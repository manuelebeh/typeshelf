//! Commands to create, open, switch, move and forget libraries.

use crate::library::{location, manage, manifest, OpenLibrary};
use crate::model::{Face, Scope};
use crate::{activation, current, fonts, machine, now, AppState, CmdResult};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub current: bool,
    /// The folder can be reached.
    pub connected: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOutcome {
    /// Set when nothing was opened: the folder is a copy of the library at this path.
    pub duplicate_of: Option<String>,
}

pub fn list(state: &AppState) -> CmdResult<Vec<LibraryInfo>> {
    let open = current(state).id.clone();
    let mut libraries: Vec<LibraryInfo> = machine(state)
        .libraries()?
        .into_iter()
        .map(|k| LibraryInfo {
            name: manifest::name_of(&k.path),
            connected: k.path.join(manifest::FILE).is_file(),
            current: k.id == open,
            path: k.path.to_string_lossy().into_owned(),
            id: k.id,
        })
        .collect();
    libraries.sort_by_cached_key(|l| (l.name.to_lowercase(), l.path.clone()));
    Ok(libraries)
}

fn show(state: &AppState, library: OpenLibrary) -> CmdResult<()> {
    machine(state).set_setting(crate::machine::CURRENT_LIBRARY, &library.id)?;
    *state.library.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(library);
    Ok(())
}

#[cfg(test)]
pub fn create(state: &AppState, path: PathBuf) -> CmdResult<()> {
    create_named(state, path, &Default::default())
}

pub fn create_named(state: &AppState, path: PathBuf, names: &manage::Names) -> CmdResult<()> {
    let path = match path.extension() {
        Some(e) if e == manifest::EXTENSION => path,
        _ => {
            let mut name = path.into_os_string();
            name.push(format!(".{}", manifest::EXTENSION));
            PathBuf::from(name)
        }
    };
    let library = manage::create_named(&state.data_dir, &machine(state), &path, now(), names)?;
    show(state, library)
}

pub fn open(state: &AppState, path: &Path, as_copy: bool) -> CmdResult<OpenOutcome> {
    let root = manifest::resolve(path)?;
    let duplicate = manage::duplicate_of(&machine(state), &root)?;
    match duplicate {
        Some(original) if !as_copy => return Ok(OpenOutcome { duplicate_of: Some(original.to_string_lossy().into_owned()) }),
        Some(_) => manage::make_separate(&root)?,
        None => {}
    }
    let library = manage::open_at(&state.data_dir, &machine(state), &root, now())?;
    show(state, library)?;
    Ok(OpenOutcome { duplicate_of: None })
}

pub fn switch(state: &AppState, id: &str) -> CmdResult<()> {
    let known = machine(state).library(id)?.ok_or("Library not found")?;
    // The folder may have gone since the interface listed it: say so rather than name a file.
    if !known.path.join(manifest::FILE).is_file() {
        return Err("This library cannot be reached".into());
    }
    let library = manage::open_at(&state.data_dir, &machine(state), &known.path, now())?;
    show(state, library)
}

pub fn relocate(state: &AppState, id: &str, parent: &Path, os: &activation::Activator) -> CmdResult<()> {
    let open = current(state);
    let target = {
        // Nothing gets written to the library while its files move.
        let _writing = (open.id == id).then(|| open.lock());
        manage::move_to(&machine(state), os, id, parent, now())?
    };
    activation::finish_batch();
    if open.id == id {
        let library = manage::open_at(&state.data_dir, &machine(state), &target, now())?;
        show(state, library)?;
    }
    Ok(())
}

pub fn forget(state: &AppState, id: &str) -> CmdResult<()> {
    if current(state).id == id {
        return Err("The open library cannot be removed from the list".into());
    }
    machine(state).forget(id)?;
    let _ = std::fs::remove_file(manage::cache_path(&state.data_dir, id));
    let _ = std::fs::remove_file(manage::head_path(&state.data_dir, id));
    machine(state).set_setting(&manage::view_only_key(id), "0")?;
    Ok(())
}

/// Whether this computer only reads a library. Other computers are not affected.
pub fn view_only(state: &AppState, id: &str, view_only: bool) -> CmdResult<()> {
    machine(state).set_setting(&manage::view_only_key(id), if view_only { "1" } else { "0" })?;
    let open = current(state);
    if open.id == id {
        open.lock().set_view_only(view_only);
    }
    Ok(())
}

