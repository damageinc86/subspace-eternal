//! The ship settings editor's preview arena: a large closed box in the
//! middle of the map, drawn with the owner's jav league tileset, with a few
//! pillars and a bar, a row along the top wall where the target ships stand,
//! and the user's spawn above the bar.
//!
//! The map is the owner's own file, `assets/maps/editor-preview.lvl`
//! (edited in a map editor, 2026-12-08); the tests below check what the
//! editor relies on: a closed box, the target row and the spawn reachable,
//! clear shots from the spawn to every target, and the tileset inside.

pub const BYTES: &[u8] = include_bytes!("../../../../assets/maps/editor-preview.lvl");

/// The user's spawn tile: over the middle of the bar (rows 517-518), one
/// tile above it (owner, 2026-12-08).
pub const SPAWN: (i64, i64) = (512, 515);

/// Facing straight down, toward [`SPAWN`] (direction 20 of 40).
pub const TARGET_ROTATION: i64 = 20_000;

/// The targets' row, 4 tiles under the top wall.
const TARGET_ROW: i64 = 484;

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
    use sim::map::TileMap;

    fn map() -> TileMap {
        TileMap::from_lvl(BYTES).unwrap()
    }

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
        let m = map();
        let inside = reach(&m, SPAWN).expect("the arena is closed");
        assert!(inside.len() > 6000, "room to fly: {}", inside.len());
        for n in 1..=9 {
            for s in target_spots(n) {
                assert!(inside.contains(&s), "{n} targets: {s:?} not reachable");
            }
        }
    }

    #[test]
    fn walls_use_the_tileset_pieces() {
        let m = map();
        assert_eq!(m.get(462, 480), 121);
        assert_eq!(m.get(561, 480), 122);
        assert_eq!(m.get(462, 549), 140);
        assert_eq!(m.get(561, 549), 141);
        assert_eq!(m.get(500, 480), 117);
        assert_eq!(m.get(462, 510), 81);
    }

    #[test]
    fn spawn_sits_just_above_the_bar() {
        // Owner's map (2026-12-08): the bar moved up to rows 517-518; the
        // spawn is over its middle with a tile to spare.
        let m = map();
        assert_eq!(m.get(506, 517), 121);
        assert_eq!(m.get(517, 518), 141);
        assert_eq!(SPAWN, (512, 515));
        assert_eq!(m.get(SPAWN.0, SPAWN.1), 0);
        assert_eq!(m.get(SPAWN.0, SPAWN.1 + 1), 0);
    }

    #[test]
    fn clear_shots_from_the_spawn_to_every_target() {
        let m = map();
        let (sx, sy) = (SPAWN.0 as f64, SPAWN.1 as f64);
        for (tx, ty) in target_spots(9) {
            let (dx, dy) = (tx as f64 + 0.5 - sx, ty as f64 + 0.5 - sy);
            for k in 0..=200 {
                let f = k as f64 / 200.0;
                let (x, y) = ((sx + dx * f).floor() as i64, (sy + dy * f).floor() as i64);
                assert_eq!(m.get(x, y), 0, "{x},{y} blocks the shot at {tx},{ty}");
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
    }

    #[test]
    fn preview_map_carries_its_tileset() {
        let t = crate::art::tileset_from_lvl(BYTES).expect("the map's own tileset");
        assert_eq!((t.width, t.height), (304, 160));
    }
}
