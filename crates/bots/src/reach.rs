//! Which open areas a ship can get between, and straight lines of sight.
//!
//! Tile `(x, y)` stands for a ship centred on that tile's top-left corner,
//! as `sim::spawn::can_fit` does. Doors count as open here (areas are
//! worked out once); each tile also records which door types a ship there
//! would touch, so routes (`crate::path`) follow the doors as they are now.

use sim::map::TileMap;
use sim::spawn::can_fit;

const NONE: u32 = u32::MAX;

/// The connected open areas for one ship radius (flood fill, as zero's
/// region registry does).
pub struct Reach {
    edge: usize,
    radius_px: i64,
    area: Vec<u32>,
    /// Door types (bit n = tile 162 + n) a ship centred here touches.
    doors: Vec<u8>,
}

/// The 8 neighbours of a tile, with the two straight neighbours a
/// diagonal step must also pass (no cutting corners).
pub(crate) const STEPS: [(i32, i32); 8] = [
    (0, -1),
    (1, 0),
    (0, 1),
    (-1, 0),
    (1, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
];

impl Reach {
    /// Find every open area a ship of `radius_px` pixels fits in.
    pub fn build(map: &TileMap, radius_px: i64) -> Reach {
        let edge = map.edge() as usize;
        let mut open = map.clone();
        open.doors_closed = 0;
        let map = &open;
        let mut fits = vec![false; edge * edge];
        for y in 0..edge {
            for x in 0..edge {
                fits[y * edge + x] = can_fit(map, x as u16, y as u16, radius_px);
            }
        }
        // Every centre tile whose ship box (radius around the tile's corner,
        // as `can_fit`) overlaps a door tile.
        let mut doors = vec![0u8; edge * edge];
        let reach_tiles = radius_px / 16 + 2;
        // The same tiles `can_fit` checks for a ship centred on tile c.
        let overlaps =
            |c: i64, t: i64| (c * 16 - radius_px) / 16 <= t && t <= (c * 16 + radius_px) / 16;
        for y in 0..edge as i64 {
            for x in 0..edge as i64 {
                let id = map.get(x, y);
                if !(162..=169).contains(&id) {
                    continue;
                }
                let bit = 1u8 << (id - 162);
                for cy in (y - reach_tiles).max(0)..=(y + reach_tiles).min(edge as i64 - 1) {
                    for cx in (x - reach_tiles).max(0)..=(x + reach_tiles).min(edge as i64 - 1) {
                        if overlaps(cx, x) && overlaps(cy, y) {
                            doors[cy as usize * edge + cx as usize] |= bit;
                        }
                    }
                }
            }
        }
        let mut area = vec![NONE; edge * edge];
        let mut next = 0u32;
        let mut stack = Vec::new();
        for start in 0..edge * edge {
            if !fits[start] || area[start] != NONE {
                continue;
            }
            area[start] = next;
            stack.push(start);
            while let Some(i) = stack.pop() {
                let (x, y) = ((i % edge) as i32, (i / edge) as i32);
                for (dx, dy) in STEPS {
                    let Some(j) = step(&fits, edge, x, y, dx, dy) else {
                        continue;
                    };
                    if area[j] == NONE {
                        area[j] = next;
                        stack.push(j);
                    }
                }
            }
            next += 1;
        }
        Reach {
            edge,
            radius_px,
            area,
            doors,
        }
    }

    /// Door types a ship centred on tile `(x, y)` would touch.
    pub fn doors_at(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.edge || y as usize >= self.edge {
            return 0;
        }
        self.doors[y as usize * self.edge + x as usize]
    }

    /// The ship radius this was built for, in pixels.
    pub fn edge(&self) -> usize {
        self.edge
    }

    pub fn radius_px(&self) -> i64 {
        self.radius_px
    }

    /// The area a ship centred on tile `(x, y)`'s corner is in, or `None`
    /// if it can't be there.
    pub fn area(&self, x: u16, y: u16) -> Option<u32> {
        let (x, y) = (x as usize, y as usize);
        if x >= self.edge || y >= self.edge {
            return None;
        }
        let a = self.area[y * self.edge + x];
        (a != NONE).then_some(a)
    }

    /// Whether a ship can fly from tile `a` to tile `b`.
    pub fn connected(&self, a: (u16, u16), b: (u16, u16)) -> bool {
        matches!((self.area(a.0, a.1), self.area(b.0, b.1)), (Some(p), Some(q)) if p == q)
    }

    /// Whether a ship fits at tile `(x, y)`.
    pub fn fits(&self, x: i32, y: i32) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.edge
            && (y as usize) < self.edge
            && self.area[y as usize * self.edge + x as usize] != NONE
    }
}

