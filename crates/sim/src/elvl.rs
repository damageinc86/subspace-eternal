//! The extended map data (eLVL) a `.lvl` file may carry: map attributes,
//! regions and the map editor's own chunks (DCME), read as ASSS
//! `core/mapdata.c` and DCME `classes/eLVLdata.cls` read them.

/// One chunk as stored: its 4-letter type and its bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawChunk {
    pub kind: [u8; 4],
    pub data: Vec<u8>,
}

/// Tiles `x0..=x1` of row `y` belong to a region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    pub y: u16,
    pub x0: u16,
    pub x1: u16,
}

/// A region's auto-warp (`rAWP`): where entering it sends a ship, in
/// tiles; a negative coordinate keeps the ship's own. With an arena name,
/// the ship goes to that arena.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoWarp {
    pub x: i16,
    pub y: i16,
    pub arena: Option<String>,
}

/// A DCME bookmark (`DCBM`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bookmark {
    pub slot: u8,
    pub x: u16,
    pub y: u16,
}

/// A named group of tiles (`REGN`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region {
    pub name: String,
    /// Sorted by row, then column.
    pub spans: Vec<Span>,
    /// The map editor's colour for it (`rCOL`).
    pub color: Option<[u8; 3]>,
    /// `rBSE`: a base in a flag game (ASSS never acts on it).
    pub is_base: bool,
    /// `rNAW`: ships inside can't antiwarp others.
    pub no_antiwarp: bool,
    /// `rNWP`: weapons fired inside hit nobody.
    pub no_weapons: bool,
    /// `rNFL`: no flag drops (ASSS never acts on it).
    pub no_flag_drops: bool,
    /// `rNRA`: ships inside aren't stopped by others' antiwarp.
    pub no_recv_antiwarp: bool,
    /// `rNRW`: ships inside can't be hit by weapons fired while they are.
    pub no_recv_weapons: bool,
    pub autowarp: Option<AutoWarp>,
    /// `rPYC`: ASSS Python code; kept, never run.
    pub code: Option<String>,
    /// Sub-chunks of other kinds, kept as they are.
    pub chunks: Vec<RawChunk>,
}

impl Region {
    /// Number of tiles in the region.
    pub fn tile_count(&self) -> usize {
        self.spans.iter().map(|s| (s.x1 - s.x0) as usize + 1).sum()
    }

    /// Whether tile `(x, y)` is in the region.
    pub fn contains(&self, x: i64, y: i64) -> bool {
        if !(0..1024).contains(&x) || !(0..1024).contains(&y) {
            return false;
        }
        let (x, y) = (x as u16, y as u16);
        // The last span starting at or before (y, x).
        let i = self.spans.partition_point(|s| (s.y, s.x0) <= (y, x));
        i > 0 && {
            let s = self.spans[i - 1];
            s.y == y && x <= s.x1
        }
    }

    /// A rectangle region `x0..=x1` by `y0..=y1` with no settings.
    pub fn rect(name: &str, x0: u16, y0: u16, x1: u16, y1: u16) -> Region {
        Region {
            name: name.to_owned(),
            spans: (y0..=y1).map(|y| Span { y, x0, x1 }).collect(),
            ..Region::default()
        }
    }
}

/// Everything in a map's eLVL section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Elvl {
    /// Every map-level chunk, in file order (regions and DCME chunks too).
    pub chunks: Vec<RawChunk>,
    /// `ATTR` key/value pairs.
    pub attrs: Vec<(String, String)>,
    pub regions: Vec<Region>,
    /// `DCWT` wall-tile sets.
    pub wall_tiles: Vec<[u8; 16]>,
    /// `DCTT` (character, tile) pairs.
    pub text_tiles: Vec<(u8, u8)>,
    pub bookmarks: Vec<Bookmark>,
    /// `DCLV` LVZ file names linked to the map.
    pub lvz: Vec<String>,
    /// `DCID`: DCME's map ID.
    pub dcme_id: Option<String>,
    /// `TILE` chunks: more 4-byte tile records, read like the map's own.
    pub tiles: Vec<u8>,
    /// What couldn't be read (the rest is kept).
    pub problems: Vec<String>,
}

