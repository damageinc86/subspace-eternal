//! Independent Warzone copy of Marvin corridor navigation.
mod gates;
pub mod graph;
mod influence;
pub mod rays;
pub mod regions;
pub mod steer;
mod survey;
pub mod tactics;
#[cfg(test)]
pub mod testkit;

use crate::zero::map::ZMap;
use crate::zero::math::{normalize, v2, Vector2f};
use sim::ship::Input;
use sim::world::World;
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{self, Receiver, SyncSender};
use steer::{MMe, MSteer, Override};
pub use survey::Survey;

type Reply = (Vec<Vector2f>, bool);

struct Request {
    map: sim::map::TileMap,
    radius: i64,
    from: Vector2f,
    goal: Vector2f,
    /// `DoorMode` and `DoorDelay`, for what a door costs.
    doors: (i16, i16),
    reply: mpsc::Sender<Reply>,
}

/// Routes longer than this (points) are worth keeping for teammates.
const SHARED_LENGTH: usize = 40;
/// Searches that can wait at once (a bot asks for one at a time).
const QUEUE: usize = 64;
/// Routes kept at once.
const SHARED_ROUTES: usize = 64;
/// How far (tiles) from a kept route a ship may join it.
const JOIN: f32 = 24.0;

/// A route teammates can join: ship radius, goal tile, the points.
struct Shared {
    radius: i64,
    goal: (i32, i32),
    points: Vec<Vector2f>,
}

/// One bounded worker per arena; the simulation never waits on it.
#[derive(Default)]
pub struct Cache {
    worker: Option<SyncSender<Request>>,
    shared: VecDeque<Shared>,
    shared_map: Option<sim::map::TileMap>,
    open_worker: Option<SyncSender<OpenRequest>>,
}

impl Cache {
    /// Keep a found route for teammates heading the same way (the longest
    /// one to each goal).
    fn share(
        &mut self,
        planned: &sim::map::TileMap,
        radius: i64,
        goal: Vector2f,
        points: &[Vector2f],
    ) {
        if points.len() < SHARED_LENGTH {
            return;
        }
        self.check_map(planned);
        let goal = (goal.x as i32, goal.y as i32);
        if let Some(s) = self
            .shared
            .iter_mut()
            .find(|s| s.radius == radius && s.goal == goal)
        {
            if points.len() > s.points.len() {
                s.points = points.to_vec();
            }
            return;
        }
        if self.shared.len() >= SHARED_ROUTES {
            self.shared.pop_front();
        }
        self.shared.push_back(Shared {
            radius,
            goal,
            points: points.to_vec(),
        });
    }

    fn check_map(&mut self, planned: &sim::map::TileMap) {
        if self
            .shared_map
            .as_ref()
            .is_none_or(|m| !m.shares_tiles(planned) || m.doors_closed != planned.doors_closed)
        {
            self.shared.clear();
            self.shared_map = Some(planned.clone());
        }
    }

    /// The rest of a kept route to `goal`, from the furthest point along it
    /// that the ship can fly straight to.
    fn join(
        &mut self,
        planned: &sim::map::TileMap,
        radius: i64,
        me: &MMe,
        goal: Vector2f,
    ) -> Option<Vec<Vector2f>> {
        self.check_map(planned);
        let map = ZMap::new(planned);
        // The point that a ship at `at` could fly straight to, looking from
        // the `from_end` of the route.
        let seen = |points: &[Vector2f], at: Vector2f, from_end: bool| {
            let n = points.len();
            (0..n)
                .map(|k| if from_end { n - 1 - k } else { k })
                .find(|&i| {
                    points[i].distance_sq(at) <= JOIN * JOIN
                        && !rays::diameter_hit(map, at, points[i], me.radius)
                })
        };
        let tile = (goal.x as i32, goal.y as i32);
        if let Some(s) = self
            .shared
            .iter()
            .find(|s| s.radius == radius && s.goal == tile)
        {
            if let Some(i) = seen(&s.points, me.position, true) {
                return Some(s.points[i..].to_vec());
            }
        }
        // Or a route that passes both of us, flown either way.
        for s in self.shared.iter().filter(|s| s.radius == radius) {
            let Some(to) = seen(&s.points, goal, false) else {
                continue;
            };
            let Some(from) = seen(&s.points, me.position, true) else {
                continue;
            };
            let mut way: Vec<Vector2f> = if from <= to {
                s.points[from..=to].to_vec()
            } else {
                // Further along than the goal: come back along it.
                let from = seen(&s.points, me.position, false).unwrap_or(from).max(to);
                s.points[to..=from].iter().rev().copied().collect()
            };
            way.push(goal);
            return Some(way);
        }
        None
    }

