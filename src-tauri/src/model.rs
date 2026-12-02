use crate::traits::Traits;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One face (style) inside a font file. Collections (.ttc/.otc) hold several.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Face {
    pub id: String,
    pub path: String,
    pub face_index: u32,
    pub ps_name: String,
    pub family: String,
    pub style: String,
    pub full_name: String,
    pub weight: u16,
    /// OS/2 usWidthClass, 1 (ultra-condensed) to 9 (ultra-expanded).
    pub width: u16,
    pub italic: bool,
    pub mono: bool,
    pub classification: String,
    /// What the file measures to (finer class, proportions, scripts). Read from the file here, not
    /// kept in a library, so it is absent until the file has been measured.
    #[serde(default)]
    pub traits: Option<Traits>,
    pub version: Option<String>,
    pub designer: Option<String>,
    pub manufacturer: Option<String>,
    /// Long texts only the details show: stored, but kept out of the lists (see `FaceDetails`).
    #[serde(skip_serializing)]
    pub license: Option<String>,
    #[serde(skip_serializing)]
    pub copyright: Option<String>,
    pub glyph_count: u16,
    pub variable: bool,
    /// GSUB and GPOS feature tags, sorted.
    pub features: Vec<String>,
    pub starred: bool,
    pub added_at: i64,
    /// The file can be found on this computer.
    pub available: bool,
    /// The other computer that imported a font it kept outside the library.
    pub imported_on: Option<String>,
    /// Other versions of this font the library keeps. The fields above are the default one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<FaceVersion>,
}

/// Another version of a library font: what differs from the default one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceVersion {
    pub path: String,
    pub face_index: u32,
    pub version: Option<String>,
    pub glyph_count: u16,
    pub width: u16,
    pub features: Vec<String>,
    pub available: bool,
    pub imported_on: Option<String>,
}

impl Face {
    /// This font as each of the versions kept: the default one first.
    pub fn copies(&self) -> impl Iterator<Item = Face> + '_ {
        let default = Face { versions: Vec::new(), ..self.clone() };
        let others = self.versions.iter().map(|v| Face {
            path: v.path.clone(),
            face_index: v.face_index,
            version: v.version.clone(),
            glyph_count: v.glyph_count,
            width: v.width,
            features: v.features.clone(),
            available: v.available,
            imported_on: v.imported_on.clone(),
            versions: Vec::new(),
            ..self.clone()
        });
        std::iter::once(default).chain(others)
    }

    /// The files of every version.
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.path).chain(self.versions.iter().map(|v| &v.path))
    }
}

/// One face per file kept: each version of each font.
pub fn every_copy(faces: &[Face]) -> Vec<Face> {
    faces.iter().flat_map(Face::copies).collect()
}

/// A label applied to families. Manual tags list their faces explicitly; smart tags
/// carry a `rule` (JSON, evaluated by the interface) and have no stored members.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub color: String,
    pub rule: Option<String>,
    pub created_at: i64,
    /// The tag this one sits in, none at the top.
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    /// The collection this one sits in, none at the top.
    pub parent: Option<String>,
}

/// A saved search: its `query` (JSON, evaluated by the interface) picks the families.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartSet {
    pub id: String,
    pub name: String,
    pub query: String,
    pub created_at: i64,
}

/// How a font file is made available to other applications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Not registered.
    None,
    /// Registered until Typeshelf quits.
    Temporary,
    /// Registered across restarts.
    Persistent,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::None => "none",
            Scope::Temporary => "temporary",
            Scope::Persistent => "persistent",
        }
    }

    pub fn parse(s: &str) -> Scope {
        match s {
            "temporary" => Scope::Temporary,
            "persistent" => Scope::Persistent,
            _ => Scope::None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub device: String,
    pub at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub id: String,
    pub name: String,
    /// The package folder.
    pub root: String,
    pub read_only: bool,
    /// The folder can be reached. Otherwise this is what was last seen.
    pub connected: bool,
    /// Part of the library has not arrived on this computer yet.
    pub waiting: bool,
    /// This computer chose to only read it.
    pub view_only_choice: bool,
    /// The sync service or drive that shares the folder (see `library::location`).
    pub shared_by: Option<&'static str>,
    /// The latest change made on another computer.
    pub last_change: Option<Change>,
    pub faces: Vec<Face>,
    pub collections: Vec<Collection>,
    /// collection id → face ids
    pub membership: HashMap<String, Vec<String>>,
    pub tags: Vec<Tag>,
    /// manual tag id → face ids
    pub tag_membership: HashMap<String, Vec<String>>,
    pub smart_sets: Vec<SmartSet>,
    /// family name → note
    pub notes: HashMap<String, String>,
    /// file path → activation scope (only active files are listed)
    pub activation: HashMap<String, Scope>,
    /// the files (named like `activation` names them) a plugin turned on by itself
    pub auto_activated: Vec<String>,
    pub fonts_dir: String,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub imported: usize,
    /// Other versions of fonts already there, kept beside them.
    pub versions: usize,
    pub skipped: usize,
    /// Files kept out because they come from the web (browser caches, web-font folders).
    pub blocked: Vec<String>,
    /// Entries whose default copy now is the same version in the preferred format.
    pub switched: usize,
    pub failures: Vec<String>,
    /// Fonts of a format Typeshelf does not read (WOFF, Type 1…), left out.
    pub unsupported: Vec<String>,
    /// Collections made from the folders imported.
    pub collections: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Axis {
    pub tag: String,
    pub name: String,
    pub min: f32,
    pub default: f32,
    pub max: f32,
}

/// A named point of a variable font ("Bold Condensed"): a value for each axis.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub name: String,
    pub values: Vec<(String, f32)>,
}

/// Vertical measures of a style, in font units (`units_per_em` to the em).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceMetrics {
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub cap_height: i16,
    pub x_height: i16,
}

/// A point of an outline, in font units with y going up.
#[derive(Debug, Serialize)]
pub struct OutlinePoint {
    pub x: f32,
    pub y: f32,
    /// On the curve, as opposed to a control point.
    pub on: bool,
}

/// The shape of one glyph: an SVG path and the points it is made of.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlyphOutline {
    pub glyph_id: u16,
    pub name: Option<String>,
    /// SVG path data in font units; y goes up, so a picture flips it.
    pub path: String,
    pub points: Vec<OutlinePoint>,
    /// Segments from a point on the curve to its control point, as `[x1, y1, x2, y2]`.
    pub handles: Vec<[f32; 4]>,
    pub advance: u16,
    /// `[x min, y min, x max, y max]`, absent for a glyph with no outline (a space).
    pub bounds: Option<[i16; 4]>,
    pub metrics: FaceMetrics,
}

/// One symbol of an icon font, with every way the font names it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconGlyph {
    pub glyph_id: u16,
    /// The character that draws it, often one of the private use area.
    pub codepoint: Option<u32>,
    /// Its name in the font (`post` or CFF), when it has a real one.
    pub name: Option<String>,
    /// The words that turn into it through ligatures, as in `home` for a house.
    pub ligatures: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceDetails {
    pub characters: Vec<u32>,
    pub characters_truncated: bool,
    pub features: Vec<String>,
    pub axes: Vec<Axis>,
    pub instances: Vec<Instance>,
    pub metrics: FaceMetrics,
    pub format: String,
    pub file_size: u64,
    pub license: Option<String>,
    pub copyright: Option<String>,
}
