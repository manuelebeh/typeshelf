//! PostScript Type 1 fonts (`.pfb`, `.pfa`, and the `LWFN` files of the classic Mac). Nothing else in the
//! app reads them, so an import turns each into an OpenType file with CFF outlines, which is kept like
//! any other font. The conversion drops the hints and keeps the outlines, the metrics and the names.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ reading the file

/// Whether the extension is one of a Type 1 font file.
pub fn has_type1_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["pfb", "pfa"].contains(&e.to_ascii_lowercase().as_str()))
}

/// Whether a file with no extension is a Mac Type 1 font (`LWFN`): its PostScript is in `POST` resources.
pub fn is_extensionless_lwfn(path: &Path) -> bool {
    path.extension().is_none() && !crate::resfork::post_segments(path).is_empty()
}

/// Whether a file is a Type 1 font, whatever the way it is stored.
pub fn is_type1_file(path: &Path) -> bool {
    has_type1_extension(path) || is_extensionless_lwfn(path)
}

fn le32(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// The readable part of a font and its encrypted part.
struct Parts {
    clear: Vec<u8>,
    encrypted: Vec<u8>,
}

fn from_segments(segments: impl Iterator<Item = (u8, Vec<u8>)>) -> Option<Parts> {
    let (mut clear, mut encrypted) = (Vec::new(), Vec::new());
    for (kind, body) in segments {
        match kind {
            1 if encrypted.is_empty() => clear.extend(body),
            2 => encrypted.extend(body),
            3 => break,
            _ => {}
        }
    }
    (!clear.is_empty() && !encrypted.is_empty()).then_some(Parts { clear, encrypted })
}

fn split(path: &Path) -> Option<Parts> {
    let data = fs::read(path).ok().filter(|d| d.len() < 64 * 1024 * 1024)?;
    if data.first() == Some(&0x80) {
        let mut at = 0;
        let mut segments = Vec::new();
        while data.get(at) == Some(&0x80) {
            let kind = *data.get(at + 1)?;
            if kind == 3 {
                break;
            }
            let length = le32(&data, at + 2)?;
            segments.push((kind, data.get(at + 6..at + 6 + length)?.to_vec()));
            at += 6 + length;
        }
        return from_segments(segments.into_iter());
    }
    if let Some(marker) = find(&data, b"eexec") {
        // The part after `eexec` is binary or, in a `.pfa`, written in hexadecimal.
        let mut rest = marker + 5;
        while data.get(rest).is_some_and(|b| b.is_ascii_whitespace()) {
            rest += 1;
        }
        let body = &data[rest..];
        let hex = body.len() >= 4 && body[..4].iter().all(u8::is_ascii_hexdigit);
        let encrypted = if hex { unhex(body) } else { body.to_vec() };
        return Some(Parts { clear: data[..marker].to_vec(), encrypted });
    }
    // A Mac `LWFN`: segments in `POST` resources, each started by its kind.
    let posts = crate::resfork::post_segments(path);
    from_segments(posts.into_iter().filter_map(|r| Some((*r.data.first()?, r.data.get(2..)?.to_vec()))))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn unhex(text: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = text.iter().filter_map(|b| (*b as char).to_digit(16).map(|d| d as u8)).collect();
    digits.iter().step_by(2).zip(digits.iter().skip(1).step_by(2)).map(|(high, low)| high << 4 | low).collect()
}

// ------------------------------------------------------------------ encryption

fn decrypt(data: &[u8], mut r: u16, skip: usize) -> Vec<u8> {
    let out: Vec<u8> = data
        .iter()
        .map(|&c| {
            let plain = c ^ (r >> 8) as u8;
            r = (u16::from(c).wrapping_add(r)).wrapping_mul(52845).wrapping_add(22719);
            plain
        })
        .collect();
    out.get(skip..).map(<[u8]>::to_vec).unwrap_or_default()
}

// ------------------------------------------------------------------ the font dictionaries

/// What the readable part says about the font.
#[derive(Default, Debug)]
struct Info {
    font_name: String,
    family: Option<String>,
    full_name: Option<String>,
    weight: Option<String>,
    version: Option<String>,
    notice: Option<String>,
    italic_angle: f64,
    underline_position: f64,
    underline_thickness: f64,
    fixed_pitch: bool,
    /// Units per em, from the font matrix.
    units: f64,
    /// The codes the font assigns its glyphs by hand, for the names no table knows.
    encoding: HashMap<String, u8>,
}

fn after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(at) = text[from..].find(key) {
        let end = from + at + key.len();
        // `/Weight` must not match `/WeightVector`.
        if !text[end..].starts_with(|c: char| c.is_ascii_alphanumeric()) {
            return Some(text[end..].trim_start());
        }
        from = end;
    }
    None
}

fn string_of(text: &str, key: &str) -> Option<String> {
    let rest = after(text, key)?.strip_prefix('(')?;
    let mut depth = 1;
    let mut out = String::new();
    for c in rest.chars() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(out);
                }
            }
            _ => {}
        }
        out.push(c);
    }
    None
}

fn number_of(text: &str, key: &str) -> Option<f64> {
    after(text, key)?.split(|c: char| c.is_whitespace() || c == '{' || c == '[').find(|t| !t.is_empty())?.parse().ok()
}

fn info_of(clear: &[u8]) -> Info {
    let text = String::from_utf8_lossy(clear);
    let font_name = after(&text, "/FontName")
        .and_then(|r| r.strip_prefix('/'))
        .map(|r| r.split(|c: char| c.is_whitespace()).next().unwrap_or("").to_string())
        .unwrap_or_default();
    let matrix = after(&text, "/FontMatrix")
        .and_then(|r| r.strip_prefix('[').or_else(|| r.strip_prefix('{')))
        .and_then(|r| r.split_whitespace().next()?.parse::<f64>().ok());
    let mut encoding = HashMap::new();
    for line in text.lines() {
        // `dup 65 /A put`
        let mut words = line.split_whitespace();
        if let (Some("dup"), Some(code), Some(name), Some("put")) = (words.next(), words.next(), words.next(), words.next()) {
            if let (Ok(code), Some(name)) = (code.parse::<u8>(), name.strip_prefix('/')) {
                encoding.entry(name.to_string()).or_insert(code);
            }
        }
    }
    Info {
        font_name,
        family: string_of(&text, "/FamilyName"),
        full_name: string_of(&text, "/FullName"),
        weight: string_of(&text, "/Weight"),
        version: string_of(&text, "/version"),
        notice: string_of(&text, "/Notice"),
        italic_angle: number_of(&text, "/ItalicAngle").unwrap_or(0.0),
        underline_position: number_of(&text, "/UnderlinePosition").unwrap_or(-100.0),
        underline_thickness: number_of(&text, "/UnderlineThickness").unwrap_or(50.0),
        fixed_pitch: after(&text, "/isFixedPitch").is_some_and(|r| r.starts_with("true")),
        units: matrix.filter(|m| *m > 0.0).map_or(1000.0, |m| (1.0 / m).round()),
        encoding,
    }
}

/// The `/WeightVector [a b c d]` of a Multiple Master font, empty for any other.
fn weight_vector(clear: &[u8]) -> Vec<f64> {
    let text = String::from_utf8_lossy(clear);
    let Some(rest) = after(&text, "/WeightVector").and_then(|r| r.strip_prefix('[')) else { return Vec::new() };
    let Some(end) = rest.find(']') else { return Vec::new() };
    rest[..end].split_whitespace().filter_map(|n| n.parse().ok()).collect()
}