/// Takes in what other computers changed in the open library. Fonts they removed from it are
/// deactivated here. Returns whether anything changed.
pub fn sync(state: &AppState, os: &activation::Activator) -> CmdResult<bool> {
    let open = current(state);
    let mut session = open.lock();
    let Some(gone) = session.sync(&open.id)? else {
        return Ok(false);
    };
    let machine = machine(state);
    machine.set_device(&open.id, session.device_id())?;
    let mut released = Vec::new();
    for path in gone {
        if session.path_in_use(&path)? {
            continue;
        }
        released.push(path.clone());
        let scope = machine.scope_of(&path)?;
        if scope == Scope::None {
            continue;
        }
        match (os.off)(Path::new(&path), scope) {
            Ok(()) => machine.set_scope(&path, Scope::None)?,
            Err(e) => eprintln!("{e}"),
        }
    }
    drop(machine);
    for path in released {
        for e in crate::subsets::release(state, os, &path) {
            eprintln!("{e}");
        }
    }
    activation::finish_batch();
    Ok(true)
}

/// Entries looked at, in all, in each folder searched for a file that moved.
const NEARBY_LIMIT: usize = 3000;
/// Font files read, at most, to recognise one that was renamed.
const RENAMED_LIMIT: usize = 40;

/// Whether the drive or volume a file is on is mounted: a file on an unplugged drive is away,
/// not gone.
fn volume_present(path: &Path) -> bool {
    if path.starts_with("/Volumes") {
        return path.components().take(3).collect::<PathBuf>().exists();
    }
    path.ancestors().last().is_none_or(Path::exists)
}
/// Calls `visit` on the files up to two folders below `base`, looking at no more than
/// `NEARBY_LIMIT` entries: it may run on a network drive.
fn walk(base: &Path, mut visit: impl FnMut(PathBuf)) {
    let mut seen = 0usize;
    let mut level = vec![base.to_path_buf()];
    for depth in 0..3 {
        let mut next = Vec::new();
        for dir in &level {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                seen += 1;
                if seen > NEARBY_LIMIT {
                    return;
                }
                let Ok(kind) = entry.file_type() else { continue };
                if kind.is_dir() {
                    if depth < 2 && !entry.file_name().to_string_lossy().starts_with('.') {
                        next.push(entry.path());
                    }
                } else if kind.is_file() {
                    visit(entry.path());
                }
            }
        }
        level = next;
    }
}

/// Where a file that moved may be: around its old place, and (`wide`) in the folders where
/// files usually end up when moved by hand.
fn search_roots(old: &Path, wide: bool) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = old.parent().and_then(Path::parent).map(Path::to_path_buf).into_iter().collect();
    if wide {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
        roots.extend(home.iter().flat_map(|h| ["Desktop", "Downloads", "Documents"].map(|d| h.join(d))));
    }
    roots
}

/// Files with the name of `old` near where it was, or in the folders of `extra`.
fn find_nearby(old: &Path, extra: &[PathBuf]) -> Vec<PathBuf> {
    let Some(name) = old.file_name() else { return Vec::new() };
    let mut found: Vec<PathBuf> = Vec::new();
    for root in search_roots(old, false).iter().chain(extra) {
        walk(root, |path| {
            if path.file_name() == Some(name) && path != old && !found.contains(&path) {
                found.push(path);
            }
        });
    }
    found
}

/// Other font files next to the old place: the file may have been renamed.
fn find_renamed(old: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Some(folder) = old.parent().and_then(Path::parent) else { return found };
    walk(folder, |path| {
        if found.len() < RENAMED_LIMIT && path != old && fonts::is_font_file(&path) {
            found.push(path);
        }
    });
    found
}

