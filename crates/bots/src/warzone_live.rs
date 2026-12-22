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
    orders: BTreeMap<u16, Manual>,
    assault_entered: BTreeMap<u16, Tile>,
    anchors: BTreeMap<u16, u16>,
    attack_rooms: BTreeMap<u16, Tile>,
    entered: BTreeMap<u16, Tile>,
    reports: BTreeMap<(u16, u16), (u32, crate::warzone::Report)>,
}

#[derive(Clone, Copy)]
struct Manual {
    sender: u16,
    frequency: u16,
    role: Role,
    issued: u32,
    duration: u32,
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

// Retain an active objective across small pressure changes, but never
// keep a room that no longer contains an enemy flag objective.
fn attack_priority(pressure: usize, committed: bool) -> (usize, bool) {
    (pressure.saturating_add(usize::from(committed)), committed)
}

// Screen the incoming threat while retaining a valid post unless moving
// yields a clear improvement. Distance is a cheap planning heuristic.
fn screen_cost(post: Tile, enemy: Tile, prior: Option<Tile>) -> i64 {
    distance(post, enemy) - if prior == Some(post) { 6 } else { 0 }
}

impl Live {
    pub fn role(&self, id: u16) -> Option<Role> {
        self.roles.get(&id).copied()
    }

    /// Apply authenticated human orders. Return acknowledgments, not claims
    /// that a movement or attachment has already succeeded.
    pub fn command(
        &mut self,
        world: &World,
        sender: u16,
        friendly: &[(u16, &str)],
        enemies: &[(u16, &str)],
        text: &str,
    ) -> Vec<(u16, String)> {
        use crate::warzone::{Message, Order, Report};
        let Some(human) = world.players.get(sender as usize).filter(|p| alive(p)) else {
            return Vec::new();
        };
        let freq = human.frequency;
        let Some(&(reply_id, _)) = friendly.first() else {
            return Vec::new();
        };
        let (recipient, order) = match crate::warzone::parse(text, friendly, enemies) {
            Ok(Some(Message::Order { recipient, order })) => (recipient, order),
            Ok(Some(Message::Report(Report::OurBase(grid)))) => {
                let goal = grid.center();
                if let Some(at) = self
                    .candidates
                    .iter()
                    .map(|b| (i64::from(b.room.0), i64::from(b.room.1)))
                    .filter(|&at| distance(at, goal) <= 40)
                    .filter(|&at| {
                        !self
                            .homes
                            .iter()
                            .any(|(&f, &h)| f != freq && distance(h, at) < 48)
                    })
                    .min_by_key(|&at| distance(at, goal))
                {
                    self.homes.insert(freq, at);
                    self.last_tick = None;
                    return vec![(reply_id, "Friendly base designated.".into())];
                }
                return vec![(reply_id, "No scanned flagroom in that square.".into())];
            }
            Ok(Some(Message::Report(report))) => {
                self.reports.insert((freq, sender), (world.tick, report));
                self.last_tick = None;
                return Vec::new();
            }
            Ok(None) => return Vec::new(),
            Err(e) => return vec![(reply_id, format!("Order rejected: {e:?}"))],
        };
        let mut eligible: Vec<_> = friendly
            .iter()
            .filter_map(|&(id, _)| {
                world
                    .players
                    .get(id as usize)
                    .filter(|p| alive(p) && p.frequency == freq)
            })
            .filter(|p| recipient.is_none_or(|id| id == p.id))
            .collect();
        eligible.sort_by_key(|p| (distance(tile(p), tile(human)), p.id));
        let mut replies = Vec::new();
        for p in eligible {
            if order == Order::ReportIn {
                replies.push((p.id, format!("Assignment: {:?}", self.role(p.id))));
                continue;
            }
            let current = self.role(p.id);
            if p.ship.flags > 0
                || matches!(
                    current,
                    Some(Role::Deposit(_) | Role::EnterBase(_) | Role::AwaitBase | Role::Defend(_))
                ) && order != Order::DefendBase
            {
                if recipient.is_some() {
                    replies.push((p.id, "Holding current flag or defense assignment.".into()));
                }
                continue;
            }
            let enemy_flag = || {
                self.flags
                    .iter()
                    .enumerate()
                    .filter_map(|(i, f)| match *f {
                        FlagState::OnMap { x, y, owner } if owner != Some(freq) => {
                            Some((i, (x, y)))
                        }
                        _ => None,
                    })
                    .min_by_key(|&(_, at)| distance(tile(p), at))
            };
            let nearest_carrier = |friendly: bool| {
                world
                    .players
                    .iter()
                    .filter(|q| alive(q) && q.ship.flags > 0 && (q.frequency == freq) == friendly)
                    .min_by_key(|q| distance(tile(p), tile(q)))
                    .map(|q| q.id)
            };
            let role = match order {
                Order::HoldGrid(g) => {
                    let at = g.center();
                    let radius = world.ships[p.kind.index()].radius_pixels();
                    sim::spawn::can_fit(&world.map, at.0 as u16, at.1 as u16, radius)
                        .then_some(Role::Defend(at))
                }
                Order::HoldPosition => Some(Role::Defend(tile(p))),
                Order::DefendBase => self.homes.get(&freq).copied().map(Role::Defend),
                Order::PushBase => enemy_flag().map(|(i, at)| Role::Attack(i, at)),
                Order::GetFlag => enemy_flag().map(|(i, at)| Role::Collect(i, at)),
                Order::KillCarrier => nearest_carrier(false).map(Role::Intercept),
                Order::Focus(id) => Some(Role::Intercept(id)),
                Order::ProtectCarrier | Order::ClearCarrier => {
                    nearest_carrier(true).map(Role::Escort)
                }
                Order::Help | Order::Cover | Order::Regroup => Some(Role::Escort(sender)),
                Order::Attach if p.attached_to.is_none() => Some(Role::Attach(sender)),
                Order::Detach if p.attached_to == Some(sender) => Some(Role::Detach(sender)),
                _ => None,
            };
            if let Some(role) = role {
                let duration = if order == Order::Help {
                    500
                } else if matches!(order, Order::Attach | Order::Detach) {
                    1000
                } else {
                    6000
                };
                self.orders.insert(
                    p.id,
                    Manual {
                        sender,
                        frequency: freq,
                        role,
                        issued: world.tick,
                        duration,
                    },
                );
                replies.push((p.id, format!("Order accepted: {role:?}")));
                if !matches!(
                    order,
                    Order::Attach | Order::Detach | Order::DefendBase | Order::PushBase
                ) {
                    break;
                }
            } else if recipient.is_some() {
                replies.push((p.id, "No eligible objective or attachment.".into()));
            }
        }
        if replies.is_empty() {
            replies.push((reply_id, "No available pilots for that order.".into()));
        }
        replies
    }