/// The glyphs of a font: the subroutines and the charstrings, decrypted.
struct Font {
    subrs: Vec<Vec<u8>>,
    glyphs: Vec<(String, Vec<u8>)>,
    index: HashMap<String, usize>,
    /// The `/WeightVector` of a Multiple Master font: how much each master counts in the instance.
    weights: Vec<f64>,
}

fn private_of(encrypted: &[u8]) -> Option<Font> {
    let private = decrypt(encrypted, 55665, 4);
    let len_iv = find(&private, b"/lenIV").and_then(|at| {
        let rest = String::from_utf8_lossy(&private[at + 6..(at + 20).min(private.len())]).into_owned();
        rest.split_whitespace().next()?.parse::<usize>().ok()
    });
    let len_iv = len_iv.unwrap_or(4);
    let mut subrs: Vec<Vec<u8>> = Vec::new();
    let mut glyphs = Vec::new();
    let mut section = 0; // 1: Subrs, 2: CharStrings
    let mut previous: Vec<(usize, usize)> = Vec::new(); // the last tokens, as spans
    let mut at = 0;
    while at < private.len() {
        while at < private.len() && private[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while at < private.len() && !private[at].is_ascii_whitespace() {
            at += 1;
        }
        if start == at {
            break;
        }
        let token = &private[start..at];
        match token {
            b"/Subrs" => section = 1,
            b"/CharStrings" => section = 2,
            b"RD" | b"-|" if previous.len() >= 2 && section > 0 => {
                let (len_span, name_span) = (previous[previous.len() - 1], previous[previous.len() - 2]);
                let length: usize =
                    std::str::from_utf8(&private[len_span.0..len_span.1]).ok().and_then(|t| t.parse().ok()).unwrap_or(usize::MAX);
                let body = private.get(at + 1..at.checked_add(1)?.checked_add(length)?)?;
                let plain = decrypt(body, 4330, len_iv);
                let name = String::from_utf8_lossy(&private[name_span.0..name_span.1]).into_owned();
                if section == 1 {
                    if let Ok(i) = name.parse::<usize>() {
                        if i < 65536 {
                            if subrs.len() <= i {
                                subrs.resize(i + 1, Vec::new());
                            }
                            subrs[i] = plain;
                        }
                    }
                } else if let Some(glyph) = name.strip_prefix('/') {
                    glyphs.push((glyph.to_string(), plain));
                }
                at += 1 + length;
                previous.clear();
                continue;
            }
            _ => {}
        }
        previous.push((start, at));
        if previous.len() > 4 {
            previous.remove(0);
        }
    }
    if glyphs.is_empty() {
        return None;
    }
    let index = glyphs.iter().enumerate().map(|(i, (n, _))| (n.clone(), i)).collect();
    Some(Font { subrs, glyphs, index, weights: Vec::new() })
}

// ------------------------------------------------------------------ Type 1 charstrings

#[derive(Debug, Clone, Copy)]
enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
}

struct Outline {
    width: f64,
    segs: Vec<Seg>,
}

/// The encoding of the characters a `seac` composes from, by their code in Adobe's standard encoding.
fn standard_name(code: u8) -> Option<&'static str> {
    const ACCENTS: [&str; 15] = [
        "grave",
        "acute",
        "circumflex",
        "tilde",
        "macron",
        "breve",
        "dotaccent",
        "dieresis",
        "",
        "ring",
        "cedilla",
        "",
        "hungarumlaut",
        "ogonek",
        "caron",
    ];
    match code {
        32..=126 => Some(ASCII[code as usize - 32]),
        193..=207 => Some(ACCENTS[code as usize - 193]).filter(|n| !n.is_empty()),
        225 => Some("AE"),
        227 => Some("ordfeminine"),
        232 => Some("Lslash"),
        233 => Some("Oslash"),
        234 => Some("OE"),
        235 => Some("ordmasculine"),
        241 => Some("ae"),
        245 => Some("dotlessi"),
        248 => Some("lslash"),
        249 => Some("oslash"),
        250 => Some("oe"),
        251 => Some("germandbls"),
        _ => None,
    }
}

struct Interpreter<'a> {
    font: &'a Font,
    stack: Vec<f64>,
    ps: Vec<f64>,
    x: f64,
    y: f64,
    width: f64,
    sbx: f64,
    segs: Vec<Seg>,
    flex: Option<Vec<(f64, f64)>>,
    steps: usize,
}

impl<'a> Interpreter<'a> {
    fn new(font: &'a Font) -> Self {
        Interpreter {
            font,
            stack: Vec::new(),
            ps: Vec::new(),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            sbx: 0.0,
            segs: Vec::new(),
            flex: None,
            steps: 0,
        }
    }

    fn pop(&mut self) -> Result<f64, String> {
        self.stack.pop().ok_or_else(|| "empty stack".to_string())
    }

    fn arg(&self, i: usize) -> Result<f64, String> {
        self.stack.get(i).copied().ok_or_else(|| "missing operand".to_string())
    }

    fn move_by(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
        match &mut self.flex {
            Some(points) => points.push((self.x, self.y)),
            None => self.segs.push(Seg::Move(self.x, self.y)),
        }
    }

    fn line_by(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
        self.segs.push(Seg::Line(self.x, self.y));
    }

    fn curve_by(&mut self, d: [f64; 6]) {
        let c1 = (self.x + d[0], self.y + d[1]);
        let c2 = (c1.0 + d[2], c1.1 + d[3]);
        let end = (c2.0 + d[4], c2.1 + d[5]);
        self.segs.push(Seg::Curve([c1.0, c1.1, c2.0, c2.1, end.0, end.1]));
        (self.x, self.y) = end;
    }

