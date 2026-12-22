//! Independent Warzone copy of Marvin corridor navigation.
pub mod graph;
pub mod rays;
pub mod regions;
pub mod steer;
#[cfg(test)]
mod testkit;

use crate::zero::map::ZMap;
use crate::zero::math::{normalize, v2, Vector2f};
use sim::ship::Input;
use sim::world::World;
use std::collections::BTreeMap;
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
    path: Vec<Vector2f>,
    goal: Option<Vector2f>,
    last_search: Option<u32>,
    pending: Option<Receiver<Reply>>,
    pub diagnostic: String,
}

impl Navigator {
    pub fn travel(
        &mut self,
        world: &World,
        id: u16,
        goal: Vector2f,
        cache: &mut Cache,
    ) -> Option<Input> {
        let m = MMe::read(world, id)?;
        let map = ZMap::new(&world.map);
        let radius = world.ships[world.players[id as usize].kind.index()].radius_pixels();
        if self.goal != Some(goal) {
            self.path.clear();
            self.goal = Some(goal);
            self.last_search = None;
            self.pending = None;
        }
        if m.position.distance(goal) < 0.5 {
            let mut steering = MSteer::default();
            steering.arrive(&m, goal, v2(0.0, 0.0));
            return Some(steering.steer(&m, 1.0 / 60.0, Override::None));
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((path, connected)) => {
                    self.diagnostic = format!("route points={}, connected={connected}, from={:?}, goal={goal:?}, radius={radius}", path.len(), m.position);
                    self.path = path;
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        let blocked = self
            .path
            .first()
            .is_none_or(|&p| rays::diameter_hit(map, m.position, p, m.radius));
        if blocked
            && self.pending.is_none()
            && self
                .last_search
                .is_none_or(|t| world.tick.wrapping_sub(t) >= 200)
        {
            self.last_search = Some(world.tick);
            self.pending = cache.request(world, radius, m.position, goal);
            if self.pending.is_none() {
                self.diagnostic = "route queue busy".into();
            }
        }
        if self.path.is_empty() {
            return None;
        }
        // Copied from Base Duel FollowPathNode: cull visible points and
        // retain speed through corners, stopping only at the destination.
        if self.path.len() > 1
            && m.position.x as u16 == self.path[0].x as u16
            && m.position.y as u16 == self.path[0].y as u16
        {
            self.path.remove(0);
        }
        while self.path.len() > 1
            && !rays::diameter_hit(map, m.position, self.path[1], m.radius * 1.055)
        {
            self.path.remove(0);
        }
        let current = self.path[0];
        if rays::diameter_hit(map, m.position, current, m.radius) {
            return None;
        }
        let mut steering = MSteer::default();
        match self.path.get(1).copied() {
            Some(next) if current.distance(m.position) > 0.5 => {
                steering.arrive_through(&m, current, next);
            }
            _ => steering.arrive(&m, current, v2(0.0, 0.0)),
        }
        if current.distance_sq(m.position) < 400.0 && m.velocity.length() > 0.1 {
            steering.avoid_walls(&m, map, 35.0);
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
