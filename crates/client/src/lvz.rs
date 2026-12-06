//! Continuum `.lvz` files read into picture packs ([`modes::pack`]).
//!
//! A `.lvz` holds sections, each `"CONT"`, u32 unpacked size, u32 file
//! time, u32 packed size, a NUL-ended name and zlib data. The section with
//! no name and time 0 is the object list: `"CLV1"`/`"CLV2"`, u32 object
//! count, u32 picture count, the objects (10 bytes each) and the pictures
//! (i16 frames across, i16 frames down, i16 frame time, NUL-ended file
//! name). Only screen objects are kept; map objects belong to maps.

use modes::pack::{Anchor, Pack, ScreenObject};

/// What an import gives: the pack, its picture files, and how many map
/// pictures were left out.
#[derive(Debug)]
pub struct Imported {
    pub pack: Pack,
    pub files: Vec<(String, Vec<u8>)>,
    pub map_objects_skipped: usize,
}

/// A cursor over bytes that fails instead of running off the end.
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len());
        let end = end.ok_or("the file ends too early")?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn name(&mut self) -> Result<String, String> {
        let rest = &self.b[self.at.min(self.b.len())..];
        let len = rest
            .iter()
            .position(|&c| c == 0)
            .ok_or("a name has no end")?;
        let s = String::from_utf8_lossy(&rest[..len]).into_owned();
        self.at += len + 1;
        Ok(s)
    }
}

/// The 12-bit signed number in the top of a screen coordinate.
fn coordinate(v: u16) -> (Anchor, i16) {
    let anchor = Anchor::ALL
        .get((v & 0xf) as usize)
        .copied()
        .unwrap_or(Anchor::TopLeft);
    (anchor, (v as i16) >> 4)
}

/// Unfiltered archive data for map artwork import. Raw placement fields
/// retain their original bit patterns until the renderer interprets them.
#[derive(Debug)]
pub struct Archive {
    pub files: Vec<(String, Vec<u8>)>,
    pub lists: Vec<ObjectList>,
}

#[derive(Debug)]
pub struct ObjectList {
    // Read by the map editor's conversion report, not the screen-pack importer.
    #[allow(dead_code)]
    pub version: u8,
    pub objects: Vec<RawObject>,
    pub pictures: Vec<Picture>,
}

#[derive(Debug)]
pub struct RawObject {
    pub id_and_kind: u16,
    pub x: u16,
    pub y: u16,
    pub image: u8,
    pub layer: u8,
    pub time_and_mode: u16,
}

#[derive(Debug)]
pub struct Picture {
    pub frames_x: i16,
    pub frames_y: i16,
    pub frame_time: i16,
    pub name: String,
}

/// Visit complete encoded sections without touching their compressed contents.
fn encoded_sections(
    bytes: &[u8],
    mut visit: impl FnMut(&str, &[u8]),
) -> Result<(usize, u32), String> {
    let mut reader = Reader { b: bytes, at: 0 };
    if reader.take(4)? != b"CONT" {
        return Err("Invalid retained LVZ archive".into());
    }
    let count = reader.u32()?;
    if count > 65_536 {
        return Err("Too many LVZ sections".into());
    }
    for _ in 0..count {
        let start = reader.at;
        if reader.take(4)? != b"CONT" {
            return Err("Invalid retained LVZ section".into());
        }
        reader.take(8)?;
        let packed = reader.u32()? as usize;
        let name = reader.name()?;
        reader.take(packed)?;
        visit(&name, &bytes[start..reader.at]);
    }
    Ok((reader.at, count))
}

pub(crate) fn section_data(bytes: &[u8]) -> Result<(&[u8], u32), String> {
    let (end, count) = encoded_sections(bytes, |_, _| {})?;
    Ok((&bytes[8..end], count))
}

pub(crate) fn without_file(bytes: &[u8], filename: &str) -> Result<Vec<u8>, String> {
    let mut remainder = b"CONT\0\0\0\0".to_vec();
    let mut count = 0u32;
    encoded_sections(bytes, |name, section| {
        if !name.eq_ignore_ascii_case(filename) {
            remainder.extend_from_slice(section);
            count += 1;
        }
    })?;
    if count == 0 {
        return Ok(Vec::new());
    }
    remainder[4..8].copy_from_slice(&count.to_le_bytes());
    Ok(remainder)
}

