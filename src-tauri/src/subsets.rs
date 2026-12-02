//! Activating some styles of a font collection (.ttc/.otc) without the others.
//!
//! The OS registers whole files. When only some faces of a collection are wanted, each of them
//! is written as a standalone font in the data folder (a stable name, so activating again reuses
//! the file) and that file is registered instead. When every face is wanted, or the file is not a
//! collection, the original file is used.

use crate::activation::Activator;
use crate::model::Scope;
use crate::{fonts, machine, plugin_api, AppState};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const DIR: &str = "collection-faces";

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Where face `index` of the collection `path` is kept on its own.
pub fn extracted_path(state: &AppState, path: &str, index: u32, ps_name: &str, otf: bool) -> PathBuf {
    let safe: String = ps_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let name = format!("{:016x}-{index}-{safe}.{}", hash(path), if otf { "otf" } else { "ttf" });
    state.data_dir.join(DIR).join(name)
}

/// Writes face `index` of `path` as a standalone font, unless an up-to-date copy is there.
fn ensure_extracted(state: &AppState, path: &str, index: u32, ps_name: &str) -> Result<String, String> {
    let source = Path::new(path);
    let data = fs::read(source).map_err(|e| format!("{path}: {e}"))?;
    let face = fonts::face_bytes(&data, index).ok_or_else(|| format!("{path}: unreadable font {index}"))?;
    let file = extracted_path(state, path, index, ps_name, face.starts_with(b"OTTO"));
    let modified = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    if !file.exists() || modified(&file) < modified(source) {
        fs::create_dir_all(file.parent().unwrap_or(&state.data_dir)).map_err(|e| e.to_string())?;
        fs::write(&file, face).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let file = file.to_string_lossy().into_owned();
    machine(state).set_extracted(&file, path, index)?;
    Ok(file)
}

/// The files to register to have exactly the faces `wanted` of `path`: one standalone file per
/// face when they are some of a collection's, otherwise `path` itself. Returns the faces with
/// the file each one comes from.
pub fn plan(state: &AppState, path: &str, wanted: &BTreeSet<u32>) -> Result<BTreeMap<u32, String>, String> {
    let whole = || wanted.iter().map(|i| (*i, path.to_string())).collect();
    if fonts::is_system_path(Path::new(path)) {
        return Ok(whole());
    }
    let Some(faces) = fonts::collection_faces(Path::new(path)) else { return Ok(whole()) };
    if faces.iter().all(|(index, _)| wanted.contains(index)) {
        return Ok(whole());
    }
    let mut out = BTreeMap::new();
    for (index, ps_name) in faces.iter().filter(|(index, _)| wanted.contains(index)) {
        out.insert(*index, ensure_extracted(state, path, *index, ps_name)?);
    }
    Ok(out)
}

/// The scope of face `index` of `path`: of the file, or of the standalone file made from it.
pub fn scope_of_face(state: &AppState, path: &str, index: u32) -> Scope {
    let machine = machine(state);
    match machine.scope_of(path) {
        Ok(Scope::None) | Err(_) => {}
        Ok(scope) => return scope,
    }
    let files = machine.extracted_of(path).unwrap_or_default();
    files.iter().find(|(_, i)| *i == index).and_then(|(file, _)| machine.scope_of(file).ok()).unwrap_or(Scope::None)
}

/// Turns off the standalone files made from the faces of `path` (the ones in `only` when given).
/// Returns what was on, with its scope and face.
pub fn turn_off(state: &AppState, os: &Activator, path: &str, only: Option<&BTreeSet<u32>>) -> Result<Vec<(String, u32, Scope)>, String> {
    let mut done = Vec::new();
    let files = machine(state).extracted_of(path)?;
    for (file, index) in files.into_iter().filter(|(_, i)| only.is_none_or(|only| only.contains(i))) {
        let scope = machine(state).scope_of(&file)?;
        if scope == Scope::None {
            continue;
        }
        plugin_api::activate_path(state, os, &file, Scope::None)?;
        done.push((file, index, scope));
    }
    Ok(done)
}

/// Turns off and deletes everything made for the collection `path`, which left the library.
pub fn release(state: &AppState, os: &Activator, path: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if let Err(e) = turn_off(state, os, path, None) {
        errors.push(e);
        return errors;
    }
    let files = machine(state).extracted_of(path).unwrap_or_default();
    for (file, _) in files {
        let _ = fs::remove_file(&file);
        let _ = machine(state).forget_extracted(&file);
    }
    errors
}

/// The activation of each file for the interface: a style of a collection that is on by itself
/// is reported under `path#index`, as the standalone file is not a font of the library.
pub fn reported(state: &AppState) -> Result<std::collections::HashMap<String, Scope>, String> {
    let machine = machine(state);
    let mut map = machine.activation()?;
    for (file, path, index) in machine.extracted_all()? {
        if let Some(scope) = map.remove(&file) {
            map.insert(format!("{path}#{index}"), scope);
        }
    }
    Ok(map)
}

/// The files a plugin turned on by itself, named as `reported` names them.
pub fn reported_auto(state: &AppState) -> Result<Vec<String>, String> {
    let machine = machine(state);
    let extracted: std::collections::HashMap<String, String> =
        machine.extracted_all()?.into_iter().map(|(file, path, index)| (file, format!("{path}#{index}"))).collect();
    Ok(machine.auto_activated()?.into_iter().map(|file| extracted.get(&file).cloned().unwrap_or(file)).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::activation::Activator;
    use crate::{activate_faces, FaceRef};
    use std::cell::RefCell;

    /// The smallest font ttf-parser reads: head, hhea and maxp.
    pub(crate) fn tiny_font() -> Vec<u8> {
        sfnt(None)
    }

    /// The same, with a PostScript name.
    pub(crate) fn named_font(ps_name: &str) -> Vec<u8> {
        sfnt(Some(ps_name))
    }

    fn sfnt(ps_name: Option<&str>) -> Vec<u8> {
        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&1000u16.to_be_bytes()); // unitsPerEm
        let hhea = vec![0u8; 36];
        let maxp = [0, 0, 0x50, 0, 0, 1].to_vec(); // version 0.5, one glyph
        let mut tables = vec![(*b"head", head), (*b"hhea", hhea), (*b"maxp", maxp)];
        if let Some(ps_name) = ps_name {
            let text: Vec<u8> = ps_name.encode_utf16().flat_map(u16::to_be_bytes).collect();
            let mut name = [0u16, 1, 18, 3, 1, 0x409, 6, text.len() as u16, 0].iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
            name.extend_from_slice(&text);
            tables.push((*b"name", name));
        }
        let mut out = vec![0u8; 12];
        out[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        out[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
        let mut offset = 12 + 16 * tables.len();
        for (tag, data) in &tables {
            out.extend_from_slice(tag);
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&(offset as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            offset += data.len();
        }
        for (_, data) in &tables {
            out.extend_from_slice(data);
        }
        out
    }

    /// A collection of `count` copies of the tiny font.
    pub(crate) fn collection(count: usize) -> Vec<u8> {
        let font = tiny_font();
        let mut out = b"ttcf".to_vec();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(count as u32).to_be_bytes());
        let mut bases = Vec::new();
        let mut next = 12 + 4 * count;
        for _ in 0..count {
            bases.push(next);
            out.extend_from_slice(&(next as u32).to_be_bytes());
            next += font.len();
        }
        for base in bases {
            let mut copy = font.clone();
            for i in 0..3 {
                let at = 12 + 16 * i + 8;
                let offset = u32::from_be_bytes(copy[at..at + 4].try_into().unwrap()) + base as u32;
                copy[at..at + 4].copy_from_slice(&offset.to_be_bytes());
            }
            out.extend_from_slice(&copy);
        }
        out
    }

    fn faces(path: &str, indices: &[u32]) -> Vec<FaceRef> {
        indices.iter().map(|i| FaceRef { path: path.to_string(), face_index: *i }).collect()
    }

    #[test]
    fn some_styles_of_a_collection_come_without_the_others() {
        let root = std::env::temp_dir().join(format!("typeshelf-subsets-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&root);
        let file = state.data_dir.join("Family.ttc");
        fs::write(&file, collection(3)).unwrap();
        let path = file.to_string_lossy().into_owned();
        assert_eq!(fonts::collection_faces(&file).unwrap().len(), 3);

        let log = RefCell::new(Vec::<String>::new());
        let (on, off) = (
            |p: &Path, s: Scope| {
                log.borrow_mut().push(format!("on {} {s:?}", p.file_name().unwrap().to_string_lossy()));
                Ok(())
            },
            |p: &Path, s: Scope| {
                log.borrow_mut().push(format!("off {} {s:?}", p.file_name().unwrap().to_string_lossy()));
                Ok(())
            },
        );
        let os = Activator { on: &on, off: &off };
        let take = || std::mem::take(&mut *log.borrow_mut());
        let scope = |i| scope_of_face(&state, &path, i);

        // One style: its own file is registered, the collection is not.
        assert!(activate_faces(&state, &os, faces(&path, &[1]), Scope::Persistent).unwrap().is_empty());
        let made = take();
        assert_eq!(made.len(), 1);
        assert!(made[0].starts_with("on ") && made[0].contains("-1-face1.ttf") && made[0].ends_with("Persistent"), "{made:?}");
        assert_eq!([scope(0), scope(1), scope(2)], [Scope::None, Scope::Persistent, Scope::None]);
        assert_eq!(machine(&state).scope_of(&path).unwrap(), Scope::None);
        // The interface sees the style, not the standalone file.
        let reported = reported(&state).unwrap();
        assert_eq!(reported.get(&format!("{path}#1")), Some(&Scope::Persistent));
        assert_eq!(reported.len(), 1);
        // The extracted file is a font of its own.
        let extracted = fs::read_dir(state.data_dir.join(DIR)).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fonts::scan(&extracted, 0).unwrap().len(), 1);

        // Again: the same file, nothing to redo.
        activate_faces(&state, &os, faces(&path, &[1]), Scope::Persistent).unwrap();
        assert!(take().is_empty());
        assert_eq!(fs::read_dir(state.data_dir.join(DIR)).unwrap().count(), 1);

        // Every style: the collection itself, and the single files go away.
        activate_faces(&state, &os, faces(&path, &[0, 1, 2]), Scope::Persistent).unwrap();
        let made = take();
        assert!(made[0].starts_with("off ") && made[1] == "on Family.ttc Persistent", "{made:?}");
        assert_eq!([scope(0), scope(1), scope(2)], [Scope::Persistent; 3]);

        // Turning one off from the whole keeps the others on, one by one.
        activate_faces(&state, &os, faces(&path, &[0]), Scope::None).unwrap();
        let made = take();
        assert_eq!(made[0], "off Family.ttc Persistent");
        assert_eq!(made.len(), 3, "{made:?}");
        assert_eq!([scope(0), scope(1), scope(2)], [Scope::None, Scope::Persistent, Scope::Persistent]);
        assert_eq!(machine(&state).scope_of(&path).unwrap(), Scope::None);

        // Turning the others off turns off their files.
        activate_faces(&state, &os, faces(&path, &[1, 2]), Scope::None).unwrap();
        assert_eq!(take().len(), 2);
        assert!(machine(&state).activation().unwrap().is_empty());

        // A collection that leaves the library takes its files with it.
        activate_faces(&state, &os, faces(&path, &[2]), Scope::Temporary).unwrap();
        take();
        assert!(release(&state, &os, &path).is_empty());
        assert_eq!(take().len(), 1);
        assert_eq!(fs::read_dir(state.data_dir.join(DIR)).unwrap().count(), 0);
        assert!(machine(&state).extracted_all().unwrap().is_empty());
        assert!(machine(&state).activation().unwrap().is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_font_that_is_not_a_collection_is_activated_whole() {
        let root = std::env::temp_dir().join(format!("typeshelf-subsets-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&root);
        let file = state.data_dir.join("Single.ttf");
        fs::write(&file, tiny_font()).unwrap();
        let path = file.to_string_lossy().into_owned();
        let plan = plan(&state, &path, &BTreeSet::from([0])).unwrap();
        assert_eq!(plan.get(&0), Some(&path));
        let _ = fs::remove_dir_all(root);
    }

    /// Joins whole fonts into a collection.
    pub(crate) fn join(fonts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"ttcf".to_vec();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
        let mut next = 12 + 4 * fonts.len();
        for font in fonts {
            out.extend_from_slice(&(next as u32).to_be_bytes());
            next += font.len().next_multiple_of(4);
        }
        for font in fonts {
            let base = out.len() as u32;
            let mut copy = font.clone();
            let tables = u16::from_be_bytes([copy[4], copy[5]]) as usize;
            for i in 0..tables {
                let at = 12 + 16 * i + 8;
                let offset = u32::from_be_bytes(copy[at..at + 4].try_into().unwrap()) + base;
                copy[at..at + 4].copy_from_slice(&offset.to_be_bytes());
            }
            out.extend_from_slice(&copy);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        out
    }

    /// Builds a collection of two fonts the machine does not have, extracts one and turns it on
    /// with the real OS, then off. CI runs it with the other real activation test.
    #[test]
    #[ignore = "downloads from Google Fonts and changes the fonts of this session"]
    fn activates_a_font_for_real_from_a_collection() {
        let root = std::env::temp_dir().join(format!("typeshelf-subsets-{}", uuid::Uuid::new_v4()));
        let state = AppState::for_tests(&root);
        let catalog = crate::google::catalog(&root.join("cache.json"), true, 0).unwrap();
        // Fonts of their own: the other real activation test runs at the same time with Lora.
        let files: Vec<PathBuf> = ["Pacifico", "Lobster"]
            .iter()
            .map(|name| {
                let family = catalog.families.iter().find(|f| f.family == *name).expect("family in the catalog");
                crate::google::download(family, &root.join("fonts").join(name)).unwrap().remove(0)
            })
            .collect();
        let fonts: Vec<Vec<u8>> = files.iter().map(|f| fs::read(f).unwrap()).collect();
        assert_eq!(fonts.len(), 2);
        let ps_names: Vec<String> = files.iter().map(|f| fonts::scan(f, 0).unwrap().remove(0).ps_name).collect();
        let file = root.join("Collection.ttc");
        fs::write(&file, join(&fonts)).unwrap();
        let path = file.to_string_lossy().into_owned();
        assert_eq!(fonts::collection_faces(&file).unwrap().iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(), ps_names);

        let seen = |name: &str, expected: bool| {
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(30) {
                if crate::activation::font_available(name) == Some(expected) {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            false
        };
        assert_eq!(crate::activation::font_available(&ps_names[0]), Some(false), "{} must not be installed already", ps_names[0]);
        let os = Activator::SYSTEM;
        for scope in [Scope::Temporary, Scope::Persistent] {
            assert!(activate_faces(&state, &os, faces(&path, &[0]), scope).unwrap().is_empty());
            crate::activation::finish_batch();
            assert!(seen(&ps_names[0], true), "{} active ({scope:?})", ps_names[0]);
            assert_eq!(crate::activation::font_available(&ps_names[1]), Some(false), "the other style stays off");
            assert!(activate_faces(&state, &os, faces(&path, &[0]), Scope::None).unwrap().is_empty());
            crate::activation::finish_batch();
            assert!(seen(&ps_names[0], false), "{} inactive again ({scope:?})", ps_names[0]);
        }
        crate::activation::clean_temporary_leftovers();
        let _ = fs::remove_dir_all(root);
    }
}
