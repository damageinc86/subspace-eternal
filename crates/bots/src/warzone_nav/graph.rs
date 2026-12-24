//! The path graph and path search of My-Marvin (`Pathfinder`,
//! `NodeProcessor`; read for facts, written here): which tiles a ship of
//! one size can be on, which neighbours it can move to, how much each tile
//! costs (dear next to walls, so paths keep to the middle of corridors),
//! and an A* search that returns the centre of the room the ship has at
//! each step.

use super::rays::{diameter_hit, solid};
use super::regions::Regions;
use crate::zero::map::{OccupiedRect, ZMap};
use crate::zero::math::{v2, Vector2f};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

const N: usize = 1024;
const FREQ: u32 = 0xFFFF;
const TRAVERSABLE: u8 = 1;
const DIAGONAL_GAP: u8 = 2;

/// Marvin's neighbour order: N, S, W, E, NW, NE, SW, SE.
const OFFSETS: [(i32, i32); 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];
const NORTH: usize = 0;
const SOUTH: usize = 1;
const WEST: usize = 2;
const EAST: usize = 3;
const NW: usize = 4;
const NE: usize = 5;
const SW: usize = 6;
const SE: usize = 7;
/// `Neighbors::None` (erasing it changes nothing).
const NONE: usize = 8;

#[inline]
fn idx(x: u16, y: u16) -> usize {
    y as usize * N + x as usize
}

fn offset_index(dx: i32, dy: i32) -> usize {
    OFFSETS.iter().position(|&o| o == (dx, dy)).unwrap_or(NONE)
}

#[derive(Clone, Copy, Default)]
struct Edges(u8);

impl Edges {
    fn is_set(self, i: usize) -> bool {
        i < 8 && self.0 & (1 << i) != 0
    }
    fn set(&mut self, i: usize) {
        self.0 |= 1 << i;
    }
    fn erase(&mut self, i: usize) {
        if i < 8 {
            self.0 &= !(1 << i);
        }
    }
}

/// One ship size's graph.
pub struct MGraph {
    pub radius: f32,
    pub regions: Regions,
    flags: Vec<u8>,
    edges: Vec<Edges>,
    weight: Vec<f32>,
}

/// Search scratch (shared by every bot; reset lazily by generation).
pub struct MSearch {
    generation: Vec<u32>,
    current: u32,
    g: Vec<f32>,
    f: Vec<f32>,
    f_last: Vec<f32>,
    parent: Vec<u32>,
    closed: Vec<bool>,
    open: Vec<bool>,
    heap: BinaryHeap<Open>,
}

