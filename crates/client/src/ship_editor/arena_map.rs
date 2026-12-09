//! The ship settings editor's preview arena: a large closed box in the
//! middle of the map drawn with the owner's jav league tileset, a few
//! pillars, a row along the top wall where the target ships stand, and the
//! user's spawn below them.
//!
//! Shipped as `assets/maps/editor-preview.lvl`, made from [`build`] by the
//! ignored test `write_preview_map` (run it after changing the layout):
//! `cargo test -p client write_preview_map -- --ignored`.

#[cfg(test)]
use sim::map::TileMap;

pub const BYTES: &[u8] = include_bytes!("../../../../assets/maps/editor-preview.lvl");

/// The map's tileset (the owner's jav league tiles, 2026-12-08), put in
/// front of the tile records as in any `.lvl` with its own tiles.
#[cfg(test)]
const TILESET: &[u8] = include_bytes!("../../../../assets/maps/editor-preview-tiles.bmp");

/// The user's spawn tile: 16 below the targets' row, so both fit on a
/// 720-pixel screen; the open floor below is for flying flat out.
pub const SPAWN: (i64, i64) = (512, 500);

/// Facing straight down, toward [`SPAWN`] (direction 20 of 40).
pub const TARGET_ROTATION: i64 = 20_000;

/// The targets' row, 4 tiles under the top wall.
const TARGET_ROW: i64 = 484;

/// The tileset's pipe pieces: corners, top/bottom, sides.
#[cfg(test)]
const PIPE: [u8; 6] = [121, 122, 140, 141, 117, 81];

/// A closed box of pipe from `(x0, y0)` to `(x1, y1)` (inclusive).
#[cfg(test)]
fn pipe_box(m: &mut TileMap, (x0, y0): (i64, i64), (x1, y1): (i64, i64)) {
    let [tl, tr, bl, br, across, down] = PIPE;
    for x in x0 + 1..x1 {
        m.set(x, y0, across);
        m.set(x, y1, across);
    }
    for y in y0 + 1..y1 {
        m.set(x0, y, down);
        m.set(x1, y, down);
    }
    m.set(x0, y0, tl);
    m.set(x1, y0, tr);
    m.set(x0, y1, bl);
    m.set(x1, y1, br);
}

/// The arena (owner, 2026-12-08: larger, to feel top speed): a 100 x 70
/// tile box (x 462-561, y 480-549); four 2x2 pillars and a 12 x 2 bar in
/// the lower half, clear of the line from the spawn to the targets.
#[cfg(test)]
pub fn build() -> TileMap {
    let mut m = TileMap::empty();
    pipe_box(&mut m, (462, 480), (561, 549));
    for (x, y) in [(480, 512), (542, 512), (480, 532), (542, 532)] {
        pipe_box(&mut m, (x, y), (x + 1, y + 1));
    }
    pipe_box(&mut m, (506, 524), (517, 525));
    m
}

/// Where `count` targets stand: along the top wall, 10 tiles apart,
/// centred on x 512.
pub fn target_spots(count: usize) -> Vec<(i64, i64)> {
    let n = count as i64;
    (0..n)
        .map(|i| (512 + (10 * (2 * i - (n - 1))).div_euclid(2), TARGET_ROW))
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
            if !(462..=561).contains(&x) || !(480..=549).contains(&y) {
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
    fn preview_map_is_closed_and_roomy() {
        let m = build();
        let inside = reach(&m, SPAWN).expect("the arena is closed");
        assert!(inside.len() > 6000, "room to fly: {}", inside.len());
        for n in 1..=9 {
            let spots = target_spots(n);
            assert_eq!(spots.len(), n);
            for s in spots {
                assert!(inside.contains(&s), "{n} targets: {s:?} not reachable");
            }
        }
    }

    #[test]
    fn walls_use_the_tileset_pieces() {
        let m = build();
        // Corners, edges (owner's jav league tileset).
        assert_eq!(m.get(462, 480), 121);
        assert_eq!(m.get(561, 480), 122);
        assert_eq!(m.get(462, 549), 140);
        assert_eq!(m.get(561, 549), 141);
        assert_eq!(m.get(500, 480), 117);
        assert_eq!(m.get(500, 549), 117);
        assert_eq!(m.get(462, 510), 81);
        assert_eq!(m.get(561, 510), 81);
        // A 2x2 pillar is a small closed square.
        assert_eq!(
            [
                m.get(480, 512),
                m.get(481, 512),
                m.get(480, 513),
                m.get(481, 513)
            ],
            [121, 122, 140, 141]
        );
    }

    #[test]
    fn nothing_between_spawn_and_targets() {
        let m = build();
        for y in 484..=SPAWN.1 {
            for x in 470..=554 {
                assert_eq!(m.get(x, y), 0, "{x},{y} blocks shots at the targets");
            }
        }
    }

    #[test]
    fn target_row() {
        assert_eq!(target_spots(1), vec![(512, 484)]);
        assert_eq!(
            target_spots(8),
            [477, 487, 497, 507, 517, 527, 537, 547].map(|x| (x, 484))
        );
        let nine = target_spots(9);
        assert_eq!((nine[0].0, nine[8].0), (472, 552));
        assert_eq!(SPAWN, (512, 500));
    }

    #[test]
    fn preview_map_asset_is_current() {
        let expected = [TILESET, &build().to_lvl()[..]].concat();
        assert!(BYTES == expected.as_slice(), "run write_preview_map");
        assert!(TileMap::from_lvl(BYTES).unwrap() == build());
    }

    #[test]
    fn preview_map_carries_its_tileset() {
        let t = crate::art::tileset_from_lvl(BYTES).expect("the map's own tileset");
        assert_eq!((t.width, t.height), (304, 160));
    }

    #[test]
    #[ignore]
    fn write_preview_map() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/maps/editor-preview.lvl"
        );
        std::fs::write(path, [TILESET, &build().to_lvl()[..]].concat()).unwrap();
    }
}