    fn request(
        &mut self,
        world: &World,
        planned: &sim::map::TileMap,
        radius: i64,
        from: Vector2f,
        goal: Vector2f,
    ) -> Option<Receiver<Reply>> {
        let worker = self.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::sync_channel::<Request>(QUEUE);
            std::thread::spawn(move || {
                let mut graphs = BTreeMap::new();
                let mut search = graph::MSearch::default();
                let mut previous: Option<sim::map::TileMap> = None;
                while let Ok(req) = rx.recv() {
                    if previous.as_ref().is_none_or(|m| {
                        !m.shares_tiles(&req.map) || m.doors_closed != req.map.doors_closed
                    }) {
                        graphs.clear();
                        previous = Some(req.map.clone());
                    }
                    let map = ZMap::new(&req.map);
                    let g = graphs
                        .entry(req.radius)
                        .or_insert_with(|| graph::MGraph::build(map, req.radius as f32 / 16.0));
                    let connected = g
                        .regions
                        .is_connected((req.from.x, req.from.y), (req.goal.x, req.goal.y));
                    let path = g.find_path(&mut search, map, req.from, req.goal, &|x, y| {
                        gates::door_cost(map, req.doors, x, y)
                    });
                    let _ = req.reply.send((path, connected));
                }
            });
            tx
        });
        let (tx, rx) = mpsc::channel();
        worker
            .try_send(Request {
                map: planned.clone(),
                radius,
                from,
                goal,
                doors: (world.arena.door_mode, world.arena.door_delay),
                reply: tx,
            })
            .ok()?;
        Some(rx)
    }
}

/// Can the ship get to `to` in a straight line? Close by, only its middle
/// has to: a ship slightly off centre still lines up with a gap two tiles
/// wide on the way in, sliding along the walls.
fn can_make(map: ZMap, from: Vector2f, to: Vector2f, radius: f32) -> bool {
    if from.distance_sq(to) <= 16.0 {
        !rays::diameter_hit(map, from, to, 0.0)
    } else {
        !rays::diameter_hit(map, from, to, radius)
    }
}

/// Is there a wall just beyond the ship on both sides at `p`?
fn tight(map: ZMap, p: Vector2f, radius: f32) -> bool {
    let r = radius + 0.4;
    let wall = |x: f32, y: f32| rays::solid(map, (p.x + x) as i32, (p.y + y) as i32);
    (wall(0.0, -r) && wall(0.0, r)) || (wall(-r, 0.0) && wall(r, 0.0))
}

#[derive(Default)]
pub struct Navigator {
    path: VecDeque<Vector2f>,
    goal: Option<Vector2f>,
    last_search: Option<u32>,
    pending: Option<Receiver<Reply>>,
    pub diagnostic: String,
    /// The route leads to where the goal was; a new one is wanted.
    stale: bool,
    wall_force: Vector2f,
    wall_tick: Option<u32>,
    breadcrumbs: VecDeque<Vector2f>,
    combat_goal: Option<Vector2f>,
    combat_tick: Option<u32>,
    progress: Option<(Vector2f, u32)>,
    assault_room: Option<Vector2f>,
    combat_anchor: bool,
    influence: influence::Influence,
    influence_tick: Option<u32>,
    mine_tick: Option<u32>,
    mine_position: Option<Vector2f>,
}

impl Navigator {
    #[cfg(test)]
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// No way known yet.
    pub fn searching(&self) -> bool {
        self.path.is_empty()
    }

    pub fn travel(
        &mut self,
        world: &World,
        id: u16,
        goal: Vector2f,
        cache: &mut Cache,
    ) -> Option<Input> {
        self.navigate(world, id, goal, cache, None)
    }

