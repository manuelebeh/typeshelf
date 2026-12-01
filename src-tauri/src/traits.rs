//! What a font looks like, measured from its file: the finer class (Didone, Humanist…), the
//! proportions and the scripts it covers. Nothing here touches the disk but the font itself.

use serde::{Deserialize, Serialize};
use std::path::Path;
use ttf_parser::{GlyphId, OutlineBuilder, Tag};

/// Bumped whenever a measure changes, so the cached ones are read again.
pub const VERSION: u32 = 1;

/// The measures the filters work on. Stored beside the file's state, never in a library.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Traits {
    /// The broad class: sans, serif, slab, mono, script, display, symbol or other.
    pub category: String,
    /// The finer class inside `category`, when it could be told.
    pub subclass: Option<String>,
    /// x-height over cap height.
    pub x_height: Option<f32>,
    /// Thickest over thinnest stroke of the "o".
    pub contrast: Option<f32>,
    /// `lining`, `oldstyle` and `tabular`: what the digits offer.
    pub figures: Vec<String>,
    /// `upright`, `italic` or `backslant`.
    pub slant: String,
    /// `truetype`, `cff`, `cff2` or `other` (bitmap fonts).
    pub technology: String,
    /// Colour glyphs (COLR, sbix, CBDT or SVG).
    pub color: bool,
    /// The file's extension: ttf, otf, ttc or otc.
    pub format: String,
    /// Scripts the font covers, from [`SCRIPTS`].
    pub scripts: Vec<String>,
}

/// A script and the letters a font must map to count as covering it.
const SCRIPTS: &[(&str, &str)] = &[
    ("latin", "abcdefghijklmnopqrstuvwxyz"),
    ("greek", "αβγδεζηθικλμνξοπρστυφχψω"),
    ("cyrillic", "абвгдежзийклмнопрстуфхцчшщъыьэюя"),
    ("arabic", "ابتثجحخدذرزسشصضطظعغفقكلمنهوي"),
    ("hebrew", "אבגדהוזחטיכלמנסעפצקרשת"),
    ("devanagari", "कखगघचछजझटठडढणतथदधनपफबभमयरलवशषसह"),
    ("bengali", "কখগঘচছজঝটঠডঢণতথদধনপফবভমযরলশষসহ"),
    ("gujarati", "કખગઘચછજઝટઠડઢણતથદધનપફબભમયરલવશષસહ"),
    ("gurmukhi", "ਕਖਗਘਚਛਜਝਟਠਡਢਣਤਥਦਧਨਪਫਬਭਮਯਰਲਵਸਹ"),
    ("odia", "କଖଗଘଚଛଜଝଟଠଡଢଣତଥଦଧନପଫବଭମଯରଲଶଷସହ"),
    ("tamil", "கஙசஞடணதநபமயரலவழளறன"),
    ("telugu", "కఖగఘచఛజఝటఠడఢణతథదధనపఫబభమయరలవశషసహ"),
    ("kannada", "ಕಖಗಘಚಛಜಝಟಠಡಢಣತಥದಧನಪಫಬಭಮಯರಲವಶಷಸಹ"),
    ("malayalam", "കഖഗഘചഛജഝടഠഡഢണതഥദധനപഫബഭമയരലവശഷസഹ"),
    ("sinhala", "කඛගඝචඡජඣටඨඩඪණතථදධනපඵබභමයරලවශෂසහ"),
    ("thai", "กขคงจฉชซญดตถทธนบปผฝพฟภมยรลวสหอ"),
    ("lao", "ກຂຄງຈສຍດຕຖທນບປຜຝພຟມຍຣລວຫອ"),
    ("georgian", "აბგდევზთიკლმნოპჟრსტუფქღყშჩცძწჭხჯჰ"),
    ("armenian", "աբգդեզէըթժիլխծկհձղճմյնշոչպջռսվտրցւփքօֆ"),
    ("han", "的一是不了人我在有他这中大来上国个到说们"),
    ("kana", "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをんアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン"),
    ("hangul", "가나다라마바사아자차카타파하한글"),
];

/// A script counts as covered when this share of its letters is mapped.
const COVERED: f32 = 0.9;

/// Where the finer classes sit in the broad ones.
fn parent(subclass: &str) -> &'static str {
    match subclass {
        "didone" | "transitional" | "oldstyle" => "serif",
        "geometric" | "humanist" | "neo-grotesque" => "sans",
        "formal" | "calligraphic" | "handwritten" => "script",
        _ => "display",
    }
}

