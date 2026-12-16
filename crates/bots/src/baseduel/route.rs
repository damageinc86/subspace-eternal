//! A base's route (Marvin `BasePaths`): one path from the freq 0 tile to
//! the freq 1 tile for a ship's radius. Distances "along the route" are
//! measured on it, and the anchor picks the furthest points it can see
//! ahead and behind on it (Marvin `FindForwardLOSNode` /
//! `FindRearLOSNode`).

use crate::zero::map::ZMap;
use crate::zero::math::Vector2f;

/// Marvin widens the ship a little for line of sight along a route, so a
/// point isn't counted as seen while the ship would graze a corner.
pub const SIGHT_WIDEN: f32 = 1.055;

/// One base's route, in tiles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseRoute {
    pub points: Vec<Vector2f>,
    /// Distance from the first point to each point, along the route.
    cum: Vec<f32>,
}

impl BaseRoute {
    pub fn new(points: Vec<Vector2f>) -> Self {
        let mut cum = Vec::with_capacity(points.len());
        let mut d = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                d += p.distance(points[i - 1]);
            }
            cum.push(d);
        }
        Self { points, cum }
    }

    /// The point nearest `p` (the first of equals).
    pub fn nearest(&self, p: Vector2f) -> usize {
        let mut best = (0, f32::MAX);
        for (i, q) in self.points.iter().enumerate() {
            let d = q.distance_sq(p);
            if d < best.1 {
                best = (i, d);
            }
        }
        best.0
    }

    /// Distance along the route between points `a` and `b` (tiles).
    pub fn distance(&self, a: usize, b: usize) -> f32 {
        match (self.cum.get(a), self.cum.get(b)) {
            (Some(x), Some(y)) => (y - x).abs(),
            _ => 0.0,
        }
    }

    /// Distance along the route between the points nearest `a` and `b`.
    pub fn distance_between(&self, a: Vector2f, b: Vector2f) -> f32 {
        self.distance(self.nearest(a), self.nearest(b))
    }

    /// The furthest point from `node` toward the freq 1 end
    /// (`toward_high`) or the freq 0 end that a ship of `radius` at `from`
    /// can fly to in a straight line; `points[node]` if none further.
    pub fn forward_visible(
        &self,
        map: ZMap,
        from: Vector2f,
        node: usize,
        radius: f32,
        toward_high: bool,
    ) -> Vector2f {
        self.visible(map, from, node, radius, toward_high)
    }

    /// As [`Self::forward_visible`], the other way along the route.
    pub fn rear_visible(
        &self,
        map: ZMap,
        from: Vector2f,
        node: usize,
        radius: f32,
        toward_high: bool,
    ) -> Vector2f {
        self.visible(map, from, node, radius, !toward_high)
    }

    fn visible(&self, map: ZMap, from: Vector2f, node: usize, radius: f32, up: bool) -> Vector2f {
        if self.points.is_empty() {
            return from;
        }
        let node = node.min(self.points.len() - 1);
        let mut best = node;
        let mut i = node;
        loop {
            let next = if up {
                if i + 1 >= self.points.len() {
                    break;
                }
                i + 1
            } else {
                if i == 0 {
                    break;
                }
                i - 1
            };
            if map
                .cast_ship(from, 0xFFFF, radius * SIGHT_WIDEN, self.points[next])
                .hit
            {
                break;
            }
            best = next;
            i = next;
        }
        self.points[best]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::MapCache;
    use crate::zero::math::v2;
    use sim::map::TileMap;

    const WALL: u8 = 1;
    /// Warbird radius 14 px.
    const R14: i64 = 14;

    /// A walled block 100..=160 with an L corridor carved 4 tiles wide:
    /// along y 110..=113 from x 105 to 150, then down x 147..=150 to y 150.
    /// Tile 0 at (106, 111), tile 1 at (148, 148).
    fn l_corridor() -> TileMap {
        let mut m = TileMap::empty();
        for x in 100..=160 {
            for y in 100..=160 {
                let across = (110..=113).contains(&y) && (105..=150).contains(&x);
                let down = (147..=150).contains(&x) && (110..=150).contains(&y);
                if !(across || down) {
                    m.set(x, y, WALL);
                }
            }
        }
        m
    }

    const TILES: [(i64, i64); 2] = [(106, 111), (148, 148)];

    fn route(m: &TileMap) -> BaseRoute {
        let mut c = MapCache::new();
        c.base_route(m, 1, 1, TILES, R14).cloned().expect("a route")
    }

    #[test]
    fn route_follows_corridor_tile_to_tile() {
        let m = l_corridor();
        let r = route(&m);
        let first = r.points[0];
        let last = *r.points.last().unwrap();
        assert!(first.distance(v2(106.5, 111.5)) < 1.5, "{first:?}");
        assert!(last.distance(v2(148.5, 148.5)) < 1.5, "{last:?}");
        // Centre line: 42 tiles across, then 37 down (79).
        let len = r.distance(0, r.points.len() - 1);
        assert!((len - 79.0).abs() < 6.0, "{len}");
    }

    #[test]
    fn nearest_and_distance_between() {
        let m = l_corridor();
        let r = route(&m);
        // Start of the corridor and the bottom of the down leg: along the
        // route, not straight across the walls.
        let d = r.distance_between(v2(110.0, 112.0), v2(148.5, 145.0));
        let straight = v2(110.0, 112.0).distance(v2(148.5, 145.0));
        assert!(d > straight + 10.0, "{d} vs {straight}");
        assert_eq!(r.nearest(r.points[3]), 3);
    }

    #[test]
    fn forward_visible_stops_at_corner() {
        let m = l_corridor();
        let r = route(&m);
        let z = ZMap::new(&m);
        let from = v2(115.0, 111.8);
        let node = r.nearest(from);
        let ahead = r.forward_visible(z, from, node, 14.0 / 16.0, true);
        assert!(ahead.y < 116.0, "not down the second leg: {ahead:?}");
        assert!(ahead.x > 140.0, "up to the corner: {ahead:?}");
        let behind = r.rear_visible(z, from, node, 14.0 / 16.0, true);
        assert!(behind.x < 110.0, "back toward tile 0: {behind:?}");
    }

    #[test]
    fn two_builds_per_tick() {
        let m = l_corridor();
        let mut c = MapCache::new();
        assert!(c.base_route(&m, 5, 1, TILES, R14).is_some());
        assert!(c.base_route(&m, 5, 2, TILES, R14).is_some());
        assert!(c.base_route(&m, 5, 3, TILES, R14).is_none(), "budget spent");
        assert!(c.base_route(&m, 5, 1, TILES, R14).is_some(), "cached");
        assert!(c.base_route(&m, 6, 3, TILES, R14).is_some(), "next tick");
    }

    #[test]
    fn blocked_base_is_none_once() {
        let mut m = l_corridor();
        for x in 147..=150 {
            m.set(x, 130, WALL);
        }
        let mut c = MapCache::new();
        assert!(c.base_route(&m, 1, 9, TILES, R14).is_none());
        assert_eq!(c.events.len(), 1, "{:?}", c.events);
        assert!(c.events[0].contains("base 9"), "{:?}", c.events);
        assert!(c.events[0].ends_with("none"), "{:?}", c.events);
        assert!(c.base_route(&m, 2, 9, TILES, R14).is_none());
        assert_eq!(c.events.len(), 1, "not rebuilt");
    }
}