impl Default for MSearch {
    fn default() -> Self {
        MSearch {
            generation: vec![0; N * N],
            current: 0,
            g: vec![0.0; N * N],
            f: vec![0.0; N * N],
            f_last: vec![0.0; N * N],
            parent: vec![u32::MAX; N * N],
            closed: vec![false; N * N],
            open: vec![false; N * N],
            heap: BinaryHeap::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Open {
    f: f32,
    node: u32,
}
impl Eq for Open {}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Open {
    /// Smallest `f` first.
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}

impl MSearch {
    fn node(&mut self, i: usize) {
        if self.generation[i] != self.current {
            self.generation[i] = self.current;
            self.g[i] = 0.0;
            self.f[i] = 0.0;
            self.f_last[i] = 0.0;
            self.parent[i] = u32::MAX;
            self.closed[i] = false;
            self.open[i] = false;
        }
    }
}

/// `Map::GetOccupyCenter`: the middle of every square a ship of `radius`
/// could sit in that covers `position`'s tile.
pub fn occupy_center(map: ZMap, position: Vector2f, radius: f32) -> Vector2f {
    let d = (radius * 2.0) as i32;
    let sx = position.x as i32;
    let sy = position.y as i32;
    let far_left = (sx - d).max(0);
    let far_right = (sx + d).min(1023);
    let far_top = (sy - d).max(0);
    let far_bottom = (sy + d).min(1023);
    if d < 1 || solid(map, sx, sy) {
        return position;
    }
    let mut accum = v2(0.0, 0.0);
    let mut count = 0;
    for cy in far_top..=far_bottom {
        let dy = (sy - cy).signum();
        if dy == 0 {
            continue;
        }
        for cx in far_left..=far_right {
            let dx = (sx - cx).signum();
            if dx == 0 {
                continue;
            }
            let mut fit = true;
            let mut y = cy;
            while (y - cy).abs() <= d && fit {
                let mut x = cx;
                while (x - cx).abs() <= d {
                    if solid(map, x, y) {
                        fit = false;
                        break;
                    }
                    x += dx;
                }
                y += dy;
            }
            if fit {
                let (x0, x1) = if cx > sx { (cx - d, cx) } else { (cx, cx + d) };
                let (y0, y1) = if cy > sy { (cy - d, cy) } else { (cy, cy + d) };
                let min = v2(x0 as f32, y0 as f32);
                let max = v2(x1 as f32 + 1.0, y1 as f32 + 1.0);
                accum += (min + max) * 0.5;
                count += 1;
            }
        }
    }
    if count == 0 {
        return position;
    }
    accum * (1.0 / count as f32)
}

impl MGraph {
    /// Marvin's set-up: regions, traversable tiles, edges, weights.
    pub fn build(map: ZMap, radius: f32) -> Self {
        let mut g = MGraph {
            radius,
            regions: Regions::build(map, radius),
            flags: vec![0; N * N],
            edges: vec![Edges::default(); N * N],
            weight: vec![1.0; N * N],
        };
        let mut rects: Vec<OccupiedRect> = Vec::with_capacity(256);
        // `SetTraversabletiles` and `CalculateEdges` in one pass: both
        // start from the squares a ship could sit in round each tile (a
        // tile the ship can overlap is one with at least one such square).
        for y in 0..N as u16 {
            for x in 0..N as u16 {
                if map.is_solid(x, y, FREQ) {
                    continue;
                }
                let at = v2(x as f32, y as f32);
                let n = map.all_occupied_rects(at, radius, FREQ, &mut rects, false);
                let i = idx(x, y);
                if n > 0 {
                    g.flags[i] |= TRAVERSABLE;
                    if n == 2
                        && rects[0].start_x != rects[1].start_x
                        && rects[0].start_y != rects[1].start_y
                    {
                        g.flags[i] |= DIAGONAL_GAP;
                    }
                }
                let mut e = Edges::default();
                let (mut north, mut south) = (false, false);
                for (k, &(ox, oy)) in OFFSETS.iter().enumerate() {
                    let needs = match k {
                        NW | NE => Some(north),
                        SW | SE => Some(south),
                        _ => None,
                    };
                    if needs == Some(false) {
                        continue;
                    }
                    let (wx, wy) = (x as i32 + ox, y as i32 + oy);
                    if !(0..N as i32).contains(&wx) || !(0..N as i32).contains(&wy) {
                        continue;
                    }
                    let p = v2(wx as f32, wy as f32);
                    if !rects[..n].iter().any(|r| r.contains(p)) {
                        continue;
                    }
                    e.set(k);
                    if k == NORTH {
                        north = true;
                    }
                    if k == SOUTH {
                        south = true;
                    }
                }
                g.edges[i] = e;
            }
        }
        // `SetMapWeights`. A table of wall counts lets open tiles with no
        // wall in reach skip the search (same answers, much faster).
        let int_radius = (radius + 0.5) as i32;
        let close = 5 + int_radius;
        let solid_grid: Vec<bool> = (0..N * N)
            .map(|i| map.is_solid((i % N) as u16, (i / N) as u16, FREQ))
            .collect();
        let walls = WallCount::new(&solid_grid);
        for y in 0..N as i32 {
            for x in 0..N as i32 {
                if solid_grid[y as usize * N + x as usize] {
                    continue;
                }
                let w = if walls.any(x - close, y - close, x + close, y + close) {
                    let mut distance = wall_distance(&solid_grid, x, y, close);
                    if distance < 1.0 {
                        distance = 1.0;
                    }
                    if distance <= int_radius as f32 {
                        100.0
                    } else if distance < close as f32 {
                        close as f32 / distance
                    } else {
                        1.0
                    }
                } else {
                    1.0
                };
                g.weight[y as usize * N + x as usize] = w;
            }
        }
        g
    }

    pub fn weight(&self, x: u16, y: u16) -> f32 {
        self.weight[idx(x, y)]
    }

    pub fn is_traversable(&self, x: u16, y: u16) -> bool {
        (x as usize) < N && (y as usize) < N && self.flags[idx(x, y)] & TRAVERSABLE != 0
    }

    /// `NodeProcessor::FindEdges` for node `i` reached from `parent`.
    fn find_edges(&self, map: ZMap, x: i32, y: i32, parent: Option<(i32, i32)>) -> Edges {
        let mut edges = self.edges[idx(x as u16, y as u16)];
        let Some((px, py)) = parent else {
            return edges;
        };
        if self.flags[idx(x as u16, y as u16)] & DIAGONAL_GAP != 0 {
            let dir = (x - px, y - py);
            for (i, &offset) in OFFSETS.iter().enumerate() {
                if !edges.is_set(i) || offset != dir {
                    continue;
                }
                let east_west = || {
                    if solid(map, px + 1, py) {
                        EAST
                    } else if solid(map, px - 1, py) {
                        WEST
                    } else {
                        NONE
                    }
                };
                let north_south = || {
                    if solid(map, px, py - 1) {
                        NORTH
                    } else if solid(map, px, py + 1) {
                        SOUTH
                    } else {
                        NONE
                    }
                };
                match i {
                    NORTH | SOUTH => {
                        edges.erase(i);
                        let other = east_west();
                        edges.erase(other);
                        let diag = match (i, other == EAST) {
                            (NORTH, true) => NE,
                            (NORTH, false) => NW,
                            (_, true) => SE,
                            (_, false) => SW,
                        };
                        edges.erase(diag);
                    }
                    EAST | WEST => {
                        edges.erase(i);
                        let other = north_south();
                        edges.erase(other);
                        let diag = match (i, other == NORTH) {
                            (EAST, true) => NE,
                            (EAST, false) => SE,
                            (_, true) => NW,
                            (_, false) => SW,
                        };
                        edges.erase(diag);
                    }
                    NW => [NORTH, WEST, NW].iter().for_each(|&k| edges.erase(k)),
                    NE => [NORTH, EAST, NE].iter().for_each(|&k| edges.erase(k)),
                    SW => [SOUTH, WEST, SW].iter().for_each(|&k| edges.erase(k)),
                    _ => [SOUTH, EAST, SE].iter().for_each(|&k| edges.erase(k)),
                }
            }
        }
        edges.erase(offset_index(px - x, py - y));
        edges
    }

    /// `GetPathableNeighbor`.
    fn pathable_neighbor(&self, map: ZMap, p: Vector2f) -> Vector2f {
        let mut check = p;
        let diameter = ((self.radius + 0.5) * 2.0) as i32 + 1;
        for i in 1..diameter {
            for y in -i..=i {
                for x in -i..=i {
                    check = v2(p.x + x as f32, p.y + y as f32);
                    if map.can_overlap_tile(check, self.radius, FREQ)
                        && self.regions.is_connected((p.x, p.y), (check.x, check.y))
                    {
                        return check;
                    }
                }
            }
        }
        check
    }

    /// `Pathfinder::FindPath`. `extra(x, y)`: added cost of that tile (an
    /// enemy mine, a door that keeps ships waiting).
    pub fn find_path(
        &self,
        s: &mut MSearch,
        map: ZMap,
        from: Vector2f,
        to: Vector2f,
        extra: &dyn Fn(u16, u16) -> f32,
    ) -> Vec<Vector2f> {
        let mut path = Vec::new();
        if !self.regions.is_connected((from.x, from.y), (to.x, to.y)) {
            return path;
        }
        let mut from = from;
        let mut to = to;
        if !map.can_overlap_tile(from, self.radius, FREQ) {
            from = self.pathable_neighbor(map, from);
        }
        if !map.can_overlap_tile(to, self.radius, FREQ) {
            to = self.pathable_neighbor(map, to);
        }
        let ok = |v: Vector2f| (0.0..N as f32).contains(&v.x) && (0.0..N as f32).contains(&v.y);
        if !ok(from) || !ok(to) {
            return path;
        }
        let start = (from.x as i32, from.y as i32);
        let goal = (to.x as i32, to.y as i32);
        let si = idx(start.0 as u16, start.1 as u16);
        let gi = idx(goal.0 as u16, goal.1 as u16);
        if self.flags[si] & TRAVERSABLE == 0 || self.flags[gi] & TRAVERSABLE == 0 {
            return path;
        }
        s.current = s.current.wrapping_add(1);
        if s.current == 0 {
            s.generation.iter_mut().for_each(|g| *g = u32::MAX);
            s.current = 1;
        }
        s.heap.clear();
        s.node(si);
        s.node(gi);
        s.heap.push(Open {
            f: 0.0,
            node: si as u32,
        });
        let euclid = |a: (i32, i32), b: (i32, i32)| {
            let (dx, dy) = ((a.0 - b.0) as f32, (a.1 - b.1) as f32);
            (dx * dx + dy * dy).sqrt()
        };
        while let Some(Open { node, .. }) = s.heap.pop() {
            let ni = node as usize;
            if ni == gi {
                break;
            }
            s.closed[ni] = true;
            if s.f[ni] > 0.0 && s.f[ni] == s.f_last[ni] {
                continue;
            }
            s.f_last[ni] = s.f[ni];
            let p = ((ni % N) as i32, (ni / N) as i32);
            let parent = (s.parent[ni] != u32::MAX).then(|| {
                let q = s.parent[ni] as usize;
                ((q % N) as i32, (q / N) as i32)
            });
            let edges = self.find_edges(map, p.0, p.1, parent);
            for (i, &(ox, oy)) in OFFSETS.iter().enumerate() {
                if !edges.is_set(i) {
                    continue;
                }
                let e = (p.0 + ox, p.1 + oy);
                let ei = idx(e.0 as u16, e.1 as u16);
                s.node(ei);
                let weight = self.weight[ei] + extra(e.0 as u16, e.1 as u16);
                let cost = s.g[ni] + weight * euclid(p, e);
                if s.closed[ei] && cost < s.g[ei] {
                    s.closed[ei] = false;
                }
                let h = euclid(e, goal);
                if !s.open[ei] || cost + h < s.f[ei] {
                    s.g[ei] = cost;
                    s.f[ei] = cost + h;
                    s.parent[ei] = ni as u32;
                    s.open[ei] = true;
                    s.heap.push(Open {
                        f: s.f[ei],
                        node: ei as u32,
                    });
                }
            }
        }
        if si == gi {
            return vec![occupy_center(map, to, self.radius)];
        }
        if s.parent[gi] == u32::MAX {
            return path;
        }
        let mut points = Vec::new();
        let mut current = gi;
        while current != si {
            points.push(current);
            let p = s.parent[current];
            if p == u32::MAX {
                break;
            }
            current = p as usize;
        }
        if s.parent[gi] != u32::MAX {
            path.push(occupy_center(
                map,
                v2(start.0 as f32, start.1 as f32),
                self.radius,
            ));
        }
        for &q in points.iter().rev() {
            let at = v2((q % N) as f32, (q / N) as f32);
            path.push(occupy_center(map, at, self.radius));
        }
        path
    }
}

/// `Pathfinder::GetWallDistance`: distance to the nearest wall within the
/// square of half-size `r` (very large when none). Off the map is wall.
fn wall_distance(solid: &[bool], x: i32, y: i32, r: i32) -> f32 {
    let mut closest = f32::MAX;
    for oy in -r..=r {
        for ox in -r..=r {
            let (cx, cy) = (x + ox, y + oy);
            let wall = !(0..N as i32).contains(&cx)
                || !(0..N as i32).contains(&cy)
                || solid[cy as usize * N + cx as usize];
            if wall {
                let d = (ox * ox + oy * oy) as f32;
                if d < closest {
                    closest = d;
                }
            }
        }
    }
    closest.sqrt()
}

/// Wall counts over rectangles (a summed-area table; off the map counts
/// as wall).
struct WallCount {
    sum: Vec<u32>,
}

impl WallCount {
    fn new(solid: &[bool]) -> Self {
        let w = N + 1;
        let mut sum = vec![0u32; w * w];
        for y in 0..N {
            let mut row = 0;
            for x in 0..N {
                row += solid[y * N + x] as u32;
                sum[(y + 1) * w + x + 1] = sum[y * w + x + 1] + row;
            }
        }
        WallCount { sum }
    }

    /// Any wall in the inclusive rectangle (any part off the map counts).
    fn any(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> bool {
        let n = N as i32;
        if x0 < 0 || y0 < 0 || x1 >= n || y1 >= n {
            return true;
        }
        let w = N + 1;
        let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize + 1, y1 as usize + 1);
        let s = self.sum[y1 * w + x1] + self.sum[y0 * w + x0]
            - self.sum[y0 * w + x1]
            - self.sum[y1 * w + x0];
        s > 0
    }
}

/// `Pathfinder::CreatePath`: keep `path` if it still ends within 3 tiles
/// of `to` and its next point is in sight, else search again.
#[allow(clippy::too_many_arguments)]
pub fn create_path(
    path: &mut Vec<Vector2f>,
    g: &MGraph,
    s: &mut MSearch,
    map: ZMap,
    position: Vector2f,
    from: Vector2f,
    to: Vector2f,
    radius: f32,
    extra: &dyn Fn(u16, u16) -> f32,
) {
    if let (Some(&back), Some(&next)) = (path.last(), path.first()) {
        if back.distance_sq(to) < 9.0 && !diameter_hit(map, position, next, radius) {
            return;
        }
    }
    *path = g.find_path(s, map, from, to, extra);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    const R: f32 = 14.0 / 16.0;

    /// A room 20..=60 with a wall across x = 40 from y = 20 to 50.
    fn room() -> TileMap {
        let mut m = TileMap::empty();
        for i in 20..=60 {
            for (x, y) in [(i, 20), (i, 60), (20, i), (60, i)] {
                m.set(x, y, 1);
            }
        }
        for y in 20..=50 {
            m.set(40, y, 1);
        }
        m
    }

    fn graph(m: &TileMap) -> MGraph {
        MGraph::build(ZMap::new(m), R)
    }

    #[test]
    fn traversable_matches_can_overlap() {
        let m = room();
        let g = graph(&m);
        let z = ZMap::new(&m);
        for y in 15..65u16 {
            for x in 15..65u16 {
                let want =
                    !z.is_solid(x, y, FREQ) && z.can_overlap_tile(v2(x as f32, y as f32), R, FREQ);
                assert_eq!(g.is_traversable(x, y), want, "{x},{y}");
            }
        }
    }

    #[test]
    fn weights_near_wall() {
        let m = room();
        let g = graph(&m);
        // Wall column x = 20, open floor round y = 45 (far from others).
        assert_eq!(g.weight(21, 45), 100.0);
        assert_eq!(g.weight(22, 45), 3.0);
        assert_eq!(g.weight(24, 45), 1.5);
        assert_eq!(g.weight(26, 45), 1.0);
    }

    #[test]
    fn path_around_wall() {
        let m = room();
        let g = graph(&m);
        let mut s = MSearch::default();
        let p = g.find_path(
            &mut s,
            ZMap::new(&m),
            v2(30.5, 30.5),
            v2(50.5, 30.5),
            &|_, _| 0.0,
        );
        assert!(p.len() > 20);
        // It goes round the bottom of the dividing wall.
        assert!(p.iter().any(|q| q.y > 51.0));
        let last = *p.last().unwrap();
        assert!(last.distance(v2(50.5, 30.5)) < 1.5, "{last:?}");
    }

    #[test]
    fn path_points_clear_of_walls() {
        let m = room();
        let g = graph(&m);
        let mut s = MSearch::default();
        let z = ZMap::new(&m);
        let p = g.find_path(&mut s, z, v2(30.5, 30.5), v2(50.5, 30.5), &|_, _| 0.0);
        for q in &p {
            assert!(
                z.can_occupy_radius(*q, R, FREQ) || z.can_overlap_tile(*q, R, FREQ),
                "{q:?}"
            );
            assert!(!solid(z, q.x as i32, q.y as i32), "{q:?}");
        }
    }

    #[test]
    fn path_from_wall_hugging_start() {
        let m = room();
        let g = graph(&m);
        let mut s = MSearch::default();
        // Tile right against the wall: the ship can't be there.
        let p = g.find_path(
            &mut s,
            ZMap::new(&m),
            v2(21.1, 30.5),
            v2(35.5, 30.5),
            &|_, _| 0.0,
        );
        assert!(!p.is_empty());
    }

    #[test]
    fn no_path_between_regions() {
        let mut m = room();
        for y in 20..=60 {
            m.set(40, y, 1);
        }
        let g = graph(&m);
        let mut s = MSearch::default();
        let p = g.find_path(
            &mut s,
            ZMap::new(&m),
            v2(30.5, 30.5),
            v2(50.5, 30.5),
            &|_, _| 0.0,
        );
        assert!(p.is_empty());
    }

    #[test]
    fn mined_tiles_cost_more() {
        let m = room();
        let g = graph(&m);
        let mut s = MSearch::default();
        let z = ZMap::new(&m);
        let plain = g.find_path(&mut s, z, v2(25.5, 55.5), v2(35.5, 55.5), &|_, _| 0.0);
        assert!(plain.iter().all(|q| (q.y - 55.5).abs() < 2.0));
        // Mines across the straight line: the path bends round them.
        let mined = |x: u16, y: u16| {
            if x == 30 && (53..=57).contains(&y) {
                10.0
            } else {
                0.0
            }
        };
        let bent = g.find_path(&mut s, z, v2(25.5, 55.5), v2(35.5, 55.5), &mined);
        assert!(bent
            .iter()
            .all(|q| !(q.x as u16 == 30 && (53..=57).contains(&(q.y as u16)))));
    }

    #[test]
    fn create_path_keeps_path_in_sight() {
        let m = room();
        let g = graph(&m);
        let mut s = MSearch::default();
        let z = ZMap::new(&m);
        let mut path = vec![v2(30.5, 30.5), v2(33.5, 30.5)];
        create_path(
            &mut path,
            &g,
            &mut s,
            z,
            v2(30.5, 30.5),
            v2(30.5, 30.5),
            v2(34.5, 30.5),
            R,
            &|_, _| 0.0,
        );
        assert_eq!(path, vec![v2(30.5, 30.5), v2(33.5, 30.5)]);
        create_path(
            &mut path,
            &g,
            &mut s,
            z,
            v2(30.5, 30.5),
            v2(30.5, 30.5),
            v2(50.5, 30.5),
            R,
            &|_, _| 0.0,
        );
        assert!(path.len() > 20);
    }
}
