//! Web fonts (`.woff`, `.woff2`). Nothing else in the app reads them, and the system cannot activate
//! them, so an import unpacks each into the plain font file (TrueType or OpenType) it was made from.
//! Nothing is lost: WOFF only compresses the tables of the font, WOFF2 also rewrites the glyphs, which
//! are rebuilt here.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Whether the extension is one of a web font.
pub fn has_woff_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["woff", "woff2"].contains(&e.to_ascii_lowercase().as_str()))
}

fn be16(data: &[u8], at: usize) -> Result<usize, String> {
    Ok(u16::from_be_bytes(data.get(at..at + 2).ok_or("truncated")?.try_into().unwrap()) as usize)
}

fn be32(data: &[u8], at: usize) -> Result<usize, String> {
    Ok(u32::from_be_bytes(data.get(at..at + 4).ok_or("truncated")?.try_into().unwrap()) as usize)
}

/// The tables of an unpacked font, in the order of their tags.
struct Sfnt {
    flavor: u32,
    tables: Vec<([u8; 4], Vec<u8>)>,
}

fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in data.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    sum
}

impl Sfnt {
    /// The font file: the directory, then the tables, each padded to four bytes.
    fn into_bytes(mut self) -> Vec<u8> {
        self.tables.sort_by_key(|t| t.0);
        let count = self.tables.len();
        let mut entry_selector = 0u16;
        while (1usize << (entry_selector + 1)) <= count {
            entry_selector += 1;
        }
        let search_range = (1u16 << entry_selector) * 16;
        let mut out = Vec::new();
        out.extend(self.flavor.to_be_bytes());
        out.extend((count as u16).to_be_bytes());
        out.extend(search_range.to_be_bytes());
        out.extend(entry_selector.to_be_bytes());
        out.extend((count as u16 * 16 - search_range).to_be_bytes());
        let mut offset = 12 + count * 16;
        let mut head_at = None;
        for (tag, data) in &mut self.tables {
            if tag == b"head" && data.len() >= 12 {
                data[8..12].fill(0);
                head_at = Some(offset);
            }
            out.extend(*tag);
            out.extend(checksum(data).to_be_bytes());
            out.extend((offset as u32).to_be_bytes());
            out.extend((data.len() as u32).to_be_bytes());
            offset += data.len().div_ceil(4) * 4;
        }
        for (_, data) in &self.tables {
            out.extend(data);
            out.resize(out.len().div_ceil(4) * 4, 0);
        }
        if let Some(at) = head_at {
            let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
            out[at + 8..at + 12].copy_from_slice(&adjustment.to_be_bytes());
        }
        out
    }
}

// ------------------------------------------------------------------ WOFF

fn unpack_woff(data: &[u8]) -> Result<Sfnt, String> {
    let flavor = be32(data, 4)? as u32;
    let count = be16(data, 12)?;
    let mut tables = Vec::new();
    for i in 0..count {
        let at = 44 + i * 20;
        let tag: [u8; 4] = data.get(at..at + 4).ok_or("truncated")?.try_into().unwrap();
        let (offset, compressed, original) = (be32(data, at + 4)?, be32(data, at + 8)?, be32(data, at + 12)?);
        let stored = data.get(offset..offset + compressed).ok_or("table outside the file")?;
        let table = if compressed < original {
            let mut out = Vec::with_capacity(original);
            flate2::read::ZlibDecoder::new(stored).take(original as u64 + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
            if out.len() != original {
                return Err("a table has the wrong size".into());
            }
            out
        } else {
            stored.to_vec()
        };
        tables.push((tag, table));
    }
    Ok(Sfnt { flavor, tables })
}

// ------------------------------------------------------------------ WOFF2

const KNOWN_TAGS: [&[u8; 4]; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm", b"glyf", b"loca", b"prep", b"CFF ", b"VORG",
    b"EBDT", b"EBLC", b"gasp", b"hdmx", b"kern", b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC",
    b"JSTF", b"MATH", b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt", b"avar", b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc",
    b"feat", b"fmtx", b"fvar", b"gvar", b"hsty", b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat",
    b"Gloc", b"Feat", b"Sill",
];

/// A number of up to five bytes, seven bits each.
fn base128(data: &[u8], at: &mut usize) -> Result<usize, String> {
    let mut value = 0usize;
    for i in 0..5 {
        let byte = *data.get(*at).ok_or("truncated")?;
        *at += 1;
        if i == 0 && byte == 0x80 {
            return Err("bad number".into());
        }
        if value > usize::MAX >> 7 || value >= 1 << 25 {
            return Err("number too large".into());
        }
        value = (value << 7) | (byte & 0x7f) as usize;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err("bad number".into())
}

/// A cursor over one stream of the transformed glyph table.
struct Stream<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Stream<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let out = self.data.get(self.at..self.at + n).ok_or("a glyph stream ends too soon")?;
        self.at += n;
        Ok(out)
    }
    fn u8(&mut self) -> Result<usize, String> {
        Ok(self.take(1)?[0] as usize)
    }
    fn u16(&mut self) -> Result<usize, String> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as usize)
    }
    /// A number that takes one to three bytes.
    fn var16(&mut self) -> Result<usize, String> {
        Ok(match self.u8()? {
            253 => self.u16()?,
            254 => 506 + self.u8()?,
            255 => 253 + self.u8()?,
            code => code,
        })
    }
}

