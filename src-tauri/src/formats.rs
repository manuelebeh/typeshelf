//! Which copy of a font to prefer when a font exists in several formats, and which fonts to
//! keep out because they come from the web (browser caches and profiles, web-font folders).
//! The settings live in the frontend; it passes them through `configure` (see `plugin_api`).

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The format of a font file, as far as its extension tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// CFF outlines: `.otf`, `.otc`.
    OpenType,
    /// TrueType outlines: `.ttf`, `.ttc`.
    TrueType,
    Other,
}

/// The format a user prefers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preference {
    Any,
    OpenType,
    TrueType,
}

impl Preference {
    pub fn parse(s: &str) -> Preference {
        match s {
            "otf" | "opentype" => Preference::OpenType,
            "ttf" | "truetype" => Preference::TrueType,
            _ => Preference::Any,
        }
    }

    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(code: u8) -> Preference {
        match code {
            1 => Preference::OpenType,
            2 => Preference::TrueType,
            _ => Preference::Any,
        }
    }
}

static PREFERRED: AtomicU8 = AtomicU8::new(0);
static BLOCK_WEB: AtomicBool = AtomicBool::new(true);

/// Said where a web font is refused.
pub const BLOCKED_MESSAGE: &str = "comes from a web cache or browser folder: web fonts are blocked (Settings › Library)";

pub fn configure(preferred: &str, block_web: bool) {
    PREFERRED.store(Preference::parse(preferred).code(), Ordering::Relaxed);
    BLOCK_WEB.store(block_web, Ordering::Relaxed);
}

pub fn preferred() -> Preference {
    Preference::from_code(PREFERRED.load(Ordering::Relaxed))
}

pub fn blocking_web() -> bool {
    BLOCK_WEB.load(Ordering::Relaxed)
}

pub fn format_of(path: &Path) -> Format {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("otf" | "otc") => Format::OpenType,
        Some("ttf" | "ttc") => Format::TrueType,
        _ => Format::Other,
    }
}

/// 1 for a copy in the preferred format, 0 otherwise (always 0 without a preference).
pub fn rank(path: &Path, preference: Preference) -> u8 {
    let wanted = match preference {
        Preference::Any => return 0,
        Preference::OpenType => Format::OpenType,
        Preference::TrueType => Format::TrueType,
    };
    u8::from(format_of(path) == wanted)
}

/// Folders where browsers keep their caches and profiles, and where web fonts are kept.
const WEB_FOLDERS: &[&str] = &[
    "/google/chrome/",
    "/chromium/",
    "/mozilla/firefox/",
    "/firefox/profiles/",
    "/com.apple.safari/",
    "/microsoft edge/",
    "/microsoft/edge/",
    "/bravesoftware/",
    "/brave-browser/",
    "/opera software/",
    "/vivaldi/",
    "/cache2/",
    "/code cache/",
    "/cachestorage/",
    "/webfonts/",
    "/web fonts/",
    "/web-fonts/",
];

/// Whether a file sits in a browser's cache or profile, a web-font folder, or is a renamed
/// `.woff` file. Folders are matched as whole names, whatever the separator or the case.
pub fn is_web_path(path: &Path) -> bool {
    let normal = format!("/{}", path.to_string_lossy().replace('\\', "/").to_lowercase());
    if WEB_FOLDERS.iter().any(|f| normal.contains(f)) {
        return true;
    }
    let name = normal.rsplit('/').next().unwrap_or_default();
    name.contains(".woff") || name.contains("webfont")
}

/// Whether a font's names say it is a subset made for the web.
pub fn is_web_name(ps_name: &str, full_name: &str) -> bool {
    [ps_name, full_name].iter().any(|n| {
        let n = n.to_lowercase();
        n.contains("webfont") || n.contains("web subset") || n.contains("websubset") || n.ends_with("-subset") || n.ends_with(" subset")
    })
}

/// Whether Typeshelf keeps this font out: only when blocking is on.
pub fn is_blocked(path: &Path, ps_name: &str, full_name: &str) -> bool {
    blocking_web() && (is_web_path(path) || is_web_name(ps_name, full_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_follow_the_extension() {
        assert_eq!(format_of(Path::new("A.OTF")), Format::OpenType);
        assert_eq!(format_of(Path::new("A.ttc")), Format::TrueType);
        assert_eq!(format_of(Path::new("A.woff2")), Format::Other);
        assert_eq!(rank(Path::new("A.otf"), Preference::OpenType), 1);
        assert_eq!(rank(Path::new("A.ttf"), Preference::OpenType), 0);
        assert_eq!(rank(Path::new("A.ttf"), Preference::Any), 0);
    }

    #[test]
    fn browser_and_web_folders_are_web_paths() {
        for p in [
            "/Users/a/Library/Caches/Google/Chrome/Default/Cache/f_00001.ttf",
            "/Users/a/.mozilla/firefox/x.default/cache2/entries/ABC.otf",
            "C:\\Users\\a\\AppData\\Local\\Microsoft\\Edge\\User Data\\Default\\Code Cache\\a.ttf",
            "/home/a/site/webfonts/Roboto.ttf",
            "/tmp/Roboto.woff.ttf",
            "/tmp/Roboto-webfont.ttf",
        ] {
            assert!(is_web_path(Path::new(p)), "{p}");
        }
        for p in [
            "/Users/a/Fonts/Roboto.ttf",
            "/Users/a/Library/Fonts/Chromium Sans.otf",
            "/Users/a/Library/Caches/com.typeshelf.app/g/Roboto.ttf",
        ] {
            assert!(!is_web_path(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn web_subsets_are_told_by_name() {
        assert!(is_web_name("Roboto-Subset", "Roboto Subset"));
        assert!(is_web_name("Foo-Regular", "Foo Webfont"));
        assert!(!is_web_name("Roboto-Regular", "Roboto Regular"));
    }
}
