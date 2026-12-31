//! Finding the way: one flood over the map from where a ship is gives the
//! distance to everything, and the way there.

use super::view::Ground;
use crate::reach::{Reach, STEPS};
use crate::zero::math::{v2, Vector2f};
use sim::map::TileMap;

const FAR: u32 = u32::MAX;
/// Tiles around what the mode needs that belong to the field, too.
const EDGE: i64 = 24;
/// Longest step's cost, and rings of the search that no two costs share.
const RINGS: usize = 256;

/// Somewhere a ship had better not go: within `radius` tiles of `at` each
/// step costs `cost` times as much more.
#[derive(Clone, Copy, Debug)]
pub struct Danger {
    pub at: Vector2f,
    pub radius: f32,
    pub cost: u32,
}

/// Distances from one place. Nodes are tile corners, as in [`Reach`].
#[derive(Default)]
pub struct Flood {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    dist: Vec<u32>,
    from: Vec<u32>,
    weight: Vec<u8>,
    rings: Vec<Vec<u32>>,
}

impl Flood {
    /// How many tiles a field for this map has: big ones are flooded less often.
    pub fn size(g: &Ground) -> i64 {
        (g.to.0 - g.from.0 + 2 * EDGE) * (g.to.1 - g.from.1 + 2 * EDGE)
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x - self.x0, y - self.y0);
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h)
            .then(|| y as usize * self.w + x as usize)
    }

    fn place(&self, i: usize) -> (i32, i32) {
        ((i % self.w) as i32 + self.x0, (i / self.w) as i32 + self.y0)
    }

    /// The nodes nearest to `p`, nearest first.
    fn around(p: Vector2f) -> impl Iterator<Item = (i32, i32)> {
        let (cx, cy) = (p.x.round() as i32, p.y.round() as i32);
        let mut all: Vec<(i32, i32)> = (-3..=3)
            .flat_map(|y| (-3..=3).map(move |x| (cx + x, cy + y)))
            .collect();
        all.sort_by(|a, b| {
            let d = |t: &(i32, i32)| v2(t.0 as f32, t.1 as f32).distance_sq(p);
            d(a).total_cmp(&d(b))
        });
        all.into_iter()
    }

    pub fn run(
        &mut self,
        g: &Ground,
        reach: &Reach,
        map: &TileMap,
        from: Vector2f,
        dangers: &[Danger],
    ) {
        let clamp = |v: i64| v.clamp(0, 1023) as i32;
        (self.x0, self.y0) = (clamp(g.from.0 - EDGE), clamp(g.from.1 - EDGE));
        self.w = (clamp(g.to.0 + EDGE) - self.x0 + 1).max(1) as usize;
        self.h = (clamp(g.to.1 + EDGE) - self.y0 + 1).max(1) as usize;
        let n = self.w * self.h;
        self.dist.clear();
        self.dist.resize(n, FAR);
        self.from.resize(n, 0);
        self.weight.clear();
        self.weight.resize(n, 1);
        for &(x, y) in &g.molasses {
            if let Some(i) = self.index(x as i32, y as i32) {
                self.weight[i] = 3;
            }
        }
        for d in dangers {
            let r = d.radius.ceil() as i32;
            let (cx, cy) = (d.at.x.round() as i32, d.at.y.round() as i32);
            for y in cy - r..=cy + r {
                for x in cx - r..=cx + r {
                    if v2(x as f32, y as f32).distance(d.at) > d.radius {
                        continue;
                    }
                    if let Some(i) = self.index(x, y) {
                        self.weight[i] = (u32::from(self.weight[i]) + d.cost).min(15) as u8;
                    }
                }
            }
        }
        if self.rings.is_empty() {
            self.rings = vec![Vec::new(); RINGS];
        }
        self.rings.iter_mut().for_each(Vec::clear);
        let Some(start) = Self::around(from)
            .filter(|&(x, y)| reach.fits(x, y))
            .find_map(|(x, y)| self.index(x, y))
        else {
            return;
        };
        (self.dist[start], self.from[start]) = (0, start as u32);
        self.rings[0].push(start as u32);
        let (mut at, mut left) = (0u32, 1usize);
        while left > 0 {
            let ring = at as usize % RINGS;
            while let Some(i) = self.rings[ring].pop() {
                left -= 1;
                let i = i as usize;
                if self.dist[i] != at {
                    continue; // A shorter way was found meanwhile.
                }
                let (x, y) = self.place(i);
                // Along a wall is the last choice: a ship in a hurry touches it.
                let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dx, dy)| !reach.fits(x + dx, y + dy));
                for (dx, dy) in STEPS {
                    let (nx, ny) = (x + dx, y + dy);
                    let slant = dx != 0 && dy != 0;
                    let Some(j) = self.index(nx, ny) else {
                        continue;
                    };
                    if !reach.fits(nx, ny)
                        || reach.doors_at(nx, ny) & map.doors_closed != 0
                        || slant && !(reach.fits(nx, y) && reach.fits(x, ny))
                    {
                        continue;
                    }
                    let step = if slant { 14 } else { 10 }
                        * (u32::from(self.weight[j]) + 2 * u32::from(beside));
                    let c = at + step;
                    if c < self.dist[j] {
                        (self.dist[j], self.from[j]) = (c, i as u32);
                        self.rings[c as usize % RINGS].push(j as u32);
                        left += 1;
                    }
                }
            }
            at += 1;
        }
    }

    /// The reached node nearest to `p`.
    fn node(&self, p: Vector2f) -> Option<usize> {
        Self::around(p)
            .filter_map(|(x, y)| self.index(x, y))
            .find(|&i| self.dist.get(i).is_some_and(|&d| d != FAR))
    }

    /// The way to `p` in tiles (dangers and molasses make it longer).
    pub fn distance(&self, p: Vector2f) -> Option<f32> {
        self.node(p).map(|i| self.dist[i] as f32 / 10.0)
    }

    /// The way to `p`: points from the first step to `p` itself.
    pub fn way(&self, p: Vector2f, out: &mut Vec<Vector2f>) {
        out.clear();
        let Some(mut i) = self.node(p) else { return };
        out.push(p);
        while self.from[i] as usize != i {
            let (x, y) = self.place(i);
            out.push(v2(x as f32, y as f32));
            i = self.from[i] as usize;
        }
        out.reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall across with one gap at its right end.
    fn walled() -> (TileMap, Ground) {
        let mut map = TileMap::empty();
        for x in 400..=460 {
            map.set(x, 380, 1);
            map.set(x, 460, 1);
            if x < 450 {
                map.set(x, 420, 1);
            }
        }
        for y in 380..=460 {
            map.set(400, y, 1);
            map.set(460, y, 1);
        }
        let g = Ground {
            from: (400, 380),
            to: (460, 460),
            ..Default::default()
        };
        (map, g)
    }

    #[test]
    fn the_way_leads_round_a_wall() {
        let (map, g) = walled();
        let reach = Reach::build(&map, 12);
        let mut f = Flood::default();
        f.run(&g, &reach, &map, v2(410.0, 400.0), &[]);
        let below = v2(410.0, 440.0);
        let d = f.distance(below).unwrap();
        assert!((80.0..130.0).contains(&d), "{d}");
        let mut way = Vec::new();
        f.way(below, &mut way);
        assert_eq!(way.last(), Some(&below));
        assert!(way
            .iter()
            .any(|p| p.x >= 451.0 && (p.y - 420.0).abs() < 1.5));
        // Outside the walls nothing is reached.
        assert_eq!(f.distance(v2(390.0, 400.0)), None);
    }

    #[test]
    fn danger_and_molasses_are_avoided_when_there_is_room() {
        let (map, mut g) = walled();
        let reach = Reach::build(&map, 12);
        let (a, b) = (v2(410.0, 400.0), v2(450.0, 400.0));
        let near = |g: &Ground, dangers: &[Danger]| {
            let (mut f, mut way) = (Flood::default(), Vec::new());
            f.run(g, &reach, &map, a, dangers);
            f.way(b, &mut way);
            let mid = v2(430.0, 400.0);
            way.iter().map(|p| p.distance(mid)).fold(99.0, f32::min)
        };
        assert!(near(&g, &[]) < 2.0);
        let d = Danger {
            at: v2(430.0, 400.0),
            radius: 8.0,
            cost: 4,
        };
        assert!(near(&g, &[d]) > 7.0);
        g.molasses = (394..=406)
            .flat_map(|y| (425..=435).map(move |x| (x, y)))
            .collect();
        assert!(near(&g, &[]) > 5.0);
    }
}