/// Follows font files that were moved, renamed or deleted outside Typeshelf. A deleted file
/// that was active loses its activation record. A moved one is found again by name near where
/// it was (or in Desktop, Downloads and Documents) and a renamed one among the font files
/// there; either is recognised by what is inside (same PostScript name, face and version).
/// When exactly one file fits, the library font is pointed at it, keeping its favourite flag,
/// collections and tags, and activated again as before. Other versions of a font are followed
/// the same way.
///
/// Every call looks at the files recorded as active. `deep` also checks every font of the
/// library. Fonts of the system, of other computers and of a shared package stay as they are.
/// Returns whether anything changed.
pub fn follow_files(state: &AppState, os: &activation::Activator, deep: bool) -> CmdResult<bool> {
    let machine = machine(state);
    let open = current(state);
    let mut session = open.lock();

    let gone: HashMap<String, Scope> = machine
        .activation()?
        .into_iter()
        .filter(|(path, scope)| {
            let path = Path::new(path);
            *scope != Scope::None && !fonts::is_system_path(path) && volume_present(path) && !path.exists()
        })
        .collect();

    let mut moved: Vec<(String, String)> = Vec::new();
    if !session.read_only() && (deep || !gone.is_empty()) {
        let shared = location::shared_by(&open.root).is_some();
        let owned = |copy: &Face| {
            let path = Path::new(&copy.path);
            !fonts::is_system_path(path) && copy.imported_on.is_none() && !(shared && path.starts_with(&open.root))
        };
        // Each version of each font: the default one, then the others.
        let copies: Vec<(usize, Face)> =
            session.faces()?.into_iter().flat_map(|f| f.copies().enumerate().collect::<Vec<_>>()).filter(|(_, c)| owned(c)).collect();
        let missing: Vec<&(usize, Face)> = if deep {
            let present = fonts::parallel_map(&copies, |(_, c)| !volume_present(Path::new(&c.path)) || Path::new(&c.path).exists());
            copies.iter().zip(present).filter(|(_, present)| !present).map(|(c, _)| c).collect()
        } else {
            copies.iter().filter(|(_, c)| gone.contains_key(&c.path)).collect()
        };

        let extra = if deep { search_roots(Path::new(""), true) } else { Vec::new() };
        let mut scanned: HashMap<PathBuf, Vec<Face>> = HashMap::new();
        let mut taken = HashSet::new();
        let (mut ops, mut readd) = (Vec::new(), Vec::new());
        for (index, copy) in missing {
            let old = Path::new(&copy.path);
            let mut fits_in = |candidates: Vec<PathBuf>| -> Vec<Face> {
                let mut fits = Vec::new();
                for candidate in candidates {
                    let found = scanned.entry(candidate.clone()).or_insert_with(|| fonts::scan(&candidate, now()).unwrap_or_default());
                    let same =
                        found.iter().find(|f| f.ps_name == copy.ps_name && f.face_index == copy.face_index && f.version == copy.version);
                    fits.extend(same.cloned());
                }
                fits
            };
            let mut fits = fits_in(find_nearby(old, &extra));
            if fits.is_empty() {
                fits = fits_in(find_renamed(old));
            }
            let [fit] = fits.as_slice() else { continue };
            if taken.contains(&fit.path) || session.path_in_use(&fit.path)? {
                continue;
            }
            taken.insert(fit.path.clone());
            if *index == 0 {
                ops.push(session.repoint_op(&copy.id, fit));
            } else {
                ops.push(session.remove_version_op(&copy.id, &copy.path, copy.face_index));
                readd.push(fit.clone());
            }
            moved.push((copy.path.clone(), fit.path.clone()));
        }
        // Written before the activation moves: a refused write leaves everything as it was.
        session.commit(ops)?;
        if !readd.is_empty() {
            session.add_faces(&readd)?;
        }
    }

    let mut changed = !moved.is_empty();
    let mut handled = HashSet::new();
    for (old, new) in moved {
        let scope = machine.scope_of(&old)?;
        if scope != Scope::None {
            let _ = (os.off)(Path::new(&old), scope);
            machine.set_scope(&old, Scope::None)?;
            match (os.on)(Path::new(&new), scope) {
                Ok(()) => machine.set_scope(&new, scope)?,
                Err(e) => eprintln!("{e}"),
            }
        }
        // The styles of a collection that are on by themselves go with it.
        for (file, index) in machine.extracted_of(&old)? {
            machine.set_extracted(&file, &new, index)?;
        }
        handled.insert(old);
    }
    // A collection that is gone takes the styles that were on by themselves with it.
    let orphans: Vec<(String, String, Scope)> = machine
        .extracted_all()?
        .into_iter()
        .filter(|(_, path, _)| {
            let path = Path::new(path);
            !fonts::is_system_path(path) && volume_present(path) && !path.exists()
        })
        .map(|(file, path, _)| {
            let scope = machine.scope_of(&file).unwrap_or(Scope::None);
            (file, path, scope)
        })
        .collect();
    // A font of another library keeps its record: that library follows it when it is opened.
    let elsewhere: HashSet<String> = if gone.keys().any(|p| !handled.contains(p)) || !orphans.is_empty() {
        manage::faces_elsewhere(&state.data_dir, &machine, &open.id)?.iter().flat_map(Face::paths).cloned().collect()
    } else {
        HashSet::new()
    };
    for (path, scope) in gone {
        if handled.contains(&path) || elsewhere.contains(&path) {
            continue;
        }
        // Whatever the OS still holds is a stale registration: the error does not matter.
        let _ = (os.off)(Path::new(&path), scope);
        machine.set_scope(&path, Scope::None)?;
        changed = true;
    }
    for (file, path, scope) in orphans {
        if elsewhere.contains(&path) {
            continue;
        }
        if scope != Scope::None {
            let _ = (os.off)(Path::new(&file), scope);
        }
        machine.set_scope(&file, Scope::None)?;
        machine.forget_extracted(&file)?;
        let _ = std::fs::remove_file(&file);
        changed = true;
    }
    if changed {
        activation::finish_batch();
    }
    Ok(changed)
}

/// Runs a library change off the main thread: it reads or copies a whole folder.
async fn blocking<T: Send + 'static>(app: AppHandle, work: impl FnOnce(&AppState) -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<AppState>())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_libraries(app: AppHandle) -> CmdResult<Vec<LibraryInfo>> {
    blocking(app, list).await
}

