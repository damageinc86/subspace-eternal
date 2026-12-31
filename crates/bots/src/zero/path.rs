//! Translated from zero's `zero/path/Node.h`, `NodeProcessor.cpp/.h`,
//! `Pathfinder.cpp/.h` and `Path.h` (plushmonkey, MIT licence; see
//! THIRD_PARTY_NOTICES.md): the path graph for one ship radius and the A*
//! search over it.
//!
//! zero gives every bot its own 1024 x 1024 node array. Here the parts
//! that depend only on the map and the radius ([`Graph`]: which tiles a
//! ship can be on, edges, wall weights, areas) are built once and shared by
//! every bot of that radius, and the per-search scratch ([`Search`]: costs,
//! parents, open set) is one buffer reused by all searches. zero marks a
//! node "initialised" per search and clears the mark on the nodes a search
//! touched; a generation number per node does the same here. The search
//! visits nodes in the same order and gives the same paths.

use super::map::{fu16, OccupiedRect, ZMap, FIRST_DOOR, LAST_DOOR, SAFE};
use super::math::*;
use super::regions::RegionRegistry;

const N: usize = 1024;
const MAX_NODES: usize = N * N;
// Emergency deterministic ceiling for a single synchronous search.
const MAX_SEARCH_EXPANSIONS: usize = 100_000;

/// The edge weight for entering a safe zone from a tile that isn't one
/// (`kSafetyWeight`).
pub const SAFETY_WEIGHT: f32 = 300.0;
/// zero's bots weight tiles within this many tiles of a wall
/// (`BotController::UpdatePathfinder`: `wall_distance = 5`, exponential).
pub const WALL_DISTANCE: i32 = 5;

// Node flags (`NodeFlag_*`) that belong to the map and radius.
const TRAVERSABLE: u8 = 1 << 3;
const SAFETY: u8 = 1 << 4;
const DYNAMIC_EMPTY: u8 = 1 << 6;
// Per-search flags.
const OPENSET: u8 = 1 << 0;
const TOUCHED: u8 = 1 << 1;

/// `CoordOffset::FromIndex` order: N, S, W, E, NW, NE, SW, SE.
const NEIGHBOURS: [(i32, i32); 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// `EdgeSet`: bit i = neighbour i can be entered; `dynamic` bit i = that
/// neighbour is a door (its state must be checked when searching).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EdgeSet {
    pub set: u8,
    pub dynamic: u8,
}

impl EdgeSet {
    pub fn is_set(self, i: usize) -> bool {
        self.set & (1 << i) != 0
    }
    fn mark(&mut self, i: usize) {
        self.set |= 1 << i;
    }
    fn erase(&mut self, i: usize) {
        self.set &= !(1 << i);
    }
    fn dynamic_is_set(self, i: usize) -> bool {
        self.dynamic & (1 << i) != 0
    }
    fn dynamic_mark(&mut self, i: usize) {
        self.dynamic |= 1 << i;
    }
}

/// `IsDynamicTile`: a door, or tile 170 (zero writes 170 into an open door,
/// so it counts that id too; a flag tile thus makes a path "dynamic").
fn is_dynamic_tile(map: ZMap, x: u16, y: u16) -> bool {
    let id = map.tile_id(x, y);
    (FIRST_DOOR..=LAST_DOOR + 1).contains(&id)
}

/// `Path`: points (tile units) to fly through; `index` is the one being
/// flown to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub index: usize,
    pub points: Vec<Vector2f>,
    /// The search went past a door or brick: drop the path when doors or
    /// bricks change.
    pub dynamic: bool,
}

impl Path {
    pub fn clear(&mut self) {
        self.points.clear();
        self.index = 0;
        self.dynamic = false;
    }
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    pub fn advance(&mut self) -> Vector2f {
        if self.is_empty() {
            return Vector2f::default();
        }
        if self.index < self.points.len() {
            self.index += 1;
        }
        if self.index >= self.points.len() - 1 {
            return self.goal();
        }
        self.points[self.index]
    }
    pub fn is_done(&self) -> bool {
        self.points.is_empty() || self.index > self.points.len() - 1
    }
    pub fn is_on_goal_node(&self) -> bool {
        !self.points.is_empty() && self.index == self.points.len() - 1
    }
    pub fn current(&self) -> Vector2f {
        if self.points.is_empty() {
            return Vector2f::default();
        }
        if self.index >= self.points.len() - 1 {
            return self.goal();
        }
        self.points[self.index]
    }
    pub fn next(&self) -> Vector2f {
        if self.points.is_empty() {
            return Vector2f::default();
        }
        if self.index >= self.points.len() - 1 {
            return self.goal();
        }
        self.points[self.index + 1]
    }
    pub fn goal(&self) -> Vector2f {
        self.points.last().copied().unwrap_or_default()
    }
    pub fn remaining_distance(&self) -> f32 {
        if self.points.is_empty() || self.index >= self.points.len() - 1 {
            return 0.0;
        }
        (self.index..self.points.len() - 1)
            .map(|i| self.points[i].distance(self.points[i + 1]))
            .sum()
    }
    /// Whether a point still ahead lies on tile (x, y).
    pub fn contains(&self, x: i32, y: i32) -> bool {
        if self.points.is_empty() || self.index >= self.points.len() - 1 {
            return false;
        }
        self.points[self.index..self.points.len() - 1]
            .iter()
            .any(|p| p.x as i32 == x && p.y as i32 == y)
    }
}

