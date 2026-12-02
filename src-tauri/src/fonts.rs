//! Font file parsing (portable: relies on ttf-parser, not on the OS font stack).

use crate::model::{Axis, Face, FaceDetails, FaceMetrics, GlyphOutline, IconGlyph, Instance, OutlinePoint};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use ttf_parser::{name_id, PlatformId};

pub const EXTENSIONS: &[&str] = &["ttf", "otf", "ttc", "otc"];
const MAX_CHARACTERS: usize = 8000;

pub fn is_font_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).map(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())).unwrap_or(false)
}

/// Other font formats, which Typeshelf does not read: an import counts them and leaves them alone.
const UNSUPPORTED_EXTENSIONS: &[&str] = &["eot", "fon", "fnt", "bdf", "pcf"];

fn is_unsupported_font(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| UNSUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Whether a file is one the import turns into a plain font file: a classic Mac font, a Type 1 or a web font.
fn is_classic(path: &Path) -> bool {
    crate::resfork::has_classic_extension(path)
        || crate::type1::has_type1_extension(path)
        || crate::woff::has_woff_extension(path)
        || (path.extension().is_none() && (crate::resfork::is_extensionless_suitcase(path) || crate::type1::is_extensionless_lwfn(path)))
}

#[derive(PartialEq)]
enum Kind {
    Font,
    Classic,
    Unsupported,
}

/// What a set of files and folders holds.
#[derive(Default)]
pub struct Found {
    pub fonts: Vec<PathBuf>,
    /// Fonts of a format Typeshelf does not read.
    pub unsupported: Vec<PathBuf>,
    /// Classic Mac files (`.dfont`, suitcases): their fonts are cut out into font files by the import.
    pub classic: Vec<PathBuf>,
    /// For each font found in a folder: the names of the folder and of the folders down to it.
    pub folders: HashMap<PathBuf, Vec<String>>,
}

/// Expands files and folders into the font files they hold. With `track_folders`, says which folder
/// each one came from.
pub fn find_files(paths: &[PathBuf], track_folders: bool) -> Found {
    let mut found = Found::default();
    for path in paths {
        if path.is_dir() {
            let top = path.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty());
            for entry in walkdir::WalkDir::new(path).follow_links(true).into_iter().flatten() {
                let hidden = entry.file_name().to_string_lossy().starts_with('.');
                if !entry.file_type().is_file() || hidden {
                    continue;
                }
                let kind = if is_font_file(entry.path()) {
                    Kind::Font
                } else if is_unsupported_font(entry.path()) {
                    Kind::Unsupported
                } else if is_classic(entry.path()) {
                    Kind::Classic
                } else {
                    continue;
                };
                if track_folders && kind != Kind::Unsupported {
                    let inside = entry.path().parent().and_then(|dir| dir.strip_prefix(path).ok());
                    let mut names = vec![top.clone().unwrap_or_else(|| "Fonts".into())];
                    names.extend(inside.into_iter().flat_map(|p| p.components()).map(|c| c.as_os_str().to_string_lossy().into_owned()));
                    found.folders.insert(entry.path().to_path_buf(), names);
                }
                match kind {
                    Kind::Font => found.fonts.push(entry.into_path()),
                    Kind::Classic => found.classic.push(entry.into_path()),
                    Kind::Unsupported => found.unsupported.push(entry.into_path()),
                }
            }
        } else if is_font_file(path) {
            found.fonts.push(path.clone());
        } else if is_unsupported_font(path) {
            found.unsupported.push(path.clone());
        } else if is_classic(path) {
            found.classic.push(path.clone());
        }
    }
    found
}

/// Expands files and folders into a flat list of font files.
pub fn font_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    find_files(paths, false).fonts
}

/// Maps a font file read-only: system collections can weigh tens of megabytes and only
/// a few tables are actually touched.
pub fn map(path: &Path) -> Result<memmap2::Mmap, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    // SAFETY: read-only mapping; a file modified while mapped only yields parse errors.
    unsafe { memmap2::Mmap::map(&file) }.map_err(|e| e.to_string())
}