    /// Anchor and rusher combat reuse asynchronous navigation.
    pub fn assault(
        &mut self,
        world: &World,
        id: u16,
        room: Vector2f,
        cache: &mut Cache,
        anchor: bool,
    ) -> Option<Input> {
        let m = MMe::read(world, id)?;
        let p = &world.players[id as usize];
        let map = ZMap::new(&world.map);
        if self.assault_room != Some(room) || self.combat_anchor != anchor {
            self.assault_room = Some(room);
            self.combat_anchor = anchor;
            self.breadcrumbs.clear();
            self.combat_goal = None;
            self.combat_tick = None;
        }
        if self
            .breadcrumbs
            .back()
            .is_none_or(|at| at.distance(m.position) >= 4.0)
        {
            if self.breadcrumbs.len() >= 64 {
                self.breadcrumbs.pop_front();
            }
            self.breadcrumbs.push_back(m.position);
        }
        let energy = p.ship.energy as f32 / p.ship.max_energy.max(1) as f32;
        let mut enemy = None;
        let mut near = f32::MAX;
        for q in &world.players {
            if q.left || !q.in_game || q.spectating || q.is_dead() || q.frequency == p.frequency {
                continue;
            }
            let at = crate::zero::steering::to_tiles(q.ship.x, q.ship.y);
            let d = m.position.distance(at);
            if d < near && d <= 100.0 && !rays::diameter_hit(map, m.position, at, 0.0) {
                near = d;
                enemy = Some((q, at));
            }
        }
        if anchor
            && self
                .influence_tick
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 10)
        {
            self.influence.refresh(world, id, m.position);
            self.influence_tick = Some(world.tick);
        }
        let incoming =
            anchor && influence::avoid(map, &self.influence, m.position, m.velocity, m.thrust);
        let backing = anchor
            && enemy.is_some_and(|(q, _)| {
                let weapons = &world.ships[q.kind.index()].weapons;
                let reach = weapons.bullet_speed as f32 / 160.0
                    * world.arena.weapons.bullet_alive_time as f32
                    / 100.0;
                let (friendly, hostile) = tactics::local_strength(world, id, m.position);
                let balance = tactics::pressure_margin(friendly, hostile);
                incoming
                    || near
                        < tactics::anchor_distance(reach, m.velocity.length(), m.thrust, energy)
                            * balance
            });
        if self
            .combat_tick
            .is_none_or(|t| world.tick.wrapping_sub(t) >= 50)
        {
            let mut goal = room;
            if anchor && !backing && !incoming {
                // Support the forward group from the route it is using.
                // Only use a teammate that is visibly ahead of us and
                // progressing toward the same objective.
                let front = world
                    .players
                    .iter()
                    .filter(|q| {
                        q.id != id
                            && !q.left
                            && q.in_game
                            && !q.spectating
                            && !q.is_dead()
                            && q.frequency == p.frequency
                            && q.attached_to.is_none()
                    })
                    .map(|q| crate::zero::steering::to_tiles(q.ship.x, q.ship.y))
                    .filter(|&at| {
                        at.distance(room) + 4.0 < m.position.distance(room)
                            && at.distance(m.position) <= 45.0
                            && !rays::diameter_hit(map, m.position, at, m.radius)
                    })
                    .min_by(|a, b| {
                        a.distance_sq(m.position)
                            .total_cmp(&b.distance_sq(m.position))
                    });
                if let Some(front) = front {
                    let direction = normalize(front - m.position);
                    let support = front - direction * 12.0;
                    if !rays::diameter_hit(map, m.position, support, m.radius) {
                        goal = support;
                    }
                }
            }
            if !anchor {
                if let Some((_, at)) = enemy {
                    // Fight in the corridor rather than blindly flying through
                    // a visible defender. Resume flagroom advance after contact.
                    if at.distance(room) < m.position.distance(room) + 10.0 {
                        let gap = tactics::rusher_gap(energy);
                        let direction = normalize(at - m.position);
                        let contact = at - direction * gap;
                        if !rays::diameter_hit(map, m.position, contact, m.radius) {
                            goal = contact;
                        }
                    }
                }
            }
            if backing {
                if let Some((_, at)) = enemy {
                    if let Some(&rear) = self.breadcrumbs.iter().rev().find(|&&point| {
                        point.distance(m.position) >= 5.0
                            && point.distance(at) > near + 2.0
                            && !rays::diameter_hit(map, m.position, point, m.radius)
                    }) {
                        goal = rear;
                    } else if self.combat_goal.is_some_and(|rear| {
                        rear.distance(at) > near + 2.0
                            && !rays::diameter_hit(map, m.position, rear, m.radius)
                    }) {
                        goal = self.combat_goal.unwrap_or(room);
                    } else {
                        // Retreat along an available traversable direction, not blindly
                        // through a wall when no breadcrumb is visible.
                        goal = tactics::retreat_point(map, &m, at).unwrap_or(m.position);
                    }
                }
            }
            if incoming && enemy.is_none() {
                goal = self
                    .breadcrumbs
                    .iter()
                    .rev()
                    .copied()
                    .find(|&rear| {
                        rear.distance(m.position) >= 5.0
                            && self.influence.value(rear) < 0.15
                            && !rays::diameter_hit(map, m.position, rear, m.radius)
                    })
                    .unwrap_or(m.position);
            }
            if self.combat_goal.is_none_or(|old| old.distance(goal) >= 3.0) || goal == room {
                self.combat_goal = Some(goal);
            }
            self.combat_tick = Some(world.tick);
        }
        let goal = self.combat_goal.unwrap_or(room);
        let mut keys = self.navigate(world, id, goal, cache, Some(anchor))?;
        if backing && !rays::diameter_hit(map, m.position, goal, m.radius) {
            if let Some((_, at)) = enemy {
                let way = normalize(goal - m.position);
                if let Some(facing) =
                    tactics::face_enemy_keys(m.heading, normalize(at - m.position), way)
                {
                    keys = facing;
                }
            }
        }
        keys.afterburner = tactics::afterburner_wanted(
            keys.forward || keys.backward,
            energy,
            tactics::nearest_enemy(world, id),
            backing,
        );
        if anchor
            && !backing
            && enemy.is_none()
            && world.tick % 10 == u32::from(id) % 10
            && self
                .mine_tick
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 4500)
            && self
                .mine_position
                .is_none_or(|at| at.distance(m.position) >= 5.0)
            && tactics::mine_opportunity(world, id, &m, room)
        {
            keys.mine = true;
            self.mine_tick = Some(world.tick);
            self.mine_position = Some(m.position);
        }
        Some(keys)
    }

    fn navigate(
        &mut self,
        world: &World,
        id: u16,
        goal: Vector2f,
        cache: &mut Cache,
        assault: Option<bool>,
    ) -> Option<Input> {
        let m = MMe::read(world, id)?;
        // Plan with the doors open; each one is waited for on arrival.
        let planned = gates::planning_map(&world.map, &world.arena);
        let map = ZMap::new(&planned);
        let radius = world.ships[world.players[id as usize].kind.index()].radius_pixels();
        // Marks can lie in slots just wide enough for a ship: aim for where
        // it fits, not the middle of a tile.
        let goal = graph::occupy_center(map, goal, m.radius);
        // A moving target that has barely moved keeps the route.
        let drifted = self
            .goal
            .is_some_and(|old| old != goal && old.distance(goal) < 3.0)
            && self
                .path
                .back()
                .is_some_and(|&end| !rays::diameter_hit(map, end, goal, m.radius));
        if drifted {
            self.goal = Some(goal);
            self.path.push_back(goal);
        }
        // One that has moved further is still flown toward by the old route
        // until the new one is found.
        let follow = !self.path.is_empty()
            && self
                .goal
                .is_some_and(|old| old != goal && old.distance(goal) < 40.0);
        if follow {
            self.goal = Some(goal);
            self.stale = true;
        }
        if self.goal != Some(goal) {
            self.stale = false;
            self.path.clear();
            self.goal = Some(goal);
            self.last_search = None;
            self.pending = None;
            self.wall_force = Vector2f::default();
            self.wall_tick = None;
            self.progress = None;
        }
        if m.position.distance(goal) > 1.5 {
            match self.progress {
                Some((at, since)) if at.distance(m.position) < 1.5 => {
                    if world.tick.wrapping_sub(since) >= 350 && self.pending.is_none() {
                        self.path.clear();
                        self.last_search = None;
                        self.progress = Some((m.position, world.tick));
                        self.diagnostic = "stalled: refreshing route from current position".into();
                    }
                }
                _ => self.progress = Some((m.position, world.tick)),
            }
        } else {
            self.progress = None;
        }
        if m.position.distance(goal) < 0.5 {
            let mut steering = MSteer::default();
            steering.arrive(&m, goal, v2(0.0, 0.0));
            return Some(steering.steer(&m, 1.0 / 60.0, Override::None));
        }
        // A short unobstructed final approach does not need a graph search.
        // Use the same corridor steering and wall avoidance as routed travel.
        if m.position.distance_sq(goal) <= 576.0
            && !rays::diameter_hit(map, m.position, goal, m.radius)
        {
            self.pending = None;
            self.path.clear();
            self.path.push_back(goal);
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((path, connected)) => {
                    self.diagnostic = format!("route points={}, connected={connected}, from={:?}, goal={goal:?}, radius={radius}", path.len(), m.position);
                    if !path.is_empty() || self.path.is_empty() {
                        cache.share(&planned, radius, goal, &path);
                        self.path = path.into();
                    }
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        // A worker's first waypoint describes its request-time position.
        // Reconnect to a visible forward waypoint if the ship has moved
        // while that request was in flight. Bound ray work per tick.
        if self
            .path
            .front()
            .is_some_and(|&p| !can_make(map, m.position, p, m.radius))
        {
            let reconnect = self
                .path
                .iter()
                .take(48)
                .enumerate()
                .rev()
                .find_map(|(i, &p)| {
                    (p.distance_sq(m.position) <= 400.0
                        && !rays::diameter_hit(map, m.position, p, m.radius))
                    .then_some(i)
                });
            if let Some(i) = reconnect {
                self.path.drain(..i);
            }
        }
        let blocked = self
            .path
            .front()
            .is_none_or(|&p| !can_make(map, m.position, p, m.radius));
        // A teammate may already know the way.
        let blocked = blocked
            && match cache.join(&planned, radius, &m, goal) {
                Some(path) => {
                    self.path = path.into();
                    self.pending = None;
                    false
                }
                None => true,
            };
        let blocked = blocked || self.stale;
        if blocked
            && self.pending.is_none()
            && self
                .last_search
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 200)
        {
            self.pending = cache.request(world, &planned, radius, m.position, goal);
            self.stale &= self.pending.is_none();
            self.last_search = Some(if self.pending.is_some() {
                world.tick
            } else {
                world.tick.wrapping_sub(180)
            });
            if self.pending.is_none() {
                self.diagnostic = "route queue busy".into();
            }
        }
        if self.path.is_empty() {
            // Brake while waiting for a worker rather than drifting away
            // from the entrance. Direct movement is allowed only if clear.
            let mut steering = MSteer::default();
            let target = if rays::diameter_hit(map, m.position, goal, m.radius) {
                m.position
            } else {
                goal
            };
            steering.arrive(&m, target, v2(0.0, 0.0));
            return Some(steering.steer(&m, 1.0 / 60.0, Override::None));
        }
        // Copied from Base Duel FollowPathNode: cull visible points and
        // retain speed through corners, stopping only at the destination.
        if self.path.len() > 1
            && m.position.x as u16 == self.path[0].x as u16
            && m.position.y as u16 == self.path[0].y as u16
        {
            self.path.pop_front();
        }
        for _ in 0..24 {
            if self.path.len() <= 1
                || rays::diameter_hit(map, m.position, self.path[1], m.radius * 1.055)
            {
                break;
            }
            self.path.pop_front();
        }
        let current = self.path[0];
        if !can_make(map, m.position, current, m.radius) {
            let mut steering = MSteer::default();
            steering.arrive(&m, m.position, v2(0.0, 0.0));
            return Some(steering.steer(&m, 1.0 / 60.0, Override::None));
        }
        if let Some(hold) = gates::hold(world, map, &m, self.path.iter().copied()) {
            // Wait short of the door, nose to it, ready to go.
            self.progress = None;
            let mut steering = MSteer::default();
            steering.arrive(&m, hold.at, v2(0.0, 0.0));
            if m.position.distance(hold.at) < 1.0 && m.velocity.length() < 1.5 {
                steering = MSteer::default();
                steering.face(&m, hold.gate);
            }
            return Some(steering.steer(&m, 1.0 / 60.0, Override::None));
        }
        let mut steering = MSteer::default();
        match self.path.get(1).copied() {
            Some(next) if current.distance(m.position) > 0.5 => {
                steering.arrive_through(&m, current, next);
            }
            _ => steering.arrive(&m, current, v2(0.0, 0.0)),
        }
        // Lining up for a tight gap: the walls' push would shove the ship
        // off its centre line and into the edge.
        let lining_up = current.distance_sq(m.position) < 144.0
            && tight(map, current, m.radius)
            && can_make(map, m.position, current, m.radius);
        if !lining_up && current.distance_sq(m.position) < 400.0 && m.velocity.length() > 0.1 {
            if self
                .wall_tick
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 3)
            {
                let mut walls = MSteer::default();
                walls.avoid_walls(&m, map, 35.0);
                self.wall_force = walls.delta;
                self.wall_tick = Some(world.tick);
            }
            steering.delta += self.wall_force;
        } else {
            self.wall_tick = None;
            self.wall_force = Vector2f::default();
        }
        if assault == Some(false) && m.position.distance(current) > 2.0 {
            // Use copied rusher separation only where its resulting movement
            // stays clear of walls; narrow corridors keep route priority.
            let mut separated = MSteer::default();
            tactics::keep_apart(world, id, &m, &mut separated);
            let desired = normalize(steering.delta + separated.delta * 0.35);
            if desired.dot(normalize(current - m.position)) > 0.35
                && !rays::diameter_hit(map, m.position, m.position + desired * 3.0, m.radius)
            {
                steering.delta += separated.delta * 0.35;
            }
        }
        let mut keys = steering.steer(&m, 1.0 / 60.0, Override::None);
        // Copied Base Duel near-stationary turn/thrust recovery.
        if m.velocity.length() < 2.0 && steering.delta.length_sq() > 0.0 {
            let way = normalize(steering.delta);
            let along = m.heading.dot(way);
            let end = if along >= 0.0 {
                m.heading
            } else {
                m.heading * -1.0
            };
            let cross = end.x * way.y - end.y * way.x;
            keys = Input::NONE;
            if end.dot(way) < 0.988 {
                keys.left = cross < 0.0;
                keys.right = !keys.left;
            }
            keys.forward = along > 0.35;
            keys.backward = along < -0.35;
        }
        Some(keys)
    }
}