    /// Runs a charstring; true once `endchar` was reached.
    fn run(&mut self, code: &[u8], depth: usize) -> Result<bool, String> {
        if depth > 12 {
            return Err("subroutines too deep".into());
        }
        let mut i = 0;
        while i < code.len() {
            self.steps += 1;
            if self.steps > 200_000 {
                return Err("charstring too long".into());
            }
            let b = code[i];
            i += 1;
            match b {
                32..=246 => self.stack.push(f64::from(b) - 139.0),
                247..=250 => {
                    let w = *code.get(i).ok_or("truncated")?;
                    i += 1;
                    self.stack.push((f64::from(b) - 247.0) * 256.0 + f64::from(w) + 108.0);
                }
                251..=254 => {
                    let w = *code.get(i).ok_or("truncated")?;
                    i += 1;
                    self.stack.push(-(f64::from(b) - 251.0) * 256.0 - f64::from(w) - 108.0);
                }
                255 => {
                    let v = i32::from_be_bytes(code.get(i..i + 4).ok_or("truncated")?.try_into().map_err(|_| "truncated")?);
                    i += 4;
                    self.stack.push(f64::from(v));
                }
                1 | 3 => self.stack.clear(),
                4 => {
                    let dy = self.arg(0)?;
                    self.move_by(0.0, dy);
                    self.stack.clear();
                }
                5 => {
                    let (dx, dy) = (self.arg(0)?, self.arg(1)?);
                    self.line_by(dx, dy);
                    self.stack.clear();
                }
                6 => {
                    let dx = self.arg(0)?;
                    self.line_by(dx, 0.0);
                    self.stack.clear();
                }
                7 => {
                    let dy = self.arg(0)?;
                    self.line_by(0.0, dy);
                    self.stack.clear();
                }
                8 => {
                    let d = [self.arg(0)?, self.arg(1)?, self.arg(2)?, self.arg(3)?, self.arg(4)?, self.arg(5)?];
                    self.curve_by(d);
                    self.stack.clear();
                }
                9 => {
                    self.segs.push(Seg::Close);
                    self.stack.clear();
                }
                10 => {
                    let n = self.pop()? as usize;
                    let subr = self.font.subrs.get(n).ok_or("missing subroutine")?.clone();
                    if self.run(&subr, depth + 1)? {
                        return Ok(true);
                    }
                }
                11 => return Ok(false),
                13 => {
                    self.sbx = self.arg(0)?;
                    self.width = self.arg(1)?;
                    (self.x, self.y) = (self.sbx, 0.0);
                    self.stack.clear();
                }
                14 => return Ok(true),
                21 => {
                    let (dx, dy) = (self.arg(0)?, self.arg(1)?);
                    self.move_by(dx, dy);
                    self.stack.clear();
                }
                22 => {
                    let dx = self.arg(0)?;
                    self.move_by(dx, 0.0);
                    self.stack.clear();
                }
                30 => {
                    let d = [0.0, self.arg(0)?, self.arg(1)?, self.arg(2)?, self.arg(3)?, 0.0];
                    self.curve_by(d);
                    self.stack.clear();
                }
                31 => {
                    let d = [self.arg(0)?, 0.0, self.arg(1)?, self.arg(2)?, 0.0, self.arg(3)?];
                    self.curve_by(d);
                    self.stack.clear();
                }
                12 => {
                    let e = *code.get(i).ok_or("truncated")?;
                    i += 1;
                    match e {
                        0..=2 => self.stack.clear(),
                        6 => {
                            self.seac()?;
                            return Ok(true);
                        }
                        7 => {
                            self.sbx = self.arg(0)?;
                            self.width = self.arg(2)?;
                            (self.x, self.y) = (self.sbx, self.arg(1)?);
                            self.stack.clear();
                        }
                        12 => {
                            let (b, a) = (self.pop()?, self.pop()?);
                            self.stack.push(if b == 0.0 { 0.0 } else { a / b });
                        }
                        16 => self.other_subr()?,
                        17 => {
                            let v = self.ps.pop().unwrap_or(0.0);
                            self.stack.push(v);
                        }
                        33 => {
                            (self.x, self.y) = (self.arg(0)?, self.arg(1)?);
                            self.stack.clear();
                        }
                        _ => return Err(format!("operator 12 {e}")),
                    }
                }
                _ => return Err(format!("operator {b}")),
            }
        }
        Ok(false)
    }

    fn other_subr(&mut self) -> Result<(), String> {
        let number = self.pop()? as i64;
        let count = self.pop()?.max(0.0) as usize;
        let mut args = Vec::new();
        for _ in 0..count {
            args.push(self.pop()?);
        }
        match number {
            0 => {
                // End of a flex: the two curves go through the points the moves collected.
                let points = self.flex.take().unwrap_or_default();
                if points.len() >= 7 {
                    for pair in [&points[1..4], &points[4..7]] {
                        self.segs.push(Seg::Curve([pair[0].0, pair[0].1, pair[1].0, pair[1].1, pair[2].0, pair[2].1]));
                    }
                    (self.x, self.y) = points[6];
                }
                // The two `pop`s after it give back the end point.
                let (y, x) = (args.first().copied().unwrap_or(self.y), args.get(1).copied().unwrap_or(self.x));
                self.ps.push(y);
                self.ps.push(x);
            }
            1 => self.flex = Some(Vec::new()),
            2 => {}
            3 => self.ps.push(args.first().copied().unwrap_or(3.0)),
            // Multiple Master: `n` base values followed by `n × (masters − 1)` deltas, blended by the weights.
            14..=18 => {
                let n = match number {
                    14 => 1,
                    15 => 2,
                    16 => 3,
                    17 => 4,
                    _ => 6,
                };
                let values: Vec<f64> = args.iter().rev().copied().collect();
                let masters = self.font.weights.len();
                if masters < 2 || values.len() != n * masters {
                    return Err("blend".to_string());
                }
                let blended: Vec<f64> = (0..n)
                    .map(|i| {
                        let deltas = &values[n + i * (masters - 1)..n + (i + 1) * (masters - 1)];
                        values[i] + deltas.iter().zip(&self.font.weights[1..]).map(|(d, w)| d * w).sum::<f64>()
                    })
                    .collect();
                // The `pop`s that follow take them back in order.
                self.ps.extend(blended.into_iter().rev());
            }
            _ => self.ps.extend(args),
        }
        Ok(())
    }

    /// An accented letter made of two glyphs: the base, and the accent moved to its place.
    fn seac(&mut self) -> Result<(), String> {
        let (asb, adx, ady) = (self.arg(0)?, self.arg(1)?, self.arg(2)?);
        let (base, accent) = (self.arg(3)? as u8, self.arg(4)? as u8);
        let find = |code: u8| standard_name(code).and_then(|n| self.font.index.get(n)).map(|&i| &self.font.glyphs[i].1);
        let (base_code, accent_code) = (find(base).ok_or("seac base")?, find(accent).ok_or("seac accent")?);
        let mut parts = Vec::new();
        for code in [base_code, accent_code] {
            let mut part = Interpreter::new(self.font);
            part.steps = self.steps;
            part.run(code, 1)?;
            parts.push(part.segs);
        }
        let (dx, dy) = (self.sbx + adx - asb, ady);
        let moved = parts.pop().unwrap_or_default().into_iter().map(|s| match s {
            Seg::Move(x, y) => Seg::Move(x + dx, y + dy),
            Seg::Line(x, y) => Seg::Line(x + dx, y + dy),
            Seg::Curve(c) => Seg::Curve([c[0] + dx, c[1] + dy, c[2] + dx, c[3] + dy, c[4] + dx, c[5] + dy]),
            Seg::Close => Seg::Close,
        });
        self.segs = parts.pop().unwrap_or_default();
        self.segs.extend(moved);
        Ok(())
    }
}

fn outline(font: &Font, code: &[u8]) -> Result<Outline, String> {
    let mut run = Interpreter::new(font);
    run.run(code, 0)?;
    Ok(Outline { width: run.width, segs: run.segs })
}

// ------------------------------------------------------------------ Type 2 charstrings and CFF