fn signed(flag: usize, value: i32) -> i32 {
    if flag & 1 == 1 {
        value
    } else {
        -value
    }
}

/// The offsets of one point, from the flag that says how they are stored.
fn triplet(flag: usize, stream: &mut Stream) -> Result<(i32, i32), String> {
    Ok(if flag < 10 {
        (0, signed(flag, (((flag & 14) << 7) + stream.u8()?) as i32))
    } else if flag < 20 {
        (signed(flag, ((((flag - 10) & 14) << 7) + stream.u8()?) as i32), 0)
    } else if flag < 84 {
        let (b0, b1) = (flag - 20, stream.u8()?);
        (signed(flag, (1 + (b0 & 0x30) + (b1 >> 4)) as i32), signed(flag >> 1, (1 + ((b0 & 0x0c) << 2) + (b1 & 0x0f)) as i32))
    } else if flag < 120 {
        let b0 = flag - 84;
        let bytes = stream.take(2)?;
        (
            signed(flag, (1 + ((b0 / 12) << 8) + bytes[0] as usize) as i32),
            signed(flag >> 1, (1 + (((b0 % 12) >> 2) << 8) + bytes[1] as usize) as i32),
        )
    } else if flag < 124 {
        let bytes = stream.take(3)?;
        (
            signed(flag, ((bytes[0] as usize) << 4) as i32 + (bytes[1] >> 4) as i32),
            signed(flag >> 1, (((bytes[1] & 0x0f) as usize) << 8) as i32 + bytes[2] as i32),
        )
    } else {
        let bytes = stream.take(4)?;
        (signed(flag, ((bytes[0] as i32) << 8) + bytes[1] as i32), signed(flag >> 1, ((bytes[2] as i32) << 8) + bytes[3] as i32))
    })
}

/// The glyph and location tables rebuilt from their transformed form, and the left edge of each glyph.
struct Glyphs {
    glyf: Vec<u8>,
    loca: Vec<u8>,
    x_min: Vec<i16>,
}