/// The path graph for one ship radius (zero's `NodeProcessor` node flags,
/// weights and edges, plus the area registry).
pub struct Graph {
    pub radius: f32,
    flags: Vec<u8>,
    /// Fixed-point weight, 10 = 1.0 (`Node::weight`).
    weight: Vec<u8>,
    edges: Vec<EdgeSet>,
    /// Open tiles that nearby doors could block (`dynamic_points`).
    dynamic_points: Vec<(u16, u16)>,
    pub regions: RegionRegistry,
    /// The doors as last seen, to notice a change (`DoorToggleEvent`).
    doors_seen: u8,
    rects: Vec<OccupiedRect>,
}

#[inline]
fn idx(x: u16, y: u16) -> usize {
    y as usize * N + x as usize
}

impl Graph {
    /// `UpdatePathfinder` / `CreateMapWeights` for ships of `radius` tiles.
    pub fn build(map: ZMap, radius: f32) -> Self {
        let mut g = Graph {
            radius,
            flags: vec![0; MAX_NODES],
            weight: vec![10; MAX_NODES],
            edges: vec![EdgeSet::default(); MAX_NODES],
            dynamic_points: Vec::new(),
            regions: RegionRegistry::create_all(map, radius),
            doors_seen: map.map.doors_closed,
            rects: Vec::with_capacity(256),
        };
        // Every door open: the static picture the graph is built from.
        let mut empty_solid = vec![false; MAX_NODES];
        for y in 0..N as u16 {
            for x in 0..N as u16 {
                empty_solid[idx(x, y)] = map.is_solid_empty_doors(x, y, 0xFFFF);
            }
        }
        g.calculate_traversables(map, &empty_solid);
        g.calculate_edges(map, &empty_solid);
        g
    }

    /// `CalculateTraversables`.
    fn calculate_traversables(&mut self, map: ZMap, empty_solid: &[bool]) {
        let mut rects = std::mem::take(&mut self.rects);
        for y in 0..N as u16 {
            for x in 0..N as u16 {
                let i = idx(x, y);
                if empty_solid[i] {
                    continue;
                }
                let at = v2(x as f32, y as f32);
                if !map.can_overlap_tile(at, self.radius, 0xFFFF) {
                    continue;
                }
                self.flags[i] |= TRAVERSABLE;
                let n = map.all_occupied_rects(at, self.radius, 0xFFFF, &mut rects, false);
                // A tile only reachable diagonally.
                if n == 2
                    && rects[0].start_x != rects[1].start_x
                    && rects[0].start_y != rects[1].start_y
                {
                    self.flags[i] &= !TRAVERSABLE;
                }
                if map.is_door(x, y) {
                    self.flags[i] |= DYNAMIC_EMPTY;
                    self.dynamic_points.push((x, y));
                    continue;
                }
                if rects[..n].iter().any(|r| r.contains_door) {
                    self.flags[i] |= DYNAMIC_EMPTY;
                    self.dynamic_points.push((x, y));
                }
            }
        }
        self.rects = rects;
    }

    /// `CalculateEdges` (the free function: edges, weight, safety).
    fn calculate_edges(&mut self, map: ZMap, empty_solid: &[bool]) {
        let mut rects = std::mem::take(&mut self.rects);
        for y in 0..N as u16 {
            for x in 0..N as u16 {
                let i = idx(x, y);
                if empty_solid[i] {
                    continue;
                }
                let n = map.all_occupied_rects(
                    v2(x as f32, y as f32),
                    self.radius,
                    0xFFFF,
                    &mut rects,
                    false,
                );
                self.edges[i] = self.cardinal_edges(map, x, y, &rects[..n]);
                let mut weight = 1.0f32;
                let mut distance = wall_distance(empty_solid, x, y, WALL_DISTANCE);
                if distance < 1.0 {
                    distance = 1.0;
                }
                if distance < WALL_DISTANCE as f32 {
                    let inv = WALL_DISTANCE as f32 - distance;
                    weight = inv * inv;
                }
                self.weight[i] = weight_to_fixed(weight);
                if map.tile_id(x, y) == SAFE {
                    self.flags[i] |= SAFETY;
                }
            }
        }
        self.rects = rects;
    }