fn rounded(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn number(out: &mut Vec<u8>, v: f64) {
    let v = rounded(v);
    if (v - v.round()).abs() > 0.0005 {
        out.push(255);
        out.extend(((v * 65536.0).round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32).to_be_bytes());
        return;
    }
    let i = v.round() as i32;
    match i {
        -107..=107 => out.push((i + 139) as u8),
        108..=1131 => {
            out.push((247 + (i - 108) / 256) as u8);
            out.push(((i - 108) % 256) as u8);
        }
        -1131..=-108 => {
            out.push((251 + (-i - 108) / 256) as u8);
            out.push(((-i - 108) % 256) as u8);
        }
        _ => {
            out.push(28);
            out.extend((i.clamp(-32768, 32767) as i16).to_be_bytes());
        }
    }
}

/// The Type 2 charstring of an outline: its width, then the moves and the lines and curves with them.
fn type2(o: &Outline) -> Vec<u8> {
    let mut out = Vec::new();
    let mut first = true;
    let width = |out: &mut Vec<u8>, first: &mut bool| {
        if *first && o.width != 0.0 {
            number(out, o.width);
        }
        *first = false;
    };
    let (mut x, mut y) = (0.0, 0.0);
    let mut pending: Option<(f64, f64)> = None;
    for seg in &o.segs {
        match *seg {
            Seg::Move(mx, my) => pending = Some((mx, my)),
            Seg::Close => {}
            Seg::Line(..) | Seg::Curve(..) => {
                if let Some((mx, my)) = pending.take() {
                    width(&mut out, &mut first);
                    number(&mut out, mx - x);
                    number(&mut out, my - y);
                    out.push(21);
                    (x, y) = (mx, my);
                }
                match *seg {
                    Seg::Line(lx, ly) => {
                        number(&mut out, lx - x);
                        number(&mut out, ly - y);
                        out.push(5);
                        (x, y) = (lx, ly);
                    }
                    Seg::Curve(c) => {
                        let mut at = (x, y);
                        for pair in c.chunks(2) {
                            number(&mut out, pair[0] - at.0);
                            number(&mut out, pair[1] - at.1);
                            at = (pair[0], pair[1]);
                        }
                        out.push(8);
                        (x, y) = at;
                    }
                    _ => {}
                }
            }
        }
    }
    width(&mut out, &mut first);
    out.push(14);
    out
}

fn bounds(o: &Outline) -> Option<[f64; 4]> {
    let mut points = o.segs.iter().flat_map(|s| match *s {
        Seg::Move(x, y) | Seg::Line(x, y) => vec![(x, y)],
        Seg::Curve(c) => vec![(c[0], c[1]), (c[2], c[3]), (c[4], c[5])],
        Seg::Close => vec![],
    });
    let first = points.next()?;
    Some(points.fold([first.0, first.1, first.0, first.1], |b, (x, y)| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]))
}

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return out;
    }
    out.push(4);
    let mut offset = 1u32;
    out.extend(offset.to_be_bytes());
    for item in items {
        offset += item.len() as u32;
        out.extend(offset.to_be_bytes());
    }
    items.iter().for_each(|i| out.extend(i));
    out
}

/// A DICT operand written on five bytes, so that the size of the dictionary does not depend on its values.
fn dict_int(out: &mut Vec<u8>, v: i32) {
    out.push(29);
    out.extend(v.to_be_bytes());
}

struct Cff {
    data: Vec<u8>,
}

fn cff(ps_name: &str, names: &[String], charstrings: &[Vec<u8>], bbox: [f64; 4]) -> Cff {
    let mut header = vec![1, 0, 4, 4];
    let name_index = index(&[ps_name.as_bytes().to_vec()]);
    // Every glyph name is a custom string: they start at 391.
    let strings = index(&names.iter().skip(1).map(|n| n.as_bytes().to_vec()).collect::<Vec<_>>());
    let subrs = index(&[]);
    let mut charset = vec![0u8];
    for i in 0..names.len().saturating_sub(1) {
        charset.extend(((391 + i) as u16).to_be_bytes());
    }
    let strings_index = strings;
    let char_strings = index(charstrings);
    let mut private = Vec::new();
    number_dict(&mut private, 0);
    private.push(20);
    number_dict(&mut private, 0);
    private.push(21);

    // The top dictionary is five operands for the box, then three offsets and a size.
    let top_len = 4 * 5 + 1 + 5 + 1 + 5 + 1 + 5 + 5 + 1;
    let top_index_len = 2 + 1 + 8 + top_len;
    let base = header.len() + name_index.len() + top_index_len + strings_index.len() + subrs.len();
    let (charset_at, charstrings_at) = (base, base + charset.len());
    let private_at = charstrings_at + char_strings.len();
    let mut top = Vec::new();
    for v in bbox {
        dict_int(&mut top, v.round() as i32);
    }
    top.push(5);
    dict_int(&mut top, charset_at as i32);
    top.push(15);
    dict_int(&mut top, charstrings_at as i32);
    top.push(17);
    dict_int(&mut top, private.len() as i32);
    dict_int(&mut top, private_at as i32);
    top.push(18);
    debug_assert_eq!(top.len(), top_len);

    let mut data = Vec::new();
    data.append(&mut header);
    data.extend(name_index);
    data.extend(index(&[top]));
    data.extend(strings_index);
    data.extend(subrs);
    data.extend(charset);
    data.extend(char_strings);
    data.extend(private);
    Cff { data }
}

/// A small integer as a DICT operand.
fn number_dict(out: &mut Vec<u8>, v: i32) {
    out.push((v + 139) as u8);
}

// ------------------------------------------------------------------ names and characters

const ASCII: [&str; 95] = [
    "space",
    "exclam",
    "quotedbl",
    "numbersign",
    "dollar",
    "percent",
    "ampersand",
    "quoteright",
    "parenleft",
    "parenright",
    "asterisk",
    "plus",
    "comma",
    "hyphen",
    "period",
    "slash",
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "colon",
    "semicolon",
    "less",
    "equal",
    "greater",
    "question",
    "at",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "bracketleft",
    "backslash",
    "bracketright",
    "asciicircum",
    "underscore",
    "quoteleft",
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    "y",
    "z",
    "braceleft",
    "bar",
    "braceright",
    "asciitilde",
];

const LATIN1: [&str; 94] = [
    "exclamdown",
    "cent",
    "sterling",
    "currency",
    "yen",
    "brokenbar",
    "section",
    "dieresis",
    "copyright",
    "ordfeminine",
    "guillemotleft",
    "logicalnot",
    "sfthyphen",
    "registered",
    "macron",
    "degree",
    "plusminus",
    "twosuperior",
    "threesuperior",
    "acute",
    "mu",
    "paragraph",
    "periodcentered",
    "cedilla",
    "onesuperior",
    "ordmasculine",
    "guillemotright",
    "onequarter",
    "onehalf",
    "threequarters",
    "questiondown",
    "Agrave",
    "Aacute",
    "Acircumflex",
    "Atilde",
    "Adieresis",
    "Aring",
    "AE",
    "Ccedilla",
    "Egrave",
    "Eacute",
    "Ecircumflex",
    "Edieresis",
    "Igrave",
    "Iacute",
    "Icircumflex",
    "Idieresis",
    "Eth",
    "Ntilde",
    "Ograve",
    "Oacute",
    "Ocircumflex",
    "Otilde",
    "Odieresis",
    "multiply",
    "Oslash",
    "Ugrave",
    "Uacute",
    "Ucircumflex",
    "Udieresis",
    "Yacute",
    "Thorn",
    "germandbls",
    "agrave",
    "aacute",
    "acircumflex",
    "atilde",
    "adieresis",
    "aring",
    "ae",
    "ccedilla",
    "egrave",
    "eacute",
    "ecircumflex",
    "edieresis",
    "igrave",
    "iacute",
    "icircumflex",
    "idieresis",
    "eth",
    "ntilde",
    "ograve",
    "oacute",
    "ocircumflex",
    "otilde",
    "odieresis",
    "divide",
    "oslash",
    "ugrave",
    "uacute",
    "ucircumflex",
    "udieresis",
    "yacute",
    "thorn",
];