    pub fn effective_role(&mut self, world: &World, id: u16) -> Option<Role> {
        if !world.players.get(id as usize).is_some_and(alive) {
            self.assault_entered.remove(&id);
            self.entered.remove(&id);
            self.anchors.retain(|_, pilot| *pilot != id);
            return None;
        }
        // Entrance crossings must be observed every simulation tick, not
        // just at the strategic planner's half-second cadence.
        if let Some(Role::EnterBase(mouth)) = self.role(id) {
            if let Some(p) = world.players.get(id as usize).filter(|p| alive(p)) {
                if let Some(&home) = self.homes.get(&p.frequency) {
                    let at = tile(p);
                    let inside_mouth = world.map.regions().iter().any(|r| {
                        r.name.to_ascii_uppercase().starts_with("BM_")
                            && r.contains(mouth.0, mouth.1)
                            && r.contains(at.0, at.1)
                    });
                    if p.ship.flags > 0 && (inside_mouth || distance(at, mouth) <= 2) {
                        self.entered.insert(id, home);
                        self.roles.insert(id, Role::Deposit(home));
                        eprintln!("Warzone player {id}: entrance reached, routing to {home:?}");
                    }
                }
            }
        }
        if let Some(Role::Reinforce(parent, _, room)) = self.role(id) {
            if world.players[id as usize].attached_to == Some(parent) {
                self.assault_entered.insert(id, room);
                self.roles.insert(id, Role::Detach(parent));
            }
        }
        if let Some(Role::AssaultMouth(mouth, room) | Role::Reinforce(_, mouth, room)) =
            self.role(id)
        {
            if let Some(p) = world.players.get(id as usize).filter(|p| alive(p)) {
                let at = tile(p);
                if distance(at, mouth) <= 2
                    || world.map.regions().iter().any(|r| {
                        r.name.to_ascii_uppercase().starts_with("BM_")
                            && r.contains(mouth.0, mouth.1)
                            && r.contains(at.0, at.1)
                    })
                {
                    self.assault_entered.insert(id, room);
                    self.roles.insert(id, Role::Assault(room, mouth));
                }
            }
        }
        // Resume corridor advancement immediately after an automatic
        // detachment rather than waiting for the next strategic refresh.
        if matches!(self.role(id), Some(Role::Detach(_))) {
            let p = &world.players[id as usize];
            if p.attached_to.is_none() && !self.orders.contains_key(&id) {
                if let Some(&room) = self.assault_entered.get(&id) {
                    if self.attack_rooms.get(&p.frequency) == Some(&room) {
                        if let Some(base) = self
                            .candidates
                            .iter()
                            .find(|b| (i64::from(b.room.0), i64::from(b.room.1)) == room)
                        {
                            let mouth = (i64::from(base.entrance.0), i64::from(base.entrance.1));
                            self.roles.insert(id, Role::Assault(room, mouth));
                        }
                    }
                }
            }
        }
        let automatic = self.role(id);
        // An automatic reinforcement must not remain a turret when the
        // strategic role changes (including after a flag is captured).
        if let Some(parent) = world.players[id as usize].attached_to {
            if !self.orders.contains_key(&id) {
                return Some(Role::Detach(parent));
            }
        }
        let Some(order) = self.orders.get(&id).copied() else {
            return automatic;
        };
        let valid = world.players.get(id as usize).is_some_and(|p| {
            alive(p)
                && p.frequency == order.frequency
                && p.ship.flags == 0
                && match order.role {
                    Role::Attach(target) => p.attached_to != Some(target),
                    Role::Detach(target) => p.attached_to == Some(target),
                    _ => true,
                }
        }) && world
            .players
            .get(order.sender as usize)
            .is_some_and(|p| alive(p) && p.frequency == order.frequency)
            && world.tick.wrapping_sub(order.issued) < order.duration;
        if !valid
            || matches!(
                automatic,
                Some(Role::Deposit(_) | Role::EnterBase(_) | Role::AwaitBase)
            )
        {
            self.orders.remove(&id);
            return automatic;
        }
        if matches!(automatic, Some(Role::Defend(home)) if world.players.iter().any(|p| alive(p) && p.frequency != order.frequency && distance(tile(p), home) <= 60))
        {
            self.orders.remove(&id);
            return automatic;
        }
        Some(order.role)
    }