/// Typefaces known by name, for fonts whose tables say nothing (or only the broad class).
const KNOWN: &[(&str, &[&str])] = &[
    ("blackletter", &["fraktur", "textura", "blackletter", "old english", "schwabacher"]),
    ("distressed", &["grunge", "distress", "rough", "stencil"]),
    ("didone", &["didot", "bodoni", "didone", "playfair", "modern no"]),
    ("oldstyle", &["garamond", "caslon", "jenson", "sabon", "bembo", "goudy", "palatino"]),
    ("transitional", &["baskerville", "times", "georgia", "caledonia"]),
    ("geometric", &["futura", "avenir", "gotham", "montserrat", "century gothic", "poppins", "josefin", "quicksand"]),
    (
        "humanist",
        &["gill sans", "frutiger", "optima", "myriad", "segoe", "verdana", "tahoma", "open sans", "source sans", "fira sans", "calibri"],
    ),
    ("neo-grotesque", &["helvetica", "arial", "univers", "roboto", "akzidenz", "grotesk", "grotesque", "sf pro", "sf compact"]),
    ("calligraphic", &["calligraph", "chancery", "roundhand", "zapfino"]),
    ("handwritten", &["handwrit", "hand", "brush", "marker"]),
];

/// Subclasses whose words are too loose to overrule what the tables say ("hand", "rough"…).
const LOOSE: &[&str] = &["distressed", "handwritten"];

/// Typefaces known by name whose broad class the tables get wrong or leave out.
const KNOWN_CATEGORY: &[(&str, &[&str])] = &[
    ("display", &["impact", "papyrus", "copperplate", "herculanum", "luminari", "party let", "phosphate", "academy engraved", "silom"]),
    ("script", &["noteworthy", "signpainter", "savoye", "corsiva"]),
    ("serif", &["stix", "athelas", "cochin", "hoefler", "songti", "stsong", "applemyungjo"]),
    ("sans", &["oswald", "din alternate", "din condensed", "heiti", "apple sd gothic", "applegothic", "thonburi"]),
    ("mono", &["monaco", "courier"]),
];

fn known_category(family: &str) -> Option<&'static str> {
    let name = family.to_lowercase();
    KNOWN_CATEGORY.iter().find(|(_, words)| words.iter().any(|w| name.contains(w))).map(|(category, _)| *category)
}

fn known_subclass(family: &str) -> Option<&'static str> {
    let name = family.to_lowercase();
    KNOWN.iter().find(|(_, words)| words.iter().any(|w| name.contains(w))).map(|(sub, _)| *sub)
}

/// The broad class from the family name alone, the last resort.
fn category_from_name(family: &str) -> &'static str {
    let n = family.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["mono", "code", "console"]) {
        "mono"
    } else if has(&["icon", "symbol", "dingbat", "emoji"]) {
        "symbol"
    } else if has(&["script", "hand", "brush"]) {
        "script"
    } else if has(&["slab"]) {
        "slab"
    } else if has(&["sans", "grotesk", "grotesque", "gothic"]) {
        "sans"
    } else if has(&["serif"]) {
        "serif"
    } else if has(&["display", "poster"]) {
        "display"
    } else {
        "other"
    }
}

/// What the OS/2 table says: sFamilyClass and its subclass first, then PANOSE.
/// `None` when the table is absent or says nothing.
fn category_from_tables(os2: &[u8], contrast: Option<f32>) -> Option<(&'static str, Option<&'static str>)> {
    if os2.len() <= 35 {
        return None;
    }
    let (class, sub) = (os2[30], os2[31]);
    match class {
        1 => return Some(("serif", Some("oldstyle"))),
        2 => return Some(("serif", Some("transitional"))),
        3 => return Some(("serif", Some("didone"))),
        4 | 5 => return Some(("slab", None)),
        7 => return Some(("serif", None)),
        8 => {
            let sub = match sub {
                1 | 5 | 6 => Some("neo-grotesque"),
                2 => Some("humanist"),
                3 | 4 => Some("geometric"),
                _ => None,
            };
            return Some(("sans", sub));
        }
        9 => return Some(("display", Some("ornamental"))),
        10 => {
            let sub = match sub {
                3 | 7 => "formal",
                5 => "calligraphic",
                _ => "handwritten",
            };
            return Some(("script", Some(sub)));
        }
        12 => return Some(("symbol", None)),
        _ => {}
    }
    match os2[32] {
        2 => {
            // Latin text: the serif style says serif or sans; a strong contrast says Didone.
            let panose_contrast = os2[36];
            match os2[33] {
                2..=10 => return Some(("serif", (panose_contrast >= 8 || contrast.is_some_and(|c| c >= 5.0)).then_some("didone"))),
                11..=13 | 15 => return Some(("sans", None)),
                14 => return Some(("sans", Some("humanist"))),
                _ => {}
            }
        }
        3 => return Some(("script", Some("handwritten"))),
        4 => return Some(("display", None)),
        5 => return Some(("symbol", None)),
        _ => {}
    }
    (os2[35] == 9).then_some(("mono", None))
}