/// Read all archive sections, including unreferenced artwork and map objects.
pub fn archive(bytes: &[u8]) -> Result<Archive, String> {
    let mut r = Reader { b: bytes, at: 0 };
    if r.take(4)? != b"CONT" {
        return Err("not a .lvz file".into());
    }
    let sections = r.u32()?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut lists = Vec::new();
    let mut total = 0usize;
    if sections > 65_536 {
        return Err("Too many LVZ sections".into());
    }
    for _ in 0..sections {
        if r.take(4)? != b"CONT" {
            return Err("a section is damaged".into());
        }
        let size = r.u32()? as usize;
        total = total.checked_add(size).ok_or("LVZ size overflow")?;
        if total > 256 * 1024 * 1024 || size > 64 * 1024 * 1024 {
            return Err("LVZ exceeds decompression limits".into());
        }
        let time = r.u32()?;
        let packed = r.u32()? as usize;
        let name = r.name()?;
        let data = r.take(packed)?;
        // Packed with zlib, or (when the sizes match) stored as it is.
        let data = match miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, size.max(1))
        {
            Ok(d) => d,
            Err(_) if packed == size => data.to_vec(),
            Err(_) => return Err(format!("\"{name}\" can't be unpacked")),
        };
        if data.len() != size {
            return Err(format!("LVZ section size mismatch: {name}"));
        }
        if name.is_empty() && time == 0 {
            lists.push(parse_list(&data)?);
        } else {
            files.push((name, data));
        }
    }
    Ok(Archive { files, lists })
}

fn parse_list(data: &[u8]) -> Result<ObjectList, String> {
    let mut r = Reader { b: data, at: 0 };
    let magic = r.take(4)?;
    if magic != b"CLV1" && magic != b"CLV2" {
        return Err("the picture list is damaged".into());
    }
    let object_count = r.u32()?;
    let picture_count = r.u32()?;
    let version = magic[3] - b'0';
    let mut raw = Vec::new();
    for _ in 0..object_count {
        let id = r.u16()?;
        let (x, y) = (r.u16()?, r.u16()?);
        let b = r.take(4)?;
        raw.push(RawObject {
            id_and_kind: id,
            x,
            y,
            image: b[0],
            layer: b[1],
            time_and_mode: u16::from_le_bytes([b[2], b[3]]),
        });
    }
    let mut pictures = Vec::new();
    for _ in 0..picture_count {
        let (fx, fy, ft) = (r.u16()? as i16, r.u16()? as i16, r.u16()? as i16);
        pictures.push(Picture {
            frames_x: fx,
            frames_y: fy,
            frame_time: ft,
            name: r.name()?,
        });
    }
    Ok(ObjectList {
        version,
        objects: raw,
        pictures,
    })
}