#[tauri::command]
pub async fn create_library(app: AppHandle, path: String, names: Option<manage::Names>) -> CmdResult<()> {
    blocking(app, move |state| create_named(state, PathBuf::from(path), &names.unwrap_or_default())).await
}

#[tauri::command]
pub async fn open_library(app: AppHandle, path: String, as_copy: bool) -> CmdResult<OpenOutcome> {
    blocking(app, move |state| open(state, Path::new(&path), as_copy)).await
}

#[tauri::command]
pub async fn switch_library(app: AppHandle, id: String) -> CmdResult<()> {
    blocking(app, move |state| switch(state, &id)).await
}

#[tauri::command]
pub async fn move_library(app: AppHandle, id: String, parent: String) -> CmdResult<()> {
    blocking(app, move |state| relocate(state, &id, Path::new(&parent), &activation::Activator::SYSTEM)).await
}

#[tauri::command]
pub fn set_view_only(state: State<AppState>, id: String, enabled: bool) -> CmdResult<()> {
    view_only(&state, &id, enabled)
}

#[tauri::command]
pub async fn sync_library(app: AppHandle) -> CmdResult<bool> {
    // Coming back to the window is also when files moved in the Finder are looked for.
    blocking(app, |state| {
        let os = &activation::Activator::SYSTEM;
        Ok(sync(state, os)? | follow_files(state, os, true)?)
    })
    .await
}

/// Looks for changes from other computers every few seconds and tells the interface.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut tick = 0u32;
        loop {
            std::thread::sleep(Duration::from_secs(10));
            tick = tick.wrapping_add(1);
            let (state, os) = (app.state::<AppState>(), &activation::Activator::SYSTEM);
            // Active files every time; all the fonts of the library about once a minute.
            let outcome = sync(&state, os).and_then(|synced| Ok(follow_files(&state, os, tick.is_multiple_of(6))? | synced));
            match outcome {
                Ok(true) => drop(app.emit("library-changed", ())),
                Ok(false) => {}
                Err(e) => eprintln!("{e}"),
            }
        }
    });
}