impl Elvl {
    /// Read the eLVL section of a whole `.lvl` file. A map without one, or
    /// one that isn't valid, gives an empty `Elvl`; parts that can't be
    /// read go into `problems`.
    pub fn parse(lvl: &[u8]) -> Elvl {
        let mut e = Elvl::default();
        // ASSS: a bitmap whose reserved field points at an "elvl" header
        // whose size fits in the file.
        if lvl.len() < 14 || !lvl.starts_with(b"BM") {
            return e;
        }
        let at = u32_at(lvl, 6).unwrap_or(0) as usize;
        if at == 0 || lvl.len() < at.saturating_add(12) || &lvl[at..at + 4] != b"elvl" {
            return e;
        }
        let total = u32_at(lvl, at + 4).unwrap_or(0) as usize;
        if total < 12 || lvl.len() < at.saturating_add(total) {
            return e;
        }
        let (chunks, problem) = read_chunks(&lvl[at + 12..at + total], true);
        if let Some(p) = problem {
            e.problems.push(format!("map data: {p}"));
        }
        for c in chunks {
            e.take(&c);
            e.chunks.push(c);
        }
        e
    }

    /// Turn one map chunk into the fields it fills.
    fn take(&mut self, c: &RawChunk) {
        let text = |d: &[u8]| {
            let end = d.iter().position(|&b| b == 0).unwrap_or(d.len());
            String::from_utf8_lossy(&d[..end]).into_owned()
        };
        match &c.kind {
            b"ATTR" => {
                let t = text(&c.data);
                match t.split_once('=') {
                    Some((k, v)) => self.attrs.push((k.to_owned(), v.to_owned())),
                    None => self.problems.push(format!("ATTR without '=': {t}")),
                }
            }
            b"REGN" => {
                if let Some(r) = self.region(&c.data) {
                    self.regions.push(r);
                }
            }
            b"TILE" => self.tiles.extend_from_slice(&c.data),
            b"DCID" => self.dcme_id = Some(text(&c.data)),
            b"DCWT" => match <[u8; 16]>::try_from(&c.data[..]) {
                Ok(set) => self.wall_tiles.push(set),
                Err(_) => self
                    .problems
                    .push(format!("DCWT of {} bytes (16 expected)", c.data.len())),
            },
            b"DCTT" => {
                for p in c.data.as_chunks::<2>().0 {
                    self.text_tiles.push((p[0], p[1]));
                }
            }
            b"DCBM" => {
                for b in c.data.as_chunks::<4>().0 {
                    self.bookmarks.push(Bookmark {
                        slot: b[3],
                        x: b[0] as u16 + 256 * (b[1] % 16) as u16,
                        y: (b[1] / 16) as u16 + 16 * b[2] as u16,
                    });
                }
            }
            // DCME: 16 header bytes, then the name; the old layout (first
            // u32 not 0) also counted 16 bytes too many (cut off by the chunk
            // reader, see `read_chunks`).
            b"DCLV" if c.data.len() > 16 => self.lvz.push(text(&c.data[16..])),
            _ => {}
        }
    }

    /// A region from its sub-chunks; `None` (and a problem) if it has no
    /// name, as ASSS drops those.
    fn region(&mut self, data: &[u8]) -> Option<Region> {
        let (chunks, problem) = read_chunks(data, false);
        let mut r = Region::default();
        let mut named = false;
        let mut problems = Vec::new();
        if let Some(p) = problem {
            problems.push(p);
        }
        let text = |d: &[u8]| {
            let end = d.iter().position(|&b| b == 0).unwrap_or(d.len());
            String::from_utf8_lossy(&d[..end]).into_owned()
        };
        for c in chunks {
            match &c.kind {
                b"rNAM" => {
                    if !named {
                        r.name = text(&c.data);
                        named = true;
                    }
                }
                b"rTIL" => match decode_rtil(&c.data) {
                    Ok(s) => r.spans = s,
                    Err(e) => problems.push(format!("tiles: {e}")),
                },
                b"rCOL" if c.data.len() >= 3 => r.color = Some([c.data[0], c.data[1], c.data[2]]),
                b"rBSE" => r.is_base = true,
                b"rNAW" => r.no_antiwarp = true,
                b"rNWP" => r.no_weapons = true,
                b"rNFL" => r.no_flag_drops = true,
                b"rNRA" => r.no_recv_antiwarp = true,
                b"rNRW" => r.no_recv_weapons = true,
                b"rAWP" if c.data.len() >= 4 => {
                    let x = i16::from_le_bytes([c.data[0], c.data[1]]);
                    let y = i16::from_le_bytes([c.data[2], c.data[3]]);
                    let name = text(&c.data[4..c.data.len().min(20)]);
                    r.autowarp = Some(AutoWarp {
                        x,
                        y,
                        arena: (!name.is_empty()).then_some(name),
                    });
                }
                b"rPYC" => r.code = Some(text(&c.data)),
                _ => r.chunks.push(c),
            }
        }
        let label = if named {
            r.name.clone()
        } else {
            "(no name)".into()
        };
        for p in problems {
            self.problems.push(format!("region {label}: {p}"));
        }
        if !named {
            self.problems
                .push("a region without a name was left out".to_owned());
            return None;
        }
        Some(r)
    }

