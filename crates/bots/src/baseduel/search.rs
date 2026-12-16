//! A base's route and the questions Marvin asks of it (`BasePaths`,
//! `PathNodeSearch`; read for facts, written here): the route is one path
//! from the freq 0 warp-in tile to the freq 1 tile; "where am I on it" is
//! found by walking out over the base's own area (never through its outer
//! wall) to the first route point reached; distances are summed along it.

use super::graph::{MGraph, MSearch};
use super::rays::radius_edge_hit;
use super::regions::Regions;
use crate::zero::map::ZMap;
use crate::zero::math::{v2, Vector2f};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Debug, Default)]
pub struct Route {
    pub points: Vec<Vector2f>,
    set: HashSet<(u16, u16)>,
}

fn coord(p: Vector2f) -> (u16, u16) {
    (p.x as u16, p.y as u16)
}

fn valid(p: Vector2f) -> bool {
    (0.0..1024.0).contains(&p.x) && (0.0..1024.0).contains(&p.y)
}

impl Route {
    pub fn new(points: Vec<Vector2f>) -> Self {
        let set = points.iter().map(|&p| coord(p)).collect();
        Route { points, set }
    }

    /// `BasePaths`: the path from `t0` to `t1` for `g`'s ship size.
    pub fn build(g: &MGraph, s: &mut MSearch, map: ZMap, t0: Vector2f, t1: Vector2f) -> Self {
        Self::new(g.find_path(s, map, t0, t1, &|_, _| false))
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// `FindNearestNodeBFS`: the index of the first route point reached
    /// walking out from `start` over its area, `None` when `start` is off
    /// the map or not in the route's area.
    pub fn nearest_bfs(&self, regions: &Regions, start: Vector2f) -> Option<usize> {
        if self.points.is_empty() || !valid(start) {
            return None;
        }
        let first = self.points[0];
        if !regions.is_connected((start.x, start.y), (first.x, first.y)) {
            return None;
        }
        let start_c = coord(start);
        let capacity = regions.tile_count(start.x, start.y) + 1;
        VISIT
            .with(|v| {
                let mut v = v.borrow_mut();
                v.bfs(self, regions, start_c, capacity)
            })
            .or_else(|| Some(self.nearest_by_distance(start)))
    }
}

/// Visit marks for the walk (one 1024x1024 grid per thread, reset by
/// generation, as Marvin's bitset).
struct Visit {
    generation: u32,
    marks: Vec<u32>,
    queue: VecDeque<(u16, u16)>,
}

thread_local! {
    static VISIT: std::cell::RefCell<Visit> = std::cell::RefCell::new(Visit {
        generation: 0,
        marks: vec![0; 1024 * 1024],
        queue: VecDeque::new(),
    });
}

impl Visit {
    fn bfs(
        &mut self,
        route: &Route,
        regions: &Regions,
        start_c: (u16, u16),
        capacity: usize,
    ) -> Option<usize> {
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.marks.iter_mut().for_each(|m| *m = 0);
            self.generation = 1;
        }
        let generation = self.generation;
        let marks = &mut self.marks;
        let queue = &mut self.queue;
        queue.clear();
        let at = |c: (u16, u16)| c.1 as usize * 1024 + c.0 as usize;
        marks[at(start_c)] = generation;
        let push = |q: &mut VecDeque<(u16, u16)>, c: (u16, u16)| {
            // Marvin's queue drops a visit when it is full.
            if q.len() < capacity {
                q.push_back(c);
            }
        };
        push(queue, start_c);
        for y in -1i32..=1 {
            for x in -1i32..=1 {
                if x == 0 && y == 0 {
                    continue;
                }
                let c = (start_c.0 as i32 + x, start_c.1 as i32 + y);
                if !valid(v2(c.0 as f32, c.1 as f32)) {
                    continue;
                }
                let c = (c.0 as u16, c.1 as u16);
                if marks[at(c)] != generation && !regions.is_edge(c.0, c.1) {
                    push(queue, c);
                    marks[at(c)] = generation;
                }
            }
        }
        let start_f = (start_c.0 as f32, start_c.1 as f32);
        while let Some(c) = queue.pop_front() {
            if !regions.is_connected((c.0 as f32, c.1 as f32), start_f) {
                continue;
            }
            if route.set.contains(&c) {
                return route.points.iter().position(|&p| coord(p) == c);
            }
            for d in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let n = (c.0 as i32 + d.0, c.1 as i32 + d.1);
                if !valid(v2(n.0 as f32, n.1 as f32)) {
                    continue;
                }
                let n = (n.0 as u16, n.1 as u16);
                if marks[at(n)] != generation && !regions.is_edge(n.0, n.1) {
                    push(queue, n);
                    marks[at(n)] = generation;
                }
            }
        }
        None
    }
}

impl Route {
    /// `FindNearestNodeByDistance`.
    pub fn nearest_by_distance(&self, p: Vector2f) -> usize {
        let mut best = (0, f32::MAX);
        for (i, q) in self.points.iter().enumerate() {
            let d = p.distance_sq(*q);
            if best.1 > d {
                best = (i, d);
            }
        }
        best.0
    }