/// Parses every face of a font file.
pub fn scan(path: &Path, added_at: i64) -> Result<Vec<Face>, String> {
    let data = map(path)?;
    let count = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
    let mut faces = Vec::new();
    for index in 0..count {
        let face = ttf_parser::Face::parse(&data, index).map_err(|e| e.to_string())?;
        let family = name(&face, &[name_id::TYPOGRAPHIC_FAMILY, name_id::FAMILY]).unwrap_or_else(|| file_stem(path));
        let style = name(&face, &[name_id::TYPOGRAPHIC_SUBFAMILY, name_id::SUBFAMILY]).unwrap_or_else(|| "Regular".into());
        let full_name = name(&face, &[name_id::FULL_NAME]).unwrap_or_else(|| format!("{family} {style}"));
        let ps_name = name(&face, &[name_id::POST_SCRIPT_NAME]).unwrap_or_else(|| format!("{family}-{style}").replace(' ', ""));

        let features = feature_tags(&face);
        let traits = crate::traits::measure(&face, &family, path, &features);
        faces.push(Face {
            id: uuid::Uuid::new_v4().to_string(),
            path: path.to_string_lossy().into_owned(),
            face_index: index,
            ps_name,
            classification: traits.category.clone(),
            traits: Some(traits),
            family,
            style,
            full_name,
            weight: face.weight().to_number(),
            width: face.width().to_number(),
            italic: face.is_italic(),
            mono: face.is_monospaced(),
            version: name(&face, &[name_id::VERSION]),
            designer: name(&face, &[name_id::DESIGNER]),
            manufacturer: name(&face, &[name_id::MANUFACTURER]),
            license: name(&face, &[name_id::LICENSE]),
            copyright: name(&face, &[name_id::COPYRIGHT_NOTICE]),
            glyph_count: face.number_of_glyphs(),
            variable: face.is_variable(),
            features,
            starred: false,
            added_at,
            available: true,
            imported_on: None,
            versions: Vec::new(),
        });
    }
    Ok(faces)
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Looks up the first available name record among `ids`, preferring English.
fn name(face: &ttf_parser::Face, ids: &[u16]) -> Option<String> {
    for &id in ids {
        let mut fallback = None;
        for record in face.names() {
            if record.name_id != id {
                continue;
            }
            let value = record.to_string().or_else(|| {
                // Macintosh Roman records: ASCII subset is good enough for names.
                (record.platform_id == PlatformId::Macintosh && record.encoding_id == 0)
                    .then(|| record.name.iter().map(|&b| b as char).collect())
            });
            if let Some(value) = value.filter(|v: &String| !v.trim().is_empty()) {
                if record.language_id == 0x0409 || record.platform_id == PlatformId::Unicode {
                    return Some(value);
                }
                fallback.get_or_insert(value);
            }
        }
        if fallback.is_some() {
            return fallback;
        }
    }
    None
}

/// The OpenType features a face offers, from both layout tables.
pub(crate) fn feature_tags(face: &ttf_parser::Face) -> Vec<String> {
    let mut features = BTreeSet::new();
    for table in [face.tables().gsub, face.tables().gpos].into_iter().flatten() {
        for feature in table.features {
            features.insert(String::from_utf8_lossy(&feature.tag.to_bytes()).into_owned());
        }
    }
    features.into_iter().collect()
}

/// Width class and feature tags of one face, for rows imported before they were stored.
pub fn metrics(data: &[u8], index: u32) -> Option<(u16, Vec<String>)> {
    let face = ttf_parser::Face::parse(data, index).ok()?;
    Some((face.width().to_number(), feature_tags(&face)))
}

/// The vertical measures a comparison draws its guides from. A font without the heights in its
/// OS/2 table still has them in the outlines of "H" and "x".
pub(crate) fn vertical_metrics(face: &ttf_parser::Face) -> FaceMetrics {
    let top = |c: char| face.glyph_index(c).and_then(|g| face.glyph_bounding_box(g)).map(|r| r.y_max);
    FaceMetrics {
        units_per_em: face.units_per_em(),
        ascender: face.ascender(),
        descender: face.descender(),
        line_gap: face.line_gap(),
        cap_height: face.capital_height().filter(|h| *h > 0).or_else(|| top('H')).unwrap_or(0),
        x_height: face.x_height().filter(|h| *h > 0).or_else(|| top('x')).unwrap_or(0),
    }
}

/// The named instances of a variable font, read from `fvar` (ttf-parser only exposes its axes).
fn instances(face: &ttf_parser::Face) -> Vec<Instance> {
    let Some(fvar) = face.raw_face().table(ttf_parser::Tag::from_bytes(b"fvar")) else {
        return Vec::new();
    };
    let u16_at = |at: usize| fvar.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let (Some(axes_at), Some(axis_count), Some(axis_size), Some(count), Some(size)) =
        (u16_at(4), u16_at(8), u16_at(10), u16_at(12), u16_at(14))
    else {
        return Vec::new();
    };
    // Axis records start with their tag, instance records with a name id and flags, then one 16.16 value per axis.
    let tags: Vec<String> = (0..axis_count)
        .filter_map(|i| fvar.get(axes_at + i * axis_size..axes_at + i * axis_size + 4))
        .map(|t| String::from_utf8_lossy(t).into_owned())
        .collect();
    if tags.len() != axis_count {
        return Vec::new();
    }
    let first = axes_at + axis_count * axis_size;
    (0..count)
        .filter_map(|i| {
            let at = first + i * size;
            let record = fvar.get(at..at + 4 + axis_count * 4)?;
            let name = name(face, &[u16::from_be_bytes([record[0], record[1]])])?;
            let values = tags
                .iter()
                .enumerate()
                .map(|(k, tag)| {
                    let v = &record[4 + k * 4..8 + k * 4];
                    (tag.clone(), i32::from_be_bytes([v[0], v[1], v[2], v[3]]) as f32 / 65536.0)
                })
                .collect();
            Some(Instance { name, values })
        })
        .collect()
}

/// Character map, OpenType features and variation axes for the detail panel.
pub fn details(path: &Path, index: u32) -> Result<FaceDetails, String> {
    let data = map(path)?;
    let face = ttf_parser::Face::parse(&data, index).map_err(|e| e.to_string())?;

    let mut chars = BTreeSet::new();
    if let Some(cmap) = face.tables().cmap {
        for subtable in cmap.subtables {
            if subtable.is_unicode() {
                subtable.codepoints(|cp| {
                    if is_visible(cp) {
                        chars.insert(cp);
                    }
                });
            }
        }
    }
    let truncated = chars.len() > MAX_CHARACTERS;
    let characters = chars.into_iter().take(MAX_CHARACTERS).collect();

    let axes = face
        .variation_axes()
        .into_iter()
        .filter(|a| !a.hidden)
        .map(|a| {
            let tag = String::from_utf8_lossy(&a.tag.to_bytes()).into_owned();
            Axis {
                name: name(&face, &[a.name_id]).unwrap_or_else(|| tag.clone()),
                tag,
                min: a.min_value,
                default: a.def_value,
                max: a.max_value,
            }
        })
        .collect();

    let format = if ttf_parser::fonts_in_collection(&data).is_some() {
        "Collection OpenType/TrueType"
    } else if data.starts_with(b"OTTO") {
        "OpenType (CFF)"
    } else {
        "TrueType"
    };

    Ok(FaceDetails {
        characters,
        characters_truncated: truncated,
        features: feature_tags(&face),
        axes,
        instances: instances(&face),
        metrics: vertical_metrics(&face),
        format: format.into(),
        file_size: data.len() as u64,
        license: name(&face, &[name_id::LICENSE]),
        copyright: name(&face, &[name_id::COPYRIGHT_NOTICE]),
    })
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// Folders where the current user installs fonts, without administrator rights.
pub fn user_font_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        dirs.extend(home.map(|h| h.join("Library/Fonts")));
    } else if cfg!(windows) {
        dirs.extend(std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Microsoft\\Windows\\Fonts")));
    } else {
        let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".local/share")));
        dirs.extend(data_home.map(|d| d.join("fonts")));
        dirs.extend(home.map(|h| h.join(".fonts")));
    }
    dirs.into_iter().filter(|d| d.is_dir()).collect()
}