fn rebuild_glyphs(data: &[u8]) -> Result<Glyphs, String> {
    let option_flags = be16(data, 2)?;
    let count = be16(data, 4)?;
    let index_format = be16(data, 6)?;
    let sizes: Vec<usize> = (0..7).map(|i| be32(data, 8 + i * 4)).collect::<Result<_, _>>()?;
    let mut at = 36;
    let mut next = |size: usize| -> Result<Stream, String> {
        let part = data.get(at..at + size).ok_or("the glyph table is cut short")?;
        at += size;
        Ok(Stream { data: part, at: 0 })
    };
    let (mut contours, mut points, mut flags, mut glyph, mut composite, mut boxes, mut instructions) =
        (next(sizes[0])?, next(sizes[1])?, next(sizes[2])?, next(sizes[3])?, next(sizes[4])?, next(sizes[5])?, next(sizes[6])?);
    let overlaps = if option_flags & 1 == 1 { data.get(at..at + count.div_ceil(8)) } else { None };
    let bitmap = boxes.take(count.div_ceil(32) * 4)?;
    let (mut glyf, mut offsets, mut x_min) = (Vec::new(), Vec::new(), Vec::new());
    for g in 0..count {
        offsets.push(glyf.len());
        let n = contours.u16()? as u16 as i16;
        let boxed = bitmap[g >> 3] & (0x80 >> (g & 7)) != 0;
        if n == 0 {
            x_min.push(0);
            continue;
        }
        let mut record = Vec::new();
        record.extend(n.to_be_bytes());
        if n < 0 {
            if !boxed {
                return Err("a composite glyph has no box".into());
            }
            record.extend(boxes.take(8)?);
            let first = composite.at;
            let mut instructed = false;
            loop {
                let flag = composite.u16()?;
                composite.take(2)?;
                composite.take(if flag & 1 != 0 { 4 } else { 2 })?;
                if flag & 0x08 != 0 {
                    composite.take(2)?;
                } else if flag & 0x40 != 0 {
                    composite.take(4)?;
                } else if flag & 0x80 != 0 {
                    composite.take(8)?;
                }
                instructed |= flag & 0x100 != 0;
                if flag & 0x20 == 0 {
                    break;
                }
            }
            record.extend(&composite.data[first..composite.at]);
            if instructed {
                let size = glyph.var16()?;
                record.extend((size as u16).to_be_bytes());
                record.extend(instructions.take(size)?);
            }
        } else {
            let mut end = 0usize;
            let mut ends = Vec::new();
            for _ in 0..n {
                end += points.var16()?;
                ends.push(end.saturating_sub(1) as u16);
            }
            let total = end;
            let mut coordinates = Vec::with_capacity(total);
            let (mut x, mut y) = (0i32, 0i32);
            for _ in 0..total {
                let flag = flags.u8()?;
                let (dx, dy) = triplet(flag & 0x7f, &mut glyph)?;
                (x, y) = (x + dx, y + dy);
                coordinates.push((x, y, flag & 0x80 == 0));
            }
            let size = glyph.var16()?;
            let bounds = [
                coordinates.iter().map(|c| c.0).min().unwrap_or(0),
                coordinates.iter().map(|c| c.1).min().unwrap_or(0),
                coordinates.iter().map(|c| c.0).max().unwrap_or(0),
                coordinates.iter().map(|c| c.1).max().unwrap_or(0),
            ];
            if boxed {
                record.extend(boxes.take(8)?);
            } else {
                for b in bounds {
                    record.extend((b as i16).to_be_bytes());
                }
            }
            for e in &ends {
                record.extend(e.to_be_bytes());
            }
            record.extend((size as u16).to_be_bytes());
            record.extend(instructions.take(size)?);
            let overlap = overlaps.is_some_and(|o| o[g >> 3] & (0x80 >> (g & 7)) != 0);
            for (i, c) in coordinates.iter().enumerate() {
                record.push(u8::from(c.2) | if overlap && i == 0 { 0x40 } else { 0 });
            }
            let mut last = 0i32;
            for c in &coordinates {
                record.extend(((c.0 - last) as i16).to_be_bytes());
                last = c.0;
            }
            last = 0;
            for c in &coordinates {
                record.extend(((c.1 - last) as i16).to_be_bytes());
                last = c.1;
            }
        }
        x_min.push(i16::from_be_bytes([record[2], record[3]]));
        glyf.extend(record);
        glyf.resize(glyf.len().div_ceil(4) * 4, 0);
    }
    offsets.push(glyf.len());
    let mut loca = Vec::new();
    for offset in offsets {
        if index_format == 0 {
            loca.extend(((offset / 2) as u16).to_be_bytes());
        } else {
            loca.extend((offset as u32).to_be_bytes());
        }
    }
    Ok(Glyphs { glyf, loca, x_min })
}