    /// `GetPathDistance(index1, index2)`.
    pub fn distance(&self, a: usize, b: usize) -> f32 {
        if self.points.is_empty() || a == b || a >= self.points.len() || b >= self.points.len() {
            return 0.0;
        }
        let (lo, hi) = (a.min(b), a.max(b));
        (lo..hi)
            .map(|i| self.points[i].distance(self.points[i + 1]))
            .sum()
    }

    /// `GetPathDistance(pos1, pos2)` (a missing index counts as Marvin's
    /// `size_t(-1)`: distance 0).
    pub fn path_distance(&self, regions: &Regions, a: Vector2f, b: Vector2f) -> f32 {
        match (self.nearest_bfs(regions, a), self.nearest_bfs(regions, b)) {
            (Some(i), Some(j)) => self.distance(i, j),
            _ => 0.0,
        }
    }

    /// `FindLOSNode`: from `index`, counting down or up, the last route
    /// point a ship of `radius` at `position` still sees past the base's
    /// edge.
    pub fn los_node(
        &self,
        map: ZMap,
        regions: &Regions,
        position: Vector2f,
        index: usize,
        radius: f32,
        count_down: bool,
    ) -> Vector2f {
        if self.points.is_empty() || index >= self.points.len() {
            return position;
        }
        let edge = |x: u16, y: u16| regions.is_edge(x, y);
        let mut last = self.points[index];
        let sees = |p: Vector2f| !radius_edge_hit(map, &edge, position, p, radius);
        if count_down {
            for i in (0..=index).rev() {
                if sees(self.points[i]) {
                    last = self.points[i];
                } else {
                    break;
                }
            }
        } else {
            for i in index..self.points.len() {
                if sees(self.points[i]) {
                    last = self.points[i];
                } else {
                    break;
                }
            }
        }
        last
    }

    /// `FindForwardLOSNode`.
    pub fn forward_los(
        &self,
        map: ZMap,
        regions: &Regions,
        position: Vector2f,
        index: usize,
        radius: f32,
        high_side: bool,
    ) -> Vector2f {
        self.los_node(map, regions, position, index, radius, high_side)
    }

    /// `FindRearLOSNode`.
    pub fn rear_los(
        &self,
        map: ZMap,
        regions: &Regions,
        position: Vector2f,
        index: usize,
        radius: f32,
        high_side: bool,
    ) -> Vector2f {
        self.los_node(map, regions, position, index, radius, !high_side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::testkit;

    const R: f32 = 14.0 / 16.0;

    fn setup() -> (sim::map::TileMap, MGraph, Route) {
        let m = testkit::map();
        let g = MGraph::build(ZMap::new(&m), R);
        let mut s = MSearch::default();
        let t = testkit::TILES;
        let route = Route::build(
            &g,
            &mut s,
            ZMap::new(&m),
            v2(t[0].0 as f32 + 0.5, t[0].1 as f32 + 0.5),
            v2(t[1].0 as f32 + 0.5, t[1].1 as f32 + 0.5),
        );
        (m, g, route)
    }

    #[test]
    fn route_runs_tile_to_tile() {
        let (_, _, r) = setup();
        assert!(r.points.len() > 40);
        assert!(r.points[0].distance(v2(106.5, 111.5)) < 2.0);
        assert!(r.points.last().unwrap().distance(v2(148.5, 148.5)) < 2.0);
    }

    #[test]
    fn bfs_finds_point_along_corridor() {
        let (_, g, r) = setup();
        // In the across corridor at x = 130: the route point there.
        let i = r.nearest_bfs(&g.regions, v2(130.5, 111.5)).unwrap();
        assert!((r.points[i].x - 130.5).abs() < 2.0, "{:?}", r.points[i]);
    }

    #[test]
    fn bfs_invalid_start() {
        let (_, g, r) = setup();
        assert_eq!(r.nearest_bfs(&g.regions, v2(-5.0, 3.0)), None);
        // In the middle box: not the base's area.
        assert_eq!(r.nearest_bfs(&g.regions, v2(512.5, 512.5)), None);
    }

    #[test]
    fn distance_sums_segments() {
        let r = Route::new(vec![v2(0.0, 0.0), v2(3.0, 4.0), v2(3.0, 10.0)]);
        assert_eq!(r.distance(0, 2), 11.0);
        assert_eq!(r.distance(2, 0), 11.0);
        assert_eq!(r.distance(1, 1), 0.0);
        assert_eq!(r.distance(0, 9), 0.0);
    }

    #[test]
    fn los_stops_at_corner() {
        let (m, g, r) = setup();
        let z = ZMap::new(&m);
        // Near the start of the across corridor: forward (up the indices)
        // sees along the corridor but not round the corner down.
        let i = r.nearest_bfs(&g.regions, v2(110.5, 111.5)).unwrap();
        let ahead = r.los_node(z, &g.regions, v2(110.5, 111.5), i, R, false);
        assert!(ahead.x > 130.0, "{ahead:?}");
        assert!(ahead.y < 116.0, "{ahead:?}");
        // Back toward tile 0 it sees the first point.
        let back = r.los_node(z, &g.regions, v2(110.5, 111.5), i, R, true);
        assert_eq!(back, r.points[0]);
        // Forward/rear swap with the side.
        assert_eq!(
            r.forward_los(z, &g.regions, v2(110.5, 111.5), i, R, true),
            back
        );
        assert_eq!(
            r.rear_los(z, &g.regions, v2(110.5, 111.5), i, R, true),
            ahead
        );
    }
}
