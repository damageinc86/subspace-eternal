//! Finding a way around walls (A*), with room for the ship's radius.

use crate::reach::{ship_line_clear, Reach, STEPS};
use sim::map::TileMap;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// A* over tiles, reusing its buffers between searches.
pub struct Pathfinder {
    radius_px: i64,
    edge: usize,
    cost: Vec<u32>,
    from: Vec<u32>,
    seen: Vec<u32>,
    generation: u32,
    open: BinaryHeap<Reverse<(u32, u32)>>,
    /// Give up (no path) after looking at this many tiles, so one search
    /// can't blow the tick's time budget.
    pub max_tiles: u32,
}

/// Whether a ship fits on tile `t` but on neither side of it (across or
/// along): a gap it must line up on exactly.
pub fn tight(reach: &Reach, t: (u16, u16)) -> bool {
    let (x, y) = (t.0 as i32, t.1 as i32);
    (!reach.fits(x - 1, y) && !reach.fits(x + 1, y))
        || (!reach.fits(x, y - 1) && !reach.fits(x, y + 1))
}

impl Pathfinder {
    pub fn new(radius_px: i64) -> Self {
        Self {
            radius_px,
            edge: 0,
            cost: Vec::new(),
            from: Vec::new(),
            seen: Vec::new(),
            generation: 0,
            open: BinaryHeap::new(),
            max_tiles: 60_000,
        }
    }