const OTHERS: &[(&str, u32)] = &[
    ("nbspace", 0xA0),
    ("ydieresis", 0xFF),
    ("quotesingle", 0x27),
    ("grave", 0x60),
    ("quotesinglbase", 0x201A),
    ("quotedblleft", 0x201C),
    ("quotedblright", 0x201D),
    ("quotedblbase", 0x201E),
    ("endash", 0x2013),
    ("emdash", 0x2014),
    ("bullet", 0x2022),
    ("ellipsis", 0x2026),
    ("dagger", 0x2020),
    ("daggerdbl", 0x2021),
    ("perthousand", 0x2030),
    ("guilsinglleft", 0x2039),
    ("guilsinglright", 0x203A),
    ("fraction", 0x2044),
    ("Euro", 0x20AC),
    ("trademark", 0x2122),
    ("minus", 0x2212),
    ("florin", 0x0192),
    ("circumflex", 0x02C6),
    ("tilde", 0x02DC),
    ("caron", 0x02C7),
    ("breve", 0x02D8),
    ("dotaccent", 0x02D9),
    ("ring", 0x02DA),
    ("ogonek", 0x02DB),
    ("hungarumlaut", 0x02DD),
    ("OE", 0x0152),
    ("oe", 0x0153),
    ("Scaron", 0x0160),
    ("scaron", 0x0161),
    ("Ydieresis", 0x0178),
    ("Zcaron", 0x017D),
    ("zcaron", 0x017E),
    ("dotlessi", 0x0131),
    ("Lslash", 0x0141),
    ("lslash", 0x0142),
    ("fi", 0xFB01),
    ("fl", 0xFB02),
    ("summation", 0x2211),
    ("partialdiff", 0x2202),
    ("radical", 0x221A),
    ("infinity", 0x221E),
    ("notequal", 0x2260),
    ("lessequal", 0x2264),
    ("greaterequal", 0x2265),
    ("approxequal", 0x2248),
    ("lozenge", 0x25CA),
    ("Omega", 0x03A9),
    ("pi", 0x03C0),
    ("integral", 0x222B),
];

/// The Unicode value of a glyph name, as far as the common names go.
fn unicode_of(name: &str) -> Option<u32> {
    if let Some(i) = ASCII.iter().position(|n| *n == name) {
        // Adobe's names for 0x27 and 0x60 are the typographic quotes.
        return Some(match i + 32 {
            0x27 => 0x2019,
            0x60 => 0x2018,
            c => c as u32,
        });
    }
    if let Some(i) = LATIN1.iter().position(|n| *n == name) {
        return Some(0xA1 + i as u32);
    }
    if let Some(&(_, cp)) = OTHERS.iter().find(|(n, _)| *n == name) {
        return Some(cp);
    }
    let hex =
        name.strip_prefix("uni").filter(|h| h.len() == 4).or_else(|| name.strip_prefix('u').filter(|h| (4..=6).contains(&h.len())))?;
    u32::from_str_radix(hex, 16).ok().filter(|cp| char::from_u32(*cp).is_some())
}

// ------------------------------------------------------------------ the OpenType file

fn be16(out: &mut Vec<u8>, v: impl Into<i64>) {
    out.extend((v.into() as i16).to_be_bytes());
}

