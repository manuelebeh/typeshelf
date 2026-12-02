//! Classic Mac fonts. A `.dfont`, or a suitcase, keeps its fonts as `sfnt` resources of a resource
//! fork. Those are TrueType or OpenType files, so they are cut out into plain font files that the
//! rest of the app reads like any other. Bitmap-only suitcases (`NFNT`, `FONT`) hold nothing to extract.

use std::fs;
use std::path::{Path, PathBuf};

/// A file bigger than this is not a classic font.
const MAX_FORK: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub kind: [u8; 4],
    pub id: i16,
    pub data: Vec<u8>,
}

fn be16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The resources of a resource fork: a header, the data, then the map that says where each one is.
pub fn parse(fork: &[u8]) -> Option<Vec<Resource>> {
    let data_offset = be32(fork, 0)? as usize;
    let map_offset = be32(fork, 4)? as usize;
    let map_length = be32(fork, 12)? as usize;
    if map_length < 30 || map_offset.checked_add(map_length)? > fork.len() || data_offset > fork.len() {
        return None;
    }
    let map = &fork[map_offset..map_offset + map_length];
    let types_at = be16(map, 24)? as usize;
    let count = be16(map, types_at)?.wrapping_add(1) as usize;
    let mut found = Vec::new();
    for i in 0..count.min(512) {
        let entry = types_at + 2 + i * 8;
        let kind: [u8; 4] = map.get(entry..entry + 4)?.try_into().ok()?;
        let resources = be16(map, entry + 4)?.wrapping_add(1) as usize;
        let refs_at = types_at + be16(map, entry + 6)? as usize;
        for r in 0..resources.min(4096) {
            let at = refs_at + r * 12;
            let id = be16(map, at)? as i16;
            let offset = u32::from_be_bytes([0, *map.get(at + 5)?, *map.get(at + 6)?, *map.get(at + 7)?]) as usize;
            let start = data_offset.checked_add(offset)?;
            let length = be32(fork, start)? as usize;
            let body = fork.get(start + 4..start.checked_add(4)?.checked_add(length)?)?;
            found.push(Resource { kind, id, data: body.to_vec() });
        }
    }
    Some(found)
}

/// The resource fork an AppleDouble file (`._name`, what other systems keep of a fork) holds.
fn apple_double(file: &[u8]) -> Option<&[u8]> {
    if be32(file, 0)? != 0x0005_1607 {
        return None;
    }
    let entries = be16(file, 24)? as usize;
    (0..entries.min(64)).find_map(|i| {
        let at = 26 + i * 12;
        if be32(file, at)? != 2 {
            return None;
        }
        let offset = be32(file, at + 4)? as usize;
        file.get(offset..offset.checked_add(be32(file, at + 8)? as usize)?)
    })
}

fn read_capped(path: &Path) -> Option<Vec<u8>> {
    (fs::metadata(path).ok()?.len() <= MAX_FORK).then(|| fs::read(path).ok()).flatten()
}

/// The resources of a file, wherever it keeps them: in its data fork (`.dfont`), in its resource
/// fork (a suitcase on macOS) or in the `._name` file beside it (a suitcase copied by another system).
pub fn read(path: &Path) -> Vec<Resource> {
    read_where(path, is_sfnt)
}

/// The resources of a file, provided some of them satisfy `wanted` (the first place that has some is used).
pub fn read_where(path: &Path, wanted: fn(&Resource) -> bool) -> Vec<Resource> {
    let has_fonts = |found: &Vec<Resource>| found.iter().any(wanted);
    let from_data = read_capped(path).and_then(|d| parse(&d)).filter(has_fonts);
    let from_fork = || read_capped(&path.join("..namedfork").join("rsrc")).and_then(|d| parse(&d)).filter(has_fonts);
    let from_double = || {
        let sibling = path.with_file_name(format!("._{}", path.file_name()?.to_string_lossy()));
        let data = read_capped(&sibling)?;
        parse(apple_double(&data)?).filter(has_fonts)
    };
    from_data.or_else(from_fork).or_else(from_double).unwrap_or_default()
}

