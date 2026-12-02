//! Adobe Fonts: the fonts Creative Cloud keeps in its local cache.
//!
//! Typeshelf only reads them. Creative Cloud turns them on and off, and the licence of an Adobe
//! font covers its use through the Adobe account: such a file is never copied into a library.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Files in the cache can be large; anything over this is not a single font.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// What every font file starts with: TrueType, OpenType with CFF, an old Mac TrueType, a collection.
const MAGIC: [&[u8; 4]; 4] = [&[0, 1, 0, 0], b"OTTO", b"true", b"ttcf"];

/// Where Creative Cloud keeps the fonts it synchronises, on this system.
pub fn cache_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "macos") {
        dirs.extend(std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Adobe/CoreSync/plugins/livetype")));
    } else if cfg!(windows) {
        dirs.extend(std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Adobe\\CoreSync\\plugins\\livetype")));
    }
    dirs.retain(|d| d.is_dir());
    dirs
}

/// Whether a file lives in the Creative Cloud font cache.
pub fn is_cache_path(path: &Path) -> bool {
    path.to_string_lossy().replace('\\', "/").to_lowercase().contains("/coresync/plugins/livetype")
}

/// The fonts in the cache. They have no extension, and their names start with a dot: they are
/// recognised by their first bytes.
pub fn cache_files() -> Vec<PathBuf> {
    files_in(&cache_dirs())
}

fn files_in(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = dirs
        .iter()
        .flat_map(|dir| walkdir::WalkDir::new(dir).into_iter().flatten())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.metadata().is_ok_and(|m| (1024..=MAX_BYTES).contains(&m.len())))
        .map(|e| e.into_path())
        .filter(|p| looks_like_font(p))
        .collect();
    found.sort();
    found
}

fn looks_like_font(path: &Path) -> bool {
    let mut start = [0u8; 4];
    fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && MAGIC.iter().any(|m| **m == start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_the_cache_by_its_folder() {
        assert!(is_cache_path(Path::new("/Users/a/Library/Application Support/Adobe/CoreSync/plugins/livetype/.r/.1")));
        assert!(is_cache_path(Path::new("C:\\Users\\a\\AppData\\Roaming\\Adobe\\CoreSync\\plugins\\livetype\\r\\1")));
        assert!(!is_cache_path(Path::new("/Library/Fonts/Arial.ttf")));
        assert!(!is_cache_path(Path::new("/Users/a/Documents/livetype/a.otf")));
    }

    #[test]
    fn finds_hidden_files_without_extension_by_their_first_bytes() {
        let dir = std::env::temp_dir().join(format!("typeshelf-adobe-{}", uuid::Uuid::new_v4()));
        let hidden = dir.join(".r");
        fs::create_dir_all(&hidden).unwrap();
        let mut font = b"OTTO".to_vec();
        font.resize(2048, 0);
        fs::write(hidden.join(".1234"), &font).unwrap();
        fs::write(dir.join("0"), &font).unwrap();
        // Not fonts: wrong first bytes, too small, a font of the right kind but empty.
        fs::write(hidden.join(".manifest"), vec![b'x'; 4096]).unwrap();
        fs::write(hidden.join(".tiny"), b"OTTO").unwrap();
        let found = files_in(std::slice::from_ref(&dir));
        let mut names: Vec<_> = found.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, [".1234", "0"]);
        let _ = fs::remove_dir_all(dir);
    }
}