/// The horizontal metrics rebuilt from their transformed form, which leaves out the side bearings
/// that equal the left edge of the glyph.
fn rebuild_metrics(data: &[u8], hhea: &[u8], glyphs: &Glyphs) -> Result<Vec<u8>, String> {
    let flags = *data.first().ok_or("truncated")?;
    let metrics = be16(hhea, 34)?;
    let count = glyphs.x_min.len();
    if metrics == 0 || metrics > count {
        return Err("bad metrics".into());
    }
    let mut at = 1;
    let mut advances = Vec::new();
    for _ in 0..metrics {
        advances.push(be16(data, at)? as u16);
        at += 2;
    }
    let mut read = |omitted: bool, n: usize, first: usize| -> Result<Vec<i16>, String> {
        let mut out = Vec::new();
        for i in 0..n {
            if omitted {
                out.push(glyphs.x_min[first + i]);
            } else {
                out.push(be16(data, at)? as u16 as i16);
                at += 2;
            }
        }
        Ok(out)
    };
    let proportional = read(flags & 1 != 0, metrics, 0)?;
    let monospaced = read(flags & 2 != 0, count - metrics, metrics)?;
    let mut out = Vec::new();
    for (advance, bearing) in advances.iter().zip(&proportional) {
        out.extend(advance.to_be_bytes());
        out.extend(bearing.to_be_bytes());
    }
    for bearing in monospaced {
        out.extend(bearing.to_be_bytes());
    }
    Ok(out)
}

fn unpack_woff2(data: &[u8]) -> Result<Sfnt, String> {
    let flavor = be32(data, 4)? as u32;
    if flavor == 0x7474_6366 {
        return Err("collections are not read".into());
    }
    let count = be16(data, 12)?;
    let compressed = be32(data, 20)?;
    let mut at = 48;
    // (tag, length in the stream, original length, rewritten)
    let mut entries: Vec<([u8; 4], usize, usize, bool)> = Vec::new();
    for _ in 0..count {
        let flags = *data.get(at).ok_or("truncated")? as usize;
        at += 1;
        let tag = if flags & 0x3f == 0x3f {
            let tag: [u8; 4] = data.get(at..at + 4).ok_or("truncated")?.try_into().unwrap();
            at += 4;
            tag
        } else {
            **KNOWN_TAGS.get(flags & 0x3f).ok_or("unknown table")?
        };
        let original = base128(data, &mut at)?;
        let version = flags >> 6;
        let rewritten = if &tag == b"glyf" || &tag == b"loca" { version == 0 } else { version != 0 };
        let length = if rewritten { base128(data, &mut at)? } else { original };
        entries.push((tag, length, original, rewritten));
    }
    let stream = data.get(at..at + compressed).ok_or("table data outside the file")?;
    let mut unpacked = Vec::new();
    brotli_decompressor::Decompressor::new(stream, 4096).read_to_end(&mut unpacked).map_err(|e| e.to_string())?;
    let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    let mut at = 0;
    let mut chunks = Vec::new();
    for (tag, length, _, _) in &entries {
        chunks.push((*tag, unpacked.get(at..at + length).ok_or("the table data is cut short")?));
        at += length;
    }
    let find = |tag: &[u8; 4]| chunks.iter().find(|c| &c.0 == tag).map(|c| c.1);
    let rewritten = |tag: &[u8; 4]| entries.iter().any(|e| &e.0 == tag && e.3);
    let glyphs = if rewritten(b"glyf") { Some(rebuild_glyphs(find(b"glyf").ok_or("no glyphs")?)?) } else { None };
    for (tag, bytes) in &chunks {
        let table = match tag {
            b"glyf" if rewritten(tag) => glyphs.as_ref().map(|g| g.glyf.clone()).unwrap(),
            b"loca" if rewritten(tag) => glyphs.as_ref().map(|g| g.loca.clone()).ok_or("no glyphs")?,
            b"hmtx" if rewritten(tag) => {
                let glyphs = glyphs.as_ref().ok_or("metrics without glyphs")?;
                rebuild_metrics(bytes, find(b"hhea").ok_or("no hhea")?, glyphs)?
            }
            _ => bytes.to_vec(),
        };
        tables.push((*tag, table));
    }
    Ok(Sfnt { flavor, tables })
}

// ------------------------------------------------------------------ files

/// The font file inside a web font.
pub fn unpack(data: &[u8]) -> Result<Vec<u8>, String> {
    let sfnt = match data.get(..4) {
        Some(b"wOFF") => unpack_woff(data)?,
        Some(b"wOF2") => unpack_woff2(data)?,
        _ => return Err("not a web font".into()),
    };
    Ok(sfnt.into_bytes())
}