/// Folders where the OS and the user install fonts.
pub fn system_font_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        dirs.extend(["/System/Library/Fonts", "/Library/Fonts"].map(PathBuf::from));
    } else if cfg!(windows) {
        let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
        dirs.push(windir.join("Fonts"));
    } else {
        dirs.extend(["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from));
    }
    dirs.retain(|d| d.is_dir());
    dirs.extend(user_font_dirs());
    dirs
}

/// Stable id for a system face, so previews keep working across rescans.
pub fn system_face_id(path: &Path, index: u32) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    format!("sys-{:016x}-{index}", hasher.finish())
}

/// Every face installed on the system (read-only: Typeshelf does not manage them).
/// True for files that live in one of the OS font folders (already installed).
pub fn is_system_path(path: &Path) -> bool {
    !path.components().any(|c| c.as_os_str().to_string_lossy().starts_with("typeshelf"))
        && system_font_dirs().iter().any(|dir| path.starts_with(dir))
}

/// For each sample text, whether the face has a glyph for every letter it contains.
pub fn supports(path: &Path, index: u32, samples: &[String]) -> Result<Vec<bool>, String> {
    let data = map(path)?;
    let face = ttf_parser::Face::parse(&data, index).map_err(|e| e.to_string())?;
    Ok(samples.iter().map(|text| text.chars().filter(|c| c.is_alphanumeric()).all(|c| face.glyph_index(c).is_some())).collect())
}