/// Read a legacy screen-picture pack, preserving the existing game-mode API.
pub fn import(bytes: &[u8]) -> Result<Imported, String> {
    let Archive {
        mut files,
        mut lists,
    } = archive(bytes)?;
    let list = lists.pop().ok_or("the file has no picture list")?;
    let mut objects = Vec::new();
    let mut map_objects_skipped = 0;
    for RawObject {
        id_and_kind: id,
        x,
        y,
        image,
        layer,
        time_and_mode: time,
    } in list.objects
    {
        if id & 1 != 0 {
            map_objects_skipped += 1;
            continue;
        }
        let Some(Picture {
            frames_x: fx,
            frames_y: fy,
            frame_time: ft,
            name: picture,
        }) = list.pictures.get(image as usize)
        else {
            return Err(format!("picture {id} uses a picture that isn't there"));
        };
        let (x_anchor, x) = coordinate(x);
        let (y_anchor, y) = coordinate(y);
        objects.push(ScreenObject {
            id: id >> 1,
            picture: picture.clone(),
            x_anchor,
            x,
            y_anchor,
            y,
            frames_x: (*fx).max(1) as u16,
            frames_y: (*fy).max(1) as u16,
            frame_time: (*ft).max(0) as u16,
            layer,
            show_time: time & 0xfff,
        });
    }
    let pack = Pack { objects };
    let used = pack.pictures();
    files.retain(|(n, _)| used.contains(&n.as_str()));
    Ok(Imported {
        pack,
        files,
        map_objects_skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CNTRTIMER: &[u8] = include_bytes!("../../../assets/packs/trench-source/cntrtimer.lvz");

    fn line(p: &Pack, id: u16) -> String {
        let o = p.objects.iter().find(|o| o.id == id).unwrap();
        modes::pack::write_pack(&Pack {
            objects: vec![o.clone()],
        })
        .lines()
        .last()
        .unwrap()
        .to_owned()
    }

    #[test]
    fn archive_retains_unreferenced_files_and_map_records() {
        fn section(out: &mut Vec<u8>, name: &str, data: &[u8]) {
            out.extend_from_slice(b"CONT");
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.push(0);
            out.extend_from_slice(data);
        }
        let mut bytes = b"CONT".to_vec();
        bytes.extend_from_slice(&2u32.to_le_bytes());
        section(&mut bytes, "unused.png", b"art");
        let mut list = b"CLV2".to_vec();
        list.extend_from_slice(&1u32.to_le_bytes());
        list.extend_from_slice(&1u32.to_le_bytes());
        for value in [3u16, 123, 456] {
            list.extend_from_slice(&value.to_le_bytes());
        }
        list.extend_from_slice(&[0, 2, 0, 0]);
        for value in [1u16, 1, 0] {
            list.extend_from_slice(&value.to_le_bytes());
        }
        list.extend_from_slice(b"unused.png\0");
        section(&mut bytes, "", &list);
        let archive = archive(&bytes).unwrap();
        assert_eq!(archive.files[0].0, "unused.png");
        assert_eq!(archive.lists[0].version, 2);
        assert_eq!(archive.lists[0].objects[0].id_and_kind, 3);
        assert_eq!(archive.lists[0].objects[0].x, 123);
        assert_eq!(archive.lists[0].objects[0].y, 456);
    }

    #[test]
    fn imports_cntrtimer() {
        let i = import(CNTRTIMER).unwrap();
        assert_eq!(i.pack.objects.len(), 88); // 61 digits+colon, 24 chevrons, 3 words
        assert_eq!(i.map_objects_skipped, 0);
        assert_eq!(i.files.len(), 26);
        assert!(i
            .files
            .iter()
            .all(|(n, b)| n.ends_with(".png") && b.starts_with(b"\x89PNG")));
        let p = &i.pack;
        assert_eq!(
            line(p, 10000),
            "10000 0w.png centre -68 energy 4 1 1 100 5 0"
        );
        let x = |id: u16| p.objects.iter().find(|o| o.id == id).unwrap();
        assert_eq!((x(10060).picture.as_str(), x(10060).x), ("colonw.png", -12));
        assert_eq!(x(10040).x, -26);
        assert_eq!(x(10050).x, 2);
        assert_eq!(
            (x(10100).picture.as_str(), x(10100).x),
            ("arrowlr.png", -96)
        );
        assert_eq!((x(10103).picture.as_str(), x(10103).x), ("arrowrr.png", 72));
        assert_eq!(
            (x(10104).picture.as_str(), x(10104).frames_x),
            ("arrowalr.png", 2)
        );
        assert_eq!(
            (x(10200).picture.as_str(), x(10200).x),
            ("arrowlb.png", -96)
        );
        assert_eq!(
            (x(10300).picture.as_str(), x(10300).x),
            ("arrowly.png", -96)
        );
        assert_eq!(
            line(p, 10500),
            "10500 victory_new.png centre -96 energy 4 1 1 100 5 50"
        );
        assert_eq!(
            line(p, 10501),
            "10501 defeat_new.png centre -81 energy 4 1 1 100 5 50"
        );
        assert_eq!(
            line(p, 10503),
            "10503 startingsoon.png centre -90 energy 4 1 1 100 5 30"
        );
        assert!(import(b"junk").is_err());
        assert!(import(&CNTRTIMER[..200]).is_err());
    }

    /// The built-in Trench Wars pack is exactly this import.
    #[test]
    fn builtin_trench_pack_is_the_import() {
        let i = import(CNTRTIMER).unwrap();
        let committed = include_str!("../../../assets/packs/trench/pack.txt");
        assert_eq!(committed, modes::pack::write_pack(&i.pack));
    }

    /// Writes `assets/packs/trench/` from the `.lvz` (run by hand:
    /// `cargo test -p client write_trench_pack -- --ignored`).
    #[test]
    #[ignore]
    fn write_trench_pack() {
        let i = import(CNTRTIMER).unwrap();
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/packs/trench");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pack.txt"), modes::pack::write_pack(&i.pack)).unwrap();
        for (name, bytes) in &i.files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
}
