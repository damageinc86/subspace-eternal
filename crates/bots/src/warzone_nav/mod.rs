//! Independent Warzone copy of Marvin corridor navigation.
pub mod graph;
mod influence;
pub mod rays;
pub mod regions;
pub(crate) mod shooter;
pub mod steer;
pub mod tactics;
#[cfg(test)]
mod testkit;

use crate::zero::map::ZMap;
use crate::zero::math::{normalize, v2, Vector2f};
use sim::ship::Input;
use sim::world::World;
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{self, Receiver, SyncSender};
use steer::{MMe, MSteer, Override};

type Reply = (Vec<Vector2f>, bool);

struct Request {
    map: sim::map::TileMap,
    radius: i64,
    from: Vector2f,
    goal: Vector2f,
    reply: mpsc::Sender<Reply>,
}

/// One bounded worker per arena; the simulation never waits on it.
#[derive(Default)]
pub struct Cache {
    worker: Option<SyncSender<Request>>,
    open_worker: Option<SyncSender<OpenRequest>>,
}

impl Cache {
    fn request(
        &mut self,
        world: &World,
        radius: i64,
        from: Vector2f,
        goal: Vector2f,
    ) -> Option<Receiver<Reply>> {
        let worker = self.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::sync_channel::<Request>(8);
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
                    let path = g.find_path(&mut search, map, req.from, req.goal, &|_, _| false);
                    let _ = req.reply.send((path, connected));
                }
            });
            tx
        });
        let (tx, rx) = mpsc::channel();
        worker
            .try_send(Request {
                map: world.map.clone(),
                radius,
                from,
                goal,
                reply: tx,
            })
            .ok()?;
        Some(rx)
    }
}

#[derive(Default)]
pub struct Navigator {
    path: VecDeque<Vector2f>,
    goal: Option<Vector2f>,
    last_search: Option<u32>,
    pending: Option<Receiver<Reply>>,
    pub diagnostic: String,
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
        let map = ZMap::new(&world.map);
        let radius = world.ships[world.players[id as usize].kind.index()].radius_pixels();
        if self.goal != Some(goal) {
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
            .is_some_and(|&p| rays::diameter_hit(map, m.position, p, m.radius))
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
            .is_none_or(|&p| rays::diameter_hit(map, m.position, p, m.radius));
        if blocked
            && self.pending.is_none()
            && self
                .last_search
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 200)
        {
            self.pending = cache.request(world, radius, m.position, goal);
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
        if rays::diameter_hit(map, m.position, current, m.radius) {
            let mut steering = MSteer::default();
            steering.arrive(&m, m.position, v2(0.0, 0.0));
            return Some(steering.steer(&m, 1.0 / 60.0, Override::None));
        }
        let mut steering = MSteer::default();
        match self.path.get(1).copied() {
            Some(next) if current.distance(m.position) > 0.5 => {
                steering.arrive_through(&m, current, next);
            }
            _ => steering.arrive(&m, current, v2(0.0, 0.0)),
        }
        if current.distance_sq(m.position) < 400.0 && m.velocity.length() > 0.1 {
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
            let (tx, rx) = mpsc::sync_channel::<OpenRequest>(8);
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
}

impl OpenNavigator {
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
        if self.goal.is_none_or(|g| g.distance_sq(goal) > 9.0) {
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
        if blocked
            && self.pending.is_none()
            && self
                .last_request
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 100)
        {
            self.last_request = Some(world.tick);
            self.pending = cache.request_open(world, &me, goal);
        }
        if blocked {
            return None;
        }
        mover.follow(&me, map, world.tick, &mut steering)?;
        Some(steering)
    }
}