    /// The four cardinal edges out of (x, y), given the squares a ship can
    /// sit in round it (`NodeProcessor::CalculateEdges`; zero only ever
    /// fills the first four of its eight edge slots).
    fn cardinal_edges(&self, map: ZMap, x: u16, y: u16, rects: &[OccupiedRect]) -> EdgeSet {
        self.cardinal_edges_r(map, x, y, rects, self.radius)
    }

    fn cardinal_edges_r(
        &self,
        map: ZMap,
        x: u16,
        y: u16,
        rects: &[OccupiedRect],
        radius: f32,
    ) -> EdgeSet {
        let mut edges = EdgeSet::default();
        for (i, &(ox, oy)) in NEIGHBOURS.iter().enumerate().take(4) {
            let wx = (x as i32 + ox) as u16;
            let wy = (y as i32 + oy) as u16;
            if radius <= 0.5 {
                if map.is_solid_empty_doors(wx, wy, 0xFFFF) {
                    continue;
                }
            } else if !rects.iter().any(|r| r.contains(v2(wx as f32, wy as f32))) {
                continue;
            }
            if wx as usize >= N || wy as usize >= N {
                continue;
            }
            if self.flags[idx(wx, wy)] & TRAVERSABLE == 0 {
                continue;
            }
            edges.mark(i);
            if is_dynamic_tile(map, wx, wy) {
                edges.dynamic_mark(i);
            }
        }
        edges
    }

    /// `MarkDynamicNodes`, when the doors have changed since last seen.
    /// Returns whether they had.
    pub fn sync_doors(&mut self, map: ZMap) -> bool {
        if map.map.doors_closed == self.doors_seen {
            return false;
        }
        self.doors_seen = map.map.doors_closed;
        self.mark_dynamic();
        true
    }

    /// `MarkDynamicNodes` (after a door change).
    pub fn mark_dynamic(&mut self) {
        for &(x, y) in &self.dynamic_points {
            self.flags[idx(x, y)] |= DYNAMIC_EMPTY | TRAVERSABLE;
        }
    }

    pub fn is_dynamic_empty(&self, x: u16, y: u16) -> bool {
        (x as usize) < N && (y as usize) < N && self.flags[idx(x, y)] & DYNAMIC_EMPTY != 0
    }

    pub fn is_traversable(&self, x: u16, y: u16) -> bool {
        (x as usize) < N && (y as usize) < N && self.flags[idx(x, y)] & TRAVERSABLE != 0
    }

    pub fn weight(&self, x: u16, y: u16) -> f32 {
        self.weight[idx(x, y)] as f32 / 10.0
    }

    pub fn edges(&self, x: u16, y: u16) -> EdgeSet {
        self.edges[idx(x, y)]
    }

    /// `FindEdges`: the stored edges, minus doors that are shut now.
    pub fn find_edges(&self, map: ZMap, x: u16, y: u16) -> EdgeSet {
        let mut edges = self.edges[idx(x, y)];
        for (i, &(ox, oy)) in NEIGHBOURS.iter().enumerate() {
            if !edges.dynamic_is_set(i) {
                continue;
            }
            // DoorSolidMethod::Dynamic (zero's bots' setting).
            if map.is_solid((x as i32 + ox) as u16, (y as i32 + oy) as u16, 0xFFFF) {
                edges.erase(i);
            }
        }
        edges
    }

    /// `UpdateDynamicNode`: work out again whether a tile near doors can be
    /// flown through with the doors as they are now, and its edges.
    fn update_dynamic_node(&mut self, map: ZMap, x: u16, y: u16, frequency: u32) -> bool {
        self.update_dynamic_node_r(map, x, y, frequency, self.radius)
    }

