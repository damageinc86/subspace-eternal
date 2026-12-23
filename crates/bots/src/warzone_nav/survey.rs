//! How far each pilot is from a flag room *along the base's corridors*
//! (Base Duel's "where am I on the route"): the way from the mouth to the
//! room is worked out once, off the game's thread, and measured.

use super::graph::{occupy_center, MGraph, MSearch};
use super::{gates, rays};
use crate::warzone_team::Tile;
use crate::zero::map::ZMap;
use crate::zero::math::{v2, Vector2f};
use sim::map::TileMap;
use sim::world::World;
use std::sync::mpsc::{self, Receiver};

/// Off the corridor's middle by more than this is not in it.
const WIDTH: f32 = 26.0;
/// The ship size corridors are surveyed for (the standard radius).
const RADIUS: f32 = 0.875;

struct Corridor {
    room: Tile,
    mouth: Vector2f,
    points: std::sync::Arc<Vec<Vector2f>>,
    /// Tiles from each point to the room.
    left: Vec<f32>,
    pending: Option<Receiver<Vec<Vector2f>>>,
}

/// Every base's corridor.
#[derive(Default)]
pub struct Survey {
    map: Option<TileMap>,
    corridors: Vec<Corridor>,
}

impl Survey {
    /// Ask for (and pick up) the corridor from `mouth` to `room`.
    pub fn learn(&mut self, world: &World, room: Tile, mouth: Tile) {
        if self
            .map
            .as_ref()
            .is_none_or(|m| !m.shares_tiles(&world.map))
        {
            self.corridors.clear();
            self.map = Some(world.map.clone());
        }
        if let Some(c) = self.corridors.iter_mut().find(|c| c.room == room) {
            let Some(rx) = &c.pending else { return };
            match rx.try_recv() {
                Ok(points) => {
                    let mut left = vec![0.0; points.len()];
                    for i in (0..points.len().saturating_sub(1)).rev() {
                        left[i] = left[i + 1] + points[i].distance(points[i + 1]);
                    }
                    c.points = std::sync::Arc::new(points);
                    c.left = left;
                    c.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => c.pending = None,
                Err(mpsc::TryRecvError::Empty) => (),
            }
            return;
        }
        let map = gates::planning_map(&world.map, &world.arena);
        let doors = (world.arena.door_mode, world.arena.door_delay);
        let centre = |t: Tile| v2(t.0 as f32 + 0.5, t.1 as f32 + 0.5);
        let (from, to) = (centre(mouth), centre(room));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let z = ZMap::new(&map);
            let g = MGraph::build(z, RADIUS);
            let cost = |x: u16, y: u16| gates::door_cost(z, doors, x, y);
            let (from, to) = (occupy_center(z, from, RADIUS), occupy_center(z, to, RADIUS));
            let _ = tx.send(g.find_path(&mut MSearch::default(), z, from, to, &cost));
        });
        self.corridors.push(Corridor {
            room,
            mouth: from,
            points: Default::default(),
            left: Vec::new(),
            pending: Some(rx),
        });
    }

    fn corridor(&self, room: Tile) -> Option<&Corridor> {
        self.corridors
            .iter()
            .find(|c| c.room == room && !c.points.is_empty())
    }

    /// The middle of every corridor known, mouth to flag room.
    pub fn lines(&self) -> Vec<std::sync::Arc<Vec<Vector2f>>> {
        self.corridors
            .iter()
            .filter(|c| !c.points.is_empty())
            .map(|c| c.points.clone())
            .collect()
    }

    pub fn known(&self, room: Tile) -> bool {
        self.corridor(room).is_some()
    }

    /// The corridor tile `tiles` before `room` (the mouth, if the corridor
    /// is shorter).
    pub fn before(&self, room: Tile, tiles: f32) -> Option<Tile> {
        let c = self.corridor(room)?;
        let p = c
            .points
            .iter()
            .zip(&c.left)
            .find(|(_, &left)| left <= tiles)
            .map_or(c.mouth, |(&p, _)| p);
        let p = if tiles >= c.left[0] { c.mouth } else { p };
        Some((p.x as i64, p.y as i64))
    }

    /// A good place to make a stand near `at` tiles before `room`: just
    /// inside a corner, so that whoever comes is seen, and sees them, only
    /// at close range. `at` itself when there is no corner.
    pub fn corner(&self, room: Tile, at: f32) -> f32 {
        const LOOK: f32 = 30.0;
        let (Some(c), Some(map)) = (self.corridor(room), self.map.as_ref()) else {
            return at;
        };
        let map = ZMap::new(map);
        let mut best = (0.0, at);
        for (i, &d) in c.left.iter().enumerate() {
            if (d - at).abs() > LOOK {
                continue;
            }
            // How far up the corridor he sees from there.
            let sight = (0..i)
                .rev()
                .take_while(|&k| !rays::diameter_hit(map, c.points[i], c.points[k], 0.0))
                .last()
                .map_or(0.0, |k| c.left[k] - d);
            let score = 40.0 - (sight - 16.0).abs() - (d - at).abs() * 0.3;
            if sight >= 8.0 && score > best.0 {
                best = (score, d);
            }
        }
        best.1
    }

    /// Tiles of corridor from the mouth to `room`.
    pub fn length(&self, room: Tile) -> Option<f32> {
        self.corridor(room).map(|c| c.left[0])
    }

    pub fn mouth(&self, room: Tile) -> Option<Vector2f> {
        self.corridor(room).map(|c| c.mouth)
    }

    /// The nearest corridor point in sight of `at`.
    fn on(&self, c: &Corridor, at: Vector2f) -> Option<usize> {
        let map = ZMap::new(self.map.as_ref()?);
        let mut near: Vec<(f32, usize)> = c
            .points
            .iter()
            .enumerate()
            .map(|(i, p)| (p.distance(at), i))
            .filter(|(d, _)| *d <= WIDTH)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter()
            .take(12)
            .find(|&(d, i)| d < 1.5 || !rays::diameter_hit(map, at, c.points[i], 0.0))
            .map(|(_, i)| i)
    }

    /// Tiles still to fly from `at` to `room`: along the corridor inside
    /// the base, by way of the mouth from outside. `None`: not surveyed.
    pub fn to_go(&self, room: Tile, at: Vector2f) -> Option<f32> {
        let c = self.corridor(room)?;
        Some(match self.on(c, at) {
            Some(i) => c.left[i] + c.points[i].distance(at),
            None => c.left[0] + c.mouth.distance(at),
        })
    }

    /// Past the mouth, in the base's corridors or its flag room.
    pub fn inside(&self, room: Tile, at: Vector2f) -> bool {
        self.corridor(room)
            .is_some_and(|c| self.on(c, at).is_some_and(|i| c.left[i] + 3.0 < c.left[0]))
    }
}