    pub fn forget(&mut self, id: u16) {
        self.reports.retain(|&(_, sender), _| sender != id);
        self.orders.remove(&id);
        self.orders.retain(|_, o| o.sender != id);
        self.roles.remove(&id);
        self.entered.remove(&id);
        self.assault_entered.remove(&id);
        self.anchors.retain(|_, pilot| *pilot != id);
    }

    pub fn refresh(&mut self, world: &World, ids: &[u16]) {
        if self
            .map
            .as_ref()
            .is_none_or(|m| !m.shares_tiles(&world.map))
        {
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
            self.orders.clear();
            self.assault_entered.clear();
            self.anchors.clear();
            self.attack_rooms.clear();
            self.entered.clear();
            self.reports.clear();
            self.roles.clear();
            self.flags.clear();
            self.last_tick = None;
            return;
        }
        if self.flags == world.flag_game.flags
            && self
                .last_tick
                .is_some_and(|t| world.tick.wrapping_sub(t) < 50)
        {
            return;
        }
        self.last_tick = Some(world.tick);
        self.reports.retain(|&(freq, id), (tick, _)| {
            world.tick.wrapping_sub(*tick) < 1500
                && world
                    .players
                    .get(id as usize)
                    .is_some_and(|p| alive(p) && p.frequency == freq)
        });
        self.flags.clone_from(&world.flag_game.flags);
        let previous_roles = std::mem::take(&mut self.roles);
        let mut teams: BTreeMap<u16, Vec<Pilot>> = BTreeMap::new();
        for &id in ids {
            let Some(p) = world.players.get(id as usize).filter(|p| alive(p)) else {
                continue;
            };
            teams.entry(p.frequency).or_default().push(Pilot {
                id,
                tile: tile(p),
                carrying: p.ship.flags > 0,
                energy_pct: (i64::from(p.ship.energy) * 100 / i64::from(p.ship.max_energy.max(1)))
                    .clamp(0, 100) as u8,
            });
        }
        for (&freq, bots) in &teams {
            let owned: Vec<Tile> = self
                .flags
                .iter()
                .filter_map(|f| match *f {
                    FlagState::OnMap {
                        x,
                        y,
                        owner: Some(owner),
                    } if owner == freq => Some((x, y)),
                    _ => None,
                })
                .collect();
            if !self.homes.contains_key(&freq) {
                let center = owned.first().copied().unwrap_or(bots[0].tile);
                let radius = bots
                    .iter()
                    .map(|b| world.ships[world.players[b.id as usize].kind.index()].radius_pixels())
                    .max()
                    .unwrap_or(14);
                let mut open = world.map.clone();
                open.doors_closed = 0;
                let free: Vec<Tile> = self
                    .candidates
                    .iter()
                    .filter_map(|b| {
                        let at = (i64::from(b.room.0), i64::from(b.room.1));
                        if self.homes.iter().any(|(&other, &h)| {
                            other != freq && distance(h, at) < 48
                                && self.flags.iter().any(|f| matches!(*f,
                                    FlagState::OnMap { x, y, owner: Some(owner) }
                                    if owner == other && distance((x,y), h) <= 40))
                        })
                            || !sim::spawn::can_fit(&open, b.room.0, b.room.1, radius)
                            || self.flags.iter().any(|f| {
                                matches!(*f,
                            FlagState::OnMap { x, y, owner: Some(other) }
                            if other != freq && distance((x,y), at) < 48)
                                || matches!(*f, FlagState::Carried { player }
                                    if world.players.get(player as usize).is_some_and(|p|
                                        alive(p) && p.frequency != freq && distance(tile(p), at) <= 40))
                            })
                        {
                            None
                        } else {
                            Some(at)
                        }
                    })
                    .collect();
                // Each team its own base while there are enough to go round.
                let candidate = free
                    .iter()
                    .copied()
                    .filter(|&at| {
                        !self
                            .homes
                            .iter()
                            .any(|(&other, &h)| other != freq && distance(h, at) < 48)
                    })
                    .min_by_key(|&at| distance(at, center))
                    .or_else(|| free.into_iter().min_by_key(|&at| distance(at, center)));
                if let Some(at) = candidate {
                    self.homes.insert(freq, at);
                }
            }
            // A remembered home is not a permanent claim. Once opponents
            // possess flags there and our flags are gone, it is contested
            // enemy territory, even on a map with only one marked base.
            let captured = self.homes.get(&freq).copied().is_some_and(|home| {
                !owned.iter().any(|&at| distance(at, home) <= 40)
                    && self.flags.iter().any(|f| {
                        matches!(*f, FlagState::OnMap { x, y, owner: Some(other) }
                            if other != freq && distance((x, y), home) <= 40)
                            || matches!(*f, FlagState::Carried { player }
                                if world.players.get(player as usize).is_some_and(|p|
                                    alive(p) && p.frequency != freq && distance(tile(p), home) <= 40))
                    })
            });
            if captured {
                if let Some(lost) = self.homes.remove(&freq) {
                    eprintln!(
                        "Warzone frequency {freq}: lost base {lost:?}, switching to recovery"
                    );
                }
                self.entered
                    .retain(|id, _| !bots.iter().any(|p| p.id == *id));
                self.anchors.remove(&freq);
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
                    if p.ship.flags > 0
                        && world
                            .players
                            .iter()
                            .any(|e| alive(e) && e.frequency != freq && distance(tile(e), at) <= 40)
                    {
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
            // Reports can raise caution, but cannot erase actual enemies
            // or invent flags. Count at most one extra threat per team.
            if let Some(home) = home {
                if self.reports.iter().any(|(&(f, _), (_, report))| {
                    f == freq && matches!(report, crate::warzone::Report::Enemy(grid) if distance(grid.center(), home) <= 60)
                }) {
                    enemies_near_home = enemies_near_home.max(1);
                }
            }
            let objectives = crate::warzone::objectives(&self.flags, freq, |id| {
                world
                    .players
                    .get(id as usize)
                    .filter(|p| alive(p))
                    .map(|p| p.frequency)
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
            let mut assignments = plan(&snapshot, &previous_roles);
            // A carrier with no uncontested room must still move. Recover
            // the nearest usable marked room instead of idling indefinitely.
            for a in &mut assignments {
                if a.role == Role::AwaitBase {
                    let p = &world.players[a.pilot as usize];
                    let radius = world.ships[p.kind.index()].radius_pixels();
                    if let Some(base) = self
                        .candidates
                        .iter()
                        .filter(|b| sim::spawn::can_fit(&world.map, b.room.0, b.room.1, radius))
                        .min_by_key(|b| {
                            distance(tile(p), (i64::from(b.room.0), i64::from(b.room.1)))
                        })
                    {
                        let room = (i64::from(base.room.0), i64::from(base.room.1));
                        a.role = Role::Deposit(room);
                        self.homes.entry(freq).or_insert(room);
                    }
                }
            }
            // A base containing enemy carriers is already an attack objective,
            // even before the flags are deposited. Use the designated mouth
            // and room, not a constantly moving carrier coordinate.
            let prior_room = self.attack_rooms.get(&freq).copied();
            let enemy_base = self
                .candidates
                .iter()
                .filter_map(|base| {
                    let room = (i64::from(base.room.0), i64::from(base.room.1));
                    let mouth = (i64::from(base.entrance.0), i64::from(base.entrance.1));
                    let pressure = objectives
                        .iter()
                        .filter(|o| {
                            matches!(o, crate::warzone::FlagObjective::Recover { tile, .. }
                        if distance(*tile, room) <= 40)
                        })
                        .count()
                        + enemy_carriers
                            .iter()
                            .filter(|(_, at)| distance(*at, room) <= 40)
                            .count();
                    (pressure > 0).then_some((pressure, room, mouth))
                })
                .max_by_key(|&(pressure, room, _)| {
                    (attack_priority(pressure, prior_room == Some(room)), room)
                });
            if let Some((_, room, mouth)) = enemy_base {
                self.attack_rooms.insert(freq, room);
                // No fifteen-second rally timeout: the first pilot advances
                // immediately, and eligible reinforcements join its progress.
                for a in &mut assignments {
                    if matches!(a.role, Role::Attack(..) | Role::Reserve)
                        || (owned.is_empty()
                            && !bots.iter().any(|p| p.carrying)
                            && matches!(a.role, Role::Defend(_)))
                        || matches!(a.role, Role::Intercept(id)
                            if enemy_carriers.iter().any(|&(e, at)| e == id && distance(at, room) <= 40))
                    {
                        a.role = Role::AssaultMouth(mouth, room);
                    }
                }
                for a in &mut assignments {
                    if a.role != Role::AssaultMouth(mouth, room) {
                        self.assault_entered.remove(&a.pilot);
                        continue;
                    }
                    let p = &world.players[a.pilot as usize];
                    if distance(tile(p), mouth) <= 2 || distance(tile(p), room) <= 2 {
                        self.assault_entered.insert(a.pilot, room);
                    }
                    if self.assault_entered.get(&a.pilot) == Some(&room) {
                        a.role = Role::Assault(room, mouth);
                    }
                }
                // Preserve the living anchor rather than switching roles
                // every planning tick. Prefer a turret-capable ship inside
                // the base; the last survivor becomes the anchor.
                let eligible = |id: u16| {
                    assignments
                        .iter()
                        .any(|a| a.pilot == id && a.role == Role::Assault(room, mouth))
                        && world.players[id as usize].attached_to.is_none()
                };
                let anchor = self
                    .anchors
                    .get(&freq)
                    .copied()
                    .filter(|&id| eligible(id))
                    .or_else(|| {
                        assignments
                            .iter()
                            .filter(|a| eligible(a.pilot))
                            .max_by_key(|a| {
                                let p = &world.players[a.pilot as usize];
                                (
                                    world.ships[p.kind.index()].weapons.turret_limit > 0,
                                    p.kind == sim::settings::ShipKind::Terrier,
                                    p.ship.energy * 100 / p.ship.max_energy.max(1),
                                    std::cmp::Reverse(a.pilot),
                                )
                            })
                            .map(|a| a.pilot)
                    });
                if let Some(id) = anchor {
                    self.anchors.insert(freq, id);
                    if let Some(a) = assignments.iter_mut().find(|a| a.pilot == id) {
                        a.role = Role::Anchor(room, mouth);
                    }
                } else {
                    self.anchors.remove(&freq);
                }
                // Only attach forward to a living pilot already through the
                // entrance. Detach on arrival, like Marvin's reinforcements.
                // Reserve capacity during this planning pass.
                let mut leads: Vec<_> = assignments
                    .iter()
                    .filter_map(|a| {
                        let p = &world.players[a.pilot as usize];
                        if !matches!(a.role, Role::Assault(..) | Role::Anchor(..))
                            || p.attached_to.is_some()
                        {
                            return None;
                        }
                        let slots = (world.ships[p.kind.index()].weapons.turret_limit as usize)
                            .saturating_sub(world.turrets_of(p.id).len());
                        (slots > 0).then_some((p.id, tile(p), slots))
                    })
                    .collect();
                leads.sort_by_key(|&(id, at, _)| (Some(id) != anchor, distance(at, room), id));
                for a in &mut assignments {
                    let p = &world.players[a.pilot as usize];
                    if !matches!(a.role, Role::Assault(..) | Role::AssaultMouth(..)) {
                        continue;
                    }
                    if let Some(parent) = p.attached_to {
                        a.role = Role::Detach(parent);
                        self.assault_entered.insert(p.id, room);
                        continue;
                    }
                    if p.ship.flags != 0
                        || !world.turrets_of(p.id).is_empty()
                        || p.ship.bounty < world.ships[p.kind.index()].weapons.attach_bounty
                        || p.ship.energy < p.ship.max_energy
                    {
                        continue;
                    }
                    if let Some(lead) = leads.iter_mut().find(|(id, at, slots)| {
                        *id != p.id
                            && *slots > 0
                            && a.role == Role::AssaultMouth(mouth, room)
                            && distance(tile(p), *at) >= 12
                    }) {
                        a.role = Role::Reinforce(lead.0, mouth, room);
                        lead.2 -= 1;
                    }
                }
            } else {
                self.anchors.remove(&freq);
                self.attack_rooms.remove(&freq);
                for a in &mut assignments {
                    self.assault_entered.remove(&a.pilot);
                    if a.role != Role::Reserve {
                        continue;
                    }
                    let p = &world.players[a.pilot as usize];
                    if let Some(enemy) = world
                        .players
                        .iter()
                        .filter(|q| alive(q) && q.frequency != freq)
                        .min_by_key(|q| distance(tile(p), tile(q)))
                    {
                        a.role = Role::Intercept(enemy.id);
                    } else if let Some(base) = self.candidates.iter().min_by_key(|b| {
                        distance(tile(p), (i64::from(b.entrance.0), i64::from(b.entrance.1)))
                    }) {
                        a.role =
                            Role::Stage((i64::from(base.entrance.0), i64::from(base.entrance.1)));
                    }
                }
            }
            // Keep one defender in the room; additional defenders can screen
            // its narrow approach, provided the selected ship fits there.
            if let Some(home) = home {
                if let Some(base) = self
                    .candidates
                    .iter()
                    .find(|b| (i64::from(b.room.0), i64::from(b.room.1)) == home)
                {
                    let room_guard = assignments
                        .iter()
                        .filter(|a| a.role == Role::Defend(home))
                        .min_by_key(|a| {
                            (
                                previous_roles.get(&a.pilot) != Some(&Role::Defend(home)),
                                distance(tile(&world.players[a.pilot as usize]), home),
                                a.pilot,
                            )
                        })
                        .map(|a| a.pilot);
                    // Distinct clearance-checked posts around the room and mouth.
                    // Retain a valid previous post before allocating a new one.
                    let mouth = (i64::from(base.entrance.0), i64::from(base.entrance.1));
                    let threat = world
                        .players
                        .iter()
                        .filter(|p| alive(p) && p.frequency != freq)
                        .map(tile)
                        .filter(|&at| distance(at, mouth).min(distance(at, home)) <= 40)
                        .min_by_key(|&at| distance(at, mouth).min(distance(at, home)));
                    // One mobile screen; keep the dedicated room guard and
                    // the other defensive posts intact.
                    let screen = threat.and_then(|at| {
                        assignments
                            .iter()
                            .filter(|a| {
                                a.role == Role::Defend(home)
                                    && room_guard != Some(a.pilot)
                                    && world.players[a.pilot as usize].ship.energy
                                        >= world.players[a.pilot as usize].ship.max_energy / 2
                            })
                            .min_by_key(|a| distance(tile(&world.players[a.pilot as usize]), at))
                            .map(|a| a.pilot)
                    });
                    let mut occupied = vec![home];
                    let spacing = (world.arena.weapons.bomb_explode_pixels as i64 / 16).max(5);
                    let mut posts = Vec::new();
                    for center in [mouth, home] {
                        for offset in [0, 5, 10, 15] {
                            for (dx, dy) in [
                                (offset, 0),
                                (-offset, 0),
                                (0, offset),
                                (0, -offset),
                                (offset, offset),
                                (-offset, offset),
                                (offset, -offset),
                                (-offset, -offset),
                            ] {
                                let at = (center.0 + dx, center.1 + dy);
                                if (0..1024).contains(&at.0)
                                    && (0..1024).contains(&at.1)
                                    && !posts.contains(&at)
                                    && !world.map.is_safe_tile(world.map.get(at.0, at.1))
                                {
                                    posts.push(at);
                                }
                            }
                        }
                    }
                    for a in &mut assignments {
                        if a.role != Role::Defend(home) || room_guard == Some(a.pilot) {
                            continue;
                        }
                        let p = &world.players[a.pilot as usize];
                        let radius = world.ships[p.kind.index()].radius_pixels();
                        let valid = |at: Tile| {
                            occupied.iter().all(|&other| distance(at, other) >= spacing)
                                && sim::spawn::can_fit(&world.map, at.0 as u16, at.1 as u16, radius)
                                && crate::reach::ship_line_clear(
                                    &world.map,
                                    (at.0 * 16 + 8, at.1 * 16 + 8),
                                    if distance(at, mouth) <= distance(at, home) {
                                        (mouth.0 * 16 + 8, mouth.1 * 16 + 8)
                                    } else {
                                        (home.0 * 16 + 8, home.1 * 16 + 8)
                                    },
                                    radius,
                                )
                        };
                        let prior = match previous_roles.get(&a.pilot) {
                            Some(Role::Defend(at)) if posts.contains(at) && valid(*at) => Some(*at),
                            _ => None,
                        };
                        let post = if screen == Some(a.pilot) {
                            threat.and_then(|enemy| {
                                posts
                                    .iter()
                                    .copied()
                                    .filter(|&at| valid(at))
                                    .min_by_key(|&at| screen_cost(at, enemy, prior))
                            })
                        } else {
                            prior.or_else(|| posts.iter().copied().find(|&at| valid(at)))
                        };
                        if let Some(at) = post {
                            occupied.push(at);
                            a.role = Role::Defend(at);
                        }
                    }
                }
            }
            for mut a in assignments {
                if let Role::Deposit(home) = a.role {
                    if let Some(base) = self
                        .candidates
                        .iter()
                        .find(|b| (i64::from(b.room.0), i64::from(b.room.1)) == home)
                    {
                        let mouth = (i64::from(base.entrance.0), i64::from(base.entrance.1));
                        let at = tile(&world.players[a.pilot as usize]);
                        if distance(at, mouth) <= 2 || distance(at, home) <= 2 {
                            self.entered.insert(a.pilot, home);
                        }
                        if self.entered.get(&a.pilot) != Some(&home) {
                            a.role = Role::EnterBase(mouth);
                        }
                    }
                } else {
                    self.entered.remove(&a.pilot);
                }
                self.roles.insert(a.pilot, a.role);
            }
        }
    }
}

/// The nearest flag in the enemy flag room `room` that pilot `id` could take,
/// once he is close to it: attackers go for the flags themselves, not the
/// middle of the room.
pub fn takeable_flag(world: &World, id: u16, room: Tile) -> Option<Tile> {
    const ROOM: i64 = 40;
    let p = world.players.get(id as usize)?;
    let at = tile(p);
    if distance(at, room) > ROOM || p.ship.flags >= world.arena.flags.carry_limit() {
        return None;
    }
    world
        .flag_game
        .flags
        .iter()
        .filter_map(|f| match *f {
            FlagState::OnMap { x, y, owner } if owner != Some(p.frequency) => Some((x, y)),
            _ => None,
        })
        .filter(|&f| distance(f, room) <= ROOM)
        .min_by_key(|&f| (distance(f, at), f))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_teams() -> (World, Live) {
        use sim::settings::ShipKind;
        let mut world = World::new(TileMap::empty());
        for freq in [0, 1] {
            let id = world.add_player(ShipKind::Warbird, freq);
            let p = &mut world.players[id as usize];
            p.in_game = true;
            p.ship.x = 500 * UNITS_PER_TILE;
            p.ship.y = 500 * UNITS_PER_TILE;
        }
        world.flag_game.flags = vec![FlagState::OnMap {
            x: 510,
            y: 500,
            owner: None,
        }];
        let base = |x| BaseCandidate {
            room: (x, 100),
            entrance: (x, 130),
            depth: 20,
            clearance: 4,
        };
        let live = Live {
            map: Some(world.map.clone()),
            candidates: vec![base(400), base(700)],
            ..Live::default()
        };
        (world, live)
    }

    #[test]
    fn teams_take_different_bases() {
        // Owner's Redstar has two marked bases; both teams used the same one.
        let (world, mut live) = two_teams();
        live.refresh(&world, &[0, 1]);
        assert_eq!(live.homes.len(), 2);
        assert_ne!(live.homes[&0], live.homes[&1]);
    }

    #[test]
    fn a_single_base_can_be_shared() {
        let (world, mut live) = two_teams();
        live.candidates.truncate(1);
        live.refresh(&world, &[0, 1]);
        assert_eq!(live.homes[&0], live.homes[&1]);
    }

    #[test]
    fn attackers_go_for_the_flags_in_the_room() {
        let (mut world, _) = two_teams();
        let room = (505, 500);
        let flag = |x, owner| FlagState::OnMap { x, y: 503, owner };
        world.flag_game.flags = vec![flag(515, Some(1)), flag(509, Some(1)), flag(501, Some(0))];
        assert_eq!(takeable_flag(&world, 0, room), Some((509, 503)));
        // Not while he is still far from the room.
        world.players[0].ship.x = 200 * UNITS_PER_TILE;
        assert_eq!(takeable_flag(&world, 0, room), None);
    }

    fn assault_world() -> (World, Live) {
        use sim::settings::ShipKind;
        let mut world = World::new(TileMap::empty());
        for kind in [ShipKind::Terrier, ShipKind::Warbird, ShipKind::Spider] {
            let id = world.add_player(kind, 0);
            let p = &mut world.players[id as usize];
            p.in_game = true;
            p.ship.x = 100 * UNITS_PER_TILE;
            p.ship.y = 100 * UNITS_PER_TILE;
        }
        world.flag_game.flags = vec![FlagState::OnMap {
            x: 120,
            y: 100,
            owner: Some(1),
        }];
        let live = Live {
            map: Some(world.map.clone()),
            candidates: vec![BaseCandidate {
                room: (120, 100),
                entrance: (100, 100),
                depth: 20,
                clearance: 4,
            }],
            ..Live::default()
        };
        (world, live)
    }

    #[test]
    fn reinforcement_detaches_and_immediately_resumes_assault() {
        let (mut world, mut live) = assault_world();
        let mouth = (100, 100);
        let room = (120, 100);
        live.attack_rooms.insert(0, room);
        live.roles.insert(1, Role::Reinforce(0, mouth, room));
        world.players[1].attached_to = Some(0);
        assert_eq!(live.effective_role(&world, 1), Some(Role::Detach(0)));
        world.players[1].attached_to = None;
        assert_eq!(
            live.effective_role(&world, 1),
            Some(Role::Assault(room, mouth))
        );
    }

    #[test]
    fn losing_anchor_promotes_surviving_assault_pilot() {
        let (mut world, mut live) = assault_world();
        live.refresh(&world, &[0, 1, 2]);
        let first = *live.anchors.get(&0).expect("initial anchor");
        world.players[first as usize].enter_delay = 100;
        assert_eq!(live.effective_role(&world, first), None);
        world.tick += 50;
        live.refresh(&world, &[0, 1, 2]);
        let next = *live.anchors.get(&0).expect("replacement anchor");
        assert_ne!(first, next);
        assert_eq!(live.role(next), Some(Role::Anchor((120, 100), (100, 100))));
        assert_eq!(live.role(first), None);
    }

    #[test]
    fn screen_moves_only_for_meaningful_gain() {
        let prior = Some((10, 10));
        let enemy = (20, 10);
        assert!(screen_cost((10, 10), enemy, prior) < screen_cost((14, 10), enemy, prior));
        assert!(screen_cost((18, 10), enemy, prior) < screen_cost((10, 10), enemy, prior));
    }

    #[test]
    fn active_assault_survives_small_pressure_changes() {
        assert!(attack_priority(2, true) > attack_priority(3, false));
        assert!(attack_priority(4, false) > attack_priority(2, true));
    }
}