    /// `UpdateDynamicNode` with zero's `ship_radius` argument (Trench Wars
    /// passes 0.85 when flooding the base).
    pub fn update_dynamic_node_r(
        &mut self,
        map: ZMap,
        x: u16,
        y: u16,
        frequency: u32,
        ship_radius: f32,
    ) -> bool {
        let i = idx(x, y);
        if self.flags[i] & DYNAMIC_EMPTY == 0 {
            return self.flags[i] & TRAVERSABLE != 0;
        }
        let at = v2(x as f32, y as f32);
        let mut rects = std::mem::take(&mut self.rects);
        let n = map.all_occupied_rects(at, ship_radius, frequency, &mut rects, true);
        let rects_now = &rects[..n];
        self.flags[i] &= !(DYNAMIC_EMPTY | TRAVERSABLE);
        self.edges[i] = EdgeSet::default();
        let result = 'r: {
            if n == 2
                && rects_now[0].start_x != rects_now[1].start_x
                && rects_now[0].start_y != rects_now[1].start_y
            {
                break 'r false;
            }
            if rects_now.iter().any(|r| r.contains(at)) {
                self.flags[i] |= TRAVERSABLE;
            }
            if self.flags[i] & TRAVERSABLE == 0 {
                break 'r false;
            }
            self.edges[i] = self.cardinal_edges_r(map, x, y, rects_now, ship_radius);
            true
        };
        self.rects = rects;
        result
    }
}

/// `Node::SetWeight`.
fn weight_to_fixed(v: f32) -> u8 {
    let calc = (v * 10.0) as u32;
    calc.min(255) as u8
}

/// `GetWallDistance`: distance to the nearest wall (doors open) within
/// `radius` tiles, or very far.
fn wall_distance(empty_solid: &[bool], x: u16, y: u16, radius: i32) -> f32 {
    let mut closest_sq = f32::MAX;
    for oy in -radius..=radius {
        for ox in -radius..=radius {
            let cx = (x as i32 + ox) as u16;
            let cy = (y as i32 + oy) as u16;
            let solid = (cx as usize) >= N || (cy as usize) >= N || empty_solid[idx(cx, cy)];
            if solid {
                let d = (ox * ox + oy * oy) as f32;
                if d < closest_sq {
                    closest_sq = d;
                }
            }
        }
    }
    closest_sq.sqrt()
}

/// Per-search scratch (zero's per-node `g`, `f`, `parent_id` and open/touched
/// flags, and the open set), shared by every search.
#[derive(PartialEq, Eq)]
struct LimitedQuery {
    start: (u16, u16),
    goal: (u16, u16),
    radius: u32,
    frequency: u32,
    greed: u32,
}

pub struct Search {
    g: Vec<f32>,
    f: Vec<f32>,
    parent: Vec<u32>,
    sflags: Vec<u8>,
    generation: Vec<u32>,
    current: u32,
    open: Vec<u32>,
    limited_map: Option<sim::map::TileMap>,
    limited_queries: std::collections::VecDeque<LimitedQuery>,
    successful_queries: std::collections::VecDeque<(LimitedQuery, Path)>,
    /// Nodes the last [`find_path`] expanded (0 when it answered from a
    /// cache or never searched): what that call cost.
    last_expansions: usize,
    /// Give up after so many: [`MAX_SEARCH_EXPANSIONS`], or fewer for a
    /// thrifty search ([`Search::thrifty`]).
    limit: usize,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            g: vec![0.0; MAX_NODES],
            f: vec![0.0; MAX_NODES],
            parent: vec![u32::MAX; MAX_NODES],
            sflags: vec![0; MAX_NODES],
            generation: vec![0; MAX_NODES],
            current: 0,
            open: Vec::with_capacity(4096),
            limited_map: None,
            limited_queries: std::collections::VecDeque::new(),
            successful_queries: std::collections::VecDeque::new(),
            last_expansions: 0,
            limit: MAX_SEARCH_EXPANSIONS,
        }
    }
}

/// The same bricks in the same places for the same teams. Their countdown
/// is left out: it changes every tick without changing any route.
fn same_bricks(a: &[sim::map::Brick], b: &[sim::map::Brick]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| (a.x, a.y, a.frequency) == (b.x, b.y, b.frequency))
}

impl Search {
    /// Nodes the last [`find_path`] expanded: 0 for an answer from a cache,
    /// [`MAX_SEARCH_EXPANSIONS`] for a search that gave up.
    pub fn last_expansions(&self) -> usize {
        self.last_expansions
    }

    /// Before a call that may do without a search: it cost nothing so far.
    pub fn begin(&mut self) {
        self.last_expansions = 0;
    }

    /// Until this is called with `false`, searches give up after a quarter
    /// of the usual work (some 4 ms). Forgets what the last one cost.
    pub fn thrifty(&mut self, on: bool) {
        self.last_expansions = 0;
        self.limit = MAX_SEARCH_EXPANSIONS / if on { 4 } else { 1 };
    }