/// The broad and the finer class of a face.
pub fn classify(face: &ttf_parser::Face, family: &str, contrast: Option<f32>) -> (&'static str, Option<&'static str>) {
    if face.is_monospaced() {
        return ("mono", None);
    }
    let from_tables = face.raw_face().table(Tag::from_bytes(b"OS/2")).and_then(|os2| category_from_tables(os2, contrast));
    let (category, mut subclass) = match from_tables {
        Some(found) => found,
        None => match known_subclass(family) {
            Some(sub) => (parent(sub), Some(sub)),
            None => (category_from_name(family), None),
        },
    };
    // The tables of a well-known typeface are often wrong (Georgia says slab, Times says oldstyle):
    // its name decides, unless the font is a symbol font.
    if let Some(sub) = known_subclass(family).filter(|sub| !LOOSE.contains(sub)) {
        if category != "symbol" {
            return (parent(sub), Some(sub));
        }
    }
    if let Some(known) = known_category(family).filter(|_| category != "symbol") {
        return (known, None);
    }
    // A name can refine the class the tables gave, never contradict it.
    if subclass.is_none() {
        subclass = known_subclass(family).filter(|sub| parent(sub) == category);
    }
    // A serif with no known style and a sharp contrast is a Didone.
    if subclass.is_none() && category == "serif" && contrast.is_some_and(|c| c >= 5.0) {
        subclass = Some("didone");
    }
    (category, subclass)
}

/// An outline cut into straight segments: x0, y0, x1, y1.
#[derive(Default)]
struct Flat {
    segments: Vec<[f32; 4]>,
    start: (f32, f32),
    at: (f32, f32),
}

impl Flat {
    fn line(&mut self, x: f32, y: f32) {
        self.segments.push([self.at.0, self.at.1, x, y]);
        self.at = (x, y);
    }
}

const STEPS: u32 = 8;

impl OutlineBuilder for Flat {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = (x, y);
        self.at = (x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.line(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x0, y0) = self.at;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            self.line(u * u * x0 + 2.0 * u * t * x1 + t * t * x, u * u * y0 + 2.0 * u * t * y1 + t * t * y);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x0, y0) = self.at;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.line(a * x0 + b * x1 + c * x2 + d * x, a * y0 + b * y1 + c * y2 + d * y);
        }
    }
    fn close(&mut self) {
        let (x, y) = self.start;
        if self.at != self.start {
            self.line(x, y);
        }
    }
}

/// Where a line at `at` crosses the outline, along `axis` (0: a horizontal line, 1: a vertical one).
fn crossings(segments: &[[f32; 4]], axis: usize, at: f32) -> Vec<f32> {
    let (a, b) = if axis == 0 { (1, 0) } else { (0, 1) };
    let mut found: Vec<f32> = segments
        .iter()
        .filter(|s| (s[a] <= at && at < s[a + 2]) || (s[a + 2] <= at && at < s[a]))
        .map(|s| s[b] + (at - s[a]) / (s[a + 2] - s[a]) * (s[b + 2] - s[b]))
        .collect();
    found.sort_by(|p, q| p.total_cmp(q));
    found
}

/// Thickest over thinnest stroke of a closed letter such as "o": the sides cut halfway up
/// against the top and bottom cut halfway across. `None` unless both cuts give a ring.
fn contrast_of(segments: &[[f32; 4]]) -> Option<f32> {
    let bounds = segments.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, s| {
        [b[0].min(s[0]).min(s[2]), b[1].min(s[1]).min(s[3]), b[2].max(s[0]).max(s[2]), b[3].max(s[1]).max(s[3])]
    });
    let sides = crossings(segments, 0, (bounds[1] + bounds[3]) / 2.0);
    let ends = crossings(segments, 1, (bounds[0] + bounds[2]) / 2.0);
    if sides.len() != 4 || ends.len() != 4 {
        return None;
    }
    let thick = ((sides[1] - sides[0]) + (sides[3] - sides[2])) / 2.0;
    let thin = ((ends[1] - ends[0]) + (ends[3] - ends[2])) / 2.0;
    (thick > 0.0 && thin > 0.0).then(|| thick / thin)
}

