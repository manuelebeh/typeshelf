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
        // The `.fexdb` backups live in Application Support; the managed fonts are often in a "Font Library"
        // folder of the home folder (a migration guide of another manager says so; not seen here).
        homes: &["Library/Application Support/Linotype/FontExplorer X", "Library/Application Support/FontExplorer X", "Font Library"],
    },
];

/// RightFont keeps one folder per library, `~/RightFont/Libraries/<name>.rightfontlibrary`, with the
/// font files in its `fonts` folder (a folder per family) and JSON metadata next to it. Its Google
/// Fonts library is a copy of the catalogue Typeshelf already browses: it is left out.
const RIGHTFONT_LIBRARIES: &str = "RightFont/Libraries";

fn rightfont_libraries(home: &Path) -> Vec<Source> {
    let Ok(entries) = std::fs::read_dir(home.join(RIGHTFONT_LIBRARIES)) else { return Vec::new() };
    let mut libraries: Vec<PathBuf> =
        entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "rightfontlibrary")).collect();
    libraries.sort();
    let mut found = Vec::new();
    for library in libraries {
        let name = std::fs::read_to_string(library.join("manifest.rightfontmetadata"))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|json| json.get("name")?.as_str().map(str::to_string))
            .or_else(|| library.file_stem().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let fonts_dir = library.join("fonts");
        if name == "Google Fonts" || !fonts_dir.is_dir() {
            continue;
        }
        let (fonts, more) = count_fonts(&fonts_dir);
        if fonts > 0 {
            found.push(Source {
                id: "rightfont".into(),
                name: format!("RightFont: {name}"),
                path: fonts_dir.to_string_lossy().into_owned(),
                fonts,
                more,
            });
        }
    }
    found
}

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
    found.extend(rightfont_libraries(home));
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
        touch(&home.join("Font Library/Roman/Alpha.otf"));
        let found = find(&home);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, "suitcase");
        assert_eq!(found[1].id, "fontexplorer");
        assert_eq!(found[1].fonts, 1);
        let found = &found[..1];
        assert_eq!(found[0].fonts, 2);
        assert!(!found[0].more);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn finds_the_rightfont_libraries_that_hold_fonts() {
        let home = std::env::temp_dir().join(format!("typeshelf-rightfont-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let libraries = home.join("RightFont/Libraries");
        let manifest = |library: &str, name: &str| {
            let path = libraries.join(format!("{library}.rightfontlibrary/manifest.rightfontmetadata"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("{{ \"kind\" : \"RFLibrary\", \"name\" : \"{name}\" }}")).unwrap();
        };
        manifest("Icon Fonts", "Icon Fonts");
        touch(&libraries.join("Icon Fonts.rightfontlibrary/fonts/FontAwesome/FontAwesome.ttf"));
        touch(&libraries.join("Icon Fonts.rightfontlibrary/fonts/Ionicons/Ionicons.ttf"));
        touch(&libraries.join("Icon Fonts.rightfontlibrary/metadata/fonts/Ionicons.rightfontmetadata"));
        // The Google Fonts library is Typeshelf's own catalogue; an empty library is not offered.
        manifest("Google Fonts", "Google Fonts");
        touch(&libraries.join("Google Fonts.rightfontlibrary/fonts/Roboto/Roboto.ttf"));
        manifest("Font Library", "Font Library");
        std::fs::create_dir_all(libraries.join("Font Library.rightfontlibrary/fonts")).unwrap();
        let found = find(&home);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].id.as_str(), found[0].name.as_str(), found[0].fonts), ("rightfont", "RightFont: Icon Fonts", 2));
        assert!(Path::new(&found[0].path).ends_with(Path::new("Icon Fonts.rightfontlibrary").join("fonts")));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The real RightFont folder of this machine, when there is one.
    #[test]
    #[ignore = "reads the home folder of the machine"]
    fn lists_this_machines_rightfont_libraries() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        for source in find(&home) {
            println!("{} | {} | {} files", source.name, source.path, source.fonts);
        }
    }

    #[test]
    fn nothing_found_in_an_empty_home() {
        assert!(find(Path::new("/nonexistent-typeshelf-home")).is_empty());
    }
}
