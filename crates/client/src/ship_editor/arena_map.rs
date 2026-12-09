//! The ship settings editor's preview arena: a closed walled box in the
//! middle of the map, with a few pillars, a row along the top wall where the
//! target ships stand, and the user's spawn in the middle.
//!
//! Shipped as `assets/maps/editor-preview.lvl`, made from [`build`] by the
//! ignored test `write_preview_map` (run it after changing the layout):
//! `cargo test -p client write_preview_map -- --ignored`.

#[cfg(test)]
use sim::map::TileMap;

pub const BYTES: &[u8] = include_bytes!("../../../../assets/maps/editor-preview.lvl");

/// The user's spawn tile.
/// 16 tiles below the targets' row, so both fit on a 720-pixel screen.
pub const SPAWN: (i64, i64) = (512, 514);

/// Facing straight down, toward [`SPAWN`] (direction 20 of 40).
pub const TARGET_ROTATION: i64 = 20_000;

/// The wall tile.
#[cfg(test)]
const WALL: u8 = 1;

/// The arena: walls on rows 494 and 529 (x 488-535) and columns 488 and
/// 535 (y 494-529); 2x2 pillars at (499, 513) and (523, 513); a 6-tile wall
/// at (509-514, 508) between the targets and the spawn.
#[cfg(test)]
pub fn build() -> TileMap {
    let mut m = TileMap::empty();
    for x in 488..=535 {
        m.set(x, 494, WALL);
        m.set(x, 529, WALL);
    }
    for y in 494..=529 {
        m.set(488, y, WALL);
        m.set(535, y, WALL);
    }
    for (px, py) in [(499, 513), (523, 513)] {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            m.set(px + dx, py + dy, WALL);
        }
    }
    for x in 509..=514 {
        m.set(x, 508, WALL);
    }
    m
}

/// Where `count` targets stand: along row 498, 5 tiles apart (room for
/// their name tags), centred on x 512.
pub fn target_spots(count: usize) -> Vec<(i64, i64)> {
    let n = count as i64;
    (0..n)
        .map(|i| (512 + (5 * (2 * i - (n - 1))).div_euclid(2), 498))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empty tiles reachable from `from` (4-way), or `None` if the fill
    /// leaves the arena's walls.
    fn reach(m: &TileMap, from: (i64, i64)) -> Option<std::collections::HashSet<(i64, i64)>> {
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![from];
        while let Some((x, y)) = stack.pop() {
            if !(488..=535).contains(&x) || !(494..=529).contains(&y) {
                return None;
            }
            if m.get(x, y) != 0 || !seen.insert((x, y)) {
                continue;
            }
            stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
        }
        Some(seen)
    }

    #[test]
    fn preview_map_is_closed() {
        let m = build();
        let inside = reach(&m, SPAWN).expect("the arena is closed");
        assert!(inside.len() > 1000, "room to fly: {}", inside.len());
        for n in 1..=9 {
            let spots = target_spots(n);
            assert_eq!(spots.len(), n);
            for s in spots {
                assert!(inside.contains(&s), "{n} targets: {s:?} not reachable");
            }
        }
        assert_eq!(m.get(488, 500), 1);
        assert_eq!(m.get(499, 513), 1, "pillar");
    }

    #[test]
    fn target_row() {
        assert_eq!(target_spots(1), vec![(512, 498)]);
        assert_eq!(
            target_spots(8),
            [494, 499, 504, 509, 514, 519, 524, 529].map(|x| (x, 498))
        );
        let nine = target_spots(9);
        assert_eq!((nine[0].0, nine[8].0), (492, 532));
    }

    #[test]
    fn preview_map_asset_is_current() {
        assert!(BYTES == build().to_lvl(), "run write_preview_map");
        assert!(TileMap::from_lvl(BYTES).unwrap() == build());
    }

    #[test]
    #[ignore]
    fn write_preview_map() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/maps/editor-preview.lvl"
        );
        std::fs::write(path, build().to_lvl()).unwrap();
    }
}