    fn refresh_limited_map(&mut self, map: &sim::map::TileMap) {
        if self.limited_map.as_ref().is_none_or(|old| {
            !old.shares_tiles(map)
                || old.doors_closed != map.doors_closed
                || !same_bricks(&old.bricks, &map.bricks)
        }) {
            self.limited_queries.clear();
            self.successful_queries.clear();
            self.limited_map = Some(map.clone());
        }
    }

    /// `NodeProcessor::GetNode`: a node fresh for this search unless this
    /// search already met it.
    #[inline]
    fn node(&mut self, i: usize) {
        if self.generation[i] != self.current {
            self.generation[i] = self.current;
            self.parent[i] = u32::MAX;
            self.sflags[i] = 0;
            self.g[i] = 0.0;
            self.f[i] = 0.0;
        }
    }

    /// `NodeCompare` (std::less for the heap): a comes after b.
    #[inline]
    fn later(&self, a: u32, b: u32) -> bool {
        self.f[a as usize] > self.f[b as usize]
    }

    /// `std::push_heap` (libstdc++'s), reading each node's f as it is now.
    fn push(&mut self, node: u32) {
        self.open.push(node);
        let mut hole = self.open.len() - 1;
        while hole > 0 {
            let parent = (hole - 1) / 2;
            if !self.later(self.open[parent], node) {
                break;
            }
            self.open[hole] = self.open[parent];
            hole = parent;
        }
        self.open[hole] = node;
    }

    /// `std::pop_heap` + `pop_back` (libstdc++'s `__adjust_heap`).
    fn pop(&mut self) -> u32 {
        let top = self.open[0];
        let last = self.open.len() - 1;
        let value = self.open[last];
        let len = last;
        if len > 0 {
            let mut hole = 0usize;
            let mut second = 0usize;
            while len > 1 && second < (len - 1) / 2 {
                second = 2 * (second + 1);
                if self.later(self.open[second], self.open[second - 1]) {
                    second -= 1;
                }
                self.open[hole] = self.open[second];
                hole = second;
            }
            if len & 1 == 0 && second == (len - 2) / 2 {
                second = 2 * (second + 1);
                self.open[hole] = self.open[second - 1];
                hole = second - 1;
            }
            // __push_heap from `hole` up to the top.
            while hole > 0 {
                let parent = (hole - 1) / 2;
                if !self.later(self.open[parent], value) {
                    break;
                }
                self.open[hole] = self.open[parent];
                hole = parent;
            }
            self.open[hole] = value;
        }
        self.open.pop();
        top
    }
}

/// Reconstruct only a complete route, with a finite bound even if the
/// parent chain is malformed. A simple route cannot contain more nodes
/// than the graph itself.
fn route_back(parents: &[u32], start: usize, goal: usize) -> Option<Vec<usize>> {
    let mut back = Vec::new();
    let mut current = goal;
    while current != start {
        if back.len() >= parents.len() {
            return None;
        }
        let parent = *parents.get(current)? as usize;
        if parent >= parents.len() {
            return None;
        }
        back.push(current);
        current = parent;
    }
    Some(back)
}

/// `Pathfinder::FindPath`: a path (tile units) for a ship of `graph`'s
/// radius on `frequency` from `from` to `to`; empty if none.
pub fn find_path(
    graph: &mut Graph,
    search: &mut Search,
    map: ZMap,
    from: Vector2f,
    to: Vector2f,
    frequency: u32,
) -> Path {
    let as_zero = Effort {
        greed: 1.0,
        most: MAX_SEARCH_EXPANSIONS,
    };
    find_path_with(graph, search, map, from, to, frequency, as_zero)
}

/// How hard [`find_path_with`] looks for a way.
#[derive(Clone, Copy, Debug)]
pub struct Effort {
    /// How many times the distance still to go counts: above 1 (zero's)
    /// the way may be a little longer, but far fewer tiles are looked at.
    /// For wide open maps, where zero's search gives up.
    pub greed: f32,
    /// Give up after this many tiles.
    pub most: usize,
}