/// The characters of `text` the face has no glyph for, in order of appearance and without repeats.
/// Spaces, control and invisible formatting characters are not counted: no font draws them.
pub fn missing(path: &Path, index: u32, text: &str) -> Result<Vec<u32>, String> {
    let data = map(path)?;
    let face = ttf_parser::Face::parse(&data, index).map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    Ok(text.chars().filter(|&c| is_drawn(c) && seen.insert(c) && face.glyph_index(c).is_none()).map(u32::from).collect())
}

/// Draws an outline as SVG path data and keeps its points and the lines to its control points.
#[derive(Default)]
struct PathBuilder {
    path: String,
    points: Vec<OutlinePoint>,
    handles: Vec<[f32; 4]>,
    at: (f32, f32),
}

impl PathBuilder {
    fn point(&mut self, x: f32, y: f32, on: bool) {
        self.points.push(OutlinePoint { x, y, on });
    }
}

impl ttf_parser::OutlineBuilder for PathBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.push_str(&format!("M{x} {y}"));
        self.point(x, y, true);
        self.at = (x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.push_str(&format!("L{x} {y}"));
        self.point(x, y, true);
        self.at = (x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.push_str(&format!("Q{x1} {y1} {x} {y}"));
        self.handles.push([self.at.0, self.at.1, x1, y1]);
        self.handles.push([x, y, x1, y1]);
        self.point(x1, y1, false);
        self.point(x, y, true);
        self.at = (x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path.push_str(&format!("C{x1} {y1} {x2} {y2} {x} {y}"));
        self.handles.push([self.at.0, self.at.1, x1, y1]);
        self.handles.push([x, y, x2, y2]);
        self.point(x1, y1, false);
        self.point(x2, y2, false);
        self.point(x, y, true);
        self.at = (x, y);
    }
    fn close(&mut self) {
        self.path.push('Z');
    }
}

fn shape(face: &ttf_parser::Face, glyph: ttf_parser::GlyphId) -> GlyphOutline {
    let mut builder = PathBuilder::default();
    let bounds = face.outline_glyph(glyph, &mut builder).map(|r| [r.x_min, r.y_min, r.x_max, r.y_max]);
    GlyphOutline {
        glyph_id: glyph.0,
        name: face.glyph_name(glyph).map(str::to_string),
        path: builder.path,
        points: builder.points,
        handles: builder.handles,
        advance: face.glyph_hor_advance(glyph).unwrap_or(0),
        bounds,
        metrics: vertical_metrics(face),
    }
}

/// The outline of the glyph a character maps to, with its name, width and the measures of the style.
pub fn outline(path: &Path, index: u32, character: u32) -> Result<GlyphOutline, String> {
    let data = map(path)?;
    let face = ttf_parser::Face::parse(&data, index).map_err(|e| e.to_string())?;
    let c = char::from_u32(character).ok_or("Not a character")?;
    let glyph = face.glyph_index(c).ok_or("This style has no glyph for this character")?;
    Ok(shape(&face, glyph))
}

/// The shape of one glyph, by its number: icon fonts have symbols no character is bound to.
pub fn outline_glyph(path: &Path, index: u32, glyph: u16) -> Result<GlyphOutline, String> {
    let data = map(path)?;
    let face = ttf_parser::Face::parse(&data, index).map_err(|e| e.to_string())?;
    let glyph = ttf_parser::GlyphId(glyph);
    Ok(shape(&face, glyph))
}

/// The most symbols one font gives; a font with more is a text font, not an icon set.
const ICON_LIMIT: usize = 30_000;

/// A name the font gives a glyph, unless a tool generated it from the number or the character.
fn real_glyph_name(name: &str) -> bool {
    let followed_by =
        |prefix: &str, ok: fn(char) -> bool| name.strip_prefix(prefix).is_some_and(|rest| !rest.is_empty() && rest.chars().all(ok));
    let hex = |c: char| c.is_ascii_hexdigit();
    let digit = |c: char| c.is_ascii_digit();
    !name.is_empty()
        && !name.starts_with('.')
        && name != "nonmarkingreturn"
        && !followed_by("uni", hex)
        && !followed_by("u", hex)
        && !followed_by("glyph", digit)
        && !followed_by("cid", digit)
        && !followed_by("gid", digit)
        && !followed_by("g", digit)
}

/// The symbols of a font: the characters that draw them, their names and the words that ligatures turn into them.
pub fn icon_glyphs(path: &Path, index: u32) -> Result<Vec<IconGlyph>, String> {
    use ttf_parser::gsub::SubstitutionSubtable;
    let data = map(path)?;
    let face = ttf_parser::Face::parse(&data, index).map_err(|e| e.to_string())?;
    let count = face.number_of_glyphs();
    // Glyph → the lowest character that draws it, and the other way round for ligature spelling.
    let mut character: HashMap<u16, u32> = HashMap::new();
    let mut glyph_of: HashMap<u32, u16> = HashMap::new();
    if let Some(cmap) = face.tables().cmap {
        for sub in cmap.subtables.into_iter().filter(|s| s.is_unicode() || (s.platform_id == PlatformId::Windows && s.encoding_id == 0)) {
            sub.codepoints(|cp| {
                if let Some(g) = sub.glyph_index(cp) {
                    glyph_of.entry(cp).or_insert(g.0);
                    let lowest = character.entry(g.0).or_insert(cp);
                    *lowest = (*lowest).min(cp);
                }
            });
        }
    }
    // The text each glyph is spelt by, when every glyph of a ligature is a character.
    let mut ligatures: HashMap<u16, Vec<String>> = HashMap::new();
    let mut parts: HashSet<u16> = HashSet::new();
    if let Some(gsub) = face.tables().gsub {
        let spell = |g: ttf_parser::GlyphId| character.get(&g.0).and_then(|&cp| char::from_u32(cp));
        for lookup in gsub.lookups {
            for sub in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                let SubstitutionSubtable::Ligature(ligature) = sub else { continue };
                for first in 0..count {
                    let first = ttf_parser::GlyphId(first);
                    let Some(set) = ligature.coverage.get(first).and_then(|i| ligature.ligature_sets.get(i)) else { continue };
                    for lig in set {
                        // A substitution of one glyph by another is not a ligature.
                        if lig.components.is_empty() {
                            continue;
                        }
                        let text: Option<String> = std::iter::once(first).chain(lig.components).map(spell).collect();
                        if let Some(text) = text {
                            parts.insert(first.0);
                            parts.extend(lig.components.into_iter().map(|g| g.0));
                            let words = ligatures.entry(lig.glyph.0).or_default();
                            if !words.contains(&text) {
                                words.push(text);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for gid in 1..count {
        let codepoint = character.get(&gid).copied();
        let words = ligatures.remove(&gid).unwrap_or_default();
        // The letters a ligature is spelt with are the alphabet of the font, not its symbols.
        if words.is_empty() && parts.contains(&gid) {
            continue;
        }
        let name = face.glyph_name(ttf_parser::GlyphId(gid)).filter(|n| real_glyph_name(n)).map(str::to_string);
        if codepoint.is_none() && words.is_empty() && name.is_none() {
            continue;
        }
        out.push(IconGlyph { glyph_id: gid, codepoint, name, ligatures: words });
        if out.len() >= ICON_LIMIT {
            break;
        }
    }
    Ok(out)
}

/// Runs `work` on every item over the available cores; results come in the order of the items.
pub fn parallel_map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let size = items.len().div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        let work = &work;
        let handles: Vec<_> = items.chunks(size).map(|chunk| scope.spawn(move || chunk.iter().map(work).collect::<Vec<_>>())).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

/// What a scan found in one system font file, and the state of the file it was found in.
#[derive(Debug, Clone)]
pub struct CachedFile {
    /// Modification time in nanoseconds.
    pub modified: i64,
    pub size: u64,
    pub faces: Vec<Face>,
}

/// File path → what the previous scan found there.
pub type ScanCache = HashMap<String, CachedFile>;

pub struct SystemFonts {
    /// Every installed copy of every face, including several files carrying the same font.
    pub faces: Vec<Face>,
    /// Files that had to be read, to add to the cache.
    pub read: ScanCache,
    /// Cached files that no longer exist.
    pub gone: Vec<String>,
}

/// Scans the OS font folders, reusing what `cache` knows about the files that did not change.
pub fn scan_system(cache: ScanCache) -> SystemFonts {
    let mut files = font_files(&system_font_dirs());
    // Links Typeshelf itself creates on Linux are library fonts, not system ones.
    files.retain(|file| !file.components().any(|c| c.as_os_str().to_string_lossy().starts_with("typeshelf")));
    // The fonts Creative Cloud synchronises are read like system ones; the interface tells them apart by their folder.
    files.extend(crate::adobe::cache_files());
    scan_files(&files, cache)
}

fn scan_files(files: &[PathBuf], mut cache: ScanCache) -> SystemFonts {
    // For each file: its cache key, its state, and what the cache still holds for it.
    let found: Vec<_> = files
        .iter()
        .map(|file| {
            let key = file.to_string_lossy().into_owned();
            let (modified, size) = file_state(file);
            let entry = cache.remove(&key);
            let cached = entry.is_some();
            let known = entry.filter(|c| c.modified == modified && c.size == size);
            (file, key, modified, size, cached, known)
        })
        .collect();
    let scans = parallel_map(&found, |(file, _, modified, _, _, known)| match known {
        Some(_) => None,
        // System fonts carry their file date, shown as "added" in the interface.
        None => scan(file, modified / 1_000_000_000).ok(),
    });

    let mut result = SystemFonts { faces: Vec::new(), read: ScanCache::new(), gone: Vec::new() };
    for ((file, key, modified, size, cached, known), scanned) in found.into_iter().zip(scans) {
        if let Some(known) = known {
            result.faces.extend(known.faces);
        } else if let Some(mut faces) = scanned {
            // macOS hides its UI fonts behind a leading dot (".SF NS", …).
            faces.retain(|f| !f.family.starts_with('.'));
            for face in &mut faces {
                face.id = system_face_id(file, face.face_index);
            }
            result.faces.extend(faces.iter().cloned());
            result.read.insert(key, CachedFile { modified, size, faces });
        } else if cached {
            // Unreadable now: forget what it held before.
            result.gone.push(key);
        }
    }
    result.gone.extend(cache.into_keys());
    result
}

pub(crate) fn file_state(file: &Path) -> (i64, u64) {
    let Ok(meta) = fs::metadata(file) else { return (0, 0) };
    let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    (modified.map_or(0, |d| d.as_nanos() as i64), meta.len())
}

/// One face per PostScript name, the first copy found.
pub fn unique_faces(faces: &[Face]) -> Vec<Face> {
    let mut seen = HashSet::new();
    faces.iter().filter(|f| seen.insert(f.ps_name.as_str())).cloned().collect()
}

/// Whether a character has a shape of its own, as opposed to spacing, controls and joiners.
fn is_drawn(c: char) -> bool {
    !c.is_whitespace() && is_visible(c as u32) && !matches!(c as u32, 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2064 | 0xFE00..=0xFE0F)
}

fn is_visible(cp: u32) -> bool {
    !(cp < 0x20 || (0x7F..0xA0).contains(&cp) || (0xD800..0xE000).contains(&cp) || cp == 0xFEFF)
}

/// The faces of a collection (.ttc/.otc) with their PostScript names, or `None` for any other file.
pub fn collection_faces(path: &Path) -> Option<Vec<(u32, String)>> {
    let data = map(path).ok()?;
    let count = ttf_parser::fonts_in_collection(&data)?;
    Some(
        (0..count)
            .map(|index| {
                let ps_name = ttf_parser::Face::parse(&data, index)
                    .ok()
                    .and_then(|face| name(&face, &[name_id::POST_SCRIPT_NAME]))
                    .unwrap_or_else(|| format!("face{index}"));
                (index, ps_name)
            })
            .collect(),
    )
}

/// Returns a standalone font for face `index`. For collections, the face's tables
/// are copied into a fresh single-font file so web views can load them.
pub fn face_bytes(data: &[u8], index: u32) -> Option<Vec<u8>> {
    if ttf_parser::fonts_in_collection(data).is_none() {
        return Some(data.to_vec());
    }
    let u16_at = |o: usize| data.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let u32_at = |o: usize| data.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));

    let start = u32_at(12 + 4 * index as usize)? as usize;
    let num_tables = u16_at(start + 4)? as usize;
    let header_len = 12 + 16 * num_tables;

    let mut out = data.get(start..start + 12)?.to_vec();
    let mut body = Vec::new();
    for i in 0..num_tables {
        let rec = start + 12 + 16 * i;
        let offset = u32_at(rec + 8)? as usize;
        let length = u32_at(rec + 12)? as usize;
        let new_offset = (header_len + body.len()) as u32;
        out.extend_from_slice(data.get(rec..rec + 8)?); // tag + checksum
        out.extend_from_slice(&new_offset.to_be_bytes());
        out.extend_from_slice(&(length as u32).to_be_bytes());
        body.extend_from_slice(data.get(offset..offset + length)?);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    out.extend_from_slice(&body);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system_font(candidates: &[&str]) -> Option<PathBuf> {
        candidates.iter().map(PathBuf::from).find(|p| p.exists())
    }

    #[test]
    fn lists_the_characters_a_face_cannot_draw() {
        let Some(path) = system_font(&[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "C:\\Windows\\Fonts\\arial.ttf",
        ]) else {
            return;
        };
        // Latin letters are covered; a private use character is not; spaces and repeats do not count.
        let missing = missing(&path, 0, "Aa  \u{E000}\u{E000} b\u{200B}").unwrap();
        assert_eq!(missing, vec![0xE000]);
    }

    #[test]
    fn lists_the_symbols_of_a_font_and_draws_them_by_number() {
        let Some(path) = system_font(&[
            "/System/Library/Fonts/Apple Symbols.ttf",
            "/System/Library/Fonts/Supplemental/Webdings.ttf",
            "C:\\Windows\\Fonts\\webdings.ttf",
        ]) else {
            return;
        };
        let symbols = icon_glyphs(&path, 0).unwrap();
        assert!(symbols.len() > 50);
        assert!(symbols.iter().all(|s| s.glyph_id > 0));
        assert!(symbols.iter().any(|s| s.codepoint.is_some()));
        let drawn = symbols.iter().find(|s| s.codepoint.is_some()).unwrap();
        let outline = outline_glyph(&path, 0, drawn.glyph_id).unwrap();
        assert_eq!(outline.glyph_id, drawn.glyph_id);
        assert!(!outline.path.is_empty() || outline.bounds.is_none());
    }

    #[test]
    fn names_the_words_a_ligature_turns_into_a_symbol() {
        // Text fonts ligate "fi" and the like: the glyph is found with its spelling.
        let Some(path) = system_font(&[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
        ]) else {
            return;
        };
        let symbols = icon_glyphs(&path, 0).unwrap();
        let spelt: Vec<&String> = symbols.iter().flat_map(|s| &s.ligatures).collect();
        assert!(!spelt.is_empty());
        assert!(spelt.iter().all(|w| w.chars().count() >= 2));
    }

    #[test]
    fn real_glyph_names_are_told_from_generated_ones() {
        assert!(real_glyph_name("home"));
        assert!(real_glyph_name("arrow-left"));
        assert!(real_glyph_name("uniFB01_fi"));
        assert!(!real_glyph_name("uniE001"));
        assert!(!real_glyph_name("glyph123"));
        assert!(!real_glyph_name("cid00012"));
        assert!(!real_glyph_name(".notdef"));
        assert!(!real_glyph_name("u1F600"));
    }

    #[test]
    fn draws_the_outline_of_a_glyph() {
        let Some(path) = system_font(&[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "C:\\Windows\\Fonts\\arial.ttf",
        ]) else {
            return;
        };
        let o = outline(&path, 0, 'o' as u32).unwrap();
        // An "o" is two closed contours: the outside and the counter.
        assert!(o.path.starts_with('M'));
        assert_eq!(o.path.matches('Z').count(), 2);
        assert!(o.points.iter().any(|p| p.on) && o.points.iter().any(|p| !p.on));
        let [x0, y0, x1, y1] = o.bounds.unwrap();
        assert!(x1 > x0 && y1 > y0 && (x1 as u16) <= o.advance + o.metrics.units_per_em / 4);
        assert!(o.advance > 0);
        // A space has a width and no shape; a private use character has no glyph.
        let space = outline(&path, 0, ' ' as u32).unwrap();
        assert!(space.path.is_empty() && space.bounds.is_none() && space.advance > 0);
        assert!(outline(&path, 0, 0xE000).is_err());
    }

    #[test]
    fn reads_named_instances_of_a_variable_font() {
        let Some(path) = system_font(&["/System/Library/Fonts/SFNS.ttf", "C:\\Windows\\Fonts\\segoeui.ttf"]) else {
            return;
        };
        let details = details(&path, 0).unwrap();
        if details.axes.is_empty() {
            return;
        }
        assert!(!details.instances.is_empty());
        for inst in &details.instances {
            assert!(!inst.name.is_empty());
            for axis in details.axes.iter() {
                let (_, v) = inst.values.iter().find(|(tag, _)| *tag == axis.tag).expect("a value for every axis");
                assert!(*v >= axis.min && *v <= axis.max, "{} {} out of range", inst.name, axis.tag);
            }
        }
    }

    #[test]
    fn detects_language_support() {
        let Some(path) = system_font(&["/System/Library/Fonts/Supplemental/Arial.ttf", "C:\\Windows\\Fonts\\arial.ttf"]) else {
            return;
        };
        let samples = ["Portez ce vieux whisky au juge blond qui fume.", "いろはにほへと"].map(String::from);
        assert_eq!(supports(&path, 0, &samples).unwrap(), vec![true, false]);
        assert!(is_system_path(&path));
        assert!(!is_system_path(Path::new("/tmp/typeshelf/x.ttf")));
    }

    #[test]
    fn scans_single_font() {
        let Some(path) = system_font(&[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]) else {
            return;
        };
        let faces = scan(&path, 0).unwrap();
        assert_eq!(faces.len(), 1);
        assert!(!faces[0].family.is_empty());
        assert!(!faces[0].ps_name.is_empty());
        assert!((1..=9).contains(&faces[0].width));
        assert!(!faces[0].features.is_empty());
        assert!(faces[0].features.windows(2).all(|w| w[0] < w[1]));
        let d = details(&path, 0).unwrap();
        assert!(d.characters.contains(&('A' as u32)));
        let m = &d.metrics;
        assert!(m.units_per_em > 0 && m.descender < 0);
        assert!(0 < m.x_height && m.x_height < m.cap_height && m.cap_height <= m.ascender);
        // The license text goes with the details only, not with every face of the lists.
        assert_eq!((d.license, d.copyright), (faces[0].license.clone(), faces[0].copyright.clone()));
        let listed = serde_json::to_value(&faces[0]).unwrap();
        assert!(listed.get("license").is_none() && listed.get("copyright").is_none());
    }

    #[test]
    fn lists_system_fonts() {
        if system_font_dirs().is_empty() {
            return;
        }
        let started = std::time::Instant::now();
        let first = scan_system(ScanCache::new());
        let all = &first.faces;
        let faces = unique_faces(all);
        eprintln!("{} system styles ({} copies) in {:?}", faces.len(), all.len(), started.elapsed());
        assert!(all.len() >= faces.len());
        assert!(!faces.is_empty());
        assert!(faces.iter().all(|f| f.id.starts_with("sys-") && !f.family.starts_with('.')));
        let unique: HashSet<_> = faces.iter().map(|f| &f.ps_name).collect();
        assert_eq!(unique.len(), faces.len(), "noms PostScript en double");
        // Ids are stable between scans, and a second scan reads no file again.
        let started = std::time::Instant::now();
        let again = scan_system(first.read);
        eprintln!("from the cache in {:?}", started.elapsed());
        assert!(again.read.is_empty() && again.gone.is_empty());
        let ids = |faces: &[Face]| faces.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(all), ids(&again.faces));
    }

    #[test]
    fn maps_in_parallel_in_order() {
        let items: Vec<usize> = (0..1000).collect();
        assert_eq!(parallel_map(&items, |n| n * 2), (0..2000).step_by(2).collect::<Vec<_>>());
        assert!(parallel_map(&[] as &[usize], |n| *n).is_empty());
    }

    #[test]
    fn rescans_only_the_files_that_changed() {
        let Some(source) = system_font(&[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("typeshelf-scan-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let files = [dir.join("one.ttf"), dir.join("two.ttf")];
        for file in &files {
            fs::copy(&source, file).unwrap();
        }
        let keys = files.each_ref().map(|f| f.to_string_lossy().into_owned());

        let first = scan_files(&files, ScanCache::new());
        assert_eq!((first.faces.len(), first.read.len()), (2, 2));

        // Unchanged files come from the cache, even with what the file itself does not say.
        let mut cache = first.read.clone();
        cache.get_mut(&keys[0]).unwrap().faces[0].family = "From the cache".into();
        let second = scan_files(&files, cache);
        assert!(second.read.is_empty());
        assert_eq!(second.faces[0].family, "From the cache");

        // A file of another size is read again; a deleted one leaves the cache.
        let mut data = fs::read(&files[0]).unwrap();
        data.push(0);
        fs::write(&files[0], data).unwrap();
        fs::remove_file(&files[1]).unwrap();
        let third = scan_files(&files[..1], first.read);
        assert_eq!(third.read.keys().collect::<Vec<_>>(), [&keys[0]]);
        assert_eq!(third.gone, [keys[1].clone()]);
        assert_eq!(third.faces.len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn extracts_faces_from_collection() {
        let Some(path) = system_font(&["/System/Library/Fonts/Helvetica.ttc", "C:\\Windows\\Fonts\\cambria.ttc"]) else {
            return;
        };
        let faces = scan(&path, 0).unwrap();
        assert!(faces.len() > 1);
        let data = fs::read(&path).unwrap();
        for face in &faces {
            let single = face_bytes(&data, face.face_index).expect("extraction");
            let parsed = ttf_parser::Face::parse(&single, 0).expect("standalone face parses");
            assert_eq!(parsed.number_of_glyphs(), face.glyph_count);
            assert!(ttf_parser::fonts_in_collection(&single).is_none());
        }
    }
}