fn be32(out: &mut Vec<u8>, v: impl Into<i64>) {
    out.extend((v.into() as i32).to_be_bytes());
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut word = [0u8; 4];
        word[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn weight_class(weight: &str) -> u16 {
    let w = weight.to_ascii_lowercase();
    [
        ("thin", 100),
        ("hairline", 100),
        ("extralight", 200),
        ("ultralight", 200),
        ("light", 300),
        ("semibold", 600),
        ("demibold", 600),
        ("demi", 600),
        ("extrabold", 800),
        ("heavy", 800),
        ("black", 900),
        ("ultra", 900),
        ("bold", 700),
        ("medium", 500),
    ]
    .iter()
    .find(|(k, _)| w.replace([' ', '-'], "").contains(k))
    .map_or(400, |(_, v)| *v)
}

/// Builds the OpenType file from the glyphs read.
fn opentype(info: &Info, glyphs: &[(String, Outline)]) -> Result<Vec<u8>, String> {
    let names: Vec<String> =
        std::iter::once(".notdef".to_string()).chain(glyphs.iter().map(|(n, _)| n.clone()).filter(|n| n != ".notdef")).collect();
    let notdef = glyphs.iter().find(|(n, _)| n == ".notdef").map(|(_, o)| o);
    let mut ordered: Vec<(&str, &Outline)> = Vec::new();
    let empty = Outline { width: notdef.map_or(500.0, |o| o.width), segs: Vec::new() };
    ordered.push((".notdef", notdef.unwrap_or(&empty)));
    ordered.extend(glyphs.iter().filter(|(n, _)| n != ".notdef").map(|(n, o)| (n.as_str(), o)));
    if ordered.len() > 65000 {
        return Err("too many glyphs".into());
    }
    let n = ordered.len();
    let boxes: Vec<Option<[f64; 4]>> = ordered.iter().map(|(_, o)| bounds(o)).collect();
    let all = boxes
        .iter()
        .flatten()
        .fold(None, |acc: Option<[f64; 4]>, b| Some(acc.map_or(*b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])));
    let bbox = all.unwrap_or([0.0, 0.0, info.units, info.units]);
    let upem = info.units.clamp(16.0, 16384.0) as i64;
    let ps_name: String = info.font_name.chars().filter(|c| c.is_ascii_graphic() && !"[](){}<>/%".contains(*c)).collect();
    let ps_name = if ps_name.is_empty() { "Untitled".to_string() } else { ps_name };
    let charstrings: Vec<Vec<u8>> = ordered.iter().map(|(_, o)| type2(o)).collect();
    let cff = cff(&ps_name, &names, &charstrings, bbox);

    let italic = info.italic_angle != 0.0;
    let weight = info.weight.clone().unwrap_or_else(|| "Regular".into());
    let bold = weight_class(&weight) >= 700;
    let family = info.family.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| ps_name.split('-').next().unwrap_or(&ps_name).to_string());
    let class = weight_class(&weight);
    let style = match (class, italic) {
        (400, false) | (500, false) => "Regular".to_string(),
        (400, true) | (500, true) => "Italic".to_string(),
        (_, true) => format!("{weight} Italic"),
        _ => weight.clone(),
    };
    let full = info.full_name.clone().unwrap_or_else(|| format!("{family} {style}"));

    let mut head = Vec::new();
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0);
    be32(&mut head, 0x5F0F_3CF5);
    be16(&mut head, 0x000B);
    be16(&mut head, upem);
    head.extend([0u8; 16]);
    for v in bbox {
        be16(&mut head, v.round() as i64);
    }
    be16(&mut head, i64::from(bold) | i64::from(italic) << 1);
    be16(&mut head, 8);
    be16(&mut head, 2);
    be16(&mut head, 0);
    be16(&mut head, 0);

    let advance_max = ordered.iter().map(|(_, o)| o.width).fold(0.0, f64::max) as i64;
    let (ascender, descender) = (bbox[3].round() as i64, bbox[1].round().min(0.0) as i64);
    let mut hhea = Vec::new();
    be32(&mut hhea, 0x0001_0000);
    be16(&mut hhea, ascender);
    be16(&mut hhea, descender);
    be16(&mut hhea, 0);
    be16(&mut hhea, advance_max);
    be16(&mut hhea, bbox[0].round() as i64);
    be16(&mut hhea, 0);
    be16(&mut hhea, bbox[2].round() as i64);
    be16(&mut hhea, 1);
    be16(&mut hhea, 0);
    be16(&mut hhea, 0);
    hhea.extend([0u8; 8]);
    be16(&mut hhea, 0);
    be16(&mut hhea, n as i64);

    let mut maxp = Vec::new();
    be32(&mut maxp, 0x0000_5000);
    be16(&mut maxp, n as i64);

    let mut hmtx = Vec::new();
    for ((_, o), b) in ordered.iter().zip(&boxes) {
        be16(&mut hmtx, o.width.round() as i64 as u16 as i64);
        be16(&mut hmtx, b.map_or(0, |b| b[0].round() as i64));
    }

    // The characters: by name where a table knows it, else by the code the font gives it, in the private use area.
    let mut codes: Vec<(u32, u16)> = Vec::new();
    for (gid, (name, _)) in ordered.iter().enumerate().skip(1) {
        let cp = unicode_of(name).or_else(|| info.encoding.get(*name).map(|&c| 0xF000 + u32::from(c)));
        if let Some(cp) = cp.filter(|cp| *cp <= 0xFFFF) {
            codes.push((cp, gid as u16));
        }
    }
    codes.sort_by_key(|(cp, _)| *cp);
    codes.dedup_by_key(|(cp, _)| *cp);
    let segments = codes.len() + 1;
    let mut cmap = Vec::new();
    be16(&mut cmap, 0);
    be16(&mut cmap, 1);
    be16(&mut cmap, 3);
    be16(&mut cmap, 1);
    be32(&mut cmap, 12);
    let length = 16 + segments * 8;
    be16(&mut cmap, 4);
    be16(&mut cmap, length as i64);
    be16(&mut cmap, 0);
    be16(&mut cmap, (segments * 2) as i64);
    let pow = (usize::BITS - 1 - segments.leading_zeros()) as usize;
    be16(&mut cmap, (2 << pow) as i64);
    be16(&mut cmap, pow as i64);
    be16(&mut cmap, (segments * 2 - (2 << pow)) as i64);
    for (cp, _) in &codes {
        be16(&mut cmap, *cp as i64);
    }
    be16(&mut cmap, 0xFFFF);
    be16(&mut cmap, 0);
    for (cp, _) in &codes {
        be16(&mut cmap, *cp as i64);
    }
    be16(&mut cmap, 0xFFFF);
    for (cp, gid) in &codes {
        be16(&mut cmap, (i64::from(*gid) - *cp as i64) & 0xFFFF);
    }
    be16(&mut cmap, 1);
    for _ in 0..segments {
        be16(&mut cmap, 0);
    }

    let height_of = |name: &str| ordered.iter().position(|(n, _)| *n == name).and_then(|i| boxes[i]).map_or(0, |b| b[3].round() as i64);
    let average = ordered.iter().skip(1).map(|(_, o)| o.width).sum::<f64>() / (n.max(2) - 1) as f64;
    let mut os2 = Vec::new();
    be16(&mut os2, 4);
    be16(&mut os2, average.round() as i64);
    be16(&mut os2, i64::from(class));
    be16(&mut os2, 5);
    be16(&mut os2, 0);
    os2.extend([0u8; 20]);
    be16(&mut os2, upem / 20);
    be16(&mut os2, upem / 4);
    be16(&mut os2, 0);
    os2.extend([0u8; 10 + 16]);
    os2.extend(*b"    ");
    be16(&mut os2, if italic { 1 } else { 0 } | if bold { 0x20 } else { 0 } | if !bold && !italic { 0x40 } else { 0 });
    be16(&mut os2, codes.first().map_or(0, |c| i64::from(c.0)));
    be16(&mut os2, codes.last().map_or(0, |c| i64::from(c.0)));
    be16(&mut os2, ascender);
    be16(&mut os2, descender);
    be16(&mut os2, 0);
    be16(&mut os2, ascender);
    be16(&mut os2, -descender);
    os2.extend([0u8; 8]);
    be16(&mut os2, height_of("x"));
    be16(&mut os2, height_of("H"));
    be16(&mut os2, 0);
    be16(&mut os2, 32);
    be16(&mut os2, 0);

    let mut post = Vec::new();
    be32(&mut post, 0x0003_0000);
    be32(&mut post, (info.italic_angle * 65536.0).round() as i64);
    be16(&mut post, info.underline_position.round() as i64);
    be16(&mut post, info.underline_thickness.round() as i64);
    be32(&mut post, i64::from(info.fixed_pitch));
    post.extend([0u8; 16]);

    let version = info.version.clone().map(|v| format!("Version {v}")).unwrap_or_else(|| "Version 1.0".into());
    let mut records: Vec<(u16, String)> = vec![(1, family.clone()), (2, style.clone()), (4, full), (5, version), (6, ps_name.clone())];
    if let Some(notice) = &info.notice {
        records.push((0, notice.clone()));
    }
    records.sort_by_key(|(id, _)| *id);
    let mut name_table = Vec::new();
    be16(&mut name_table, 0);
    be16(&mut name_table, records.len() as i64);
    be16(&mut name_table, (6 + records.len() * 12) as i64);
    let mut strings = Vec::new();
    for (id, text) in &records {
        let encoded = utf16(text);
        be16(&mut name_table, 3);
        be16(&mut name_table, 1);
        be16(&mut name_table, 0x409);
        be16(&mut name_table, i64::from(*id));
        be16(&mut name_table, encoded.len() as i64);
        be16(&mut name_table, strings.len() as i64);
        strings.extend(encoded);
    }
    name_table.extend(strings);

    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"CFF ", cff.data),
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"maxp", maxp),
        (*b"name", name_table),
        (*b"post", post),
    ];
    tables.sort_by_key(|(tag, _)| *tag);
    let count = tables.len();
    let pow = (usize::BITS - 1 - count.leading_zeros()) as usize;
    let mut file = Vec::new();
    file.extend(*b"OTTO");
    be16(&mut file, count as i64);
    be16(&mut file, ((1 << pow) * 16) as i64);
    be16(&mut file, pow as i64);
    be16(&mut file, (count * 16 - (1 << pow) * 16) as i64);
    let mut offset = 12 + count * 16;
    for (tag, data) in &tables {
        file.extend(tag);
        file.extend(checksum(data).to_be_bytes());
        file.extend((offset as u32).to_be_bytes());
        file.extend((data.len() as u32).to_be_bytes());
        offset += data.len().div_ceil(4) * 4;
    }
    for (_, data) in &tables {
        file.extend(data);
        file.resize(file.len().div_ceil(4) * 4, 0);
    }
    Ok(file)
}