/// The tile one step `(dx, dy)` from `(x, y)` if a ship can make that step.
fn step(fits: &[bool], edge: usize, x: i32, y: i32, dx: i32, dy: i32) -> Option<usize> {
    let ok = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && (x as usize) < edge
            && (y as usize) < edge
            && fits[y as usize * edge + x as usize]
    };
    let (nx, ny) = (x + dx, y + dy);
    if !ok(nx, ny) {
        return None;
    }
    if dx != 0 && dy != 0 && !(ok(x + dx, y) && ok(x, y + dy)) {
        return None;
    }
    Some(ny as usize * edge + nx as usize)
}

/// Whether the straight line between two points (in pixels) crosses no
/// solid tile. Checked every 2 pixels.
pub fn line_clear(map: &TileMap, from: (i64, i64), to: (i64, i64)) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let n = (dx.abs().max(dy.abs()) / 2).max(1);
    (0..=n).all(|k| {
        let px = from.0 + dx * k / n;
        let py = from.1 + dy * k / n;
        !map.is_solid(px.div_euclid(16), py.div_euclid(16))
    })
}

/// Whether a ship of `radius_px` can slide in a straight line between two
/// points (in pixels) without touching a solid tile. Checked every 4 pixels.
pub fn ship_line_clear(map: &TileMap, from: (i64, i64), to: (i64, i64), radius_px: i64) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let n = (dx.abs().max(dy.abs()) / 4).max(1);
    (0..=n).all(|k| {
        let px = from.0 + dx * k / n;
        let py = from.1 + dy * k / n;
        let t = |a: i64| a.div_euclid(16);
        let (l, r, top, bot) = (
            t(px - radius_px),
            t(px + radius_px),
            t(py - radius_px),
            t(py + radius_px),
        );
        (top..=bot).all(|ty| (l..=r).all(|tx| !map.is_solid(tx, ty)))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sim::map::TileMap;

    /// A 1024x1024 map, empty but for walls: a box of walls around
    /// (100..=140, 100..=140) with one gap, and a closed room at
    /// (200..=210, 200..=210).
    pub(crate) fn maze() -> TileMap {
        let mut m = TileMap::empty();
        for i in 100..=140 {
            m.set(i, 100, 1);
            m.set(i, 140, 1);
            m.set(100, i, 1);
            m.set(140, i, 1);
        }
        // A wall across the middle of the box, with a gap at its right end.
        for x in 100..=135 {
            m.set(x, 120, 1);
        }
        // The way in: a 3-tile gap in the top wall.
        for x in 118..=120 {
            m.set(x, 100, 0);
        }
        for i in 200..=210 {
            m.set(i, 200, 1);
            m.set(i, 210, 1);
            m.set(200, i, 1);
            m.set(210, i, 1);
        }
        m
    }

    #[test]
    fn door_types_are_recorded_exactly_where_a_ship_touches_them() {
        let mut map = TileMap::empty();
        map.set(100, 100, 165); // door type 3
        let r = Reach::build(&map, 14);
        // A ship centred on tile 100's corner covers tiles 99..=100.
        assert_eq!(r.doors_at(100, 100), 1 << 3);
        assert_eq!(r.doors_at(101, 100), 1 << 3, "box reaches back one tile");
        assert_eq!(r.doors_at(102, 100), 0, "two tiles away is clear");
        assert_eq!(r.doors_at(99, 100), 0);
    }

    #[test]
    fn closed_room_is_not_connected() {
        let r = Reach::build(&maze(), 7);
        assert!(r.area(50, 50).is_some());
        assert!(r.connected((50, 50), (130, 110)));
        assert!(!r.connected((50, 50), (205, 205)));
        // Inside a wall: no area.
        assert_eq!(r.area(100, 110), None);
    }

    #[test]
    fn line_clear_in_open_space_and_blocked_by_wall() {
        let m = maze();
        let px = |t: i64| t * 16 + 8;
        assert!(line_clear(&m, (px(10), px(10)), (px(60), px(40))));
        assert!(!line_clear(&m, (px(90), px(110)), (px(110), px(110))));
        // Diagonal through a single wall tile.
        let mut one = TileMap::empty();
        one.set(20, 20, 1);
        assert!(!line_clear(&one, (px(18), px(18)), (px(22), px(22))));
    }
}
