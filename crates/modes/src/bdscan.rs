//! Scan a map for Base Duel warp-in/tag points (owner, 2026-12-10): every
//! region whose name ends in `_0` (freq 0) or `_1` (freq 1), the number
//! right before that being the base number. Nothing else counts.

use crate::baseduel::Base;
use sim::elvl::Region;
use sim::map::TileMap;

/// What the scan found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    /// Bases with both tiles, by number.
    pub bases: Vec<Base>,
    /// What was left out or looks wrong, in plain words.
    pub warnings: Vec<String>,
}

/// The region's tile nearest its middle (the mean of its tiles' centres);
/// ties: the upper, then the left one. `None` for a region with no tiles.
pub fn warp_tile(r: &Region) -> Option<(i64, i64)> {
    let n = r.tile_count() as i128;
    if n == 0 {
        return None;
    }
    let tiles = || {
        r.spans
            .iter()
            .flat_map(|s| (s.x0..=s.x1).map(move |x| (x as i128, s.y as i128)))
    };
    let (sx, sy) = tiles().fold((0, 0), |(a, b), (x, y)| (a + x, b + y));
    // Distance to the middle, scaled by n to stay in whole numbers; spans
    // come sorted by row then column, so the first best is the upper left.
    let far = |(x, y): (i128, i128)| (x * n - sx).pow(2) + (y * n - sy).pow(2);
    let mut best: Option<((i128, i128), i128)> = None;
    for t in tiles() {
        let d = far(t);
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((t, d));
        }
    }
    best.map(|((x, y), _)| (x as i64, y as i64))
}

/// A region name's base: (prefix, number, freq), or why it has none.
/// `None` when the name doesn't end in `_0` or `_1` (not ours).
fn base_of(name: &str) -> Option<Result<(String, u32, u16), String>> {
    let freq = match name.get(name.len().saturating_sub(2)..)? {
        "_0" => 0,
        "_1" => 1,
        _ => return None,
    };
    let stem = &name[..name.len() - 2];
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (prefix, number) = stem.split_at(stem.len() - digits);
    match number.parse::<u32>() {
        Ok(n) if digits > 0 => Some(Ok((prefix.to_owned(), n, freq))),
        _ => Some(Err(format!("{name}: no number before _0/_1, ignored"))),
    }
}

/// A base's two warp-in tiles as found so far (freq 0, freq 1).
type Pair = [Option<(i64, i64)>; 2];

/// Scan `map`'s regions for Base Duel bases.
pub fn scan(map: &TileMap) -> Scan {
    use std::collections::BTreeMap;
    let mut out = Scan::default();
    // Base number -> (prefix, freq) -> warp-in tile.
    let mut found: BTreeMap<u32, BTreeMap<String, Pair>> = BTreeMap::new();
    for r in map.regions() {
        let (prefix, number, freq) = match base_of(&r.name) {
            None => continue,
            Some(Err(w)) => {
                out.warnings.push(w);
                continue;
            }
            Some(Ok(b)) => b,
        };
        let Some(tile) = warp_tile(r) else {
            out.warnings.push(format!("{}: no tiles, left out", r.name));
            continue;
        };
        let slot = &mut found.entry(number).or_default().entry(prefix).or_default()[freq as usize];
        slot.get_or_insert(tile);
    }
    for (number, prefixes) in found {
        if prefixes.len() > 1 {
            let names: Vec<&str> = prefixes.keys().map(String::as_str).collect();
            out.warnings.push(format!(
                "base {number}: two regions with this number ({}), both left out",
                names.join(", ")
            ));
            continue;
        }
        let Some((prefix, tiles)) = prefixes.into_iter().next() else {
            continue;
        };
        let [Some(t0), Some(t1)] = tiles else {
            let missing = if tiles[0].is_none() { 0 } else { 1 };
            out.warnings.push(format!(
                "base {number} ({prefix}): no _{missing} region, left out"
            ));
            continue;
        };
        for (f, (x, y)) in [t0, t1].into_iter().enumerate() {
            if map.is_solid(x, y) {
                out.warnings.push(format!(
                    "base {number} freq {f}: warp-in tile ({x}, {y}) is inside a wall"
                ));
            }
        }
        out.bases.push(Base {
            number,
            prefix,
            warp: [t0, t1],
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BDEG: &[u8] = include_bytes!("../../../testdata/bdeg/bdeg.lvl");

    fn map_with(regions: Vec<Region>) -> TileMap {
        let mut m = TileMap::empty();
        m.elvl = std::sync::Arc::new(sim::elvl::Elvl {
            regions,
            ..Default::default()
        });
        m
    }

    fn numbers(s: &Scan) -> Vec<u32> {
        s.bases.iter().map(|b| b.number).collect()
    }

    #[test]
    fn bdeg_has_48_bases() {
        let s = scan(&TileMap::from_lvl(BDEG).unwrap());
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        assert_eq!(numbers(&s), (1..=48).collect::<Vec<_>>());
        assert_eq!(
            s.bases[0],
            Base {
                number: 1,
                prefix: "EG".into(),
                warp: [(128, 42), (107, 83)]
            }
        );
        assert_eq!(s.bases[47].warp, [(231, 959), (298, 959)]);
    }

    #[test]
    fn other_prefixes_and_problems() {
        let one = |n: &str, x: u16, y: u16| Region::rect(n, x, y, x, y);
        let mut m = map_with(vec![
            one("2NR35_0", 10, 10),
            one("2NR35_1", 20, 10),
            one("EG7_0", 30, 30),
            one("XY7_0", 31, 30),
            one("XY7_1", 32, 30),
            one("EG7_1", 33, 30),
            one("LONE3_0", 50, 50),
            Region {
                name: "EMPTY4_0".into(),
                ..Region::default()
            },
            one("EMPTY4_1", 52, 50),
            one("NONUM_1", 54, 50),
            one("SKIP_EG1", 56, 50),
            Region::rect("M9_0", 40, 40, 44, 42),
            one("M9_1", 60, 60),
        ]);
        m.set(60, 60, 1);
        let s = scan(&m);
        assert_eq!(numbers(&s), vec![9, 35]);
        assert_eq!(s.bases[1].prefix, "2NR");
        assert_eq!(s.bases[1].warp, [(10, 10), (20, 10)]);
        assert_eq!(s.bases[0].warp[0], (42, 41));
        let has = |w: &str| s.warnings.iter().any(|x| x == w);
        assert!(
            has("base 7: two regions with this number (EG, XY), both left out"),
            "{:?}",
            s.warnings
        );
        assert!(
            has("base 3 (LONE): no _1 region, left out"),
            "{:?}",
            s.warnings
        );
        assert!(has("EMPTY4_0: no tiles, left out"));
        assert!(has("base 4 (EMPTY): no _0 region, left out"));
        assert!(has("NONUM_1: no number before _0/_1, ignored"));
        assert!(has("base 9 freq 1: warp-in tile (60, 60) is inside a wall"));
        assert!(!s.warnings.iter().any(|w| w.contains("SKIP")));
    }

    #[test]
    fn middle_ties_go_up_then_left() {
        // 2x2 square: middle is between all four; the upper left wins.
        assert_eq!(
            warp_tile(&Region::rect("A", 10, 10, 11, 11)),
            Some((10, 10))
        );
        assert_eq!(warp_tile(&Region::default()), None);
    }
}