fn measured_contrast(face: &ttf_parser::Face) -> Option<f32> {
    let glyph = face.glyph_index('o')?;
    let mut flat = Flat::default();
    face.outline_glyph(glyph, &mut flat)?;
    contrast_of(&flat.segments)
}

fn digits(face: &ttf_parser::Face, features: &[String], x_height: i16, cap_height: i16) -> Vec<String> {
    let has = |tag: &str| features.iter().any(|f| f == tag);
    let mut out = Vec::new();
    // The digits a font shows by default: a zero as tall as the capitals is lining.
    let zero_top = face.glyph_index('0').and_then(|g| face.glyph_bounding_box(g)).map(|r| r.y_max);
    if let Some(top) = zero_top.filter(|_| cap_height > 0 && x_height > 0) {
        out.push(if i32::from(top) * 2 <= i32::from(x_height) + i32::from(cap_height) { "oldstyle" } else { "lining" }.to_string());
    }
    if has("lnum") && !out.iter().any(|f| f == "lining") {
        out.push("lining".into());
    }
    if has("onum") && !out.iter().any(|f| f == "oldstyle") {
        out.push("oldstyle".into());
    }
    let advances: Vec<Option<u16>> = ('0'..='9').map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g))).collect();
    if has("tnum") || (advances[0].is_some() && advances.iter().all(|a| *a == advances[0])) {
        out.push("tabular".into());
    }
    out
}

fn technology(face: &ttf_parser::Face) -> (&'static str, bool) {
    let has = |tag: &[u8; 4]| face.raw_face().table(Tag::from_bytes(tag)).is_some();
    let technology = if has(b"glyf") {
        "truetype"
    } else if has(b"CFF2") {
        "cff2"
    } else if has(b"CFF ") {
        "cff"
    } else {
        "other"
    };
    (technology, has(b"COLR") || has(b"sbix") || has(b"CBDT") || has(b"SVG "))
}

fn scripts(face: &ttf_parser::Face) -> Vec<String> {
    let maps = |c: char| face.glyph_index(c).is_some_and(|g| g != GlyphId(0));
    SCRIPTS
        .iter()
        .filter(|(_, letters)| {
            let total = letters.chars().count();
            // Gives up as soon as too many letters are missing: most fonts cover few scripts.
            let allowed = (total as f32 * (1.0 - COVERED)).floor() as usize;
            letters.chars().filter(|c| !maps(*c)).nth(allowed).is_none()
        })
        .map(|(name, _)| (*name).to_string())
        .collect()
}

fn slant(face: &ttf_parser::Face) -> &'static str {
    let angle = face.italic_angle();
    // `post` counts a lean to the right as a negative angle.
    if angle > 0.5 {
        "backslant"
    } else if face.is_italic() || face.is_oblique() || angle < -0.5 {
        "italic"
    } else {
        "upright"
    }
}

/// Measures one face. `features` are the GSUB and GPOS tags already read from it.
pub fn measure(face: &ttf_parser::Face, family: &str, path: &Path, features: &[String]) -> Traits {
    let metrics = crate::fonts::vertical_metrics(face);
    let contrast = measured_contrast(face);
    let (category, subclass) = classify(face, family, contrast);
    let (technology, color) = technology(face);
    Traits {
        category: category.into(),
        subclass: subclass.map(str::to_owned),
        x_height: (metrics.cap_height > 0 && metrics.x_height > 0).then(|| f32::from(metrics.x_height) / f32::from(metrics.cap_height)),
        contrast,
        figures: digits(face, features, metrics.x_height, metrics.cap_height),
        slant: slant(face).into(),
        technology: technology.into(),
        color,
        format: path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default(),
        scripts: scripts(face),
    }
}