/// Reads a web font and writes the font file it holds under `into`, `None` when it cannot be read.
pub fn convert(path: &Path, into: &Path) -> Option<PathBuf> {
    let file = unpack(&fs::read(path).ok()?).ok()?;
    let ext = if file.starts_with(b"OTTO") { "otf" } else { "ttf" };
    let folder = into.join(crate::resfork::folder_name(path));
    fs::create_dir_all(&folder).ok()?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Font".into());
    let out = folder.join(format!("{stem}.{ext}"));
    fs::write(&out, file).ok()?;
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every glyph of an unpacked font is outlined, and its outline fits the box the font gives it.
    fn check(font: &[u8]) -> (usize, usize) {
        let face = ttf_parser::Face::parse(font, 0).expect("the unpacked font parses");
        let (mut checked, mut drawn) = (0, 0);
        struct Bounds(Option<[f32; 4]>);
        impl ttf_parser::OutlineBuilder for Bounds {
            fn move_to(&mut self, x: f32, y: f32) {
                self.add(x, y);
            }
            fn line_to(&mut self, x: f32, y: f32) {
                self.add(x, y);
            }
            fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) {
                self.add(x, y);
            }
            fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
                self.add(x, y);
            }
            fn close(&mut self) {}
        }
        impl Bounds {
            fn add(&mut self, x: f32, y: f32) {
                let b = self.0.get_or_insert([x, y, x, y]);
                *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
        }
        for id in 0..face.number_of_glyphs() {
            let mut bounds = Bounds(None);
            let glyph = ttf_parser::GlyphId(id);
            if let Some(bbox) = face.outline_glyph(glyph, &mut bounds) {
                drawn += 1;
                // Only the end points of the segments are compared: the curves may reach further out of them.
                if let Some(b) = bounds.0 {
                    assert!(
                        b[0] >= bbox.x_min as f32 - 1.0
                            && b[2] <= bbox.x_max as f32 + 1.0
                            && b[1] >= bbox.y_min as f32 - 1.0
                            && b[3] <= bbox.y_max as f32 + 1.0,
                        "glyph {id} leaves its box: {b:?} against {bbox:?}"
                    );
                }
            }
            checked += 1;
        }
        (checked, drawn)
    }

    const TABLES: [(&[u8; 4], &[u8]); 2] = [(b"name", b"some name table bytes, long enough to compress"), (b"zzzz", b"xy")];

    fn woff1() -> Vec<u8> {
        use std::io::Write;
        let mut out = vec![0u8; 44 + TABLES.len() * 20];
        out[..4].copy_from_slice(b"wOFF");
        out[4..8].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        out[12..14].copy_from_slice(&(TABLES.len() as u16).to_be_bytes());
        for (i, (tag, data)) in TABLES.iter().enumerate() {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(data).unwrap();
            let z = z.finish().unwrap();
            let stored = if z.len() < data.len() { z } else { data.to_vec() };
            let at = 44 + i * 20;
            out[at..at + 4].copy_from_slice(*tag);
            let offset = out.len() as u32;
            out[at + 4..at + 8].copy_from_slice(&offset.to_be_bytes());
            out[at + 8..at + 12].copy_from_slice(&(stored.len() as u32).to_be_bytes());
            out[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend(&stored);
            out.resize(out.len().div_ceil(4) * 4, 0);
        }
        out
    }

    fn woff2() -> Vec<u8> {
        // One table, kept as it is, in a Brotli stream made of a single stored block.
        let data = TABLES[0].1;
        let header = (((data.len() - 1) as u32) << 4) | (1 << 20);
        let mut stream = header.to_le_bytes()[..3].to_vec();
        stream.extend(data);
        stream.push(0x03);
        let mut out = vec![0u8; 48];
        out[..4].copy_from_slice(b"wOF2");
        out[4..8].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        out[12..14].copy_from_slice(&1u16.to_be_bytes());
        out[20..24].copy_from_slice(&(stream.len() as u32).to_be_bytes());
        out.push(5); // "name", not transformed
        out.push(data.len() as u8);
        out.extend(stream);
        out
    }

    /// A WOFF holding a whole font file as its only table, for the import tests.
    pub(crate) fn wrap_woff(font: &[u8]) -> Vec<u8> {
        use std::io::Write;
        // Every table of the font goes in as it is.
        let count = be16(font, 4).unwrap();
        let mut out = vec![0u8; 44 + count * 20];
        out[..4].copy_from_slice(b"wOFF");
        out[4..8].copy_from_slice(&font[..4]);
        out[12..14].copy_from_slice(&(count as u16).to_be_bytes());
        for i in 0..count {
            let at = 12 + i * 16;
            let (offset, length) = (be32(font, at + 8).unwrap(), be32(font, at + 12).unwrap());
            let table = &font[offset..offset + length];
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(table).unwrap();
            let z = z.finish().unwrap();
            let stored = if z.len() < table.len() { z } else { table.to_vec() };
            let entry = 44 + i * 20;
            let start = out.len() as u32;
            out[entry..entry + 4].copy_from_slice(&font[at..at + 4]);
            out[entry + 4..entry + 8].copy_from_slice(&start.to_be_bytes());
            out[entry + 8..entry + 12].copy_from_slice(&(stored.len() as u32).to_be_bytes());
            out[entry + 12..entry + 16].copy_from_slice(&(length as u32).to_be_bytes());
            out.extend(&stored);
            out.resize(out.len().div_ceil(4) * 4, 0);
        }
        out
    }

    fn tables_of(font: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        (0..be16(font, 4).unwrap())
            .map(|i| {
                let at = 12 + i * 16;
                let (offset, length) = (be32(font, at + 8).unwrap(), be32(font, at + 12).unwrap());
                (font[at..at + 4].try_into().unwrap(), font[offset..offset + length].to_vec())
            })
            .collect()
    }

    #[test]
    fn woff_tables_come_back_as_they_were() {
        let font = unpack(&woff1()).unwrap();
        assert_eq!(&font[..4], &[0, 1, 0, 0]);
        let tables = tables_of(&font);
        assert_eq!(tables.len(), 2);
        for (tag, data) in TABLES {
            assert_eq!(tables.iter().find(|t| &t.0 == tag).unwrap().1, data);
        }
    }

    #[test]
    fn woff2_tables_come_back_as_they_were() {
        let tables = tables_of(&unpack(&woff2()).unwrap());
        assert_eq!(tables, vec![(*b"name", TABLES[0].1.to_vec())]);
    }

    #[test]
    fn what_is_not_a_web_font_is_refused() {
        assert!(unpack(b"").is_err());
        assert!(unpack(b"junk").is_err());
        assert!(unpack(b"\0\x01\0\0 a plain font").is_err());
        let mut cut = woff1();
        cut.truncate(60);
        assert!(unpack(&cut).is_err());
        let mut cut = woff2();
        cut.truncate(52);
        assert!(unpack(&cut).is_err());
    }

    #[test]
    fn a_web_font_is_written_as_a_plain_font() {
        let dir = std::env::temp_dir().join(format!("typeshelf-woff-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("Sample.woff");
        fs::write(&source, woff1()).unwrap();
        let out = convert(&source, &dir.join("converted")).unwrap();
        assert_eq!(out.extension().unwrap(), "ttf");
        assert_eq!(out.file_stem().unwrap(), "Sample");
        assert!(convert(&dir.join("missing.woff"), &dir.join("converted")).is_none());
        fs::remove_dir_all(&dir).ok();
    }

    /// The font files of a folder, for trying the unpacking on real web fonts:
    /// `TYPESHELF_WEBFONTS=/path cargo test real_web_fonts -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_web_fonts_are_unpacked() {
        let Ok(dir) = std::env::var("TYPESHELF_WEBFONTS") else { return };
        let (mut ok, mut failed) = (0, Vec::new());
        for entry in walkdir::WalkDir::new(dir).into_iter().flatten() {
            if !has_woff_extension(entry.path()) {
                continue;
            }
            match unpack(&fs::read(entry.path()).unwrap()) {
                Ok(font) => {
                    let path = entry.path().display().to_string();
                    match std::panic::catch_unwind(|| check(&font)) {
                        Ok((n, drawn)) => {
                            println!("{path} {n} glyphs, {drawn} drawn");
                            ok += 1;
                        }
                        Err(e) => failed.push(format!("{path}: {:?}", e.downcast_ref::<String>())),
                    }
                }
                Err(e) => failed.push(format!("{}: {e}", entry.path().display())),
            }
        }
        println!("{ok} unpacked, {} failed", failed.len());
        assert!(failed.is_empty(), "{failed:?}");
    }
}