/// Reads a Type 1 font and writes it as an OpenType file with CFF outlines under `into`.
/// A glyph that cannot be read is left empty. `None` when the file is not a Type 1 font.
pub fn convert(path: &Path, into: &Path) -> Option<PathBuf> {
    let parts = split(path)?;
    let info = info_of(&parts.clear);
    let mut font = private_of(&parts.encrypted)?;
    font.weights = weight_vector(&parts.clear);
    let glyphs: Vec<(String, Outline)> = font
        .glyphs
        .iter()
        .map(|(name, code)| (name.clone(), outline(&font, code).unwrap_or(Outline { width: 0.0, segs: Vec::new() })))
        .collect();
    let file = opentype(&info, &glyphs).ok()?;
    let folder = into.join(crate::resfork::folder_name(path));
    fs::create_dir_all(&folder).ok()?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Font".into());
    let out = folder.join(format!("{stem}.otf"));
    fs::write(&out, file).ok()?;
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[derive(Clone)]
    enum T {
        N(i32),
        Op(u8),
        Op2(u8),
    }
    use T::{Op, Op2, N};

    fn charstring(tokens: &[T]) -> Vec<u8> {
        let mut out = Vec::new();
        for t in tokens {
            match *t {
                N(v @ -107..=107) => out.push((v + 139) as u8),
                N(v @ 108..=1131) => out.extend([(247 + (v - 108) / 256) as u8, ((v - 108) % 256) as u8]),
                N(v @ -1131..=-108) => out.extend([(251 + (-v - 108) / 256) as u8, ((-v - 108) % 256) as u8]),
                N(v) => {
                    out.push(255);
                    out.extend(v.to_be_bytes());
                }
                Op(o) => out.push(o),
                Op2(o) => out.extend([12, o]),
            }
        }
        out
    }

    fn encrypt(plain: &[u8], mut r: u16) -> Vec<u8> {
        std::iter::repeat_n(b'x', 4)
            .chain(plain.iter().copied())
            .map(|p| {
                let c = p ^ (r >> 8) as u8;
                r = (u16::from(c).wrapping_add(r)).wrapping_mul(52845).wrapping_add(22719);
                c
            })
            .collect()
    }

    /// A Type 1 font the test writes itself: readable header, then the encrypted private dictionary.
    fn type1(units: f64, glyphs: &[(&str, Vec<u8>)], subrs: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
        let clear = format!(
            "%!PS-AdobeFont-1.0: Test Sans 001.000\n/FontInfo 8 dict dup begin\n/version (001.000) readonly def\n/Notice (Made by a test) readonly def\n/FullName (Test Sans Bold Italic) readonly def\n/FamilyName (Test Sans) readonly def\n/Weight (Bold) readonly def\n/ItalicAngle -10 def\n/isFixedPitch false def\nend readonly def\n/FontName /TestSans-BoldItalic def\n/FontMatrix [{} 0 0 {} 0 0] readonly def\n/Encoding 256 array\n0 1 255 {{1 index exch /.notdef put}} for\ndup 65 /A put\ndup 200 /custom put\nreadonly def\ncurrentdict end\ncurrentfile eexec\n",
            1.0 / units,
            1.0 / units
        )
        .into_bytes();
        let mut private = b"dup /Private 8 dict dup begin\n/RD {string currentfile exch readstring pop} executeonly def\n/ND {noaccess def} executeonly def\n/NP {noaccess put} executeonly def\n/lenIV 4 def\n".to_vec();
        private.extend(format!("/Subrs {} array\n", subrs.len()).bytes());
        for (i, code) in subrs.iter().enumerate() {
            let body = encrypt(code, 4330);
            private.extend(format!("dup {i} {} RD ", body.len()).bytes());
            private.extend(body);
            private.extend(b" NP\n");
        }
        private.extend(b"ND\n");
        private.extend(format!("2 index /CharStrings {} dict dup begin\n", glyphs.len()).bytes());
        for (name, code) in glyphs {
            let body = encrypt(code, 4330);
            private.extend(format!("/{name} {} RD ", body.len()).bytes());
            private.extend(body);
            private.extend(b" ND\n");
        }
        private.extend(b"end end readonly put noaccess put dup /FontName get exch definefont pop mark currentfile closefile\n");
        (clear, encrypt(&private, 55665))
    }

    fn pfb(clear: &[u8], encrypted: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for (kind, body) in [(1u8, clear), (2, encrypted)] {
            out.extend([0x80, kind]);
            out.extend((body.len() as u32).to_le_bytes());
            out.extend(body);
        }
        out.extend([0x80, 3]);
        out
    }

    fn pfa(clear: &[u8], encrypted: &[u8]) -> Vec<u8> {
        let mut out = clear.to_vec();
        for line in encrypted.chunks(32) {
            out.extend(line.iter().flat_map(|b| format!("{b:02X}").into_bytes()));
            out.push(b'\n');
        }
        out.extend(b"0000000000000000000000000000000000000000000000000000000000000000\ncleartomark\n");
        out
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("typeshelf-type1-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn box_of(face: &ttf_parser::Face, c: char) -> [i16; 4] {
        struct Nothing;
        impl ttf_parser::OutlineBuilder for Nothing {
            fn move_to(&mut self, _: f32, _: f32) {}
            fn line_to(&mut self, _: f32, _: f32) {}
            fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
            fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
            fn close(&mut self) {}
        }
        let r = face.outline_glyph(face.glyph_index(c).expect("mapped"), &mut Nothing).expect("drawn");
        [r.x_min, r.y_min, r.x_max, r.y_max]
    }

    /// The standard subroutines: flex end, flex start, flex point, nothing; then a hint set.
    fn standard_subrs() -> Vec<Vec<u8>> {
        vec![
            charstring(&[N(3), N(0), Op2(16), Op2(17), Op2(17), Op2(33), Op(11)]),
            charstring(&[N(0), N(1), Op2(16), Op(11)]),
            charstring(&[N(0), N(2), Op2(16), Op(11)]),
            charstring(&[Op(11)]),
            charstring(&[N(0), N(10), Op(1), Op(11)]),
        ]
    }

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32, advance: i32) -> Vec<T> {
        vec![
            N(x0),
            N(advance),
            Op(13),
            N(0),
            N(y0),
            Op(21),
            N(x1 - x0),
            N(0),
            Op(5),
            N(0),
            N(y1 - y0),
            Op(5),
            N(x0 - x1),
            N(0),
            Op(5),
            Op(9),
            Op(14),
        ]
    }

    /// A small Type 1 font in a `.pfb`, for the tests of the import.
    pub fn sample_pfb() -> Vec<u8> {
        let (clear, encrypted) = type1(1000.0, &[("A", charstring(&rect(50, 0, 450, 700, 500)))], &standard_subrs());
        pfb(&clear, &encrypted)
    }

    #[test]
    fn converts_a_pfa_with_flex_hint_replacement_and_seac() {
        let a = [vec![N(4), N(1), N(3), Op2(16), Op2(17), Op(10)], rect(50, 0, 450, 700, 500)].concat();
        let acute = rect(100, 0, 200, 100, 300);
        let aacute = vec![N(50), N(500), Op(13), N(100), N(150), N(750), N(65), N(194), Op2(6)];
        let flex = vec![
            N(0),
            N(600),
            Op(13),
            N(0),
            N(0),
            Op(21),
            N(1),
            Op(10),
            N(100),
            N(0),
            Op(21),
            N(2),
            Op(10),
            N(-50),
            N(0),
            Op(21),
            N(2),
            Op(10),
            N(30),
            N(10),
            Op(21),
            N(2),
            Op(10),
            N(20),
            N(0),
            Op(21),
            N(2),
            Op(10),
            N(20),
            N(0),
            Op(21),
            N(2),
            Op(10),
            N(30),
            N(-10),
            Op(21),
            N(2),
            Op(10),
            N(50),
            N(0),
            Op(21),
            N(2),
            Op(10),
            N(50),
            N(200),
            N(0),
            N(0),
            Op(10),
            N(0),
            N(100),
            Op(5),
            Op(9),
            Op(14),
        ];
        let glyphs = [
            ("A", charstring(&a)),
            ("acute", charstring(&acute)),
            ("Aacute", charstring(&aacute)),
            ("uni0102", charstring(&flex)),
            ("custom", charstring(&rect(0, 0, 10, 10, 20))),
        ];
        let (clear, encrypted) = type1(1000.0, &glyphs, &standard_subrs());
        let dir = scratch("pfa");
        let path = dir.join("TestSans.pfa");
        fs::write(&path, pfa(&clear, &encrypted)).unwrap();

        let out = convert(&path, &dir.join("converted")).expect("converts");
        let data = fs::read(&out).unwrap();
        let face = ttf_parser::Face::parse(&data, 0).expect("the OpenType file reads");
        assert_eq!(face.number_of_glyphs(), 6, ".notdef and five glyphs");
        assert_eq!(face.units_per_em(), 1000);
        let family = face.names().into_iter().find(|n| n.name_id == 1).and_then(|n| n.to_string());
        let ps = face.names().into_iter().find(|n| n.name_id == 6).and_then(|n| n.to_string());
        assert_eq!((family.as_deref(), ps.as_deref()), (Some("Test Sans"), Some("TestSans-BoldItalic")));
        assert_eq!((face.weight().to_number(), face.is_italic(), face.is_bold()), (700, true, true));
        let a_id = face.glyph_index('A').expect("A is mapped");
        assert_eq!(face.glyph_hor_advance(a_id), Some(500));
        assert_eq!(box_of(&face, 'A'), [50, 0, 450, 700]);
        // The accented letter: the base, and the accent shifted by `sbx + adx - asb` and raised by `ady`.
        assert_eq!(box_of(&face, '\u{C1}'), [50, 0, 450, 850]);
        // The flex became two curves, then the line after them.
        assert_eq!(box_of(&face, '\u{102}'), [0, 0, 200, 100]);
        // A glyph the font encodes by hand is found at its code in the private use area.
        assert!(face.glyph_index('\u{F0C8}').is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Outlines taken from a real font, written as Type 1 and read back.
    #[test]
    fn keeps_the_outlines_of_a_real_font_through_a_pfb() {
        let Some(source) = [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists()) else {
            return;
        };
        let bytes = fs::read(&source).unwrap();
        let original = ttf_parser::Face::parse(&bytes, 0).unwrap();
        let upem = f64::from(original.units_per_em());

        struct Writer {
            tokens: Vec<T>,
            at: (i32, i32),
            last: (f32, f32),
        }
        impl Writer {
            fn to(&mut self, x: f32, y: f32) -> (i32, i32) {
                let d = (x.round() as i32 - self.at.0, y.round() as i32 - self.at.1);
                self.at = (x.round() as i32, y.round() as i32);
                self.last = (x, y);
                d
            }
        }
        impl ttf_parser::OutlineBuilder for Writer {
            fn move_to(&mut self, x: f32, y: f32) {
                let d = self.to(x, y);
                self.tokens.extend([N(d.0), N(d.1), Op(21)]);
            }
            fn line_to(&mut self, x: f32, y: f32) {
                let d = self.to(x, y);
                self.tokens.extend([N(d.0), N(d.1), Op(5)]);
            }
            fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
                let (x0, y0) = self.last;
                let c1 = (x0 + 2.0 / 3.0 * (x1 - x0), y0 + 2.0 / 3.0 * (y1 - y0));
                let c2 = (x + 2.0 / 3.0 * (x1 - x), y + 2.0 / 3.0 * (y1 - y));
                self.curve_to(c1.0, c1.1, c2.0, c2.1, x, y);
            }
            fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
                let a = self.to(x1, y1);
                let b = self.to(x2, y2);
                let c = self.to(x, y);
                self.tokens.extend([N(a.0), N(a.1), N(b.0), N(b.1), N(c.0), N(c.1), Op(8)]);
            }
            fn close(&mut self) {
                self.tokens.push(Op(9));
            }
        }

        let letters = ['A', 'B', 'O', 'a', 'g', 'e', 'Q', '&'];
        let mut glyphs = Vec::new();
        for c in letters {
            let id = original.glyph_index(c).unwrap();
            let mut w = Writer { tokens: Vec::new(), at: (0, 0), last: (0.0, 0.0) };
            let sbx = original.glyph_hor_side_bearing(id).unwrap_or(0).into();
            w.at = (sbx, 0);
            original.outline_glyph(id, &mut w).unwrap();
            let mut tokens = vec![N(sbx), N(i32::from(original.glyph_hor_advance(id).unwrap())), Op(13)];
            tokens.extend(w.tokens);
            tokens.push(Op(14));
            let name = ASCII.get(c as usize - 32).copied().unwrap_or("ampersand");
            glyphs.push((name, charstring(&tokens)));
        }
        let (clear, encrypted) = type1(upem, &glyphs, &standard_subrs());
        let dir = scratch("pfb");
        let path = dir.join("Test Sans.pfb");
        fs::write(&path, pfb(&clear, &encrypted)).unwrap();
        let out = convert(&path, &dir.join("converted")).expect("converts");
        let data = fs::read(&out).unwrap();
        let face = ttf_parser::Face::parse(&data, 0).unwrap();
        assert_eq!(face.units_per_em(), original.units_per_em());
        for c in letters {
            let (id, orig) = (face.glyph_index(c).unwrap(), original.glyph_index(c).unwrap());
            assert_eq!(face.glyph_hor_advance(id), original.glyph_hor_advance(orig), "advance of {c}");
            let (got, want) = (box_of(&face, c), box_of(&original, c));
            // Curves are rebuilt from the original control points: the box is the one of the control points, a little wider.
            assert!(
                got[0] <= want[0] + 2 && got[1] <= want[1] + 2 && got[2] >= want[2] - 2 && got[3] >= want[3] - 2,
                "box of {c}: {got:?} vs {want:?}"
            );
            assert!(
                i32::from(got[2] - got[0]) < i32::from(want[2] - want[0]) + (upem * 0.05) as i32,
                "box of {c} is not far wider: {got:?} vs {want:?}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_the_postscript_of_a_mac_lwfn_and_refuses_other_files() {
        let (clear, encrypted) = type1(1000.0, &[("A", charstring(&rect(50, 0, 450, 700, 500)))], &standard_subrs());
        let post = |kind: u8, body: &[u8]| [&[kind, 0][..], body].concat();
        let (first, second, last) = (post(1, &clear), post(2, &encrypted), post(5, &[]));
        let fork = crate::resfork::fixtures::fork(&[(b"POST", 501, &first), (b"POST", 502, &second), (b"POST", 503, &last)]);
        let dir = scratch("lwfn");
        let path = dir.join("TestSans");
        // The fork is read from the file beside it, as for a suitcase copied by another system.
        fs::write(&path, b"").unwrap();
        let mut double = Vec::new();
        double.extend(0x0005_1607u32.to_be_bytes());
        double.extend(0x0002_0000u32.to_be_bytes());
        double.extend([0u8; 16]);
        double.extend(1u16.to_be_bytes());
        double.extend(2u32.to_be_bytes());
        double.extend(38u32.to_be_bytes());
        double.extend((fork.len() as u32).to_be_bytes());
        double.extend(&fork);
        fs::write(dir.join("._TestSans"), double).unwrap();
        assert!(is_extensionless_lwfn(&path));
        let out = convert(&path, &dir.join("converted")).expect("converts");
        let data = fs::read(out).unwrap();
        assert_eq!(box_of(&ttf_parser::Face::parse(&data, 0).unwrap(), 'A'), [50, 0, 450, 700]);

        fs::write(dir.join("notes.pfb"), b"just text").unwrap();
        assert!(convert(&dir.join("notes.pfb"), &dir.join("converted")).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn multiple_master_values_are_blended_by_the_weight_vector() {
        let code =
            charstring(&[N(0), N(500), Op(13), N(0), N(0), Op(21), N(100), N(40), N(2), N(14), Op2(16), Op2(17), N(0), Op(5), Op(14)]);
        let font = Font {
            subrs: Vec::new(),
            glyphs: vec![("A".to_string(), code.clone())],
            index: HashMap::from([("A".to_string(), 0)]),
            weights: vec![0.5, 0.5],
        };
        let outline = outline(&font, &code).unwrap();
        assert!(outline.segs.iter().any(|s| matches!(s, Seg::Line(x, _) if (*x - 120.0).abs() < 1e-9)), "{:?}", outline.segs);
    }

    #[test]
    fn decrypts_what_the_format_encrypts() {
        let plain = b"hello charstring";
        assert_eq!(decrypt(&encrypt(plain, 4330), 4330, 4), plain);
        assert_eq!(unicode_of("A"), Some(0x41));
        assert_eq!(unicode_of("quoteright"), Some(0x2019));
        assert_eq!(unicode_of("eacute"), Some(0xE9));
        assert_eq!(unicode_of("uni20AC"), Some(0x20AC));
        assert_eq!(unicode_of("mystery"), None);
    }
}