struct OpenRequest {
    map: sim::map::TileMap,
    radius: i64,
    frequency: u32,
    from: Vector2f,
    goal: Vector2f,
    reply: mpsc::Sender<crate::zero::path::Path>,
}

impl Cache {
    fn request_open(
        &mut self,
        world: &World,
        me: &crate::zero::steering::Me,
        goal: Vector2f,
    ) -> Option<Receiver<crate::zero::path::Path>> {
        use crate::zero::path::{find_path, Graph, Search};
        let worker = self.open_worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::sync_channel::<OpenRequest>(QUEUE);
            std::thread::spawn(move || {
                let mut graphs = BTreeMap::new();
                let mut search = Search::default();
                let mut previous: Option<sim::map::TileMap> = None;
                while let Ok(req) = rx.recv() {
                    if previous.as_ref().is_none_or(|m| !m.shares_tiles(&req.map)) {
                        graphs.clear();
                        previous = Some(req.map.clone());
                    }
                    let map = ZMap::new(&req.map);
                    let graph = graphs
                        .entry(req.radius)
                        .or_insert_with(|| Graph::build(map, req.radius as f32 / 16.0));
                    graph.sync_doors(map);
                    let path =
                        find_path(graph, &mut search, map, req.from, req.goal, req.frequency);
                    let _ = req.reply.send(path);
                }
            });
            tx
        });
        let (tx, rx) = mpsc::channel();
        worker
            .try_send(OpenRequest {
                map: world.map.clone(),
                radius: (me.radius * 16.0).round() as i64,
                frequency: u32::from(me.frequency),
                from: me.position,
                goal,
                reply: tx,
            })
            .ok()?;
        Some(rx)
    }
}