fn is_sfnt(r: &Resource) -> bool {
    &r.kind == b"sfnt" && matches!(r.data.get(..4), Some([0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf"))
}

/// Whether the extension is one a classic font file has.
pub fn has_classic_extension(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["dfont", "suit", "suitcase"].contains(&e.to_ascii_lowercase().as_str()))
}

/// Whether a file with no extension is a suitcase: the old Mac OS named fonts without one.
pub fn is_extensionless_suitcase(path: &Path) -> bool {
    path.extension().is_none() && read(path).iter().any(is_sfnt)
}

/// The `POST` resources of a Type 1 font of the Mac (`LWFN`), in order: its PostScript, cut into segments.
pub fn post_segments(path: &Path) -> Vec<Resource> {
    let mut found: Vec<Resource> = read_where(path, |r| &r.kind == b"POST").into_iter().filter(|r| &r.kind == b"POST").collect();
    found.sort_by_key(|r| r.id);
    found
}

/// A name for the folder of a file's fonts: the same file gives the same folder, an edited one another.
pub fn folder_name(path: &Path) -> String {
    let modified = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let size = fs::metadata(path).map_or(0, |m| m.len());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().bytes().chain(modified.to_le_bytes()).chain(size.to_le_bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Cuts the `sfnt` resources of a classic font file out into font files under `into`, and returns
/// them. A file done before is not written again. Nothing comes back for a bitmap-only suitcase.
pub fn extract(path: &Path, into: &Path) -> Vec<PathBuf> {
    let fonts: Vec<Resource> = read(path).into_iter().filter(is_sfnt).collect();
    if fonts.is_empty() {
        return Vec::new();
    }
    let folder = into.join(folder_name(path));
    if fs::create_dir_all(&folder).is_err() {
        return Vec::new();
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Font".into());
    fonts
        .iter()
        .enumerate()
        .filter_map(|(n, font)| {
            let extension = match font.data.get(..4) {
                Some(b"OTTO") => "otf",
                Some(b"ttcf") => "ttc",
                _ => "ttf",
            };
            let name = if n == 0 { format!("{stem}.{extension}") } else { format!("{stem} {}.{extension}", n + 1) };
            let out = folder.join(name);
            (out.exists() || fs::write(&out, &font.data).is_ok()).then_some(out)
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod fixtures {
    /// A resource fork holding `resources` (kind, id, data), laid out as the format says.
    pub fn fork(resources: &[(&[u8; 4], i16, &[u8])]) -> Vec<u8> {
        let mut data = Vec::new();
        let mut offsets = Vec::new();
        for (_, _, body) in resources {
            offsets.push(data.len() as u32);
            data.extend((body.len() as u32).to_be_bytes());
            data.extend(*body);
        }
        // One type list entry per distinct kind, in order of appearance.
        let mut kinds: Vec<&[u8; 4]> = Vec::new();
        for (k, _, _) in resources {
            if !kinds.contains(k) {
                kinds.push(k);
            }
        }
        let types_len = 2 + kinds.len() * 8;
        let mut types = Vec::new();
        let mut refs = Vec::new();
        types.extend(((kinds.len() as u16).wrapping_sub(1)).to_be_bytes());
        for kind in &kinds {
            let members: Vec<usize> = (0..resources.len()).filter(|&i| resources[i].0 == *kind).collect();
            types.extend(kind.iter());
            types.extend(((members.len() as u16).wrapping_sub(1)).to_be_bytes());
            types.extend(((types_len + refs.len()) as u16).to_be_bytes());
            for i in members {
                refs.extend(resources[i].1.to_be_bytes());
                refs.extend(0xFFFFu16.to_be_bytes());
                refs.push(0);
                refs.extend(&offsets[i].to_be_bytes()[1..]);
                refs.extend([0u8; 4]);
            }
        }
        let mut map = vec![0u8; 24];
        map.extend(28u16.to_be_bytes());
        map.extend((28 + types.len() as u16 + refs.len() as u16).to_be_bytes());
        map.extend(&types);
        map.extend(&refs);
        let mut out = Vec::new();
        out.extend(256u32.to_be_bytes());
        out.extend((256 + data.len() as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        out.extend((map.len() as u32).to_be_bytes());
        out.resize(256, 0);
        out.extend(&data);
        out.extend(&map);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::fork;
    use super::*;

    fn sfnt(tag: &[u8; 4]) -> Vec<u8> {
        let mut data = tag.to_vec();
        data.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        data
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("typeshelf-resfork-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_the_resources_of_a_fork() {
        let ttf = sfnt(&[0, 1, 0, 0]);
        let found = parse(&fork(&[(b"NFNT", 128, b"bits"), (b"sfnt", 129, &ttf), (b"sfnt", 130, &sfnt(b"OTTO"))])).unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found[1], Resource { kind: *b"sfnt", id: 129, data: ttf });
        assert!(parse(b"not a fork").is_none());
        assert!(parse(&fork(&[(b"sfnt", 1, b"x")])[..300]).is_none());
    }

    #[test]
    fn extracts_the_fonts_of_a_dfont_and_leaves_a_bitmap_suitcase() {
        let dir = scratch("dfont");
        let dfont = dir.join("Old Face.dfont");
        fs::write(&dfont, fork(&[(b"sfnt", 1, &sfnt(&[0, 1, 0, 0])), (b"sfnt", 2, &sfnt(b"OTTO"))])).unwrap();
        let out = extract(&dfont, &dir.join("converted"));
        let names: Vec<_> = out.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Old Face.ttf", "Old Face 2.otf"]);
        assert_eq!(extract(&dfont, &dir.join("converted")), out, "extracting twice gives the same files");

        let bitmap = dir.join("Chicago.suit");
        fs::write(&bitmap, fork(&[(b"NFNT", 1, b"bits"), (b"FONT", 2, b"bits")])).unwrap();
        assert!(extract(&bitmap, &dir.join("converted")).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_the_fork_of_a_suitcase_in_its_apple_double_file() {
        let dir = scratch("double");
        let body = fork(&[(b"sfnt", 1, &sfnt(b"true"))]);
        let mut double = Vec::new();
        double.extend(0x0005_1607u32.to_be_bytes());
        double.extend(0x0002_0000u32.to_be_bytes());
        double.extend([0u8; 16]);
        double.extend(1u16.to_be_bytes());
        double.extend(2u32.to_be_bytes());
        double.extend(38u32.to_be_bytes());
        double.extend((body.len() as u32).to_be_bytes());
        double.extend(&body);
        fs::write(dir.join("._Suitcase"), double).unwrap();
        fs::write(dir.join("Suitcase"), b"").unwrap();
        assert!(is_extensionless_suitcase(&dir.join("Suitcase")));
        assert_eq!(extract(&dir.join("Suitcase"), &dir.join("converted")).len(), 1);
        fs::write(dir.join("README"), b"hello").unwrap();
        assert!(!is_extensionless_suitcase(&dir.join("README")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_a_real_dfont() {
        let real = Path::new(
            "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Fonts/ApplicationSupport/GenevaCY.dfont",
        );
        if !real.exists() {
            return;
        }
        let dir = scratch("real");
        let out = extract(real, &dir);
        assert!(!out.is_empty());
        for font in &out {
            let faces = crate::fonts::scan(font, 0).expect("the extracted font reads");
            assert!(!faces.is_empty() && !faces[0].family.is_empty());
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