    /// The regions containing tile `(x, y)`, as indices, ascending.
    pub fn regions_at(&self, x: i64, y: i64) -> Vec<u16> {
        (0..self.regions.len())
            .filter(|&i| self.regions[i].contains(x, y))
            .map(|i| i as u16)
            .collect()
    }

    /// The first region with this name, ignoring ASCII case (as ASSS).
    pub fn region_named(&self, name: &str) -> Option<u16> {
        self.regions
            .iter()
            .position(|r| r.name.eq_ignore_ascii_case(name))
            .map(|i| i as u16)
    }

    /// One line for the session log: chunk counts by type, regions,
    /// problems.
    pub fn summary(&self) -> String {
        if self.chunks.is_empty() && self.problems.is_empty() {
            return "none".to_owned();
        }
        let mut counts: Vec<(String, usize)> = Vec::new();
        for c in &self.chunks {
            let k = String::from_utf8_lossy(&c.kind).into_owned();
            match counts.iter_mut().find(|(n, _)| *n == k) {
                Some((_, n)) => *n += 1,
                None => counts.push((k, 1)),
            }
        }
        let list: Vec<String> = counts.iter().map(|(k, n)| format!("{k} x{n}")).collect();
        format!(
            "{} ({} regions, {} problems)",
            list.join(", "),
            self.regions.len(),
            self.problems.len()
        )
    }
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Read chunks (type, size, data, padding to 4) until the data runs out.
/// Returns what was read and, if it stopped early, why. `map` chunks
/// handle DCME's old `DCLV` layout, whose size counted 16 bytes too many.
fn read_chunks(mut d: &[u8], map: bool) -> (Vec<RawChunk>, Option<String>) {
    let mut out = Vec::new();
    while d.len() >= 8 {
        let kind = [d[0], d[1], d[2], d[3]];
        let mut size = u32_at(d, 4).unwrap_or(0) as usize;
        if map && &kind == b"DCLV" && size >= 32 && u32_at(d, 8) != Some(0) {
            size -= 16;
        }
        if size > d.len() - 8 {
            let k = String::from_utf8_lossy(&kind).into_owned();
            return (
                out,
                Some(format!("chunk {k} of {size} bytes runs past the end")),
            );
        }
        out.push(RawChunk {
            kind,
            data: d[8..8 + size].to_vec(),
        });
        let next = (8 + size + 3) & !3;
        d = &d[next.min(d.len())..];
    }
    (out, None)
}

/// Decode a region's `rTIL` tiles (ASSS `read_rle_tile_data`): spans
/// sorted by row, then column.
pub fn decode_rtil(data: &[u8]) -> Result<Vec<Span>, String> {
    let (mut cx, mut cy) = (0usize, 0usize);
    let mut spans: Vec<Span> = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if cx > 1023 || cy > 1023 {
            return Err(format!("runs past the map at byte {i}"));
        }
        let b = data[i];
        i += 1;
        let op = b >> 6;
        let mut n = (b & 31) as usize + 1;
        if b & 32 != 0 {
            let Some(&lo) = data.get(i) else {
                return Err("ends inside a code".into());
            };
            i += 1;
            n = (((b & 31) as usize) << 8) + lo as usize + 1;
        }
        match op {
            0 => cx += n,
            1 => {
                if cx + n > 1024 {
                    return Err(format!("row {cy} runs past column 1023"));
                }
                let s = Span {
                    y: cy as u16,
                    x0: cx as u16,
                    x1: (cx + n - 1) as u16,
                };
                spans.push(s);
                cx += n;
            }
            2 => {
                if cx != 0 {
                    return Err(format!("empty rows in the middle of row {cy}"));
                }
                cy += n;
            }
            _ => {
                if cx != 0 || cy == 0 {
                    return Err(format!("row repeat at row {cy}"));
                }
                if cy + n > 1024 {
                    return Err("rows run past the map".into());
                }
                let prev: Vec<Span> = spans
                    .iter()
                    .filter(|s| s.y as usize == cy - 1)
                    .copied()
                    .collect();
                for y in cy..cy + n {
                    spans.extend(prev.iter().map(|s| Span { y: y as u16, ..*s }));
                }
                cy += n;
            }
        }
        if cx > 1024 {
            return Err(format!("row {cy} runs past column 1023"));
        }
        if cx == 1024 {
            cx = 0;
            cy += 1;
        }
    }
    if cx != 0 || cy != 1024 {
        return Err(format!(
            "ends at row {cy}, column {cx} (not the end of the map)"
        ));
    }
    spans.sort();
    Ok(spans)
}