/// Keeps Zero's existing open-space steering, but never runs A* on the
/// simulation thread. Moving targets tolerate a small amount of drift.
#[derive(Default)]
pub struct OpenNavigator {
    goal: Option<Vector2f>,
    last_request: Option<u32>,
    pending: Option<Receiver<crate::zero::path::Path>>,
    progress: Option<(Vector2f, u32)>,
    no_route: Option<u32>,
    /// The route leads to where the goal was.
    stale: bool,
}

impl OpenNavigator {
    #[cfg(test)]
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// Open-space routing found no way (the goal or the ship is inside a
    /// base, behind doors): the corridor navigator takes over for a while.
    pub fn needs_corridors(&self, tick: u32) -> bool {
        self.no_route.is_some_and(|t| tick.wrapping_sub(t) < 500)
    }

    pub fn travel(
        &mut self,
        world: &World,
        id: u16,
        goal: Vector2f,
        mover: &mut crate::zero::movement::Mover,
        cache: &mut Cache,
    ) -> Option<crate::zero::steering::Steering> {
        use crate::zero::steering::{Me, Steering};
        let me = Me::read(world, id)?;
        let map = ZMap::new(&world.map);
        let freq = u32::from(me.frequency);
        let mut steering = Steering::default();
        // No graph or A* needed when the destination is directly reachable.
        if !map.cast_ship(me.position, freq, me.radius, goal).hit {
            mover.path.clear();
            self.pending = None;
            self.goal = None;
            self.progress = None;
            steering.arrive(&me, goal, 7.0, 0.15);
            if me.velocity.length_sq() > 64.0 {
                steering.avoid_walls(&me, map);
            }
            return Some(steering);
        }
        let moved = self.goal.map_or(f32::MAX, |g| g.distance(goal));
        if moved > 3.0 && moved < 40.0 && !mover.path.is_empty() {
            // Keep flying the old route until the new one is found.
            self.goal = Some(goal);
            self.stale = true;
        } else if moved > 3.0 {
            self.stale = false;
            self.goal = Some(goal);
            self.pending = None;
            self.progress = None;
            mover.path.clear();
        }
        match self.progress {
            Some((at, tick)) if at.distance_sq(me.position) < 2.25 => {
                if world.tick.wrapping_sub(tick) >= 350 && self.pending.is_none() {
                    mover.path.clear();
                    self.last_request = None;
                    self.progress = Some((me.position, world.tick));
                }
            }
            _ => self.progress = Some((me.position, world.tick)),
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(path) => {
                    self.no_route = path.is_empty().then_some(world.tick);
                    if !path.is_empty() || mover.path.is_empty() {
                        mover.path = path;
                    }
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        let blocked = mover.path.is_empty()
            || map
                .cast_ship(me.position, freq, me.radius, mover.path.current())
                .hit;
        if (blocked || self.stale)
            && self.pending.is_none()
            && self
                .last_request
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 100)
        {
            self.last_request = Some(world.tick);
            self.pending = cache.request_open(world, &me, goal);
            self.stale &= self.pending.is_none();
        }
        if blocked {
            return None;
        }
        mover.follow(&me, map, world.tick, &mut steering)?;
        Some(steering)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warzone_nav::testkit;
    use sim::settings::ShipKind::Warbird;

    /// The L-shaped test base with a door across each arm, of two
    /// different door types, so both are seldom open together.
    fn doored(door_mode: i16, delay: i16) -> World {
        let mut w = testkit::world(&[(Warbird, 0, (106, 111))]);
        for y in 110..=113 {
            w.map.set(130, y, 162);
        }
        for x in 147..=150 {
            w.map.set(x, 130, 165);
        }
        w.map.doors_closed = 255;
        w.arena.door_mode = door_mode;
        w.arena.door_delay = delay;
        w.doors.reseed(7, w.tick);
        w
    }

    /// Fly player 0 to `goal`; the tick it arrives and how often a closing
    /// door caught it.
    fn fly(w: &mut World, goal: Vector2f, ticks: u32) -> (Option<u32>, usize) {
        let mut nav = Navigator::default();
        let mut cache = Cache::default();
        let mut caught = 0;
        for t in 0..ticks {
            let keys = steady(&mut nav, w, 0, goal, &mut cache);
            w.step(&[keys]);
            let m = MMe::read(w, 0).unwrap();
            if m.position.x > 400.0 {
                caught += 1;
                testkit::place(w, 0, (106, 111));
            }
            if m.position.distance(goal) < 1.5 {
                return (Some(t), caught);
            }
        }
        (None, caught)
    }

    /// This tick's keys, with the world held still while a search runs (so
    /// a busy machine doesn't change the flight).
    fn steady(nav: &mut Navigator, w: &World, id: u16, goal: Vector2f, cache: &mut Cache) -> Input {
        for _ in 0..30_000 {
            let keys = nav.travel(w, id, goal, cache).unwrap_or(Input::NONE);
            if nav.pending.is_none() {
                return keys;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the search never answered");
    }

    #[test]
    fn passes_doors_that_are_never_open_together() {
        // Owner's Redstar: doors change every 2 s; carriers stopped at the
        // base mouth because no route existed through shut doors.
        let (mut caught, mut slowest) = (0, 0);
        for seed in 1..=20 {
            let mut w = doored(-2, 200);
            w.doors.reseed(seed * 7919, w.tick);
            let (at, c) = fly(&mut w, v2(148.5, 145.5), 6000);
            let at = at.unwrap_or_else(|| panic!("seed {seed}: never reached the room"));
            slowest = slowest.max(at);
            caught += c;
        }
        assert_eq!(caught, 0, "caught in closing doors");
        assert!(slowest < 3000, "slowest flight {slowest} ticks");
    }

    #[test]
    fn waits_clear_of_a_shut_door() {
        let mut w = doored(255, 200);
        // Planned as if the doors could open, although they stay shut.
        w.arena.door_mode = -2;
        w.arena.door_delay = 30000;
        let mut nav = Navigator::default();
        let mut cache = Cache::default();
        for _ in 0..1500 {
            let keys = steady(&mut nav, &w, 0, v2(148.5, 145.5), &mut cache);
            w.step(&[keys]);
        }
        let m = MMe::read(&w, 0).unwrap();
        assert!((122.0..129.2).contains(&m.position.x), "{:?}", m.position);
        assert!(m.velocity.length() < 3.0, "{:?}", m.velocity);
    }

    #[test]
    fn a_known_corridor_serves_other_goals_on_it() {
        // Chasers each searched the whole map for a carrier in a base a
        // teammate already knew the way through, and the queue filled up.
        let mut w = testkit::world(&[(Warbird, 0, (106, 111)), (Warbird, 0, (148, 140))]);
        let mut cache = Cache::default();
        steady(
            &mut Navigator::default(),
            &w,
            0,
            v2(148.5, 145.5),
            &mut cache,
        );
        w.tick += 1;
        for (id, goal) in [(0, v2(148.5, 128.5)), (1, v2(115.5, 111.5))] {
            let mut nav = Navigator::default();
            nav.travel(&w, id, goal, &mut cache);
            assert!(nav.pending.is_none(), "pilot {id}: no new search");
            let end = *nav.path.back().expect("a way");
            assert!(end.distance(goal) < 3.0, "pilot {id}: {end:?}");
        }
    }

    #[test]
    fn a_full_team_can_all_ask_at_once() {
        let w = testkit::world(&[(Warbird, 0, (106, 111))]);
        let planned = gates::planning_map(&w.map, &w.arena);
        let mut cache = Cache::default();
        let asked: Vec<_> = (0..32)
            .map(|_| cache.request(&w, &planned, 14, v2(106.5, 111.5), v2(148.5, 145.5)))
            .collect();
        assert!(asked.iter().all(Option::is_some));
    }

    #[test]
    fn chasing_in_the_open_keeps_the_route() {
        // From outside the middle box, round to a target behind it.
        let mut w = testkit::world(&[(Warbird, 0, (480, 512))]);
        let mut nav = OpenNavigator::default();
        let mut mover = crate::zero::movement::Mover::default();
        let mut cache = Cache::default();
        for _ in 0..30_000 {
            nav.travel(&w, 0, v2(545.5, 512.5), &mut mover, &mut cache);
            if nav.pending.is_none() && !mover.path.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!mover.path.is_empty());
        w.tick += 100;
        let st = nav.travel(&w, 0, v2(545.5, 520.5), &mut mover, &mut cache);
        assert!(st.is_some(), "flies on while the new route is found");
        assert!(nav.pending.is_some(), "and looks for the new route");
    }

    #[test]
    fn threads_two_tile_gaps() {
        // Owner's Redstar has posts that leave gaps two tiles wide; bots a
        // little off centre thought they were blocked and stopped there.
        for (k, &(sx, sy)) in [(0, 0), (0, 700), (300, -500), (-200, 900), (400, 300)]
            .iter()
            .enumerate()
        {
            let mut w = testkit::world(&[(Warbird, 0, (106, 111))]);
            for x in [120, 128, 136] {
                w.map.set(x, 112, 1);
            }
            w.players[0].ship.x += sx * 10;
            w.players[0].ship.y += sy * 10;
            let (at, _) = fly(&mut w, v2(148.5, 145.5), 3000);
            let m = MMe::read(&w, 0).unwrap();
            let at = at.unwrap_or_else(|| panic!("start {k}: stuck at {:?}", m.position));
            assert!(at < 2000, "start {k}: took {at} ticks");
        }
    }

    /// Solo flights from each marked base mouth to its flag room on a real
    /// map (`WZ_MAP`, `WZ_CONF`): `cargo test -p bots --release
    /// real_map_flights -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a map file"]
    fn real_map_flights() {
        let read = |k| std::fs::read(std::env::var(k).unwrap()).unwrap();
        let map = sim::map::TileMap::from_lvl(&read("WZ_MAP")).unwrap();
        let cfg = sim::cfg::Cfg::parse(&String::from_utf8_lossy(&read("WZ_CONF")));
        for base in crate::warzone_map::scan(&map) {
            for (from, to) in [(base.entrance, base.room), (base.room, base.entrance)] {
                for (k, kind) in [Warbird, sim::settings::ShipKind::Lancaster]
                    .into_iter()
                    .enumerate()
                {
                    for seed in 1..=3 {
                        let mut w = World::new(map.clone());
                        w.apply_cfg(&cfg);
                        w.add_player(kind, 0);
                        w.step(&[Input::NONE]);
                        testkit::place(&mut w, 0, (from.0 as i64, from.1 as i64));
                        let at = graph::occupy_center(
                            ZMap::new(&w.map),
                            v2(from.0 as f32 + 0.5, from.1 as f32 + 0.5),
                            MMe::read(&w, 0).unwrap().radius,
                        );
                        w.players[0].ship.x = (at.x * sim::UNITS_PER_TILE as f32) as i64;
                        w.players[0].ship.y = (at.y * sim::UNITS_PER_TILE as f32) as i64;
                        w.doors.reseed(seed * 7919, w.tick);
                        let goal = v2(to.0 as f32 + 0.5, to.1 as f32 + 0.5);
                        let mut nav = Navigator::default();
                        let mut cache = Cache::default();
                        let mut arrived = None;
                        let mut slow: BTreeMap<(i32, i32), u32> = BTreeMap::new();
                        for t in 0..24_000 {
                            let keys = steady(&mut nav, &w, 0, goal, &mut cache);
                            w.step(&[keys]);
                            let m = MMe::read(&w, 0).unwrap();
                            if m.velocity.length() < 2.0 {
                                let c = (m.position.x as i32 / 4 * 4, m.position.y as i32 / 4 * 4);
                                *slow.entry(c).or_default() += 1;
                            }
                            if m.position.distance(goal) < 1.5 {
                                arrived = Some(t / 100);
                                break;
                            }
                        }
                        slow.retain(|_, n| *n > 150);
                        println!(
                            "{from:?}->{to:?} ship {k} seed {seed}: {arrived:?} s; slow {slow:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_moving_target_keeps_the_ship_flying() {
        // Hunters of a moving carrier dropped their route every time he
        // moved, and sat still until the next search came back.
        let mut w = testkit::world(&[(Warbird, 0, (106, 111))]);
        let mut nav = Navigator::default();
        let mut cache = Cache::default();
        steady(&mut nav, &w, 0, v2(148.5, 125.5), &mut cache);
        assert!(!nav.path.is_empty());
        w.tick += 200;
        nav.travel(&w, 0, v2(148.5, 135.5), &mut cache);
        assert!(
            !nav.path.is_empty(),
            "flies on while the new route is found"
        );
        steady(&mut nav, &w, 0, v2(148.5, 135.5), &mut cache);
        let end = *nav.path.back().unwrap();
        assert!(end.distance(v2(148.5, 135.5)) < 2.0, "{end:?}");
    }

    #[test]
    fn teammates_share_a_route() {
        let mut w = testkit::world(&[(Warbird, 0, (106, 111)), (Warbird, 0, (112, 111))]);
        let goal = v2(148.5, 145.5);
        let mut cache = Cache::default();
        let mut first = Navigator::default();
        while first.path.is_empty() {
            first.travel(&w, 0, goal, &mut cache);
            std::thread::sleep(std::time::Duration::from_millis(1));
            w.tick += 1;
        }
        let mut second = Navigator::default();
        second.travel(&w, 1, goal, &mut cache);
        assert!(second.pending.is_none(), "no new search");
        assert!(!second.path.is_empty(), "joins the known route at once");
    }
}
