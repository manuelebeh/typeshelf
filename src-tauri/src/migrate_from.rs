//! Finds the font stores other font managers left on this computer, to import their fonts.
//!
//! Only the fonts themselves are read, and the folders they are kept in (each becomes a
//! collection on import): the databases of those managers (Suitcase Fusion's vault,
//! FontExplorer X's `.fexdb`) are proprietary and are not opened.

use serde::Serialize;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// A manager and where it keeps things, from its home folder.
struct Manager {
    id: &'static str,
    name: &'static str,
    /// Relative to the user's home folder.
    homes: &'static [&'static str],
}

const MANAGERS: &[Manager] = &[
    Manager { id: "suitcase", name: "Suitcase Fusion", homes: &["Library/Extensis/Suitcase Fusion"] },
    Manager {
        id: "fontexplorer",
        name: "FontExplorer X",
        homes: &["Library/Application Support/Linotype/FontExplorer X", "Library/Application Support/FontExplorer X"],
    },
];

/// Files counted as fonts (the ones the import reads, Type 1 and classic Mac ones included).
const FONT_EXTENSIONS: &[&str] = &["ttf", "otf", "ttc", "otc", "pfb", "pfa", "dfont", "suit"];
/// Counting stops here: a store can hold hundreds of thousands of files.
const COUNT_LIMIT: usize = 50_000;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub path: String,
    pub fonts: usize,
    /// There are more than `fonts` (the count stopped).
    pub more: bool,
}

fn is_font(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| FONT_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The fonts under `dir`, and whether the count was cut short.
pub fn count_fonts(dir: &Path) -> (usize, bool) {
    let mut n = 0;
    for entry in WalkDir::new(dir).follow_links(false).into_iter().filter_map(Result::ok) {
        if entry.file_type().is_file() && is_font(entry.path()) {
            n += 1;
            if n >= COUNT_LIMIT {
                return (n, true);
            }
        }
    }
    (n, false)
}

/// The stores of the managers found under `home` that hold fonts.
pub fn find(home: &Path) -> Vec<Source> {
    let mut found = Vec::new();
    for manager in MANAGERS {
        for relative in manager.homes {
            let dir: PathBuf = home.join(relative);
            if !dir.is_dir() {
                continue;
            }
            let (fonts, more) = count_fonts(&dir);
            if fonts > 0 {
                found.push(Source {
                    id: manager.id.into(),
                    name: manager.name.into(),
                    path: dir.to_string_lossy().into_owned(),
                    fonts,
                    more,
                });
            }
        }
    }
    found
}

/// What the dialog lists.
#[tauri::command]
pub async fn migration_sources() -> Result<Vec<Source>, String> {
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from) else {
        return Ok(Vec::new());
    };
    tauri::async_runtime::spawn_blocking(move || find(&home)).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }

    #[test]
    fn finds_the_stores_that_hold_fonts() {
        let home = std::env::temp_dir().join(format!("typeshelf-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // Suitcase Fusion: fonts in nested folders, next to files that are not fonts.
        touch(&home.join("Library/Extensis/Suitcase Fusion/Vault/Sets/A/one.OTF"));
        touch(&home.join("Library/Extensis/Suitcase Fusion/Vault/two.ttf"));
        touch(&home.join("Library/Extensis/Suitcase Fusion/Vault/notes.txt"));
        // FontExplorer X: a store without fonts is not offered.
        touch(&home.join("Library/Application Support/FontExplorer X/library.fexdb"));
        let found = find(&home);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "suitcase");
        assert_eq!(found[0].fonts, 2);
        assert!(!found[0].more);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn nothing_found_in_an_empty_home() {
        assert!(find(Path::new("/nonexistent-typeshelf-home")).is_empty());
    }
}
