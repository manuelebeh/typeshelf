mod activation;
mod adobe;
mod bridge;
mod db;
mod documents;
mod fonts;
mod formats;
mod google;
mod hosts;
mod insights;
mod libraries;
mod library;
mod machine;
#[cfg(target_os = "macos")]
mod menu;
mod migrate_from;
mod model;
mod plugin_api;
mod plugin_install;
mod pointer;
mod policy;
mod resfork;
mod subsets;
mod traits;
mod tray;
mod type1;
mod updates;
mod versions;
mod woff;

use library::journal::Op;
use library::{manage, OpenLibrary};
use machine::{MachineDb, UsageEvent, Use};
use model::{every_copy, Face, FaceDetails, GlyphOutline, IconGlyph, ImportSummary, Library, Scope};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::http::{header, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

struct AppState {
    data_dir: PathBuf,
    /// Activation and known libraries. Lock after a library session when both are needed.
    machine: Mutex<MachineDb>,
    library: RwLock<Arc<OpenLibrary>>,
    /// Fonts installed on the system, scanned in the background and cached.
    system: RwLock<Option<Arc<SystemScan>>>,
    /// Libraries the OS asked to open, until the interface takes them.
    pending_open: Mutex<Vec<String>>,
    /// Fonts and folders the OS handed over (dropped on the Dock icon, "Open with"), until the interface imports them.
    pending_import: Mutex<Vec<String>>,
    /// The fonts of the documents the plugins reported.
    documents: Mutex<documents::Documents>,
}

struct SystemScan {
    /// Every installed copy, for Insights.
    all: Vec<Face>,
    /// One face per PostScript name, for the library list and the plugins.
    unique: Vec<Face>,
    /// Face id → position in `unique`.
    by_id: HashMap<String, usize>,
}

impl SystemScan {
    fn new(all: Vec<Face>) -> Self {
        let unique = fonts::unique_faces(&all);
        let by_id = unique.iter().enumerate().map(|(i, face)| (face.id.clone(), i)).collect();
        SystemScan { all, unique, by_id }
    }
}

fn system_scan(state: &AppState) -> Arc<SystemScan> {
    if let Some(scan) = state.system.read().unwrap_or_else(|p| p.into_inner()).as_ref() {
        return scan.clone();
    }
    // Holding the write lock while scanning keeps concurrent callers from scanning twice.
    let mut cache = state.system.write().unwrap_or_else(|p| p.into_inner());
    cache.get_or_insert_with(|| Arc::new(SystemScan::new(scan_system_fonts(state)))).clone()
}

/// Reads the installed fonts, keeping what did not change since the last time.
fn scan_system_fonts(state: &AppState) -> Vec<Face> {
    let started = Instant::now();
    // The cache only saves time: without it, every file is read.
    let cache = machine(state).system_cache(&format!("{}+traits{}", env!("CARGO_PKG_VERSION"), traits::VERSION)).unwrap_or_else(|e| {
        eprintln!("system font cache: {e}");
        Default::default()
    });
    // Not locked while reading the files.
    let found = fonts::scan_system(cache);
    if let Err(e) = machine(state).update_system_cache(&found.read, &found.gone) {
        eprintln!("system font cache: {e}");
    }
    if cfg!(debug_assertions) {
        eprintln!("{} installed styles, {} files read, in {:?}", found.faces.len(), found.read.len(), started.elapsed());
    }
    found.faces
}

/// Forgets the cached system fonts, after files were added to or removed from the OS folders.
fn invalidate_system(state: &AppState) {
    *state.system.write().unwrap_or_else(|p| p.into_inner()) = None;
}

/// Library faces live in the database; system faces (`sys-…` ids) in memory.
fn lookup_face(state: &AppState, id: &str) -> Option<Face> {
    if id.starts_with("sys-") {
        let scan = system_scan(state);
        scan.by_id.get(id).map(|&i| scan.unique[i].clone())
    } else {
        current(state).lock().face(id).ok().flatten()
    }
}

#[tauri::command]
async fn system_fonts(app: AppHandle) -> CmdResult<Vec<Face>> {
    tauri::async_runtime::spawn_blocking(move || system_scan(&app.state::<AppState>()).unique.clone()).await.map_err(|e| e.to_string())
}

type CmdResult<T> = Result<T, String>;

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The open library. Holding it keeps it usable even if another one gets opened meanwhile.
fn current(state: &AppState) -> Arc<OpenLibrary> {
    state.library.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

fn machine(state: &AppState) -> std::sync::MutexGuard<'_, MachineDb> {
    state.machine.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl AppState {
    fn new(data_dir: PathBuf) -> CmdResult<AppState> {
        fs::create_dir_all(&data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
        let machine = MachineDb::open(&data_dir.join("machine.sqlite"))?;
        library::migrate::run(&data_dir, &machine, &activation::Activator::SYSTEM, now())?;
        activation::finish_batch();
        let library = manage::startup(&data_dir, &machine, now())?;
        Ok(AppState {
            data_dir,
            machine: Mutex::new(machine),
            library: RwLock::new(Arc::new(library)),
            system: RwLock::new(None),
            pending_open: Mutex::default(),
            pending_import: Mutex::default(),
            documents: Mutex::default(),
        })
    }

    /// A state over a throwaway library under `root`.
    #[cfg(test)]
    fn for_tests(root: &Path) -> Self {
        AppState::new(root.to_path_buf()).unwrap()
    }
}

// ---------------------------------------------------------------- library

#[tauri::command]
async fn load_library(app: AppHandle) -> CmdResult<Library> {
    // Off the main thread: every library file is checked, possibly on a network drive.
    tauri::async_runtime::spawn_blocking(move || library_blocking(&app.state::<AppState>())).await.map_err(|e| e.to_string())?
}

fn library_blocking(state: &AppState) -> CmdResult<Library> {
    let library = current(state);
    let mut content = {
        let session = library.lock();
        Library {
            id: library.id.clone(),
            name: library.name(),
            root: library.root.to_string_lossy().into_owned(),
            read_only: session.read_only(),
            connected: session.connected(),
            waiting: session.waiting(),
            view_only_choice: session.view_only_choice(),
            shared_by: library::location::shared_by(&library.root),
            last_change: session.last_change().map(|(device, at)| model::Change { device, at }),
            faces: session.faces()?,
            collections: session.collections()?,
            membership: session.membership()?,
            tags: session.tags()?,
            tag_membership: session.tag_membership()?,
            smart_sets: session.smart_sets()?,
            notes: session.notes()?,
            activation: subsets::reported(state)?,
            auto_activated: subsets::reported_auto(state)?,
            fonts_dir: library.fonts_dir().to_string_lossy().into_owned(),
        }
    };
    mark_available(&mut content.faces);
    attach_traits(state, &mut content.faces);
    Ok(content)
}

/// Gives each available face what its file measures to. Files that did not change since the last
/// time come from the cache; the others are read, several at a time.
fn attach_traits(state: &AppState, faces: &mut [Face]) {
    let cache = machine(state).trait_cache(traits::VERSION).unwrap_or_else(|e| {
        eprintln!("font measures cache: {e}");
        Default::default()
    });
    // One job per file, so a collection is read once.
    let mut files: std::collections::BTreeMap<&str, Vec<(u32, &str)>> = std::collections::BTreeMap::new();
    for face in faces.iter().filter(|f| f.available) {
        files.entry(face.path.as_str()).or_default().push((face.face_index, face.family.as_str()));
    }
    let jobs: Vec<_> = files.into_iter().collect();
    let results = fonts::parallel_map(&jobs, |(path, wanted)| {
        let (modified, size) = fonts::file_state(Path::new(path));
        let mut mapped = None;
        let mut found = Vec::new();
        for &(index, family) in wanted {
            let key = ((*path).to_string(), index);
            let entry = match cache.get(&key).filter(|c| c.modified == modified && c.size == size) {
                Some(known) => known.clone(),
                None => {
                    let data = mapped.get_or_insert_with(|| fonts::map(Path::new(path)).ok());
                    let Some(traits) = data.as_ref().and_then(|d| traits::measure_file(d, index, family, Path::new(path))) else {
                        continue;
                    };
                    machine::CachedTraits { modified, size, traits }
                }
            };
            found.push((key, entry));
        }
        found
    });
    let mut known: machine::TraitCache = results.into_iter().flatten().collect();
    let fresh: machine::TraitCache = known.iter().filter(|(k, v)| cache.get(*k) != Some(*v)).map(|(k, v)| (k.clone(), v.clone())).collect();
    if let Err(e) = machine(state).update_trait_cache(traits::VERSION, &fresh) {
        eprintln!("font measures cache: {e}");
    }
    for face in faces {
        face.traits = known.remove(&(face.path.clone(), face.face_index)).map(|c| c.traits).or(face.traits.take());
    }
}

/// Notes which files are there. Each is checked once, several at a time: on a network drive
/// every check is a round trip.
fn mark_available(faces: &mut [Face]) {
    let paths: Vec<String> = faces.iter().flat_map(Face::paths).cloned().collect::<BTreeSet<_>>().into_iter().collect();
    let found = fonts::parallel_map(&paths, |path| Path::new(path).exists());
    let found: HashMap<&String, bool> = paths.iter().zip(found).collect();
    for face in faces {
        face.available = found[&face.path];
        for version in &mut face.versions {
            version.available = found[&version.path];
        }
    }
}

#[tauri::command]
async fn import_paths(
    app: AppHandle,
    paths: Vec<String>,
    copy: bool,
    collections: Option<bool>,
    convert_type1: Option<bool>,
) -> CmdResult<ImportSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        import_converting(&state, paths, copy, formats::preferred(), collections.unwrap_or(false), convert_type1.unwrap_or(true))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What an import would convert, so that the user can be asked first.
#[derive(serde::Serialize)]
struct ImportPreview {
    /// Type 1 fonts, which the conversion to OpenType leaves without their hints.
    type1: usize,
}

#[tauri::command]
async fn import_preview(paths: Vec<String>) -> CmdResult<ImportPreview> {
    tauri::async_runtime::spawn_blocking(move || {
        let inputs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let found = fonts::find_files(&inputs, false);
        ImportPreview { type1: found.classic.iter().filter(|f| type1::is_type1_file(f)).count() }
    })
    .await
    .map_err(|e| e.to_string())
}

fn import_blocking(state: &AppState, paths: Vec<String>, copy: bool) -> CmdResult<ImportSummary> {
    import_preferring(state, paths, copy, formats::preferred())
}

fn import_preferring(state: &AppState, paths: Vec<String>, copy: bool, preference: formats::Preference) -> CmdResult<ImportSummary> {
    import_with(state, paths, copy, preference, false)
}

/// With `folders`, each folder imported becomes a collection, nested like the folders in it.
fn import_with(
    state: &AppState,
    paths: Vec<String>,
    copy: bool,
    preference: formats::Preference,
    folders: bool,
) -> CmdResult<ImportSummary> {
    import_converting(state, paths, copy, preference, folders, true)
}

/// With `convert_type1` off, Type 1 fonts are left out instead of being converted to OpenType.
fn import_converting(
    state: &AppState,
    paths: Vec<String>,
    copy: bool,
    preference: formats::Preference,
    folders: bool,
    convert_type1: bool,
) -> CmdResult<ImportSummary> {
    let library = current(state);
    let mut known = {
        let session = library.lock();
        if session.read_only() {
            return Err("This library is view-only".into());
        }
        session.known_versions()?
    };
    let mut summary = ImportSummary::default();
    let mut pending = Vec::new();
    // Library entries whose default copy gives way to a copy in the preferred format.
    let mut switches: Vec<(String, Face)> = Vec::new();
    let mut library_faces: Option<Vec<Face>> = None;
    let added_at = now();
    let inputs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();

    // Parsed in parallel; what is kept and copied is still decided file after file.
    let found = fonts::find_files(&inputs, folders);
    let mut unsupported = found.unsupported;
    let mut folder_of = found.folders;
    // The fonts of each folder, to put in its collection afterwards.
    let mut placed: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut files = found.fonts;
    // Classic Mac files become plain font files, which are what the library then keeps.
    for classic in &found.classic {
        if !convert_type1 && type1::is_type1_file(classic) {
            continue;
        }
        let converted = state.data_dir.join("converted");
        let mut extracted = if woff::has_woff_extension(classic) {
            // Web fonts are kept out while blocking is on; otherwise they are unpacked into plain fonts.
            if formats::is_blocked(classic, "", "") {
                summary.blocked.push(file_name(classic));
                continue;
            }
            woff::convert(classic, &converted).into_iter().collect()
        } else {
            resfork::extract(classic, &converted)
        };
        if extracted.is_empty() && !woff::has_woff_extension(classic) {
            extracted = type1::convert(classic, &converted).into_iter().collect();
        }
        if extracted.is_empty() {
            unsupported.push(classic.clone());
        }
        for font in extracted {
            if let Some(folder) = folder_of.get(classic).cloned() {
                folder_of.insert(font.clone(), folder);
            }
            files.push(font);
        }
    }
    summary.unsupported = unsupported.iter().map(|f| file_name(f)).collect();
    // Copies in the preferred format go first: of two files of one version, the first is kept.
    files.sort_by_key(|f| std::cmp::Reverse(formats::rank(f, preference)));
    let scans = fonts::parallel_map(&files, |file| fonts::scan(file, added_at));
    for (file, scanned) in files.into_iter().zip(scans) {
        // An Adobe font is licensed through the Adobe account: it is never copied into a library.
        if adobe::is_cache_path(&file) || formats::is_blocked(&file, "", "") {
            summary.blocked.push(file_name(&file));
            continue;
        }
        let scanned = match scanned {
            Ok(f) if !f.is_empty() => f,
            _ => {
                summary.failures.push(file_name(&file));
                continue;
            }
        };
        let web = scanned.iter().any(|f| formats::is_blocked(&file, &f.ps_name, &f.full_name));
        if web {
            summary.blocked.push(file_name(&file));
            continue;
        }
        if let Some(folder) = folder_of.get(&file) {
            placed.push((folder.clone(), scanned.iter().map(|f| f.ps_name.clone()).collect()));
        }
        let mut fresh: Vec<_> = scanned
            .iter()
            .filter(|f| {
                let kept = known.get(&f.ps_name).into_iter().flatten().map(Option::as_deref);
                versions::is_new(kept, f.version.as_deref())
            })
            .cloned()
            .collect();
        summary.skipped += scanned.len() - fresh.len();
        // A duplicate of a version already kept, but in the preferred format: it becomes the
        // default copy, unless the kept one is on (it stays until it is turned off).
        let wants_switch = formats::rank(&file, preference) == 1 && fresh.len() < scanned.len();
        let mut switch: Vec<Face> = Vec::new();
        if wants_switch {
            let faces = library_faces.get_or_insert_with(|| library.lock().faces().unwrap_or_default());
            for dup in scanned.iter().filter(|f| !fresh.iter().any(|n| n.id == f.id)) {
                let kept = faces.iter().find(|k| {
                    k.ps_name == dup.ps_name
                        && versions::fit(k.version.as_deref(), dup.version.as_deref()) == versions::Fit::Exact
                        && formats::rank(Path::new(&k.path), preference) == 0
                        && !switches.iter().any(|(id, _)| *id == k.id)
                });
                if let Some(kept) = kept.filter(|k| machine(state).scope_of(&k.path).unwrap_or(Scope::None) == Scope::None) {
                    switch.push(Face { id: kept.id.clone(), ..dup.clone() });
                }
            }
        }
        if fresh.is_empty() && switch.is_empty() {
            continue;
        }
        let first = fresh.first().or(switch.first()).map(|f| f.family.clone()).unwrap_or_default();
        let final_path = if should_copy(&library.root, &file, copy) {
            match copy_into_library(&library.fonts_dir(), &file, &first) {
                Ok(p) => p,
                Err(_) => {
                    summary.failures.push(file_name(&file));
                    continue;
                }
            }
        } else {
            file.clone()
        };
        for face in &mut fresh {
            face.path = final_path.to_string_lossy().into_owned();
            known.entry(face.ps_name.clone()).or_default().push(face.version.clone());
        }
        pending.extend(fresh);
        for mut face in switch {
            face.path = final_path.to_string_lossy().into_owned();
            switches.push((face.id.clone(), face));
        }
    }
    if !switches.is_empty() {
        let mut session = library.lock();
        let ops: Vec<Op> = switches.iter().map(|(id, face)| session.repoint_op(id, face)).collect();
        session.commit(ops)?;
        summary.switched = switches.len();
    }
    let added = library.lock().add_faces(&pending)?;
    (summary.imported, summary.versions) = (added.fonts, added.versions);
    if !placed.is_empty() {
        summary.collections = collect_by_folder(&mut library.lock(), &placed, added_at)?;
    }
    Ok(summary)
}

/// Puts the fonts of each folder in a collection of the folder's name, inside the one of its parent
/// folder. A collection of the same name at the same place is used again. Returns how many were made.
fn collect_by_folder(session: &mut library::Session, placed: &[(Vec<String>, Vec<String>)], at: i64) -> CmdResult<usize> {
    let ids: HashMap<String, String> = session.faces()?.into_iter().map(|f| (f.ps_name, f.id)).collect();
    let mut collections = session.collections()?;
    let mut ops = Vec::new();
    let mut members: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut made = 0;
    for (path, names) in placed {
        let mut parent: Option<String> = None;
        for name in path {
            let existing = collections.iter().find(|c| c.parent == parent && c.name == *name).map(|c| c.id.clone());
            let id = existing.unwrap_or_else(|| {
                let id = uuid::Uuid::new_v4().to_string();
                ops.push(Op::CollectionCreate { id: id.clone(), name: name.clone(), created_at: at });
                if parent.is_some() {
                    ops.push(Op::CollectionMove { id: id.clone(), parent: parent.clone() });
                }
                collections.push(model::Collection { id: id.clone(), name: name.clone(), created_at: at, parent: parent.clone() });
                made += 1;
                id
            });
            parent = Some(id);
        }
        if let Some(id) = parent {
            members.entry(id).or_default().extend(names.iter().filter_map(|n| ids.get(n).cloned()));
        }
    }
    ops.extend(
        members
            .into_iter()
            .filter(|(_, faces)| !faces.is_empty())
            .map(|(id, faces)| Op::CollectionAdd { id, faces: faces.into_iter().collect() }),
    );
    session.commit(ops)?;
    Ok(made)
}

/// Whether importing `file` into the library at `root` copies it there. A shared library
/// copies even when not asked to, since other computers cannot reach this one's folders. OS
/// fonts stay references: each computer has its own copy.
fn should_copy(root: &Path, file: &Path, asked: bool) -> bool {
    let shared = library::location::shared_by(root).is_some() && !fonts::is_system_path(file);
    (asked || shared) && !file.starts_with(root)
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn copy_into_library(root: &Path, file: &Path, family: &str) -> std::io::Result<PathBuf> {
    let safe: String = family.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    let folder = root.join(if safe.trim().is_empty() { "Sans nom".into() } else { safe });
    fs::create_dir_all(&folder)?;
    let mut dest = folder.join(file.file_name().unwrap_or_default());
    let mut n = 2;
    while dest.exists() {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let ext = file.extension().unwrap_or_default().to_string_lossy();
        dest = folder.join(format!("{stem} {n}.{ext}"));
        n += 1;
    }
    fs::copy(file, &dest)?;
    Ok(dest)
}

#[tauri::command]
fn remove_families(state: State<AppState>, families: Vec<String>) -> CmdResult<Vec<String>> {
    let library = current(&state);
    let mut session = library.lock();
    if session.read_only() {
        return Err("This library is view-only".into());
    }
    let faces = session.faces_of_families(&families)?;
    let paths: BTreeSet<String> = faces.iter().flat_map(Face::paths).cloned().collect();
    let mut errors = Vec::new();
    {
        let machine = machine(&state);
        for path in &paths {
            let previous = machine.scope_of(path)?;
            match activation::deactivate(Path::new(path), previous) {
                Ok(()) => machine.set_scope(path, Scope::None)?,
                Err(e) => errors.push(e),
            }
        }
    }
    for path in &paths {
        errors.extend(subsets::release(&state, &activation::Activator::SYSTEM, path));
    }
    activation::finish_batch();
    session.commit(vec![Op::FaceRemove { ids: faces.iter().map(|f| f.id.clone()).collect() }])?;
    // Files copied into the library go to the Trash once nothing references them.
    for path in &paths {
        if Path::new(path).starts_with(library.fonts_dir()) && Path::new(path).exists() && !session.path_in_use(path)? {
            if let Err(e) = trash::delete(path) {
                errors.push(format!("{}: {e}", file_name(Path::new(path))));
            }
        }
    }
    Ok(errors)
}

// ---------------------------------------------------------------- insights

/// Duplicates and conflicts. `refresh` rescans the OS font folders first.
#[tauri::command]
async fn insights(app: AppHandle, refresh: bool) -> CmdResult<insights::Insights> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if refresh {
            invalidate_system(&state);
        }
        insights::collect(&state, &insights::Roots::new(&current(&state).fonts_dir()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn trash_copies(app: AppHandle, paths: Vec<String>) -> CmdResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let roots = insights::Roots::new(&current(&state).fonts_dir());
        insights::trash_copies(&state, &roots, paths, |path| trash::delete(path).map_err(|e| e.to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------- activation

/// A style of a font file: what the interface turns on or off.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FaceRef {
    path: String,
    face_index: u32,
}

/// Turns styles on or off. The styles asked for are the only ones of a collection that come on:
/// see `subsets`.
#[tauri::command]
fn set_faces_activation(state: State<AppState>, faces: Vec<FaceRef>, scope: Scope) -> CmdResult<Vec<String>> {
    let wanted: BTreeSet<(String, u32)> = faces.iter().map(|f| (f.path.clone(), f.face_index)).collect();
    let errors = activate_faces(&state, &activation::Activator::SYSTEM, faces, scope)?;
    if scope != Scope::None && errors.is_empty() {
        record_uses(&state, Use::Activated, "", |f| wanted.contains(&(f.path.clone(), f.face_index)));
    }
    Ok(errors)
}

/// Notes in the journal that the library fonts matching `wanted` were used, once per font. The journal
/// is a convenience: failing to write it never fails what the user did.
pub(crate) fn record_uses(state: &AppState, kind: Use, app: &str, wanted: impl Fn(&Face) -> bool) {
    let Ok(faces) = current(state).lock().faces() else { return };
    let at = now();
    let mut seen = HashSet::new();
    let events: Vec<UsageEvent> = every_copy(&faces)
        .into_iter()
        .filter(|f| wanted(f) && seen.insert(f.ps_name.clone()))
        .map(|f| UsageEvent { ps_name: f.ps_name, family: f.family, kind, app: app.to_string(), at })
        .collect();
    record_usage(state, &events);
}

pub(crate) fn record_usage(state: &AppState, events: &[UsageEvent]) {
    if let Err(e) = machine(state).record_usage(events) {
        eprintln!("usage journal: {e}");
    }
}

/// The last use of each font within `days`, most recent first.
#[tauri::command]
fn usage_recent(state: State<AppState>, days: u32) -> CmdResult<Vec<machine::UsageRow>> {
    machine(&state).recent_usage(now() - i64::from(days) * 86400)
}

fn activate_faces(state: &AppState, os: &activation::Activator, faces: Vec<FaceRef>, scope: Scope) -> CmdResult<Vec<String>> {
    let mut by_path: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for face in faces {
        by_path.entry(face.path).or_default().insert(face.face_index);
    }
    let mut files: Vec<String> = Vec::new();
    // Styles of a collection that was on as a whole and that stay on after some were turned off.
    let mut remaining: Vec<(String, BTreeSet<u32>, Scope)> = Vec::new();
    for (path, wanted) in &by_path {
        if fonts::is_system_path(Path::new(path)) {
            continue;
        }
        let whole = machine(state).scope_of(path)?;
        if scope == Scope::None {
            // The standalone files of these styles, and the file when it is on.
            subsets::turn_off(state, os, path, Some(wanted))?;
            if whole != Scope::None {
                let left: BTreeSet<u32> = fonts::collection_faces(Path::new(path))
                    .map(|faces| faces.into_iter().map(|(i, _)| i).filter(|i| !wanted.contains(i)).collect())
                    .unwrap_or_default();
                if !left.is_empty() {
                    remaining.push((path.clone(), left, whole));
                }
                files.push(path.clone());
            }
        } else if whole != Scope::None {
            // Already on as a whole.
            files.push(path.clone());
        } else {
            let plan = subsets::plan(state, path, wanted)?;
            if plan.values().any(|file| file == path) {
                // Every style comes: the standalone files are not needed any more.
                subsets::turn_off(state, os, path, None)?;
            }
            files.extend(plan.into_values());
        }
    }
    let mut errors = activate_files(state, os, files, scope)?;
    for (path, left, scope) in remaining {
        let outcome = subsets::plan(state, &path, &left)
            .and_then(|plan| plan.into_values().try_for_each(|file| plugin_api::activate_path(state, os, &file, scope)));
        errors.extend(outcome.err());
    }
    activation::finish_batch();
    Ok(errors)
}

#[tauri::command]
fn set_activation(state: State<AppState>, paths: Vec<String>, scope: Scope) -> CmdResult<Vec<String>> {
    let wanted: BTreeSet<String> = paths.iter().cloned().collect();
    let errors = activate_files(&state, &activation::Activator::SYSTEM, paths, scope)?;
    if scope != Scope::None && errors.is_empty() {
        record_uses(&state, Use::Activated, "", |f| wanted.contains(&f.path));
    }
    Ok(errors)
}

/// Turns files on or off. Only one version of a font is on at a time: the files of the other
/// versions the open library keeps are turned off with it, unless they hold other fonts too.
fn activate_files(state: &AppState, os: &activation::Activator, paths: Vec<String>, scope: Scope) -> CmdResult<Vec<String>> {
    let faces = current(state).lock().faces()?;
    let library = every_copy(&faces);
    let paths: BTreeSet<String> = paths.into_iter().collect();
    let names: BTreeSet<String> = match faces.iter().any(|f| !f.versions.is_empty() && f.paths().any(|p| paths.contains(p))) {
        true => paths.iter().flat_map(|p| plugin_api::names_in(p, &library)).collect(),
        false => BTreeSet::new(),
    };
    let mut errors = Vec::new();
    for path in &paths {
        if scope != Scope::None && plugin_api::is_blocked_path(path, &library) {
            errors.push(format!("{}: {}", file_name(Path::new(path)), formats::BLOCKED_MESSAGE));
            continue;
        }
        // Fonts in the OS folders are always active: nothing to (un)register.
        if fonts::is_system_path(Path::new(path)) {
            continue;
        }
        let others: BTreeSet<&String> = faces
            .iter()
            .filter(|f| !f.versions.is_empty() && f.paths().any(|p| p == path))
            .flat_map(Face::paths)
            .filter(|other| !paths.contains(*other) && !fonts::is_system_path(Path::new(other)))
            .collect();
        let mut turned_off: Vec<(String, Scope)> = Vec::new();
        let mut outcome = Ok(());
        for other in others {
            // The file, and the styles of it that are on by themselves (collections).
            let mut candidates = vec![other.clone()];
            candidates.extend(machine(state).extracted_of(other)?.into_iter().map(|(file, _)| file));
            for file in candidates {
                let previous = machine(state).scope_of(&file)?;
                if previous == Scope::None || !plugin_api::names_in(&file, &library).is_subset(&names) {
                    continue;
                }
                outcome = plugin_api::activate_path(state, os, &file, Scope::None);
                if outcome.is_err() {
                    break;
                }
                turned_off.push((file, previous));
            }
            if outcome.is_err() {
                break;
            }
        }
        outcome = outcome.and_then(|()| plugin_api::activate_path(state, os, path, scope));
        if let Err(e) = outcome {
            errors.push(e);
            for (other, previous) in turned_off {
                let _ = plugin_api::activate_path(state, os, &other, previous);
            }
        }
    }
    activation::finish_batch();
    Ok(errors)
}

// ---------------------------------------------------------------- versions

/// Makes one of the other versions of a font the default one. What was on follows.
fn use_version_blocking(state: &AppState, os: &activation::Activator, id: &str, path: &str, face_index: u32) -> CmdResult<Vec<String>> {
    let library = current(state);
    let previous = {
        let mut session = library.lock();
        let face = session.face(id)?.ok_or("Font not found")?;
        let copy = face.copies().skip(1).find(|c| c.path == path && c.face_index == face_index).ok_or("Version not found")?;
        if !Path::new(&copy.path).exists() {
            return Err("The file of this version is not on this computer".into());
        }
        let op = session.repoint_op(&face.id, &copy);
        session.commit(vec![op])?;
        machine(state).scope_of(&face.path)?
    };
    match previous {
        Scope::None => Ok(Vec::new()),
        scope => activate_files(state, os, vec![path.to_string()], scope),
    }
}

/// Drops one of the other versions of a font. Its file goes to the Trash with `trash` when it
/// is in the library and nothing else uses it.
fn remove_version_blocking(
    state: &AppState,
    os: &activation::Activator,
    id: &str,
    path: &str,
    face_index: u32,
    trash: impl Fn(&Path) -> Result<(), String>,
) -> CmdResult<Vec<String>> {
    let library = current(state);
    let mut session = library.lock();
    let face = session.face(id)?.ok_or("Font not found")?;
    if !face.versions.iter().any(|v| v.path == path && v.face_index == face_index) {
        return Err("Version not found".into());
    }
    let op = session.remove_version_op(&face.id, path, face_index);
    session.commit(vec![op])?;
    let mut errors = Vec::new();
    if session.path_in_use(path)? {
        return Ok(errors);
    }
    let file = Path::new(path);
    let previous = machine(state).scope_of(path)?;
    if previous != Scope::None {
        if let Err(e) = plugin_api::activate_path(state, os, path, Scope::None) {
            errors.push(e);
        }
        activation::finish_batch();
    }
    if file.starts_with(library.fonts_dir()) && file.exists() {
        if let Err(e) = trash(file) {
            errors.push(format!("{}: {e}", file_name(file)));
        }
    }
    Ok(errors)
}

#[tauri::command]
fn use_version(state: State<AppState>, id: String, path: String, face_index: u32) -> CmdResult<Vec<String>> {
    use_version_blocking(&state, &activation::Activator::SYSTEM, &id, &path, face_index)
}

#[tauri::command]
fn remove_version(state: State<AppState>, id: String, path: String, face_index: u32) -> CmdResult<Vec<String>> {
    remove_version_blocking(&state, &activation::Activator::SYSTEM, &id, &path, face_index, |file| {
        trash::delete(file).map_err(|e| e.to_string())
    })
}

/// Unregisters every font Typeshelf activated, whatever library it came from.
#[tauri::command]
fn deactivate_all(state: State<AppState>) -> CmdResult<Vec<String>> {
    let machine = machine(&state);
    let mut errors = Vec::new();
    for (path, scope) in machine.activation()? {
        match activation::deactivate(Path::new(&path), scope) {
            Ok(()) => machine.set_scope(&path, Scope::None)?,
            Err(e) => errors.push(e),
        }
    }
    activation::finish_batch();
    Ok(errors)
}

/// Undo temporary activations (called on quit and at startup after a crash).
fn reset_temporary(state: &AppState) {
    let machine = machine(state);
    if let Ok(map) = machine.activation() {
        for (path, scope) in map {
            if scope == Scope::Temporary {
                let _ = activation::deactivate(Path::new(&path), scope);
                let _ = machine.set_scope(&path, Scope::None);
            }
        }
    }
    activation::clean_temporary_leftovers();
    activation::finish_batch();
}

/// Where the OS can report registrations (macOS), drop records it no longer knows.
fn reconcile_with_system(state: &AppState) {
    let machine = machine(state);
    if let Ok(map) = machine.activation() {
        for (path, _) in map {
            if activation::system_scope(Path::new(&path)) == Some(Scope::None) {
                let _ = machine.set_scope(&path, Scope::None);
            }
        }
    }
}

// ---------------------------------------------------------------- favorites & collections

fn commit(state: &AppState, op: Op) -> CmdResult<()> {
    current(state).lock().commit(vec![op])
}

/// Applies `op` to the ids of every face of these families.
fn commit_faces(state: &AppState, families: &[String], op: impl FnOnce(Vec<String>) -> Op) -> CmdResult<()> {
    let library = current(state);
    let mut session = library.lock();
    let ids = session.faces_of_families(families)?.into_iter().map(|f| f.id).collect();
    session.commit(vec![op(ids)])
}

fn required(name: &str) -> CmdResult<String> {
    match name.trim() {
        "" => Err("The name cannot be empty".into()),
        name => Ok(name.into()),
    }
}

#[tauri::command]
fn set_starred(state: State<AppState>, family: String, starred: bool) -> CmdResult<()> {
    commit_faces(&state, &[family], |ids| Op::FaceStar { ids, starred })
}

const NOTE_LIMIT: usize = 10_000;

#[tauri::command]
fn set_note(state: State<AppState>, family: String, note: String) -> CmdResult<()> {
    write_note(&state, family, &note)
}

fn write_note(state: &AppState, family: String, note: &str) -> CmdResult<()> {
    let note = note.trim();
    if note.chars().count() > NOTE_LIMIT {
        return Err(format!("A note holds at most {NOTE_LIMIT} characters"));
    }
    let library = current(state);
    let mut session = library.lock();
    // Leaving the field without a change must not add to the journal.
    if session.notes()?.get(&family).map_or("", String::as_str) == note {
        return Ok(());
    }
    session.commit(vec![Op::FamilyNote { family, note: note.into() }])
}

/// Puts several families under one name. Only the library's record changes, never a font file; the notes
/// of the families merged are joined under the new name.
#[tauri::command]
fn merge_families(state: State<AppState>, families: Vec<String>, into: String) -> CmdResult<()> {
    merge_families_in(&state, &families, &into)
}

fn merge_families_in(state: &AppState, families: &[String], into: &str) -> CmdResult<()> {
    let into = required(into)?;
    let library = current(state);
    let mut session = library.lock();
    if session.read_only() {
        return Err("This library is view-only".into());
    }
    let ids: Vec<String> = session.faces_of_families(families)?.into_iter().filter(|f| f.family != into).map(|f| f.id).collect();
    let mut ops = Vec::new();
    if !ids.is_empty() {
        ops.push(Op::FamilyRename { ids, family: into.clone() });
    }
    let notes = session.notes()?;
    let mut parts: Vec<&str> = notes.get(&into).map(String::as_str).into_iter().collect();
    let sources: BTreeSet<&String> = families.iter().filter(|f| **f != into && notes.contains_key(*f)).collect();
    parts.extend(sources.iter().map(|f| notes[*f].as_str()));
    if !sources.is_empty() {
        let joined: String = parts.join("\n\n").chars().take(NOTE_LIMIT).collect();
        ops.push(Op::FamilyNote { family: into.clone(), note: joined });
        ops.extend(sources.into_iter().map(|f| Op::FamilyNote { family: f.clone(), note: String::new() }));
    }
    if ops.is_empty() {
        return Ok(());
    }
    session.commit(ops)
}

#[tauri::command]
fn create_collection(state: State<AppState>, name: String) -> CmdResult<String> {
    let name = required(&name)?;
    let id = uuid::Uuid::new_v4().to_string();
    commit(&state, Op::CollectionCreate { id: id.clone(), name, created_at: now() })?;
    Ok(id)
}

#[tauri::command]
fn rename_collection(state: State<AppState>, id: String, name: String) -> CmdResult<()> {
    commit(&state, Op::CollectionRename { id, name: required(&name)? })
}

/// Puts a collection inside another (`parent`), or back at the top.
#[tauri::command]
fn move_collection(state: State<AppState>, id: String, parent: Option<String>) -> CmdResult<()> {
    let collections = current(&state).lock().collections()?;
    check_move(collections.iter().map(|c| (c.id.as_str(), c.parent.as_deref())).collect(), &id, parent.as_deref())?;
    commit(&state, Op::CollectionMove { id, parent })
}

/// Puts a tag inside another (`parent`), or back at the top.
#[tauri::command]
fn move_tag(state: State<AppState>, id: String, parent: Option<String>) -> CmdResult<()> {
    let tags = current(&state).lock().tags()?;
    check_move(tags.iter().map(|t| (t.id.as_str(), t.parent.as_deref())).collect(), &id, parent.as_deref())?;
    commit(&state, Op::TagMove { id, parent })
}

/// A collection or a tag (`nodes`: id and parent) cannot go inside itself or inside what it holds.
fn check_move(nodes: HashMap<&str, Option<&str>>, id: &str, parent: Option<&str>) -> CmdResult<()> {
    if !nodes.contains_key(id) {
        return Err("Not found".into());
    }
    let mut at = parent;
    while let Some(current) = at {
        if current == id {
            return Err("Cannot go inside itself".into());
        }
        at = *nodes.get(current).ok_or("Not found")?;
    }
    Ok(())
}

#[tauri::command]
fn delete_collection(state: State<AppState>, id: String) -> CmdResult<()> {
    commit(&state, Op::CollectionDelete { id })
}

#[tauri::command]
fn add_to_collection(state: State<AppState>, id: String, families: Vec<String>) -> CmdResult<()> {
    commit_faces(&state, &families, |faces| Op::CollectionAdd { id, faces })
}

#[tauri::command]
fn remove_from_collection(state: State<AppState>, id: String, families: Vec<String>) -> CmdResult<()> {
    commit_faces(&state, &families, |faces| Op::CollectionRemove { id, faces })
}

// ---------------------------------------------------------------- tags

const TAG_COLORS: &[&str] = &["red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "gray"];

fn validate_tag(name: &str, color: &str, rule: &Option<String>) -> CmdResult<()> {
    required(name)?;
    if !TAG_COLORS.contains(&color) {
        return Err(format!("Unknown color: {color}"));
    }
    if let Some(rule) = rule {
        serde_json::from_str::<serde_json::Value>(rule).map_err(|e| format!("Invalid rule: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn create_tag(state: State<AppState>, name: String, color: String, rule: Option<String>) -> CmdResult<String> {
    validate_tag(&name, &color, &rule)?;
    let id = uuid::Uuid::new_v4().to_string();
    commit(&state, Op::TagSave { id: id.clone(), name: name.trim().into(), color, rule, created_at: now() })?;
    Ok(id)
}

#[tauri::command]
fn update_tag(state: State<AppState>, id: String, name: String, color: String, rule: Option<String>) -> CmdResult<()> {
    validate_tag(&name, &color, &rule)?;
    let library = current(&state);
    let mut session = library.lock();
    let existing = session.tags()?.into_iter().find(|t| t.id == id).ok_or("Tag not found")?;
    session.commit(vec![Op::TagSave { id, name: name.trim().into(), color, rule, created_at: existing.created_at }])
}

/// A library that has not been used yet still has its default collections and tags in English:
/// they take the names of the interface's language. Names the person chose, and any library
/// that already holds fonts, are left alone. Returns how many were renamed.
#[tauri::command]
fn localize_defaults(state: State<AppState>, names: std::collections::BTreeMap<String, String>) -> CmdResult<usize> {
    let library = current(&state);
    let mut session = library.lock();
    if !session.faces()?.is_empty() {
        return Ok(0);
    }
    let wanted = |english: &str| names.get(english).map(|n| n.trim().to_string()).filter(|n| !n.is_empty() && n != english);
    let mut ops = Vec::new();
    for c in session.collections()? {
        if library::DEFAULT_COLLECTIONS.contains(&c.name.as_str()) {
            if let Some(name) = wanted(&c.name) {
                ops.push(Op::CollectionRename { id: c.id, name });
            }
        }
    }
    for t in session.tags()? {
        if library::DEFAULT_TAGS.contains(&t.name.as_str()) {
            if let Some(name) = wanted(&t.name) {
                ops.push(Op::TagSave { id: t.id, name, color: t.color, rule: t.rule, created_at: t.created_at });
            }
        }
    }
    let renamed = ops.len();
    if renamed > 0 {
        session.commit(ops)?;
    }
    Ok(renamed)
}

/// The texts of the menu bar in the language of the window (macOS; elsewhere there is none to change).
#[tauri::command]
fn set_menu_labels(app: tauri::AppHandle, labels: std::collections::BTreeMap<String, String>) {
    #[cfg(target_os = "macos")]
    menu::set(&app, &labels);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, labels);
}

#[tauri::command]
fn delete_tag(state: State<AppState>, id: String) -> CmdResult<()> {
    commit(&state, Op::TagDelete { id })
}

#[tauri::command]
fn set_tagged(state: State<AppState>, id: String, families: Vec<String>, tagged: bool) -> CmdResult<()> {
    tag_families(&state, id, &families, tagged)
}

fn tag_families(state: &AppState, id: String, families: &[String], tagged: bool) -> CmdResult<()> {
    let tag = current(state).lock().tags()?.into_iter().find(|t| t.id == id).ok_or("Tag not found")?;
    if tag.rule.is_some() {
        return Err("A smart tag fills itself".into());
    }
    commit_faces(state, families, |faces| Op::TagSet { id, faces, tagged })
}

// ---------------------------------------------------------------- smart sets

fn validate_smart_set(name: &str, query: &str) -> CmdResult<()> {
    required(name)?;
    serde_json::from_str::<serde_json::Value>(query).map_err(|e| format!("Invalid query: {e}"))?;
    Ok(())
}

#[tauri::command]
fn create_smart_set(state: State<AppState>, name: String, query: String) -> CmdResult<String> {
    validate_smart_set(&name, &query)?;
    let id = uuid::Uuid::new_v4().to_string();
    commit(&state, Op::SetCreate { id: id.clone(), name: name.trim().into(), query, created_at: now() })?;
    Ok(id)
}

#[tauri::command]
fn update_smart_set(state: State<AppState>, id: String, name: String, query: String) -> CmdResult<()> {
    change_smart_set(&state, id, &name, query)
}

fn change_smart_set(state: &AppState, id: String, name: &str, query: String) -> CmdResult<()> {
    validate_smart_set(name, &query)?;
    let library = current(state);
    let mut session = library.lock();
    if !session.smart_sets()?.iter().any(|s| s.id == id) {
        return Err("Smart set not found".into());
    }
    session.commit(vec![Op::SetUpdate { id, name: name.trim().into(), query }])
}

#[tauri::command]
fn delete_smart_set(state: State<AppState>, id: String) -> CmdResult<()> {
    commit(&state, Op::SetDelete { id })
}

// ---------------------------------------------------------------- details

#[tauri::command]
async fn face_details(app: AppHandle, id: String) -> CmdResult<FaceDetails> {
    tauri::async_runtime::spawn_blocking(move || {
        let face = lookup_face(&app.state::<AppState>(), &id).ok_or("Style not found")?;
        fonts::details(Path::new(&face.path), face.face_index)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------- Google Fonts

fn google_cache(state: &AppState) -> PathBuf {
    state.data_dir.join("google-fonts.json")
}

#[tauri::command]
async fn google_catalog(app: AppHandle, refresh: bool) -> CmdResult<google::GoogleCatalog> {
    google_allowed()?;
    tauri::async_runtime::spawn_blocking(move || google::catalog(&google_cache(&app.state::<AppState>()), refresh, now()))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleDownload {
    summary: ImportSummary,
    paths: Vec<String>,
}

/// Downloads a Google Fonts family into the library folder and imports it.
#[tauri::command]
async fn google_download(app: AppHandle, family: String) -> CmdResult<GoogleDownload> {
    google_allowed()?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let catalog = google::catalog(&google_cache(&state), false, now())?;
        let entry = catalog.families.iter().find(|f| f.family == family).ok_or("Family not in the Google Fonts catalog")?;
        let library = current(&state);
        if library.lock().read_only() {
            return Err("This library is view-only".into());
        }
        let files = google::download(entry, &library.fonts_dir().join("Google Fonts"))?;
        let paths: Vec<String> = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let summary = import_blocking(&state, paths.clone(), false)?;
        Ok(GoogleDownload { summary, paths })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The Google families in the library, with whether Google changed them since they were downloaded.
#[tauri::command]
async fn google_installed(app: AppHandle) -> CmdResult<Vec<google::Installed>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut catalog = google::catalog(&google_cache(&state), false, now())?;
        // A catalogue cached before the dates were kept: ask for a new one, once.
        if !catalog.families.is_empty() && catalog.families.iter().all(|f| f.last_modified.is_empty()) {
            catalog = google::catalog(&google_cache(&state), true, now()).unwrap_or(catalog);
        }
        Ok(google::installed(&current(&state).fonts_dir().join("Google Fonts"), &catalog))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct GoogleUpdate {
    /// Styles replaced by the new files.
    updated: usize,
    /// Styles the family has now and the library did not.
    added: usize,
}

/// Downloads a family again and replaces its files. The styles stay the same entries of the library,
/// with their favourites, collections and tags, and what was active is activated again.
#[tauri::command]
async fn google_update(app: AppHandle, family: String) -> CmdResult<GoogleUpdate> {
    google_allowed()?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let catalog = google::catalog(&google_cache(&state), false, now())?;
        let entry = catalog.families.iter().find(|f| f.family == family).ok_or("Family not in the Google Fonts catalog")?;
        let library = current(&state);
        if library.lock().read_only() {
            return Err("This library is view-only".into());
        }
        let root = library.fonts_dir().join("Google Fonts");
        let staging = root.join(format!(".update-{}", uuid::Uuid::new_v4()));
        let result = update_from(&state, entry, &root, &staging);
        let _ = fs::remove_dir_all(&staging);
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

fn update_from(state: &AppState, entry: &google::GoogleFamily, root: &Path, staging: &Path) -> CmdResult<GoogleUpdate> {
    // Nothing of the family is touched until every new file is here and readable.
    google::download(entry, staging)?;
    let name = google::safe_name(&entry.family);
    replace_family(state, &staging.join(&name), &root.join(&name), &activation::Activator::SYSTEM)
}

/// Moves the files of `fresh` over those of `folder`, keeps the library entries of the styles that were
/// there, and activates again what was on. Files of `folder` that `fresh` does not have are left alone.
fn replace_family(state: &AppState, fresh: &Path, folder: &Path, os: &activation::Activator) -> CmdResult<GoogleUpdate> {
    let library = current(state);
    let files: Vec<PathBuf> = fs::read_dir(fresh).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;

    // What is on goes off while its file is replaced, then on again with the same scope.
    let on: Vec<(PathBuf, Scope)> = files
        .iter()
        .map(|f| folder.join(f.file_name().unwrap_or_default()))
        .filter_map(|dest| machine(state).scope_of(&dest.to_string_lossy()).ok().filter(|s| *s != Scope::None).map(|s| (dest, s)))
        .collect();
    for (dest, scope) in &on {
        let _ = (os.off)(dest, *scope);
    }
    let mut replaced = Vec::new();
    for file in &files {
        let dest = folder.join(file.file_name().unwrap_or_default());
        fs::rename(file, &dest).or_else(|_| fs::copy(file, &dest).map(|_| ())).map_err(|e| e.to_string())?;
        replaced.push(dest);
    }
    let faces = library.lock().faces()?;
    let mut ops = Vec::new();
    {
        let session = library.lock();
        for dest in replaced.iter().filter(|p| fonts::is_font_file(p)) {
            for mut scanned in fonts::scan(dest, now()).unwrap_or_default() {
                scanned.path = dest.to_string_lossy().into_owned();
                if let Some(kept) = faces.iter().find(|f| f.path == scanned.path && f.ps_name == scanned.ps_name) {
                    ops.push(session.repoint_op(&kept.id, &scanned));
                }
            }
        }
    }
    let updated = ops.len();
    library.lock().commit(ops)?;
    for (dest, scope) in &on {
        if let Err(e) = (os.on)(dest, *scope) {
            eprintln!("{e}");
        }
    }
    if !on.is_empty() {
        activation::finish_batch();
    }
    // Styles Google added since: imported like a first download.
    let paths: Vec<String> = replaced.iter().filter(|p| fonts::is_font_file(p)).map(|p| p.to_string_lossy().into_owned()).collect();
    let added = import_blocking(state, paths, false)?.imported;
    Ok(GoogleUpdate { updated, added })
}

#[tauri::command]
async fn language_support(app: AppHandle, id: String, samples: Vec<String>) -> CmdResult<Vec<bool>> {
    tauri::async_runtime::spawn_blocking(move || {
        let face = lookup_face(&app.state::<AppState>(), &id).ok_or("Style not found")?;
        fonts::supports(Path::new(&face.path), face.face_index, &samples)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The shape of the glyph a character has in a style.
#[tauri::command]
async fn glyph_outline(app: AppHandle, id: String, character: u32) -> CmdResult<GlyphOutline> {
    tauri::async_runtime::spawn_blocking(move || {
        let face = lookup_face(&app.state::<AppState>(), &id).ok_or("Style not found")?;
        fonts::outline(Path::new(&face.path), face.face_index, character)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The shape of a glyph by its number, for the symbols no character is bound to.
#[tauri::command]
async fn glyph_outline_by_id(app: AppHandle, id: String, glyph: u16) -> CmdResult<GlyphOutline> {
    tauri::async_runtime::spawn_blocking(move || {
        let face = lookup_face(&app.state::<AppState>(), &id).ok_or("Style not found")?;
        fonts::outline_glyph(Path::new(&face.path), face.face_index, glyph)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The symbols of an icon font: characters, names and ligature words.
#[tauri::command]
async fn icon_glyphs(app: AppHandle, id: String) -> CmdResult<Vec<IconGlyph>> {
    tauri::async_runtime::spawn_blocking(move || {
        let face = lookup_face(&app.state::<AppState>(), &id).ok_or("Style not found")?;
        fonts::icon_glyphs(Path::new(&face.path), face.face_index)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// For each (face id, text) pair, the characters of the text the face cannot draw.
/// A face that is not found gives an empty list: the preview then simply shows no mark.
#[tauri::command]
async fn missing_characters(app: AppHandle, requests: Vec<(String, String)>) -> CmdResult<Vec<Vec<u32>>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let jobs: Vec<_> = requests.into_iter().map(|(id, text)| (lookup_face(&state, &id), text)).collect();
        Ok(fonts::parallel_map(&jobs, |(face, text)| {
            face.as_ref().and_then(|f| fonts::missing(Path::new(&f.path), f.face_index, text).ok()).unwrap_or_default()
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Serves `tsfont://localhost/<face id>` so the web view can preview any face,
/// activated or not, including faces inside .ttc/.otc collections.
fn serve_font(app: &AppHandle, uri_path: &str) -> Response<Vec<u8>> {
    let not_found = || Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap();
    let state = app.state::<AppState>();
    // `<library id>~<face id>`: two copies of a library share their face ids, not their files.
    let id = uri_path.trim_start_matches('/');
    let id = match id.split_once('~') {
        Some((library, face)) if library == current(&state).id => face,
        Some(_) => return not_found(),
        None => id,
    };
    let Some(face) = lookup_face(&state, id) else {
        return not_found();
    };
    let Some(bytes) = fonts::map(Path::new(&face.path)).ok().and_then(|d| fonts::face_bytes(&d, face.face_index)) else {
        return not_found();
    };
    let mime = if bytes.starts_with(b"OTTO") { "font/otf" } else { "font/ttf" };
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
        .body(bytes)
        .unwrap()
}

/// Serves `tsdesign://localhost/<id>`: the picture of the artboard a plugin sent.
fn serve_backdrop(uri_path: &str) -> Response<Vec<u8>> {
    let found = uri_path.trim_start_matches('/').parse().ok().and_then(|id| bridge::global().backdrop(id));
    let Some((bytes, mime)) = found else {
        return Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap();
    };
    Response::builder().header(header::CONTENT_TYPE, mime).header(header::CACHE_CONTROL, "no-store").body(bytes).unwrap()
}

// ---------------------------------------------------------------- plugins

/// Turns on the fonts of a document's card (all the ones still to activate when `names` is empty).
#[tauri::command]
async fn document_activate(app: AppHandle, client: String, document: Option<String>, names: Vec<String>, google: bool) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let change =
            plugin_api::activate_for_document(&state, &activation::Activator::SYSTEM, &client, document.as_deref(), &names, google)?;
        // The card and the library follow through the event the plugins' requests send too.
        app.emit("document-fonts", change).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The preferred format ("any", "otf" or "ttf") and whether web fonts are kept out.
#[tauri::command]
fn font_preferences(format: String, block_web: bool) {
    let format = policy::all().get("fontFormat").cloned().unwrap_or(format);
    formats::configure(&format, policy::flag_or("blockWebFonts", block_web));
}

#[tauri::command]
fn plugin_api_status() -> plugin_api::ApiStatus {
    plugin_api::status()
}

#[tauri::command]
fn plugin_api_config(enabled: bool, google: bool, family: bool, ask: bool) -> plugin_api::ApiStatus {
    let (enabled, google, family, ask) = (
        policy::flag_or("plugins", enabled),
        policy::flag_or("pluginsGoogle", google),
        policy::flag_or("pluginsFamily", family),
        policy::flag_or("pluginsAsk", ask),
    );
    plugin_api::configure(enabled, google, family, ask)
}

/// The design applications whose Typeshelf plugin is running.
/// The applications Typeshelf can script itself, and which of them are turned on.
/// Sets the key combination that brings Typeshelf forward from any application (`None` turns it off).
#[tauri::command]
fn global_shortcut_set(app: AppHandle, accelerator: Option<String>) -> CmdResult<()> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    if let Some(accelerator) = accelerator.filter(|a| !a.is_empty()) {
        let shortcut: tauri_plugin_global_shortcut::Shortcut = accelerator.parse().map_err(|e| format!("{e}"))?;
        shortcuts.register(shortcut).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn hosts_status() -> Vec<hosts::HostState> {
    hosts::status()
}

#[tauri::command]
fn hosts_config(enabled: Vec<String>) -> Vec<hosts::HostState> {
    hosts::configure(enabled)
}

#[tauri::command]
fn bridge_apps() -> Vec<bridge::ConnectedApp> {
    bridge::global().connected(Instant::now())
}

/// A font let go outside the window: the application under the pointer gets it, when it has a plugin.
/// `None` when the pointer is over anything else, Typeshelf included.
#[tauri::command]
async fn bridge_drop(app: AppHandle, ps_name: String) -> CmdResult<Option<BridgeDrop>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(owner) = pointer::app_under_cursor() else { return Ok(None) };
        let dropped = plugin_api::drop_font(&app.state::<AppState>(), &owner, &ps_name)?;
        Ok(dropped.map(|(client, id)| BridgeDrop { client, id }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
struct BridgeDrop {
    client: String,
    id: u64,
}

/// The fonts of the documents the plugins reported lately, most recent first.
#[tauri::command]
fn document_reports(state: State<'_, AppState>) -> Vec<documents::Report> {
    state.documents.lock().unwrap_or_else(|p| p.into_inner()).reports()
}

#[tauri::command]
async fn bridge_apply(app: AppHandle, client: String, ps_name: String) -> CmdResult<u64> {
    tauri::async_runtime::spawn_blocking(move || plugin_api::apply_font(&app.state::<AppState>(), &client, &ps_name))
        .await
        .map_err(|e| e.to_string())?
}

/// Asks an application for its selected text; the answer comes as a `bridge-result` event.
#[tauri::command]
fn bridge_request_selection(client: String) -> CmdResult<u64> {
    bridge::global().enqueue(Instant::now(), &client, bridge::SELECTION, None)
}

fn plugin_env(app: &AppHandle) -> CmdResult<plugin_install::Env> {
    let resources = app.path().resource_dir().map_err(|e| e.to_string())?.join("plugins");
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    plugin_install::Env::new(resources, data_dir).ok_or_else(|| "Plugins cannot be installed on this system".to_string())
}

/// The bundled plugins and whether each one is installed. Only Figma's on Linux.
#[tauri::command]
async fn plugins_list(app: AppHandle) -> CmdResult<Vec<plugin_install::PluginState>> {
    tauri::async_runtime::spawn_blocking(move || Ok(plugin_env(&app).map(|env| plugin_install::list(&env)).unwrap_or_default()))
        .await
        .map_err(|e| e.to_string())?
}

/// Google Fonts is turned off by the organisation.
fn google_allowed() -> CmdResult<()> {
    if policy::flag("google") == Some(false) {
        return Err("Google Fonts is turned off by your organization".into());
    }
    Ok(())
}

#[tauri::command]
async fn plugin_install(app: AppHandle, id: String) -> CmdResult<plugin_install::InstallOutcome> {
    if policy::flag("pluginInstall") == Some(false) {
        return Err("Installing plugins is turned off by your organization".into());
    }
    tauri::async_runtime::spawn_blocking(move || plugin_install::install(&plugin_env(&app)?, &id)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn plugin_uninstall(app: AppHandle, id: String) -> CmdResult<plugin_install::PluginState> {
    tauri::async_runtime::spawn_blocking(move || plugin_install::uninstall(&plugin_env(&app)?, &id)).await.map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------- entry point

/// Keeps what the OS handed over for the interface, and tells it when it listens already: the libraries
/// to open, and the font files and folders to import.
fn request_open(app: &AppHandle, paths: impl IntoIterator<Item = PathBuf>) {
    let (libraries, imports) = sort_opened(paths);
    let Some(state) = app.try_state::<AppState>() else { return };
    if !libraries.is_empty() {
        state.pending_open.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(libraries);
        let _ = app.emit("open-library", ());
    }
    if !imports.is_empty() {
        state.pending_import.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(imports);
        let _ = app.emit("import-paths", ());
    }
}

/// Splits what was opened into libraries and things to import (font files, folders). The rest is ignored.
fn sort_opened(paths: impl IntoIterator<Item = PathBuf>) -> (Vec<String>, Vec<String>) {
    let (mut libraries, mut imports) = (Vec::new(), Vec::new());
    for path in paths {
        let text = path.to_string_lossy().into_owned();
        if library::manifest::is_library_path(&path) {
            libraries.push(text);
        } else if path.is_dir() || fonts::is_font_file(&path) || resfork::has_classic_extension(&path) || type1::has_type1_extension(&path)
        {
            imports.push(text);
        }
    }
    (libraries, imports)
}

#[tauri::command]
fn take_pending_import(state: State<AppState>) -> Vec<String> {
    std::mem::take(&mut state.pending_import.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

#[tauri::command]
fn take_pending_open(state: State<AppState>) -> Vec<String> {
    std::mem::take(&mut state.pending_open.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // First: a second launch hands its files to the running app and stops.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            tray::show(app);
            request_open(app, args.iter().skip(1).map(|a| Path::new(&cwd).join(a)));
        }))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    // The shortcut that brings Typeshelf forward, with the cursor in the search field.
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                        let _ = app.emit("focus-search", ());
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("tsfont", |ctx, request| serve_font(ctx.app_handle(), request.uri().path()))
        .register_uri_scheme_protocol("tsdesign", |_, request| serve_backdrop(request.uri().path()))
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let state = AppState::new(data_dir)?;
            reset_temporary(&state);
            reconcile_with_system(&state);
            app.manage(state);
            app.manage(updates::Pending::default());
            // Windows and Linux pass the file that was double-clicked as an argument.
            request_open(app.handle(), std::env::args_os().skip(1).map(PathBuf::from));
            // Warm the system font list so the sidebar fills quickly.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                system_scan(&handle.state::<AppState>());
            });
            // Started at login with the icon kept: no window until it is asked for.
            let state = app.state::<AppState>();
            let icon = tray::wanted(&state.data_dir);
            tray::start(app.handle());
            #[cfg(target_os = "macos")]
            menu::start(app.handle());
            if icon && tray::started_hidden() {
                tray::hide(app.handle());
            } else if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
            }
            plugin_api::start(app.handle().clone());
            hosts::start(app.handle().clone());
            libraries::watch(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && tray::keeping() {
                    api.prevent_close();
                    tray::hide(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            tray::tray_config,
            tray::autostart_get,
            tray::autostart_set,
            migrate_from::migration_sources,
            policy::managed_settings,
            load_library,
            system_fonts,
            insights,
            trash_copies,
            import_paths,
            import_preview,
            remove_families,
            set_activation,
            set_faces_activation,
            usage_recent,
            use_version,
            remove_version,
            deactivate_all,
            document_reports,
            take_pending_open,
            take_pending_import,
            libraries::list_libraries,
            libraries::create_library,
            localize_defaults,
            set_menu_labels,
            libraries::open_library,
            libraries::switch_library,
            libraries::move_library,
            libraries::forget_library,
            libraries::set_view_only,
            libraries::sync_library,
            set_starred,
            set_note,
            merge_families,
            create_collection,
            rename_collection,
            move_collection,
            move_tag,
            delete_collection,
            add_to_collection,
            remove_from_collection,
            create_tag,
            update_tag,
            delete_tag,
            set_tagged,
            create_smart_set,
            update_smart_set,
            delete_smart_set,
            face_details,
            language_support,
            missing_characters,
            glyph_outline,
            glyph_outline_by_id,
            icon_glyphs,
            google_catalog,
            google_download,
            google_installed,
            google_update,
            plugin_api_status,
            plugin_api_config,
            font_preferences,
            document_activate,
            plugins_list,
            plugin_install,
            plugin_uninstall,
            bridge_apps,
            hosts_status,
            global_shortcut_set,
            hosts_config,
            bridge_apply,
            bridge_drop,
            bridge_request_selection,
            updates::update_check,
            updates::update_install,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Typeshelf");

    app.run(|handle, event| match event {
        RunEvent::Exit => reset_temporary(&handle.state::<AppState>()),
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => request_open(handle, urls.iter().filter_map(|u| u.to_file_path().ok())),
        // Opened again from the Dock, Finder or Spotlight while the window is hidden in the menu bar.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { has_visible_windows, .. } if !has_visible_windows => tray::show(handle),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    /// The measures of a library font are attached, cached, and read from the cache the next time.
    #[test]
    fn attaches_and_caches_the_traits_of_library_fonts() {
        let Some(font) = [
            "/System/Library/Fonts/Supplemental/Georgia.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "C:\\Windows\\Fonts\\georgia.ttf",
        ]
        .into_iter()
        .map(Path::new)
        .find(|p| p.exists()) else {
            return;
        };
        let state = AppState::for_tests(&std::env::temp_dir().join(format!("typeshelf-traits-{}", uuid::Uuid::new_v4())));
        let mut faces = fonts::scan(font, 0).unwrap();
        for face in &mut faces {
            face.traits = None;
        }
        attach_traits(&state, &mut faces);
        assert!(faces[0].traits.as_ref().is_some_and(|t| t.scripts.contains(&"latin".to_string())));
        let cache = machine(&state).trait_cache(traits::VERSION).unwrap();
        assert_eq!(cache.len(), faces.len());

        // A second pass answers from the cache with the same measures.
        let measured = faces[0].traits.clone();
        faces[0].traits = None;
        attach_traits(&state, &mut faces);
        assert_eq!(faces[0].traits, measured);
    }

    use super::*;

    fn temp_root(kind: &str) -> PathBuf {
        std::env::temp_dir().join(format!("typeshelf-{kind}-{}", uuid::Uuid::new_v4()))
    }

    fn content(state: &AppState) -> serde_json::Value {
        serde_json::to_value(library_blocking(state).unwrap()).unwrap()
    }

    #[test]
    fn new_library_seeds_defaults_once() {
        let root = temp_root("seed");
        let state = AppState::for_tests(&root);
        let session = current(&state);
        assert_eq!(session.lock().collections().unwrap().len(), 4);
        let tags = session.lock().tags().unwrap();
        assert_eq!((tags.len(), tags.iter().filter(|t| t.rule.is_some()).count()), (7, 3));
        for tag in &tags {
            if let Some(rule) = &tag.rule {
                serde_json::from_str::<serde_json::Value>(rule).expect("valid default rule");
            }
        }
        commit(&state, Op::TagDelete { id: tags[0].id.clone() }).unwrap();
        drop((session, state));
        // Reopening must not bring back what the user deleted.
        assert_eq!(current(&AppState::for_tests(&root)).lock().tags().unwrap().len(), 6);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn replay_matches_direct_writes() {
        let root = temp_root("replay");
        let state = AppState::for_tests(&root);
        let col = create_collection_in(&state, "Brand");
        let set = SetIds::new(&state);
        commit(&state, Op::CollectionRename { id: col.clone(), name: "Brand 2".into() }).unwrap();
        change_smart_set(&state, set.0.clone(), "Heavy", r#"{"search":"x"}"#.into()).unwrap();
        write_note(&state, "Inter".into(), "For titles").unwrap();
        let before = content(&state);
        drop(state);
        // The cache is only a cache.
        fs::remove_dir_all(root.join("Caches")).unwrap();
        assert_eq!(content(&AppState::for_tests(&root)), before);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn collections_nest_without_loops() {
        let root = temp_root("nesting");
        let state = AppState::for_tests(&root);
        let [a, b, c] = ["A", "B", "C"].map(|name| create_collection_in(&state, name));
        let parents = |state: &AppState| {
            let mut found: Vec<_> = current(state)
                .lock()
                .collections()
                .unwrap()
                .into_iter()
                .filter(|c| c.name.len() == 1)
                .map(|c| (c.name, c.parent))
                .collect();
            found.sort();
            found
        };
        move_collection_in(&state, &b, Some(&a)).unwrap();
        move_collection_in(&state, &c, Some(&b)).unwrap();
        assert_eq!(parents(&state), [("A".into(), None), ("B".into(), Some(a.clone())), ("C".into(), Some(b.clone()))]);
        // Inside itself, or inside what it holds.
        assert!(move_collection_in(&state, &a, Some(&a)).is_err());
        assert!(move_collection_in(&state, &a, Some(&c)).is_err());
        // A journal that says so anyway (two computers moved things the other way) is not followed.
        commit(&state, Op::CollectionMove { id: a.clone(), parent: Some(c.clone()) }).unwrap();
        assert_eq!(parents(&state)[0], ("A".into(), None));
        // Deleting B lifts C up to A.
        commit(&state, Op::CollectionDelete { id: b }).unwrap();
        assert_eq!(parents(&state), [("A".into(), None), ("C".into(), Some(a.clone()))]);
        move_collection_in(&state, &c, None).unwrap();
        assert_eq!(parents(&state), [("A".into(), None), ("C".into(), None)]);
        // Replaying the journal gives the same tree.
        drop(state);
        fs::remove_dir_all(root.join("Caches")).unwrap();
        assert_eq!(parents(&AppState::for_tests(&root)), [("A".into(), None), ("C".into(), None)]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tags_nest_like_collections() {
        let root = temp_root("tag-nesting");
        let state = AppState::for_tests(&root);
        let save = |id: &str| {
            commit(&state, Op::TagSave { id: id.into(), name: id.into(), color: "red".into(), rule: None, created_at: 1 }).unwrap();
        };
        for id in ["x", "y", "z"] {
            save(id);
        }
        let parents = |state: &AppState| {
            let mut found: Vec<_> =
                current(state).lock().tags().unwrap().into_iter().filter(|t| t.id.len() == 1).map(|t| (t.id, t.parent)).collect();
            found.sort();
            found
        };
        commit(&state, Op::TagMove { id: "y".into(), parent: Some("x".into()) }).unwrap();
        commit(&state, Op::TagMove { id: "z".into(), parent: Some("y".into()) }).unwrap();
        commit(&state, Op::TagMove { id: "x".into(), parent: Some("z".into()) }).unwrap();
        assert_eq!(parents(&state), [("x".into(), None), ("y".into(), Some("x".into())), ("z".into(), Some("y".into()))]);
        let tags = current(&state).lock().tags().unwrap();
        assert!(check_move(tags.iter().map(|t| (t.id.as_str(), t.parent.as_deref())).collect(), "x", Some("z")).is_err());
        commit(&state, Op::TagDelete { id: "y".into() }).unwrap();
        assert_eq!(parents(&state), [("x".into(), None), ("z".into(), Some("x".into()))]);
        drop(state);
        fs::remove_dir_all(root.join("Caches")).unwrap();
        assert_eq!(parents(&AppState::for_tests(&root)), [("x".into(), None), ("z".into(), Some("x".into()))]);
        let _ = fs::remove_dir_all(&root);
    }

    fn move_collection_in(state: &AppState, id: &str, parent: Option<&str>) -> CmdResult<()> {
        let collections = current(state).lock().collections()?;
        check_move(collections.iter().map(|c| (c.id.as_str(), c.parent.as_deref())).collect(), id, parent)?;
        commit(state, Op::CollectionMove { id: id.into(), parent: parent.map(String::from) })
    }

    fn create_collection_in(state: &AppState, name: &str) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        commit(state, Op::CollectionCreate { id: id.clone(), name: name.into(), created_at: 1 }).unwrap();
        id
    }

    struct SetIds(String);

    impl SetIds {
        fn new(state: &AppState) -> Self {
            commit(state, Op::SetCreate { id: "s1".into(), name: "Bold".into(), query: "{}".into(), created_at: 1 }).unwrap();
            SetIds("s1".into())
        }
    }

    #[test]
    fn notes_are_kept_by_family_name() {
        let root = temp_root("notes");
        let state = AppState::for_tests(&root);
        let library = current(&state);
        let notes = || library.lock().notes().unwrap();
        let journal = || fs::read_to_string(library::journal::files(&library.root).unwrap().remove(0)).unwrap();

        // No face of that name is needed: removing a font and importing it again keeps its note.
        write_note(&state, "Inter".into(), "  For titles \n").unwrap();
        assert_eq!(notes()["Inter"], "For titles");
        let before = journal();
        write_note(&state, "Inter".into(), "For titles").unwrap();
        write_note(&state, "Other".into(), "   ").unwrap();
        assert_eq!(journal(), before);

        write_note(&state, "Inter".into(), "For body text").unwrap();
        assert_eq!(notes()["Inter"], "For body text");
        assert!(write_note(&state, "Inter".into(), &"é".repeat(NOTE_LIMIT + 1)).is_err());
        write_note(&state, "Inter".into(), "").unwrap();
        assert!(notes().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn shared_libraries_always_copy() {
        let local = Path::new("/home/a/Fonts.typeshelf");
        let shared = Path::new("/home/a/Dropbox/Team.typeshelf");
        let file = Path::new("/home/a/Downloads/x.ttf");
        assert!(!should_copy(local, file, false) && should_copy(local, file, true));
        assert!(should_copy(shared, file, false));
        // Already inside the package, as downloaded Google fonts are.
        assert!(!should_copy(shared, &shared.join("Fonts").join("x.ttf"), true));
        let system = fonts::system_font_dirs().remove(0).join("x.ttf");
        assert!(!should_copy(shared, &system, false) && should_copy(shared, &system, true));
    }

    #[test]
    fn commands_refuse_invalid_input_before_journaling() {
        let root = temp_root("refuse");
        let state = AppState::for_tests(&root);
        let journal = || {
            let file = library::journal::files(&current(&state).root).unwrap().remove(0);
            fs::read_to_string(file).unwrap()
        };
        let before = journal();
        assert!(change_smart_set(&state, "missing".into(), "x", "{}".into()).is_err());
        assert!(tag_families(&state, "missing".into(), &[], true).is_err());
        let smart = current(&state).lock().tags().unwrap().into_iter().find(|t| t.rule.is_some()).unwrap();
        assert!(tag_families(&state, smart.id, &[], true).is_err());
        assert!(required("  ").is_err());
        assert!(validate_smart_set(" ", "{}").is_err());
        assert!(validate_smart_set("x", "{not json").is_err());
        assert!(validate_tag("x", "red", &Some("{pas du json".into())).is_err());
        assert!(validate_tag("x", "fuchsia", &None).is_err());
        assert_eq!(journal(), before);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn one_version_is_on_at_a_time_and_versions_are_swapped_and_dropped() {
        let root = temp_root("versions");
        let state = AppState::for_tests(&root);
        let library = current(&state);
        let off = |_: &Path, _: Scope| Ok(());
        let os = activation::Activator { on: &|_, _| Ok(()), off: &off };
        let [v1, v2] = ["1.0", "2.0"].map(|version| {
            let path = library.fonts_dir().join(format!("{version}.ttf"));
            fs::write(&path, b"font").unwrap();
            let path = path.to_string_lossy().into_owned();
            let face: Face = serde_json::from_value(serde_json::json!({
                "id": version, "path": path, "faceIndex": 0, "psName": "TypeshelfSwap-Regular", "family": "Typeshelf Swap",
                "style": "Regular", "fullName": "Typeshelf Swap", "weight": 400, "width": 5, "italic": false, "mono": false,
                "classification": "sans", "version": version, "designer": null, "manufacturer": null, "license": null,
                "copyright": null, "glyphCount": 1, "variable": false, "features": [], "starred": false, "addedAt": 0,
                "available": true, "importedOn": null
            }))
            .unwrap();
            library.lock().add_faces(&[face]).unwrap();
            path
        });
        let scopes = || [&v1, &v2].map(|p| machine(&state).scope_of(p).unwrap());
        let activate = |path: &str, scope| activate_files(&state, &os, vec![path.to_string()], scope).unwrap();

        // As a plugin would for a document: the other version is on. Turning the font on replaces it.
        plugin_api::activate_path(&state, &os, &v2, Scope::Temporary).unwrap();
        assert!(activate(&v1, Scope::Persistent).is_empty());
        assert_eq!(scopes(), [Scope::Persistent, Scope::None]);
        // Turning the font off turns off whichever version is on.
        plugin_api::activate_path(&state, &os, &v2, Scope::Temporary).unwrap();
        activate(&v1, Scope::None);
        assert_eq!(scopes(), [Scope::None, Scope::None]);

        // A file the system refuses leaves the other version as it was.
        activate(&v1, Scope::Persistent);
        let refusing = activation::Activator { on: &|p, _| if p.ends_with("2.0.ttf") { Err("refused".into()) } else { Ok(()) }, off: &off };
        assert_eq!(activate_files(&state, &refusing, vec![v2.clone()], Scope::Temporary).unwrap(), ["refused"]);
        assert_eq!(scopes(), [Scope::Persistent, Scope::None]);

        use_version_blocking(&state, &os, "1.0", &v2, 0).unwrap();
        assert_eq!(library.lock().face("1.0").unwrap().unwrap().version.as_deref(), Some("2.0"));
        assert_eq!(scopes(), [Scope::None, Scope::Persistent]);

        let trash = |file: &Path| fs::remove_file(file).map_err(|e| e.to_string());
        assert!(remove_version_blocking(&state, &os, "1.0", &v2, 0, trash).is_err(), "the default one stays");
        assert!(remove_version_blocking(&state, &os, "1.0", &v1, 0, trash).unwrap().is_empty());
        assert!(!Path::new(&v1).exists() && Path::new(&v2).exists());
        assert!(library.lock().face("1.0").unwrap().unwrap().versions.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn another_version_replaces_the_styles_of_a_collection_that_were_on_alone() {
        let root = temp_root("collection-versions");
        let state = AppState::for_tests(&root);
        let library = current(&state);
        let os = activation::Activator { on: &|_, _| Ok(()), off: &|_, _| Ok(()) };
        let ps = "TypeshelfSwap-Regular";
        let (v1, v2) = (library.fonts_dir().join("v1.ttc"), library.fonts_dir().join("v2.ttf"));
        let other = subsets::tests::named_font("TypeshelfSwap-Other");
        fs::write(&v1, subsets::tests::join(&[other, subsets::tests::named_font(ps)])).unwrap();
        fs::write(&v2, subsets::tests::named_font(ps)).unwrap();
        let face = |path: &Path, index: u32, version: &str| -> Face {
            serde_json::from_value(serde_json::json!({
                "id": version, "path": path, "faceIndex": index, "psName": ps, "family": "Typeshelf Swap",
                "style": "Regular", "fullName": "Typeshelf Swap", "weight": 400, "width": 5, "italic": false, "mono": false,
                "classification": "sans", "version": version, "designer": null, "manufacturer": null, "license": null,
                "copyright": null, "glyphCount": 1, "variable": false, "features": [], "starred": false, "addedAt": 0,
                "available": true, "importedOn": null
            }))
            .unwrap()
        };
        library.lock().add_faces(&[face(&v1, 1, "1.0")]).unwrap();
        library.lock().add_faces(&[face(&v2, 0, "2.0")]).unwrap();
        let (v1, v2) = (v1.to_string_lossy().into_owned(), v2.to_string_lossy().into_owned());

        // Style 1 of the collection is on by itself, then version 2 is turned on.
        let faces = |path: &str, index| vec![FaceRef { path: path.to_string(), face_index: index }];
        assert!(activate_faces(&state, &os, faces(&v1, 1), Scope::Persistent).unwrap().is_empty());
        assert_eq!(subsets::scope_of_face(&state, &v1, 1), Scope::Persistent);
        assert!(activate_faces(&state, &os, faces(&v2, 0), Scope::Persistent).unwrap().is_empty());
        assert_eq!(subsets::scope_of_face(&state, &v1, 1), Scope::None, "the style of the other version is off");
        assert_eq!(machine(&state).scope_of(&v2).unwrap(), Scope::Persistent);
        let _ = fs::remove_dir_all(root);
    }

    /// Files are read in parallel: what is kept still follows their order.
    #[test]
    fn imports_files_in_order() {
        let candidates = [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        let Some(font) = candidates.iter().map(PathBuf::from).find(|p| p.exists()) else {
            return;
        };
        let root = temp_root("order");
        let state = AppState::for_tests(&root);
        let source = root.join("source");
        fs::create_dir_all(&source).unwrap();
        let files = ["first.ttf", "broken.ttf", "again.ttf"].map(|name| source.join(name));
        fs::copy(&font, &files[0]).unwrap();
        fs::write(&files[1], b"not a font").unwrap();
        fs::copy(&font, &files[2]).unwrap();

        let paths = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        let summary = import_blocking(&state, paths, false).unwrap();
        assert_eq!((summary.imported, summary.skipped, summary.failures), (1, 1, vec!["broken.ttf".to_string()]));
        let mut library = library_blocking(&state).unwrap();
        assert_eq!(library.faces[0].path, files[0].to_string_lossy());
        assert!(library.faces[0].available);
        fs::remove_file(&files[0]).unwrap();
        mark_available(&mut library.faces);
        assert!(!library.faces[0].available);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn opened_things_go_to_libraries_or_imports() {
        let root = temp_root("opened");
        let (folder, font, library) = (root.join("Fonts"), root.join("a.otf"), root.join("Team.typeshelf"));
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&library).unwrap();
        fs::write(&font, b"x").unwrap();
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let other = root.join("notes.txt");
        fs::write(&other, b"x").unwrap();
        let (libraries, imports) = sort_opened([library.clone(), folder.clone(), font.clone(), other]);
        assert_eq!((libraries, imports), (vec![text(&library)], vec![text(&folder), text(&font)]));
        let _ = fs::remove_dir_all(root);
    }

    /// Two different system fonts, to tell what lands in which folder.
    fn two_fonts() -> Option<(PathBuf, PathBuf)> {
        let pairs = [
            ("/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
            ("C:\\Windows\\Fonts\\arial.ttf", "C:\\Windows\\Fonts\\arialbd.ttf"),
            ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
        ];
        pairs.iter().map(|(a, b)| (PathBuf::from(a), PathBuf::from(b))).find(|(a, b)| a.exists() && b.exists())
    }

    /// A `.dfont` is imported through the plain font files cut out of it.
    #[test]
    fn import_reads_a_dfont() {
        let real = Path::new(
            "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Fonts/ApplicationSupport/GenevaCY.dfont",
        );
        if !real.exists() {
            return;
        }
        let root = temp_root("dfont");
        let state = AppState::for_tests(&root);
        let folder = root.join("Classic");
        fs::create_dir_all(&folder).unwrap();
        fs::copy(real, folder.join("Geneva.dfont")).unwrap();
        let summary = import_with(&state, vec![folder.to_string_lossy().into_owned()], false, formats::Preference::Any, true).unwrap();
        assert!(summary.imported >= 1 && summary.unsupported.is_empty() && summary.failures.is_empty(), "{summary:?}");
        let faces = current(&state).lock().faces().unwrap();
        assert!(faces.iter().all(|f| f.path.contains("converted")), "{:?}", faces.iter().map(|f| &f.path).collect::<Vec<_>>());
        let _ = fs::remove_dir_all(root);
    }

    /// A Type 1 font is imported through the OpenType file made from it; its metrics files are left out of the count.
    #[test]
    fn import_converts_a_type1_font() {
        let root = temp_root("type1");
        let state = AppState::for_tests(&root);
        let folder = root.join("Old");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Sans.pfb"), type1::tests::sample_pfb()).unwrap();
        fs::write(folder.join("Sans.pfm"), b"metrics").unwrap();
        fs::write(folder.join("Sans.afm"), b"metrics").unwrap();
        let summary = import_with(&state, vec![folder.to_string_lossy().into_owned()], false, formats::Preference::Any, true).unwrap();
        assert!(summary.imported >= 1 && summary.unsupported.is_empty() && summary.failures.is_empty(), "{summary:?}");
        let faces = current(&state).lock().faces().unwrap();
        assert!(
            faces.iter().any(|f| f.family == "Test Sans" && f.path.contains("converted") && f.path.ends_with(".otf")),
            "{:?}",
            faces.iter().map(|f| (&f.family, &f.path)).collect::<Vec<_>>()
        );
        let _ = fs::remove_dir_all(root);
    }

    /// Declining the conversion leaves Type 1 fonts out; the preview counts them first.
    #[test]
    fn type1_fonts_can_be_declined() {
        let root = temp_root("type1-declined");
        let state = AppState::for_tests(&root);
        let folder = root.join("Old");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Sans.pfb"), type1::tests::sample_pfb()).unwrap();
        let paths = vec![folder.to_string_lossy().into_owned()];
        let found = fonts::find_files(std::slice::from_ref(&folder), false);
        assert_eq!(found.classic.iter().filter(|f| type1::is_type1_file(f)).count(), 1);
        let summary = import_converting(&state, paths, false, formats::Preference::Any, false, false).unwrap();
        assert_eq!((summary.imported, summary.unsupported.len(), summary.failures.len()), (0, 0, 0), "{summary:?}");
        assert!(current(&state).lock().faces().unwrap().is_empty());
        let _ = fs::remove_dir_all(root);
    }

    /// Each folder imported becomes a collection, nested like the folders; formats not read are counted.
    #[test]
    fn import_makes_collections_from_folders() {
        let Some((regular, bold)) = two_fonts() else { return };
        let root = temp_root("folders");
        let state = AppState::for_tests(&root);
        let top = root.join("Brand");
        fs::create_dir_all(top.join("Bold")).unwrap();
        fs::copy(&regular, top.join("a.ttf")).unwrap();
        fs::copy(&bold, top.join("Bold").join("b.ttf")).unwrap();
        fs::write(top.join("c.eot"), b"web").unwrap();
        fs::write(top.join("._hidden.woff"), b"junk").unwrap();
        let path = top.to_string_lossy().into_owned();

        let summary = import_with(&state, vec![path.clone()], false, formats::Preference::Any, true).unwrap();
        assert!(summary.imported >= 2, "{summary:?}");
        assert_eq!((summary.collections, summary.unsupported.clone()), (2, vec!["c.eot".to_string()]));
        assert!(summary.failures.is_empty());
        let library = library_blocking(&state).unwrap();
        let named = |name: &str| library.collections.iter().find(|c| c.name == name).unwrap();
        let (brand, sub) = (named("Brand"), named("Bold"));
        assert_eq!((brand.parent.clone(), sub.parent.clone()), (None, Some(brand.id.clone())));
        // Each holds the fonts of its own folder.
        let inside = |id: &str| library.membership[id].len();
        assert!(inside(&brand.id) >= 1 && inside(&sub.id) >= 1, "{:?}", library.membership);

        // Importing again reuses them, and a plain import makes none.
        let before = library.collections.len();
        let again = import_with(&state, vec![path.clone()], false, formats::Preference::Any, true).unwrap();
        assert_eq!((again.imported, again.collections), (0, 0));
        assert_eq!(library_blocking(&state).unwrap().collections.len(), before);
        let plain = import_with(&state, vec![path], false, formats::Preference::Any, false).unwrap();
        assert_eq!(plain.collections, 0);
        let _ = fs::remove_dir_all(root);
    }

    /// The web-font switch is shared by the whole process: the tests that read or change it take turns.
    static WEB_FONTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A web font is imported through the plain font unpacked from it when blocking is off, and refused by name when on.
    #[test]
    fn import_unpacks_web_fonts() {
        let Some((regular, _)) = two_fonts() else { return };
        let Ok(font) = fs::read(&regular) else { return };
        let _turn = WEB_FONTS.lock().unwrap_or_else(|e| e.into_inner());
        let root = temp_root("woff");
        let state = AppState::for_tests(&root);
        let folder = root.join("Web");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Sans.woff"), woff::tests::wrap_woff(&font)).unwrap();
        fs::write(folder.join("Broken.woff2"), b"wOF2 not really").unwrap();
        let path = folder.to_string_lossy().into_owned();

        formats::configure("any", true);
        let blocked = import_with(&state, vec![path.clone()], false, formats::Preference::Any, false).unwrap();
        assert_eq!(blocked.imported, 0, "{blocked:?}");
        assert_eq!(blocked.blocked.len(), 2, "{blocked:?}");

        formats::configure("any", false);
        let summary = import_with(&state, vec![path], false, formats::Preference::Any, false);
        formats::configure("any", true);
        let summary = summary.unwrap();
        assert!(summary.imported >= 1 && summary.failures.is_empty() && summary.blocked.is_empty(), "{summary:?}");
        assert_eq!(summary.unsupported, vec!["Broken.woff2".to_string()]);
        let faces = current(&state).lock().faces().unwrap();
        assert!(
            faces.iter().any(|f| f.path.contains("converted") && f.path.ends_with(".ttf")),
            "{:?}",
            faces.iter().map(|f| &f.path).collect::<Vec<_>>()
        );
        let _ = fs::remove_dir_all(root);
    }

    /// A font found in a browser cache or a web-font folder is refused, with its name.
    #[test]
    fn import_blocks_web_fonts() {
        let candidates = [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        let Some(font) = candidates.iter().map(PathBuf::from).find(|p| p.exists()) else {
            return;
        };
        let _turn = WEB_FONTS.lock().unwrap_or_else(|e| e.into_inner());
        let root = temp_root("web");
        let state = AppState::for_tests(&root);
        let cache = root.join("Google").join("Chrome").join("Default").join("Cache");
        fs::create_dir_all(&cache).unwrap();
        fs::copy(&font, cache.join("f_000001.ttf")).unwrap();
        let summary = import_blocking(&state, vec![cache.to_string_lossy().into_owned()], false).unwrap();
        assert_eq!((summary.imported, summary.blocked), (0, vec!["f_000001.ttf".to_string()]));
        let _ = fs::remove_dir_all(root);
    }

    /// A duplicate of a version already kept, in the preferred format, becomes its default copy.
    #[test]
    fn import_switches_a_duplicate_to_the_preferred_format() {
        let candidates = [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        let Some(font) = candidates.iter().map(PathBuf::from).find(|p| p.exists()) else {
            return;
        };
        let root = temp_root("prefer");
        let state = AppState::for_tests(&root);
        let source = root.join("source");
        fs::create_dir_all(&source).unwrap();
        let (ttf, otf) = (source.join("a.ttf"), source.join("a.otf"));
        fs::copy(&font, &ttf).unwrap();
        // The header says CFF, as the extension does.
        let mut bytes = fs::read(&font).unwrap();
        bytes[..4].copy_from_slice(b"OTTO");
        fs::write(&otf, bytes).unwrap();
        let path = |p: &Path| vec![p.to_string_lossy().into_owned()];
        let first = import_preferring(&state, path(&ttf), false, formats::Preference::OpenType).unwrap();
        assert_eq!((first.imported > 0, first.switched), (true, 0));
        let second = import_preferring(&state, path(&otf), false, formats::Preference::OpenType).unwrap();
        assert_eq!((second.imported, second.switched), (0, first.imported));
        assert!(library_blocking(&state).unwrap().faces.iter().all(|f| f.path == otf.to_string_lossy()));
        // Without a preference, the second copy is a plain duplicate.
        let again = import_preferring(&state, path(&ttf), false, formats::Preference::Any).unwrap();
        assert_eq!((again.imported, again.switched), (0, 0));
        let _ = fs::remove_dir_all(root);
    }

    /// Imports the fonts listed in TYPESHELF_TEST_FONTS (a folder) into a throwaway
    /// library, then activates and deactivates one of them for real.
    #[test]
    fn import_and_activate_round_trip() {
        let Some(source) = std::env::var_os("TYPESHELF_TEST_FONTS").map(PathBuf::from) else {
            eprintln!("TYPESHELF_TEST_FONTS not set: test skipped");
            return;
        };
        let root = temp_root("test");
        let state = AppState::for_tests(&root);
        let library = current(&state);

        let src = source.to_string_lossy().into_owned();
        let first = import_blocking(&state, vec![src.clone()], true).unwrap();
        assert!(first.imported > 0, "no style imported: {first:?}");
        assert!(first.failures.is_empty(), "{:?}", first.failures);

        // Re-importing the same folder must not duplicate anything.
        let second = import_blocking(&state, vec![src], true).unwrap();
        assert_eq!(second.imported, 0);
        assert_eq!(second.skipped, first.imported);

        let faces = library.lock().faces().unwrap();
        assert!(faces.iter().all(|f| Path::new(&f.path).starts_with(library.fonts_dir())));
        assert!(faces.iter().any(|f| f.variable), "a variable font was expected");
        let collection_faces = faces.iter().filter(|f| f.path.ends_with(".ttc")).count();
        assert!(collection_faces > 1, "the styles of the .ttc must be imported separately");

        // Activation on the real OS, using a font that is not installed system-wide.
        {
            let face = faces.iter().find(|f| f.family.to_lowercase().contains("feather")).expect("the Feather test font is expected");
            let path = face.path.clone();
            let db = machine(&state);
            for scope in [Scope::Temporary, Scope::Persistent] {
                let previous = db.scope_of(&path).unwrap();
                activation::activate(Path::new(&path), scope, previous).unwrap();
                db.set_scope(&path, scope).unwrap();
                if let Some(seen) = activation::system_scope(Path::new(&path)) {
                    assert_eq!(seen, scope);
                }
            }
            activation::deactivate(Path::new(&path), Scope::Persistent).unwrap();
            db.set_scope(&path, Scope::None).unwrap();
            if let Some(seen) = activation::system_scope(Path::new(&path)) {
                assert_eq!(seen, Scope::None);
            }
        }

        // Collections and favourites.
        let family = faces[0].family.clone();
        let families = std::slice::from_ref(&family);
        let id = create_collection_in(&state, "Test");
        commit_faces(&state, families, |faces| Op::CollectionAdd { id: id.clone(), faces }).unwrap();
        commit_faces(&state, families, |ids| Op::FaceStar { ids, starred: true }).unwrap();
        {
            let session = library.lock();
            let members = session.faces_of_families(families).unwrap();
            assert_eq!(session.membership().unwrap()[&id].len(), members.len());
            assert!(members.iter().all(|f| f.starred));
        }

        // Manual and smart tags.
        let manual = Op::TagSave { id: "t1".into(), name: "Mine".into(), color: "red".into(), rule: None, created_at: now() };
        commit(&state, manual).unwrap();
        let ids: Vec<String> = faces.iter().take(2).map(|f| f.id.clone()).collect();
        let tagged = |tag: &str| library.lock().tag_membership().unwrap().get(tag).map_or(0, Vec::len);
        commit(&state, Op::TagSet { id: "t1".into(), faces: ids.clone(), tagged: true }).unwrap();
        assert_eq!(tagged("t1"), 2);
        commit(&state, Op::TagSet { id: "t1".into(), faces: ids[..1].to_vec(), tagged: false }).unwrap();
        assert_eq!(tagged("t1"), 1);

        // Turning it into a smart tag clears explicit members and refuses manual tagging.
        let rule = Some(r#"{"match":"all","conditions":[]}"#.to_string());
        commit(&state, Op::TagSave { id: "t1".into(), name: "Mine".into(), color: "red".into(), rule, created_at: now() }).unwrap();
        assert_eq!(tagged("t1"), 0);
        assert!(tag_families(&state, "t1".into(), families, true).is_err());

        // Deleting a face removes it from manual tags (foreign key cascade).
        commit(&state, Op::TagSave { id: "t2".into(), name: "Other".into(), color: "red".into(), rule: None, created_at: now() }).unwrap();
        commit(&state, Op::TagSet { id: "t2".into(), faces: ids.clone(), tagged: true }).unwrap();
        commit(&state, Op::FaceRemove { ids: ids[..1].to_vec() }).unwrap();
        assert_eq!(tagged("t2"), ids.len() - 1);

        // The tsfont protocol extracts a standalone font for each face of the collection.
        for face in faces.iter().filter(|f| f.path.ends_with(".ttc")) {
            let data = fs::read(&face.path).unwrap();
            let bytes = fonts::face_bytes(&data, face.face_index).unwrap();
            assert_eq!(ttf_parser::Face::parse(&bytes, 0).unwrap().number_of_glyphs(), face.glyph_count);
        }

        // System fonts: found by id (as the tsfont protocol does) and served as standalone fonts.
        if let Some(sys) = system_scan(&state).unique.iter().find(|f| f.path.ends_with(".ttc")) {
            let found = lookup_face(&state, &sys.id).expect("system font found by its id");
            let data = fonts::map(Path::new(&found.path)).unwrap();
            let bytes = fonts::face_bytes(&data, found.face_index).unwrap();
            assert_eq!(ttf_parser::Face::parse(&bytes, 0).unwrap().number_of_glyphs(), found.glyph_count);
            assert!(fonts::details(Path::new(&found.path), found.face_index).unwrap().characters.len() > 10);
        }
        assert!(lookup_face(&state, "sys-inconnu-0").is_none());

        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod shortcut_tests {
    use tauri_plugin_global_shortcut::Shortcut;

    /// The strings the settings produce are understood by the plugin.
    #[test]
    fn the_accelerators_of_the_settings_parse() {
        for accelerator in ["CommandOrControl+Alt+T", "CommandOrControl+Shift+F5", "Alt+Space", "CommandOrControl+Digit1"] {
            assert!(accelerator.parse::<Shortcut>().is_ok(), "{accelerator}");
        }
        assert!("T".parse::<Shortcut>().is_ok());
        assert!("Nonsense+".parse::<Shortcut>().is_err());
    }
}