/// Measures the face at `index` of a font file already in memory.
pub fn measure_file(data: &[u8], index: u32, family: &str, path: &Path) -> Option<Traits> {
    let face = ttf_parser::Face::parse(data, index).ok()?;
    let features = crate::fonts::feature_tags(&face);
    Some(measure(&face, family, path, &features))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rectangle as four segments, in the outline's direction.
    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 4]> {
        vec![[x0, y0, x1, y0], [x1, y0, x1, y1], [x1, y1, x0, y1], [x0, y1, x0, y0]]
    }

    fn os2(class: u8, sub: u8, panose: [u8; 10]) -> Vec<u8> {
        let mut table = vec![0u8; 96];
        table[30] = class;
        table[31] = sub;
        table[32..42].copy_from_slice(&panose);
        table
    }

    #[test]
    fn measures_the_contrast_of_a_ring() {
        // Sides 30 thick, top and bottom 5 thick.
        let mut ring = rect(0.0, 0.0, 100.0, 100.0);
        ring.extend(rect(30.0, 5.0, 70.0, 95.0));
        assert_eq!(contrast_of(&ring), Some(6.0));
        // Even strokes give 1.
        let mut even = rect(0.0, 0.0, 100.0, 100.0);
        even.extend(rect(10.0, 10.0, 90.0, 90.0));
        assert_eq!(contrast_of(&even), Some(1.0));
        // Not a ring: no answer.
        assert_eq!(contrast_of(&rect(0.0, 0.0, 10.0, 10.0)), None);
    }

    #[test]
    fn flattens_curves_into_segments() {
        let mut flat = Flat::default();
        flat.move_to(0.0, 0.0);
        flat.quad_to(5.0, 10.0, 10.0, 0.0);
        flat.close();
        // The curve, then the line that closes the contour.
        assert_eq!(flat.segments.len(), STEPS as usize + 1);
        assert_eq!(flat.segments.last().map(|s| (s[2], s[3])), Some((0.0, 0.0)));
    }

    #[test]
    fn reads_the_class_from_the_tables() {
        let panose = [0; 10];
        assert_eq!(category_from_tables(&os2(1, 0, panose), None), Some(("serif", Some("oldstyle"))));
        assert_eq!(category_from_tables(&os2(3, 0, panose), None), Some(("serif", Some("didone"))));
        assert_eq!(category_from_tables(&os2(5, 0, panose), None), Some(("slab", None)));
        assert_eq!(category_from_tables(&os2(8, 2, panose), None), Some(("sans", Some("humanist"))));
        assert_eq!(category_from_tables(&os2(8, 4, panose), None), Some(("sans", Some("geometric"))));
        assert_eq!(category_from_tables(&os2(8, 5, panose), None), Some(("sans", Some("neo-grotesque"))));
        assert_eq!(category_from_tables(&os2(10, 5, panose), None), Some(("script", Some("calligraphic"))));
        assert_eq!(category_from_tables(&os2(10, 2, panose), None), Some(("script", Some("handwritten"))));
        assert_eq!(category_from_tables(&os2(9, 1, panose), None), Some(("display", Some("ornamental"))));
        // No class: PANOSE takes over.
        assert_eq!(category_from_tables(&os2(0, 0, [2, 11, 0, 0, 0, 0, 0, 0, 0, 0]), None), Some(("sans", None)));
        assert_eq!(category_from_tables(&os2(0, 0, [2, 2, 0, 0, 8, 0, 0, 0, 0, 0]), None), Some(("serif", Some("didone"))));
        assert_eq!(category_from_tables(&os2(0, 0, [2, 2, 0, 0, 3, 0, 0, 0, 0, 0]), None), Some(("serif", None)));
        assert_eq!(category_from_tables(&os2(0, 0, [2, 2, 0, 0, 3, 0, 0, 0, 0, 0]), Some(6.0)), Some(("serif", Some("didone"))));
        assert_eq!(category_from_tables(&os2(0, 0, [3, 0, 0, 0, 0, 0, 0, 0, 0, 0]), None), Some(("script", Some("handwritten"))));
        // Nothing to go by.
        assert_eq!(category_from_tables(&os2(0, 0, panose), None), None);
        assert_eq!(category_from_tables(&[0; 20], None), None);
    }

    #[test]
    fn knows_typefaces_by_name() {
        assert_eq!(known_subclass("Bodoni 72"), Some("didone"));
        assert_eq!(known_subclass("Gill Sans MT"), Some("humanist"));
        assert_eq!(known_subclass("Helvetica Neue"), Some("neo-grotesque"));
        assert_eq!(known_subclass("UnifrakturCook"), Some("blackletter"));
        assert_eq!(known_subclass("Some Family"), None);
        assert!(LOOSE.contains(&"handwritten"));
        assert_eq!(known_category("Impact"), Some("display"));
        assert_eq!(known_category("Monaco"), Some("mono"));
        assert_eq!(known_category("Some Family"), None);
        assert_eq!(parent("didone"), "serif");
        assert_eq!(parent("blackletter"), "display");
        assert_eq!(category_from_name("Fira Code"), "mono");
        assert_eq!(category_from_name("Mystery"), "other");
    }

    #[test]
    fn every_script_has_letters() {
        for (name, letters) in SCRIPTS {
            assert!(letters.chars().count() >= 15, "{name}");
        }
    }
}
