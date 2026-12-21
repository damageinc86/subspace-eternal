//! Runtime adapter for the Warzone planner.
use crate::warzone_map::{scan, BaseCandidate};
use crate::warzone_team::{plan, Pilot, Role, Snapshot, Tile};
use sim::flaggame::FlagState;
use sim::map::TileMap;
use sim::player::Player;
use sim::world::World;
use sim::UNITS_PER_TILE;
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver};

#[derive(Default)]
pub struct Live {
    map: Option<TileMap>,
    scan_rx: Option<Receiver<Vec<BaseCandidate>>>,
    candidates: Vec<BaseCandidate>,
    homes: BTreeMap<u16, Tile>,
    roles: BTreeMap<u16, Role>,
    last_tick: Option<u32>,
    flags: Vec<FlagState>,
}

fn alive(p: &Player) -> bool {
    !p.left && p.in_game && !p.spectating && !p.is_dead()
}

fn tile(p: &Player) -> Tile {
    (p.ship.x / UNITS_PER_TILE, p.ship.y / UNITS_PER_TILE)
}

fn distance(a: Tile, b: Tile) -> i64 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}

impl Live {
    pub fn role(&self, id: u16) -> Option<Role> {
        self.roles.get(&id).copied()
    }

    pub fn refresh(&mut self, world: &World, ids: &[u16]) {
        if self.map.as_ref().is_none_or(|m| !m.shares_tiles(&world.map)) {
            *self = Self::default();
            self.map = Some(world.map.clone());
            let map = world.map.clone();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(scan(&map));
            });
            self.scan_rx = Some(rx);
        }
        if let Some(rx) = &self.scan_rx {
            match rx.try_recv() {
                Ok(candidates) => {
                    self.candidates = candidates;
                    self.scan_rx = None;
                    self.last_tick = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.scan_rx = None,
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        if world.flag_game.flags.is_empty() {
            self.homes.clear();
            self.roles.clear();
            self.flags.clear();
            self.last_tick = None;
            return;
        }
        if self.flags == world.flag_game.flags
            && self.last_tick.is_some_and(|t| world.tick.wrapping_sub(t) < 50)
        {
            return;
        }
        self.last_tick = Some(world.tick);
        self.flags.clone_from(&world.flag_game.flags);
        self.roles.clear();
        let mut teams: BTreeMap<u16, Vec<Pilot>> = BTreeMap::new();
        for &id in ids {
            let Some(p) = world.players.get(id as usize).filter(|p| alive(p)) else {
                continue;
            };
            teams.entry(p.frequency).or_default().push(Pilot {
                id,
                tile: tile(p),
                carrying: p.ship.flags > 0,
                energy_pct: (i64::from(p.ship.energy) * 100
                    / i64::from(p.ship.max_energy.max(1)))
                .clamp(0, 100) as u8,
            });
        }
        for (&freq, bots) in &teams {
            let owned: Vec<Tile> = self.flags.iter().filter_map(|f| match *f {
                FlagState::OnMap { x, y, owner: Some(owner) } if owner == freq => Some((x, y)),
                _ => None,
            }).collect();
            if !self.homes.contains_key(&freq) {
                let center = owned.first().copied().unwrap_or(bots[0].tile);
                let radius = bots.iter().map(|b| {
                    world.ships[world.players[b.id as usize].kind.index()].radius_pixels()
                }).max().unwrap_or(14);
                let mut open = world.map.clone();
                open.doors_closed = 0;
                let candidate = self.candidates.iter().filter_map(|b| {
                    let at = (i64::from(b.room.0), i64::from(b.room.1));
                    if self.homes.values().any(|&h| distance(h, at) < 48)
                        || !sim::spawn::can_fit(&open, b.room.0, b.room.1, radius)
                        || self.flags.iter().any(|f| matches!(*f,
                            FlagState::OnMap { x, y, owner: Some(other) }
                            if other != freq && distance((x,y), at) < 48))
                    {
                        None
                    } else {
                        Some(at)
                    }
                }).min_by_key(|&at| distance(at, center));
                if let Some(at) = candidate {
                    self.homes.insert(freq, at);
                }
            }
            let home = self.homes.get(&freq).copied();
            let mut enemies_near_home = 0;
            let mut humans_defending = 0;
            let mut threatened_carriers = Vec::new();
            let mut enemy_carriers = Vec::new();
            for p in world.players.iter().filter(|p| alive(p)) {
                let at = tile(p);
                let near = home.is_some_and(|h| distance(h, at) <= 60);
                if p.frequency == freq {
                    if near && !ids.contains(&p.id) && p.ship.flags == 0 {
                        humans_defending += 1;
                    }
                    if p.ship.flags > 0 && world.players.iter().any(|e| {
                        alive(e) && e.frequency != freq && distance(tile(e), at) <= 40
                    }) {
                        threatened_carriers.push((p.id, at));
                    }
                } else {
                    if near {
                        enemies_near_home += 1;
                    }
                    if p.ship.flags > 0 {
                        enemy_carriers.push((p.id, at));
                    }
                }
            }
            let objectives = crate::warzone::objectives(&self.flags, freq, |id| {
                world.players.get(id as usize).filter(|p| alive(p)).map(|p| p.frequency)
            });
            let snapshot = Snapshot {
                bots,
                home,
                secured_flags: owned.len(),
                enemies_near_home,
                humans_defending,
                threatened_carriers: &threatened_carriers,
                objectives: &objectives,
                enemy_carriers: &enemy_carriers,
            };
            for a in plan(&snapshot) {
                self.roles.insert(a.pilot, a.role);
            }
        }
    }
}