#[tauri::command]
pub fn forget_library(state: State<AppState>, id: String) -> CmdResult<()> {
    forget(&state, &id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::journal::{self, Clock, Event, Op};
    use crate::library::tests::face;
    use std::cell::RefCell;
    use std::time::Duration;

    #[test]
    fn remote_changes_are_picked_up_and_removed_fonts_deactivated() {
        let data = std::env::temp_dir().join(format!("typeshelf-sync-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let open = current(&state);
        open.lock().commit(vec![face("f", "Inter-Regular")]).unwrap();
        let path = open.lock().faces().unwrap()[0].path.clone();
        machine(&state).set_scope(&path, Scope::Persistent).unwrap();

        let calls = RefCell::new(Vec::new());
        let off = |p: &Path, _: Scope| {
            calls.borrow_mut().push(p.to_string_lossy().into_owned());
            Ok(())
        };
        let os = activation::Activator { on: &|_, _| Ok(()), off: &off };
        assert!(!sync(&state, &os).unwrap(), "our own changes are not news");

        let remote = Event { dev: "other".into(), seq: 1, t: Clock(u64::MAX / 2, 0), op: Op::FaceRemove { ids: vec!["f".into()] } };
        journal::append(&journal::path_for(&open.root, "other"), &[remote]).unwrap();
        assert!(sync(&state, &os).unwrap());
        assert!(open.lock().faces().unwrap().is_empty());
        assert_eq!(calls.borrow().as_slice(), std::slice::from_ref(&path));
        assert_eq!(machine(&state).scope_of(&path).unwrap(), Scope::None);
        assert!(!sync(&state, &os).unwrap());

        // Unplugged, then back.
        std::fs::rename(&open.root, data.join("away")).unwrap();
        assert!(sync(&state, &os).unwrap() && open.lock().read_only());
        assert!(!sync(&state, &os).unwrap());
        std::fs::rename(data.join("away"), &open.root).unwrap();
        assert!(sync(&state, &os).unwrap() && !open.lock().read_only());
        let _ = std::fs::remove_dir_all(data);
    }

    /// Two installs, each with its own data folder, sharing one package.
    #[test]
    fn two_computers_share_a_library() {
        let root = std::env::temp_dir().join(format!("typeshelf-two-{}", uuid::Uuid::new_v4()));
        let (a, b) = (AppState::for_tests(&root.join("a")), AppState::for_tests(&root.join("b")));
        let os = activation::Activator { on: &|_, _| Ok(()), off: &|_, _| Ok(()) };
        let shared = root.join("Dropbox").join("Team.typeshelf");
        std::fs::create_dir_all(root.join("Dropbox")).unwrap();
        create(&a, shared.clone()).unwrap();
        open(&b, &shared, false).unwrap();
        // Opening may have taken a moment: bring both up to date.
        sync(&a, &os).unwrap();

        let names = |s: &AppState| current(s).lock().collections().unwrap().into_iter().map(|c| c.name).collect::<Vec<_>>();
        let add = |s: &AppState, name: &str| {
            let op = Op::CollectionCreate { id: name.into(), name: name.into(), created_at: 1 };
            current(s).lock().commit(vec![op])
        };
        add(&a, "From A").unwrap();
        assert!(sync(&b, &os).unwrap());
        add(&b, "From B").unwrap();
        assert!(sync(&a, &os).unwrap());
        assert_eq!(names(&a), names(&b));
        assert!(names(&a).contains(&"From A".to_string()) && names(&a).contains(&"From B".to_string()));
        assert_eq!(journal::files(&shared).unwrap().len(), 2, "one journal per computer");
        assert!(current(&a).lock().last_change().is_some() && !current(&a).lock().waiting());

        let id = current(&b).id.clone();
        view_only(&b, &id, true).unwrap();
        assert!(add(&b, "Refused").is_err());
        add(&a, "Still A").unwrap();
        assert!(sync(&b, &os).unwrap());
        assert!(names(&b).contains(&"Still A".to_string()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn activation_survives_switching_libraries() {
        let data = std::env::temp_dir().join(format!("typeshelf-switch-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let first = current(&state).id.clone();
        machine(&state).set_scope("/a.ttf", Scope::Persistent).unwrap();

        create(&state, data.join("Second")).unwrap();
        let second = current(&state).id.clone();
        assert_ne!(first, second);
        assert_eq!(machine(&state).scope_of("/a.ttf").unwrap(), Scope::Persistent);
        let listed = list(&state).unwrap();
        assert_eq!(listed.iter().map(|l| (l.name.as_str(), l.current)).collect::<Vec<_>>(), [("Second", true), ("Typeshelf", false)]);
        assert!(forget(&state, &second).is_err());

        switch(&state, &first).unwrap();
        assert_eq!(current(&state).id, first);
        // The next launch reopens the library last switched to.
        drop(state);
        let state = AppState::for_tests(&data);
        assert_eq!(current(&state).id, first);
        std::fs::rename(data.join("Second.typeshelf"), data.join("away")).unwrap();
        assert_eq!(switch(&state, &second).unwrap_err(), "This library cannot be reached");
        assert_eq!(current(&state).id, first);
        std::fs::rename(data.join("away"), data.join("Second.typeshelf")).unwrap();
        forget(&state, &second).unwrap();
        assert_eq!(list(&state).unwrap().len(), 1);
        assert!(data.join("Second.typeshelf").is_dir(), "forgetting never deletes the folder");
        let _ = std::fs::remove_dir_all(data);
    }

    /// A font of the system copied to `path`, imported by reference into the open library.
    fn import_copy(state: &AppState, path: &Path) -> Option<Face> {
        let source = [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists())?;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(source, path).unwrap();
        let mut faces = fonts::scan(path, 1).unwrap();
        faces[0].path = path.to_string_lossy().into_owned();
        current(state).lock().add_faces(&faces[..1]).unwrap();
        Some(current(state).lock().faces().unwrap().remove(0))
    }

    type Calls = RefCell<Vec<String>>;

    fn log<'a>(calls: &'a Calls) -> impl Fn(&Path, Scope) -> Result<(), String> + 'a {
        move |p: &Path, _: Scope| {
            calls.borrow_mut().push(p.to_string_lossy().into_owned());
            Ok(())
        }
    }

    #[test]
    fn a_deleted_collection_takes_its_single_styles_with_it() {
        let data = std::env::temp_dir().join(format!("typeshelf-gone-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let file = data.join("Fonts").join("Family.ttc");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, crate::subsets::tests::collection(3)).unwrap();
        let path = file.to_string_lossy().into_owned();
        let (on, off) = (Calls::default(), Calls::default());
        let (on_fn, off_fn) = (log(&on), log(&off));
        let os = activation::Activator { on: &on_fn, off: &off_fn };
        let one = vec![crate::FaceRef { path: path.clone(), face_index: 1 }];
        crate::activate_faces(&state, &os, one, Scope::Persistent).unwrap();
        assert_eq!(on.borrow().len(), 1);
        assert!(!follow_files(&state, &os, true).unwrap(), "the collection is there");

        std::fs::remove_file(&file).unwrap();
        assert!(follow_files(&state, &os, true).unwrap());
        assert_eq!(off.borrow().len(), 1, "the single style is turned off");
        assert!(machine(&state).activation().unwrap().is_empty() && machine(&state).extracted_all().unwrap().is_empty());
        assert!(!follow_files(&state, &os, true).unwrap());
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_deleted_active_file_loses_its_activation() {
        let data = std::env::temp_dir().join(format!("typeshelf-gone-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let Some(face) = import_copy(&state, &data.join("Fonts").join("A").join("Font.ttf")) else { return };
        machine(&state).set_scope(&face.path, Scope::Persistent).unwrap();
        let (on, off) = (Calls::default(), Calls::default());
        let (on_fn, off_fn) = (log(&on), log(&off));
        let os = activation::Activator { on: &on_fn, off: &off_fn };

        assert!(!follow_files(&state, &os, true).unwrap(), "nothing moved: nothing to do");
        std::fs::remove_dir_all(data.join("Fonts")).unwrap();
        assert!(follow_files(&state, &os, false).unwrap());
        assert_eq!(machine(&state).scope_of(&face.path).unwrap(), Scope::None);
        assert_eq!(off.borrow().as_slice(), std::slice::from_ref(&face.path));
        assert!(on.borrow().is_empty());
        // The font stays in the library, shown as unavailable.
        assert_eq!(current(&state).lock().faces().unwrap().len(), 1);
        assert!(!follow_files(&state, &os, true).unwrap());
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn a_moved_file_is_found_again_and_activated_as_before() {
        let data = std::env::temp_dir().join(format!("typeshelf-moved-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let old = data.join("Fonts").join("A").join("Font.ttf");
        let Some(face) = import_copy(&state, &old) else { return };
        current(&state).lock().commit(vec![Op::FaceStar { ids: vec![face.id.clone()], starred: true }]).unwrap();
        machine(&state).set_scope(&face.path, Scope::Temporary).unwrap();
        let (on, off) = (Calls::default(), Calls::default());
        let (on_fn, off_fn) = (log(&on), log(&off));
        let os = activation::Activator { on: &on_fn, off: &off_fn };

        let new = data.join("Fonts").join("Elsewhere").join("Font.ttf");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::rename(&old, &new).unwrap();
        assert!(follow_files(&state, &os, false).unwrap());
        let new_path = new.to_string_lossy().into_owned();
        let faces = current(&state).lock().faces().unwrap();
        assert_eq!(
            (faces.len(), faces[0].id.as_str(), faces[0].path.as_str(), faces[0].starred),
            (1, face.id.as_str(), new_path.as_str(), true)
        );
        assert_eq!(machine(&state).scope_of(&new_path).unwrap(), Scope::Temporary);
        assert_eq!(machine(&state).scope_of(&face.path).unwrap(), Scope::None);
        assert_eq!((on.borrow().as_slice(), off.borrow().as_slice()), (&[new_path.clone()][..], std::slice::from_ref(&face.path)));

        // An inactive font is followed too, by the wider check only.
        machine(&state).set_scope(&new_path, Scope::None).unwrap();
        let newer = data.join("Fonts").join("Font.ttf");
        std::fs::rename(&new, &newer).unwrap();
        assert!(!follow_files(&state, &os, false).unwrap());
        assert!(follow_files(&state, &os, true).unwrap());
        assert_eq!(current(&state).lock().faces().unwrap()[0].path, newer.to_string_lossy());
        assert_eq!(machine(&state).scope_of(&newer.to_string_lossy()).unwrap(), Scope::None);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn an_ambiguous_or_different_file_is_not_followed() {
        let data = std::env::temp_dir().join(format!("typeshelf-ambiguous-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let old = data.join("Fonts").join("A").join("Font.ttf");
        let Some(face) = import_copy(&state, &old) else { return };
        let os = activation::Activator { on: &|_, _| Ok(()), off: &|_, _| Ok(()) };
        machine(&state).set_scope(&face.path, Scope::Persistent).unwrap();
        let copy = |to: &str| {
            let to = data.join("Fonts").join(to).join("Font.ttf");
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(&old, &to).unwrap();
        };
        // Two copies fit: which one is meant is not guessed. The record is dropped all the same.
        copy("B");
        copy("C");
        std::fs::remove_file(&old).unwrap();
        assert!(follow_files(&state, &os, true).unwrap());
        assert_eq!(current(&state).lock().faces().unwrap()[0].path, face.path);
        assert_eq!(machine(&state).scope_of(&face.path).unwrap(), Scope::None);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn view_only_libraries_are_not_repointed() {
        let data = std::env::temp_dir().join(format!("typeshelf-viewonly-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let old = data.join("Fonts").join("A").join("Font.ttf");
        let Some(face) = import_copy(&state, &old) else { return };
        let os = activation::Activator { on: &|_, _| Ok(()), off: &|_, _| Ok(()) };
        let id = current(&state).id.clone();
        view_only(&state, &id, true).unwrap();
        let new = data.join("Fonts").join("B").join("Font.ttf");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::rename(&old, &new).unwrap();
        assert!(!follow_files(&state, &os, true).unwrap());
        assert_eq!(current(&state).lock().faces().unwrap()[0].path, face.path);
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn the_search_stays_near_the_old_place() {
        let root = std::env::temp_dir().join(format!("typeshelf-near-{}", uuid::Uuid::new_v4()));
        let old = root.join("Fonts").join("A").join("F.ttf");
        for near in ["Fonts/B/F.ttf", "Fonts/B/C/F.ttf", "F.ttf", "Fonts/B/C/D/F.ttf", "Fonts/B/Other.ttf"] {
            let path = root.join(near);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        let mut found: Vec<String> =
            find_nearby(&old, &[]).iter().map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/")).collect();
        found.sort();
        assert_eq!(found, ["Fonts/B/C/F.ttf", "Fonts/B/F.ttf"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_renamed_file_is_recognised_by_its_content() {
        let data = std::env::temp_dir().join(format!("typeshelf-renamed-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let old = data.join("Fonts").join("A").join("Font.ttf");
        let Some(face) = import_copy(&state, &old) else { return };
        let os = activation::Activator { on: &|_, _| Ok(()), off: &|_, _| Ok(()) };
        let new = data.join("Fonts").join("B").join("Other name.ttf");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::rename(&old, &new).unwrap();
        assert!(follow_files(&state, &os, true).unwrap());
        let faces = current(&state).lock().faces().unwrap();
        assert_eq!((faces[0].id.as_str(), faces[0].path.as_str()), (face.id.as_str(), &*new.to_string_lossy()));
        let _ = std::fs::remove_dir_all(data);
    }

    /// Another version of the font at `path`: the same file with a digit of its version changed.
    fn bump_version(from: &Path, to: &Path) -> bool {
        let Some(version) = fonts::scan(from, 1).ok().and_then(|f| f[0].version.clone()) else { return false };
        let Some(digit) = version.rfind(|c: char| c.is_ascii_digit()) else { return false };
        let mut bytes = std::fs::read(from).unwrap();
        let next = if version.as_bytes()[digit] == b'9' { b'8' } else { version.as_bytes()[digit] + 1 };
        let mut changed = false;
        // The string is in the name table, as ASCII (Mac) or UTF-16 (Windows).
        let ascii = version.as_bytes().to_vec();
        let wide: Vec<u8> = version.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for (needle, offset) in [(ascii, digit), (wide, digit * 2 + 1)] {
            let mut at = 0;
            while let Some(found) = bytes[at..].windows(needle.len()).position(|w| w == needle.as_slice()) {
                bytes[at + found + offset] = next;
                at += found + needle.len();
                changed = true;
            }
        }
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, bytes).unwrap();
        changed && fonts::scan(to, 1).ok().is_some_and(|f| f[0].version.as_deref() != Some(version.as_str()))
    }

    #[test]
    fn a_google_family_is_replaced_in_place_and_keeps_its_entry() {
        let data = std::env::temp_dir().join(format!("typeshelf-google-update-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let folder = data.join("Fonts").join("Google Fonts").join("Demo");
        let Some(face) = import_copy(&state, &folder.join("Demo-400.ttf")) else { return };
        let ops = vec![crate::library::journal::Op::FaceStar { ids: vec![face.id.clone()], starred: true }];
        current(&state).lock().commit(ops).unwrap();
        // The new files: the same font in another version, as Google would serve it.
        let fresh = data.join("staging").join("Demo");
        assert!(bump_version(&folder.join("Demo-400.ttf"), &fresh.join("Demo-400.ttf")), "a second version could not be made");
        let new_version = fonts::scan(&fresh.join("Demo-400.ttf"), 1).unwrap()[0].version.clone();
        let (on, off) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let os = activation::Activator {
            on: &|p, _| {
                on.borrow_mut().push(p.to_path_buf());
                Ok(())
            },
            off: &|p, _| {
                off.borrow_mut().push(p.to_path_buf());
                Ok(())
            },
        };
        machine(&state).set_scope(&face.path, Scope::Persistent).unwrap();
        let update = crate::replace_family(&state, &fresh, &folder, &os).unwrap();
        assert_eq!((update.updated, update.added), (1, 0));
        let after = current(&state).lock().faces().unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!((after[0].id.as_str(), after[0].path.as_str(), after[0].starred), (face.id.as_str(), face.path.as_str(), true));
        assert_eq!(after[0].version, new_version);
        assert_ne!(after[0].version, face.version);
        assert!(after[0].versions.is_empty(), "the new files replace the old ones: no second version");
        // Off before the file changed, on again afterwards, for the same file.
        assert_eq!((off.borrow().clone(), on.borrow().clone()), (vec![PathBuf::from(&face.path)], vec![PathBuf::from(&face.path)]));
        let _ = std::fs::remove_dir_all(data);
    }

    #[test]
    fn another_version_of_a_font_is_followed_too() {
        let data = std::env::temp_dir().join(format!("typeshelf-version-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let Some(face) = import_copy(&state, &data.join("Fonts").join("A").join("Font.ttf")) else { return };
        let other = data.join("Fonts").join("V2").join("Font.ttf");
        assert!(bump_version(Path::new(&face.path), &other), "a second version could not be made");
        let mut second = fonts::scan(&other, 1).unwrap();
        second[0].path = other.to_string_lossy().into_owned();
        current(&state).lock().add_faces(&second[..1]).unwrap();
        let before = current(&state).lock().faces().unwrap();
        assert_eq!((before.len(), before[0].versions.len(), before[0].path.as_str()), (1, 1, face.path.as_str()));

        let os = activation::Activator { on: &|_, _| Ok(()), off: &|_, _| Ok(()) };
        let moved = data.join("Fonts").join("Elsewhere").join("Font.ttf");
        std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
        std::fs::rename(&other, &moved).unwrap();
        assert!(follow_files(&state, &os, true).unwrap());
        let after = current(&state).lock().faces().unwrap();
        assert_eq!((after.len(), after[0].path.as_str()), (1, face.path.as_str()), "the default version stays");
        assert_eq!(after[0].versions.iter().map(|v| v.path.as_str()).collect::<Vec<_>>(), [&*moved.to_string_lossy()]);
        let _ = std::fs::remove_dir_all(data);
    }

    /// Activates a font for real, moves its file in the file system, and checks the OS follows:
    /// then deletes it and checks the OS lets go. CI runs it with the other real activation tests.
    #[test]
    #[ignore = "downloads from Google Fonts and changes the fonts of this session"]
    fn activates_a_font_for_real_and_follows_it_when_moved_then_deleted() {
        let data = std::env::temp_dir().join(format!("typeshelf-follow-real-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&data);
        let catalog = crate::google::catalog(&data.join("cache.json"), true, 0).unwrap();
        // A family of its own: the other real activation tests run at the same time.
        let family = catalog.families.iter().find(|f| f.family == "Satisfy").expect("Satisfy in the catalog");
        let old = crate::google::download(family, &data.join("Fonts").join("A")).unwrap().remove(0);
        let mut faces = fonts::scan(&old, 1).unwrap();
        let ps_name = faces[0].ps_name.clone();
        faces[0].path = old.to_string_lossy().into_owned();
        current(&state).lock().add_faces(&faces[..1]).unwrap();

        let becomes = |expected: bool| {
            let start = std::time::Instant::now();
            while start.elapsed() < Duration::from_secs(30) {
                if activation::font_available(&ps_name) == Some(expected) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            false
        };
        assert_eq!(activation::font_available(&ps_name), Some(false), "{ps_name} must not be installed already");
        let os = activation::Activator::SYSTEM;
        let mut location = old.clone();
        for scope in [Scope::Temporary, Scope::Persistent] {
            let at = location.to_string_lossy().into_owned();
            activation::activate(&location, scope, Scope::None).unwrap();
            machine(&state).set_scope(&at, scope).unwrap();
            activation::finish_batch();
            assert!(becomes(true), "{ps_name} active ({scope:?})");

            // Moved in the file system: the library follows it and the OS holds the new file.
            let moved = data.join("Fonts").join("A").join(format!("{scope:?}")).join(old.file_name().unwrap());
            std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
            std::fs::rename(&location, &moved).unwrap();
            assert!(follow_files(&state, &os, false).unwrap());
            let now_at = moved.to_string_lossy().into_owned();
            assert_eq!(current(&state).lock().faces().unwrap()[0].path, now_at);
            assert_eq!(machine(&state).scope_of(&now_at).unwrap(), scope);
            assert_eq!(machine(&state).scope_of(&at).unwrap(), Scope::None);
            assert!(becomes(true), "{ps_name} still active at its new place ({scope:?})");
            if let Some(reported) = activation::system_scope(&moved) {
                assert_eq!(reported, scope);
            }
            location = moved;
        }

        // Deleted: nothing is left of the activation.
        std::fs::remove_file(&location).unwrap();
        assert!(follow_files(&state, &os, false).unwrap());
        assert_eq!(machine(&state).scope_of(&location.to_string_lossy()).unwrap(), Scope::None);
        // Windows keeps a font loaded until the application quits when its file is deleted first:
        // GDI cannot be told to let go of a file that is no longer there.
        if !cfg!(windows) {
            assert!(becomes(false), "{ps_name} inactive once its file is gone");
        }
        activation::clean_temporary_leftovers();
        let _ = std::fs::remove_dir_all(data);
    }
}