    /// A way from tile `from` to tile `to` for a ship that fits `reach`:
    /// tiles to fly through, first `from`, last `to`, with points in
    /// between dropped while the ship can fly straight past them. `None`
    /// if there is no way (decided at once when the two are in different
    /// areas).
    pub fn find(
        &mut self,
        map: &TileMap,
        reach: &Reach,
        from: (u16, u16),
        to: (u16, u16),
    ) -> Option<Vec<(u16, u16)>> {
        let edge = reach.edge();
        if edge != map.edge() as usize || !reach.connected(from, to) {
            return None;
        }
        if self.edge != edge {
            self.edge = edge;
            self.cost.resize(edge * edge, 0);
            self.from.resize(edge * edge, 0);
            self.seen.clear();
            self.seen.resize(edge * edge, 0);
            self.generation = 0;
        }
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.seen.iter_mut().for_each(|s| *s = 0);
            self.generation = 1;
        }
        let g = self.generation;
        let idx = |t: (u16, u16)| t.1 as usize * edge + t.0 as usize;
        let h = |i: usize| {
            let (x, y) = ((i % edge) as i64, (i / edge) as i64);
            let (dx, dy) = ((x - to.0 as i64).abs(), (y - to.1 as i64).abs());
            // Weighted (x2): slightly longer paths, far fewer tiles searched.
            (2 * (10 * dx.max(dy) + 4 * dx.min(dy))) as u32
        };
        let (s, goal) = (idx(from), idx(to));
        self.open.clear();
        self.cost[s] = 0;
        self.from[s] = s as u32;
        self.seen[s] = g;
        self.open.push(Reverse((h(s), s as u32)));
        let mut found = false;
        let mut looked = 0u32;
        while let Some(Reverse((f, i))) = self.open.pop() {
            let i = i as usize;
            looked += 1;
            if looked > self.max_tiles {
                break;
            }
            if i == goal {
                found = true;
                break;
            }
            if f > self.cost[i] + h(i) {
                continue; // stale entry
            }
            let (x, y) = ((i % edge) as i32, (i / edge) as i32);
            for (dx, dy) in STEPS {
                let (nx, ny) = (x + dx, y + dy);
                if !reach.fits(nx, ny) || reach.doors_at(nx, ny) & map.doors_closed != 0 {
                    continue;
                }
                if dx != 0 && dy != 0 && !(reach.fits(x + dx, y) && reach.fits(x, y + dy)) {
                    continue;
                }
                let j = ny as usize * edge + nx as usize;
                let c = self.cost[i] + if dx != 0 && dy != 0 { 14 } else { 10 };
                if self.seen[j] != g || c < self.cost[j] {
                    self.seen[j] = g;
                    self.cost[j] = c;
                    self.from[j] = i as u32;
                    self.open.push(Reverse((c + h(j), j as u32)));
                }
            }
        }
        if !found {
            return None;
        }
        let mut tiles = vec![to];
        let mut i = goal;
        while i != s {
            i = self.from[i] as usize;
            tiles.push(((i % edge) as u16, (i / edge) as u16));
        }
        tiles.reverse();
        Some(self.smooth(map, reach, &tiles))
    }

    /// Keep only the points the ship can't fly straight past, and every
    /// point in a gap barely wider than the ship (it lines up on those).
    fn smooth(&self, map: &TileMap, reach: &Reach, tiles: &[(u16, u16)]) -> Vec<(u16, u16)> {
        let px = |t: (u16, u16)| (t.0 as i64 * 16, t.1 as i64 * 16);
        let mut out = vec![tiles[0]];
        let mut i = 0;
        while i + 1 < tiles.len() {
            let mut j = i + 1;
            while j + 1 < tiles.len()
                && !tight(reach, tiles[j])
                && ship_line_clear(map, px(tiles[i]), px(tiles[j + 1]), self.radius_px)
            {
                j += 1;
            }
            out.push(tiles[j]);
            i = j;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_pathfinder_resizes_and_routes_around_collision_masks() {
        use super::*;
        use sim::map::NativeCollision;
        let mut map = TileMap::empty();
        map.set_native_edge(512).unwrap();
        for y in 0..512 {
            if !(250..=260).contains(&y) {
                map.set_native_collision(256, y, NativeCollision::SOLID)
                    .unwrap();
            }
        }
        let reach = Reach::build(&map, 14);
        assert_eq!(reach.edge(), 512);
        assert!(!reach.fits(512, 100));
        assert!(!reach.fits(256, 200));
        let mut path = Pathfinder::new(14);
        let route = path.find(&map, &reach, (240, 240), (270, 240)).unwrap();
        assert_eq!(route.first(), Some(&(240, 240)));
        assert_eq!(route.last(), Some(&(270, 240)));
        assert!(route.iter().all(|&(x, y)| x < 512 && y < 512));
        assert!(route.windows(2).all(|w| {
            let px = |p: (u16, u16)| (i64::from(p.0) * 16, i64::from(p.1) * 16);
            ship_line_clear(&map, px(w[0]), px(w[1]), 14)
        }));
        let legacy = TileMap::empty();
        let legacy_reach = Reach::build(&legacy, 14);
        assert!(path
            .find(&legacy, &legacy_reach, (600, 600), (610, 610))
            .is_some());
    }

    use super::*;
    use crate::reach::{line_clear, tests::maze, Reach};
    use sim::map::TileMap;
    use sim::spawn::can_fit;

    fn check_path(m: &TileMap, radius: i64, path: &[(u16, u16)]) {
        for &(x, y) in path {
            assert!(can_fit(m, x, y, radius), "({x},{y}) does not fit");
        }
        for w in path.windows(2) {
            let a = (w[0].0 as i64 * 16, w[0].1 as i64 * 16);
            let b = (w[1].0 as i64 * 16, w[1].1 as i64 * 16);
            assert!(
                line_clear(m, a, b),
                "{:?} -> {:?} crosses a wall",
                w[0],
                w[1]
            );
        }
    }

    #[test]
    fn path_goes_around_wall() {
        let m = maze();
        let r = Reach::build(&m, 7);
        let mut pf = Pathfinder::new(7);
        // From above the box into its lower half: in through the top gap,
        // round the end of the middle wall.
        let path = pf.find(&m, &r, (119, 80), (110, 130)).expect("a way in");
        assert_eq!(path.first(), Some(&(119, 80)));
        assert_eq!(path.last(), Some(&(110, 130)));
        check_path(&m, 7, &path);
    }

    #[test]
    fn unreachable_target_is_none() {
        let m = maze();
        let r = Reach::build(&m, 7);
        let mut pf = Pathfinder::new(7);
        assert_eq!(pf.find(&m, &r, (50, 50), (205, 205)), None);
    }

    #[test]
    fn big_ship_takes_wide_corridor() {
        // A wall with a 2-tile gap at x=50..=51 and a 4-tile gap at
        // x=80..=83. (A ship sits on tile corners here, so even a small
        // one needs two open tiles side by side.)
        let mut m = TileMap::empty();
        for x in 20..=120 {
            m.set(x, 60, 1);
        }
        m.set(50, 60, 0);
        m.set(51, 60, 0);
        for x in 80..=83 {
            m.set(x, 60, 0);
        }
        // Close the ends so the wall can't be flown round.
        for y in 0..1024 {
            m.set(19, y, 1);
            m.set(121, y, 1);
        }
        let small = Reach::build(&m, 5);
        let big = Reach::build(&m, 20);
        let mut pf_small = Pathfinder::new(5);
        let mut pf_big = Pathfinder::new(20);
        let s = pf_small.find(&m, &small, (50, 40), (50, 80)).unwrap();
        let b = pf_big.find(&m, &big, (50, 40), (50, 80)).unwrap();
        check_path(&m, 20, &b);
        let crosses = |p: &[(u16, u16)], x0: u16, x1: u16| {
            p.windows(2).any(|w| {
                let (a, c) = (w[0], w[1]);
                (a.1 < 60) != (c.1 < 60) && a.0.min(c.0) <= x1 && a.0.max(c.0) >= x0
            }) || p.iter().any(|t| t.1 == 60 && t.0 >= x0 && t.0 <= x1)
        };
        assert!(
            crosses(&s, 50, 51) && !crosses(&s, 80, 83),
            "small ship should use the narrow gap: {s:?}"
        );
        assert!(crosses(&b, 80, 83), "big ship must use the wide gap: {b:?}");
    }

    #[test]
    fn svs_map_paths_are_quick() {
        let m = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
        let r = Reach::build(&m, 14);
        let mut pf = Pathfinder::new(14);
        let mut rng = sim::rng::VieRng::new(7);
        let mut open = Vec::new();
        while open.len() < 20 {
            let x = (rng.next() % 1024) as u16;
            let y = (rng.next() % 1024) as u16;
            if r.area(x, y).is_some() {
                open.push((x, y));
            }
        }
        // Whole-map searches: no cap, to measure the worst case.
        pf.max_tiles = u32::MAX;
        let start = std::time::Instant::now();
        let mut found = 0;
        for w in open.windows(2) {
            if r.connected(w[0], w[1]) {
                let p = pf.find(&m, &r, w[0], w[1]).expect("connected means a path");
                check_path(&m, 14, &p);
                found += 1;
            }
        }
        let per = start.elapsed() / found.max(1);
        println!("{found} paths, {per:?} each");
        assert!(found > 0);

        // Typical bot searches: to a target within radar range (100 tiles).
        pf.max_tiles = Pathfinder::new(14).max_tiles;
        let start = std::time::Instant::now();
        let mut near = 0;
        for &(x, y) in &open {
            let to = (x.saturating_add(60).min(1023), y.saturating_sub(40));
            if r.connected((x, y), to) && pf.find(&m, &r, (x, y), to).is_some() {
                near += 1;
            }
        }
        println!(
            "{near} near paths, {:?} each",
            start.elapsed() / near.max(1)
        );
    }
}