/// A test `.lvl` with an eLVL section holding `chunks` (type, data), and
/// `body` tile records after the bitmap.
#[cfg(test)]
pub(crate) fn lvl_with_chunks(chunks: &[(&[u8; 4], Vec<u8>)], body: &[u8]) -> Vec<u8> {
    let mut e = Vec::new();
    for (kind, data) in chunks {
        e.extend_from_slice(*kind);
        e.extend_from_slice(&(data.len() as u32).to_le_bytes());
        e.extend_from_slice(data);
        while e.len() % 4 != 0 {
            e.push(0);
        }
    }
    let header = 14 + 40; // bitmap file header + info header
    let total = (12 + e.len()) as u32;
    let fsize = header + total as usize;
    let mut out = Vec::new();
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(fsize as u32).to_le_bytes());
    out.extend_from_slice(&(header as u32).to_le_bytes()); // res1: eLVL offset
    out.extend_from_slice(&(header as u32).to_le_bytes()); // pixel data offset
    out.resize(header, 0);
    out.extend_from_slice(b"elvl");
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&e);
    out.extend_from_slice(body);
    out
}

/// A sub-chunk list as region data.
#[cfg(test)]
pub(crate) fn sub_chunks(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut e = Vec::new();
    for (kind, data) in chunks {
        e.extend_from_slice(*kind);
        e.extend_from_slice(&(data.len() as u32).to_le_bytes());
        e.extend_from_slice(data);
        while e.len() % 4 != 0 {
            e.push(0);
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    const BDEG: &[u8] = include_bytes!("../../../testdata/bdeg/bdeg.lvl");
    const TRENCH: &[u8] = include_bytes!("../../../assets/maps/trench.lvl");

    #[test]
    fn bdeg_regions() {
        let e = Elvl::parse(BDEG);
        assert!(e.problems.is_empty(), "{:?}", e.problems);
        assert_eq!(e.regions.len(), 98);
        let at = |n: &str| &e.regions[e.region_named(n).unwrap() as usize];
        assert_eq!(
            at("EG1_0").spans,
            vec![Span {
                y: 42,
                x0: 128,
                x1: 128
            }]
        );
        assert_eq!(
            at("eg1_1").spans,
            vec![Span {
                y: 83,
                x0: 107,
                x1: 107
            }]
        );
        assert_eq!(
            at("EG48_0").spans,
            vec![Span {
                y: 959,
                x0: 231,
                x1: 231
            }]
        );
        assert_eq!(
            at("EG48_1").spans,
            vec![Span {
                y: 959,
                x0: 298,
                x1: 298
            }]
        );
        assert_eq!(at("STYLE_BDEG").tile_count(), 0);
        assert_eq!(
            at("SKIP_EG25_EG26_EG27_EG28_EG29_EG30_EG31_EG32_EG33_EG41").tile_count(),
            0
        );
        assert_eq!(e.wall_tiles.len(), 5);
        assert_eq!(e.dcme_id.as_deref(), Some("B9D65552"));
        assert_eq!(
            e.regions_at(128, 42),
            vec![e.region_named("EG1_0").unwrap()]
        );
        assert!(e.regions_at(129, 42).is_empty());
        assert!(at("EG1_0").color.is_some());
        assert!(e.summary().contains("98 regions"), "{}", e.summary());
    }

    #[test]
    fn trench_has_only_dcme_chunks() {
        let e = Elvl::parse(TRENCH);
        assert!(e.regions.is_empty() && e.tiles.is_empty() && e.problems.is_empty());
        assert!(!e.chunks.is_empty());
        assert!(e
            .chunks
            .iter()
            .all(|c| &c.kind == b"DCID" || &c.kind == b"DCWT"));
    }

    #[test]
    fn plain_maps_have_no_elvl() {
        let e = Elvl::parse(include_bytes!("../../../testdata/svs/svs.lvl"));
        assert_eq!(e, Elvl::default());
    }

    #[test]
    fn rle_codes() {
        // 2 empty, 3 present, then 1019 empty (two-byte form) ends row 0;
        // row 0 repeated twice; 1020 empty rows; 1 empty row.
        let mut d = vec![0x01, 0x42, 0x23, 0xFA];
        d.extend([0xC1, 0xA3, 0xFB, 0x80]);
        let s = decode_rtil(&d).unwrap();
        assert_eq!(
            s,
            vec![
                Span { y: 0, x0: 2, x1: 4 },
                Span { y: 1, x0: 2, x1: 4 },
                Span { y: 2, x0: 2, x1: 4 },
            ]
        );
        assert!(decode_rtil(&[0xC0]).is_err(), "repeat on row 0");
        assert!(
            decode_rtil(&[0x5F, 0x7F, 0xFF]).is_err(),
            "runs past column 1023"
        );
        assert!(decode_rtil(&[0x80]).is_err(), "stops before row 1024");
    }

    #[test]
    fn region_contains() {
        let r = Region::rect("A", 10, 5, 12, 6);
        assert_eq!(r.tile_count(), 6);
        assert!(r.contains(10, 5) && r.contains(12, 6));
        assert!(!r.contains(9, 5) && !r.contains(13, 6) && !r.contains(10, 7));
        assert!(!r.contains(-1, 5));
    }

    fn rtil_rect() -> Vec<u8> {
        // rows 0-4 empty (0x84), row 5: 10 empty (0x09), 2 present (0x41),
        // 1012 empty (0x23 0xF3); rows 6..1023 empty: 1018 rows (0xA3 0xF9).
        vec![0x84, 0x09, 0x41, 0x23, 0xF3, 0xA3, 0xF9]
    }

    fn hand_made_lvl() -> Vec<u8> {
        let mut awp = Vec::new();
        awp.extend_from_slice(&(-1i16).to_le_bytes());
        awp.extend_from_slice(&300i16.to_le_bytes());
        let mut name = b"duel".to_vec();
        name.resize(16, 0);
        awp.extend_from_slice(&name);
        let regn = sub_chunks(&[
            (b"rNAM", b"A".to_vec()),
            (b"rTIL", rtil_rect()),
            (b"rNAW", vec![]),
            (b"rNWP", vec![]),
            (b"rNRA", vec![]),
            (b"rNRW", vec![]),
            (b"rBSE", vec![]),
            (b"rNFL", vec![]),
            (b"rAWP", awp),
            (b"rPYC", b"print 1".to_vec()),
            (b"rCOL", vec![1, 2, 3, 0]),
            (b"rZZZ", vec![1, 2, 3]),
        ]);
        let mut lv = vec![0u8; 16];
        lv.extend_from_slice(b"pics.lvz");
        lvl_with_chunks(
            &[
                (b"ATTR", b"NAME=Test".to_vec()),
                (b"REGN", regn),
                (
                    b"DCBM",
                    vec![
                        (700 % 256) as u8,
                        (700 / 256) as u8 | ((900 % 16) << 4) as u8,
                        (900 / 16) as u8,
                        3,
                    ],
                ),
                (b"DCTT", vec![b'A', 7, b'B', 8]),
                (b"DCLV", lv),
                (b"XXXX", vec![9]),
            ],
            &[],
        )
    }

    #[test]
    fn region_flags_and_unknown_chunks_kept() {
        let e = Elvl::parse(&hand_made_lvl());
        assert!(e.problems.is_empty(), "{:?}", e.problems);
        let r = &e.regions[0];
        assert_eq!(r.name, "A");
        assert_eq!(
            r.spans,
            vec![Span {
                y: 5,
                x0: 10,
                x1: 11
            }]
        );
        assert!(r.no_antiwarp && r.no_weapons && r.no_recv_antiwarp && r.no_recv_weapons);
        assert!(r.is_base && r.no_flag_drops);
        assert_eq!(
            r.autowarp,
            Some(AutoWarp {
                x: -1,
                y: 300,
                arena: Some("duel".into())
            })
        );
        assert_eq!(r.code.as_deref(), Some("print 1"));
        assert_eq!(r.color, Some([1, 2, 3]));
        assert_eq!(r.chunks.iter().filter(|c| &c.kind == b"rZZZ").count(), 1);
        assert_eq!(e.attrs, vec![("NAME".into(), "Test".into())]);
        assert_eq!(
            e.bookmarks,
            vec![Bookmark {
                slot: 3,
                x: 700,
                y: 900
            }]
        );
        assert_eq!(e.text_tiles, vec![(b'A', 7), (b'B', 8)]);
        assert_eq!(e.lvz, vec!["pics.lvz".to_owned()]);
        assert!(e.chunks.iter().any(|c| &c.kind == b"XXXX"));
        assert_eq!(e.chunks.len(), 6);
    }

    #[test]
    fn autowarp_without_arena() {
        let mut awp = Vec::new();
        awp.extend_from_slice(&5i16.to_le_bytes());
        awp.extend_from_slice(&6i16.to_le_bytes());
        let regn = sub_chunks(&[(b"rNAM", b"W".to_vec()), (b"rAWP", awp)]);
        let e = Elvl::parse(&lvl_with_chunks(&[(b"REGN", regn)], &[]));
        assert_eq!(
            e.regions[0].autowarp,
            Some(AutoWarp {
                x: 5,
                y: 6,
                arena: None
            })
        );
    }

    #[test]
    fn broken_sections_are_problems_not_panics() {
        // A chunk claiming more bytes than the section has.
        let mut bytes = lvl_with_chunks(&[(b"ATTR", b"A=B".to_vec())], &[]);
        let at = 14 + 40 + 12 + 4;
        bytes[at..at + 4].copy_from_slice(&10_000u32.to_le_bytes());
        let e = Elvl::parse(&bytes);
        assert!(!e.problems.is_empty());
        assert!(e.attrs.is_empty());
        // A region with bad tiles keeps its name, loses its tiles.
        let regn = sub_chunks(&[(b"rNAM", b"B".to_vec()), (b"rTIL", vec![0xC0])]);
        let e = Elvl::parse(&lvl_with_chunks(&[(b"REGN", regn)], &[]));
        assert_eq!(e.regions[0].name, "B");
        assert_eq!(e.regions[0].tile_count(), 0);
        assert_eq!(e.problems.len(), 1);
        // A region without a name is dropped.
        let regn = sub_chunks(&[(b"rNWP", vec![])]);
        let e = Elvl::parse(&lvl_with_chunks(&[(b"REGN", regn)], &[]));
        assert!(e.regions.is_empty());
        assert_eq!(e.problems.len(), 1);
        // Truncated files never panic.
        let full = hand_made_lvl();
        for n in 0..full.len() {
            let _ = Elvl::parse(&full[..n]);
        }
    }

    #[test]
    fn tile_chunks_are_kept_for_the_map() {
        let rec = (5u32 | (6 << 12) | (1 << 24)).to_le_bytes().to_vec();
        let e = Elvl::parse(&lvl_with_chunks(&[(b"TILE", rec.clone())], &[]));
        assert_eq!(e.tiles, rec);
    }
}