/// [`find_path`] with another [`Effort`] than zero's.
pub fn find_path_with(
    graph: &mut Graph,
    search: &mut Search,
    map: ZMap,
    from: Vector2f,
    to: Vector2f,
    frequency: u32,
    effort: Effort,
) -> Path {
    let mut timer = crate::perf::SearchTimer::new();
    let radius = graph.radius;
    let mut path = Path::default();
    let tp = |v: Vector2f| (fu16(v.x), fu16(v.y));
    search.last_expansions = 0;
    search.current = search.current.wrapping_add(1);
    if search.current == 0 {
        search.generation.iter_mut().for_each(|g| *g = u32::MAX);
        search.current = 1;
    }
    let valid = |p: (u16, u16)| (p.0 as usize) < N && (p.1 as usize) < N;

    let mut start = tp(from);
    let mut goal = tp(to);
    if !valid(start) || !valid(goal) {
        return path;
    }
    // Try another start or goal next to the asked one if a ship can't be
    // there.
    if !graph.is_traversable(start.0, start.1) {
        let center = v2(from.x.floor() + 0.5, from.y.floor() + 0.5);
        start = tp(center + normalize(from - center));
        if !graph.is_traversable(start.0, start.1) {
            return path;
        }
    }
    if !graph.is_traversable(goal.0, goal.1) {
        let center = v2(to.x.floor() + 0.5, to.y.floor() + 0.5);
        goal = tp(center + normalize(to - center));
        if !graph.is_traversable(goal.0, goal.1) {
            return path;
        }
    }
    if !graph.regions.is_connected(start, goal) {
        return path;
    }
    search.refresh_limited_map(map.map);
    let query = LimitedQuery {
        start,
        goal,
        radius: radius.to_bits(),
        frequency,
        greed: effort.greed.to_bits(),
    };
    if search.limited_queries.contains(&query) {
        return path;
    }
    if let Some((_, cached)) = search
        .successful_queries
        .iter()
        .find(|(key, _)| *key == query)
    {
        return cached.clone();
    }
    let (si, gi) = (idx(start.0, start.1), idx(goal.0, goal.1));
    search.node(si);
    search.node(gi);
    search.open.clear();
    search.sflags[si] |= TOUCHED | OPENSET;
    search.push(si as u32);
    let has_bricks = !map.map.bricks.is_empty();

    let mut expansions = 0;
    while !search.open.is_empty() {
        if expansions >= effort.most.min(search.limit) {
            timer.limited();
            // An identical deterministic search on unchanged geometry will
            // exhaust the same budget. Bound the negative cache per lane.
            // (A thrifty one says nothing about a whole one.)
            if search.limit == MAX_SEARCH_EXPANSIONS {
                if search.limited_queries.len() >= 256 {
                    search.limited_queries.pop_front();
                }
                search.limited_queries.push_back(query);
            }
            search.open.clear();
            search.last_expansions = expansions;
            return Path::default();
        }
        expansions += 1;
        timer.expanded(expansions);
        let node = search.pop() as usize;
        if node == gi {
            break;
        }
        search.sflags[node] &= !OPENSET;
        let (nx, ny) = ((node % N) as u16, (node / N) as u16);
        let edges = graph.find_edges(map, nx, ny);
        if edges.dynamic != 0 {
            path.dynamic = true;
        }
        for (i, &(ox, oy)) in NEIGHBOURS.iter().enumerate() {
            if !edges.is_set(i) {
                continue;
            }
            let (ex, ey) = ((nx as i32 + ox) as u16, (ny as i32 + oy) as u16);
            let e = idx(ex, ey);
            search.node(e);
            if graph.flags[e] & TRAVERSABLE == 0 {
                continue;
            }
            // A brick may stand here (zero's `NodeFlag_Brick`).
            if has_bricks && map.map.brick_at(ex as i64, ey as i64).is_some() {
                path.dynamic = true;
                if map.is_solid(ex, ey, frequency) {
                    continue;
                }
            }
            if graph.flags[e] & DYNAMIC_EMPTY != 0
                && !graph.update_dynamic_node(map, ex, ey, frequency)
            {
                continue;
            }
            let mut cost = search.g[node] + graph.weight[e] as f32 / 10.0;
            // Dear only on first entering a safe zone.
            if graph.flags[e] & SAFETY != 0 && graph.flags[node] & SAFETY == 0 {
                cost = search.g[node] + SAFETY_WEIGHT;
            }
            let (dx, dy) = (ex as i32 - goal.0 as i32, ey as i32 - goal.1 as i32);
            let h = ((dx * dx + dy * dy) as f32).sqrt();
            if cost < search.g[e] || search.sflags[e] & TOUCHED == 0 {
                search.g[e] = cost;
                search.f[e] = cost + h * effort.greed;
                search.parent[e] = node as u32;
                search.sflags[e] |= TOUCHED;
                if search.sflags[e] & OPENSET == 0 {
                    search.sflags[e] |= OPENSET;
                    search.push(e as u32);
                }
            }
        }
    }

    search.last_expansions = expansions;
    // Only when the goal was reached.
    if search.parent[gi] != u32::MAX {
        let Some(back) = route_back(&search.parent, si, gi) else {
            return path;
        };
        path.points
            .push(v2(start.0 as f32 + 0.5, start.1 as f32 + 0.5));
        for &n in back.iter().rev() {
            let pos = v2((n % N) as f32 + 0.5, (n / N) as f32 + 0.5);
            path.points
                .push(map.resolve_ship_collision(pos, radius, 0xFFFF));
        }
    }
    // Only store complete paths of bounded size. Each caller owns its
    // own path cursor, so advancing a returned route cannot mutate the cache.
    if !path.is_empty() && path.points.len() <= 2048 {
        if search.successful_queries.len() >= 128 {
            search.successful_queries.pop_front();
        }
        search.successful_queries.push_back((query, path.clone()));
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    const R14: f32 = 14.0 / 16.0;

    #[test]
    fn brick_countdown_does_not_clear_route_caches() {
        use sim::map::Brick;
        let brick = |remaining_ticks| Brick {
            x: 10,
            y: 10,
            frequency: 1,
            remaining_ticks,
        };
        assert!(same_bricks(&[brick(50)], &[brick(49)]));
        assert!(!same_bricks(&[brick(50)], &[]));
        assert!(!same_bricks(&[brick(50)], &[Brick { x: 11, ..brick(50) }]));
    }

    #[test]
    fn route_reconstruction_rejects_cycles_and_broken_parents() {
        assert_eq!(route_back(&[u32::MAX, 0, 1], 0, 2), Some(vec![2, 1]));
        assert_eq!(route_back(&[u32::MAX, 2, 1], 0, 2), None);
        assert_eq!(route_back(&[u32::MAX, u32::MAX, 1], 0, 2), None);
        assert_eq!(route_back(&[u32::MAX, 9], 0, 1), None);
    }

    #[test]
    fn heap_pops_lowest_f_first() {
        let mut s = Search {
            current: 1,
            ..Default::default()
        };
        let fs = [5.0, 1.0, 9.0, 3.0, 7.0, 2.0, 8.0, 0.5, 4.0];
        for (i, &f) in fs.iter().enumerate() {
            s.node(i);
            s.f[i] = f;
            s.push(i as u32);
        }
        let mut out = Vec::new();
        while !s.open.is_empty() {
            let n = s.pop() as usize;
            out.push(s.f[n]);
        }
        let mut sorted = fs.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(out, sorted);
    }

    #[test]
    fn weights_rise_near_walls() {
        // A wall along x = 100: (5 - d)^2 for d < 5, else 1.
        let mut m = TileMap::empty();
        for y in 0..1024 {
            m.set(100, y, 1);
        }
        let g = Graph::build(ZMap::new(&m), R14);
        assert_eq!(g.weight(101, 500), 16.0); // d = 1
        assert_eq!(g.weight(102, 500), 9.0);
        assert_eq!(g.weight(104, 500), 1.0); // d = 4: (5 - 4)^2
        assert_eq!(g.weight(106, 500), 1.0);
        // Tiles next to the map edge are near a wall too.
        assert_eq!(g.weight(0, 500), 16.0);
    }

    #[test]
    fn graph_in_a_two_tile_gap() {
        // Wall at x = 500 with a 2-tile gap at y 600..=601.
        let mut m = TileMap::empty();
        for y in 0..1024 {
            if y != 600 && y != 601 {
                m.set(500, y, 1);
            }
        }
        let g = Graph::build(ZMap::new(&m), R14);
        assert!(g.is_traversable(500, 600) && g.is_traversable(500, 601));
        // Through the gap: east-west edges on both rows.
        let e = g.edges(500, 600);
        assert!(e.is_set(2) && e.is_set(3), "{e:?}");
        // A tile next to the wall but beside the gap is still fine (the ship
        // covers it with part of itself).
        assert!(g.is_traversable(499, 599));
    }

    #[test]
    fn a_thrifty_search_gives_up_sooner_and_spoils_nothing() {
        // Behind a wall as high as the map with one gap far away.
        let mut m = TileMap::empty();
        for y in (0..1024).filter(|y| !(100..110).contains(y)) {
            m.set(500, y, 1);
        }
        let map = ZMap::new(&m);
        let (mut g, mut s) = (Graph::build(map, R14), Search::default());
        let (from, to) = (v2(480.5, 300.5), v2(520.5, 300.5));
        s.thrifty(true);
        assert!(find_path(&mut g, &mut s, map, from, to, 0).is_empty());
        assert_eq!(s.last_expansions(), MAX_SEARCH_EXPANSIONS / 4);
        s.thrifty(false);
        assert_eq!(s.last_expansions(), 0);
        assert!(!find_path(&mut g, &mut s, map, from, to, 0).is_empty());
        assert!(s.last_expansions() > MAX_SEARCH_EXPANSIONS / 4);
    }

    #[test]
    fn path_threads_a_two_tile_gap() {
        let mut m = TileMap::empty();
        for y in 0..1024 {
            if y != 600 && y != 601 {
                m.set(500, y, 1);
            }
        }
        let z = ZMap::new(&m);
        let mut g = Graph::build(z, R14);
        let mut s = Search::default();
        let p = find_path(&mut g, &mut s, z, v2(480.5, 590.5), v2(520.5, 590.5), 0);
        assert!(!p.is_empty());
        assert_eq!(p.points[0], v2(480.5, 590.5));
        assert_eq!(p.goal(), v2(520.5, 590.5));
        // It goes through the gap, every point a ship can sit on.
        assert!(p
            .points
            .iter()
            .any(|q| q.x as i32 == 500 && (600.0..602.0).contains(&q.y)));
        for q in &p.points {
            assert!(
                !z.cast_ship(*q, 0, R14 - 1.0 / 16.0, *q + v2(0.001, 0.0))
                    .hit,
                "{q:?}"
            );
        }
        // Path points in the gap are pushed off its walls: a 14 px ship
        // there has 4 px to spare, so 600.875..=601.125.
        for q in p.points.iter().filter(|q| q.x as i32 == 500) {
            assert!((600.875..=601.125).contains(&q.y), "{q:?}");
        }
        // A second search reuses the route and owns an independent cursor.
        assert_eq!(s.successful_queries.len(), 1);
        let mut p2 = find_path(&mut g, &mut s, z, v2(480.5, 590.5), v2(520.5, 590.5), 0);
        assert_eq!(p, p2);
        p2.advance();
        assert_eq!(s.successful_queries[0].1.index, 0);
        assert_eq!(s.successful_queries.len(), 1);
    }

    #[test]
    fn doors_block_until_open() {
        // Wall at x = 500 with a 2-tile door gap at y 600..=601.
        let mut m = TileMap::empty();
        for y in 0..1024 {
            m.set(500, y, if y == 600 || y == 601 { 162 } else { 1 });
        }
        let mut g = Graph::build(ZMap::new(&m), R14);
        let mut s = Search::default();
        let (a, b) = (v2(480.5, 600.5), v2(520.5, 600.5));
        let p = find_path(&mut g, &mut s, ZMap::new(&m), a, b, 0);
        assert!(p.is_empty(), "door shut");
        m.doors_closed = 0;
        assert!(g.sync_doors(ZMap::new(&m)));
        let p = find_path(&mut g, &mut s, ZMap::new(&m), a, b, 0);
        assert!(!p.is_empty(), "door open");
        assert!(p.dynamic);
        assert_eq!(s.successful_queries.len(), 1);
        m.doors_closed = 0xFF;
        assert!(g.sync_doors(ZMap::new(&m)));
        let p = find_path(&mut g, &mut s, ZMap::new(&m), a, b, 0);
        assert!(p.is_empty(), "shut again");
        assert!(s.successful_queries.is_empty());
    }

    #[test]
    fn unconnected_is_empty_and_safe_zones_are_avoided() {
        let mut m = TileMap::empty();
        for y in 0..1024 {
            m.set(500, y, 1);
        }
        // A safe-zone strip in the way, with a short way round it (20 tiles
        // each side: much less than the 300 it costs to enter it).
        for y in 480..=520 {
            m.set(300, y, SAFE);
        }
        let z = ZMap::new(&m);
        let mut g = Graph::build(z, R14);
        let mut s = Search::default();
        assert!(find_path(&mut g, &mut s, z, v2(400.5, 400.5), v2(600.5, 400.5), 0).is_empty());
        let p = find_path(&mut g, &mut s, z, v2(290.5, 500.5), v2(310.5, 500.5), 0);
        assert!(!p.is_empty());
        assert!(
            p.points
                .iter()
                .all(|q| q.x as i32 != 300 || !(480..=520).contains(&(q.y as i32))),
            "should go round the safe zone (300 per entry is dearer)"
        );
    }
}

#[cfg(test)]
mod trench {
    use super::*;
    use sim::map::TileMap;

    /// Timing only: `cargo test --release -p bots trench_graph -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn trench_graph_build_time() {
        let m = TileMap::from_lvl(include_bytes!("../../../../assets/maps/trench.lvl")).unwrap();
        let t = std::time::Instant::now();
        let _r = RegionRegistry::create_all(ZMap::new(&m), 14.0 / 16.0);
        println!("regions {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let g = Graph::build(ZMap::new(&m), 14.0 / 16.0);
        println!(
            "build {:?}, {} dynamic points",
            t.elapsed(),
            g.dynamic_points.len()
        );
    }
}
