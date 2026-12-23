//! Runtime adapter for the Warzone planner.
use crate::warzone_map::{scan, BaseCandidate};
use crate::warzone_nav::Survey;
use crate::warzone_team::{plan, Pilot, Role, Snapshot, Tile};
use crate::warzone_tree::{self as tree, Capture};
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
    survey: Survey,
    /// Where each rider is bound.
    bound: BTreeMap<u16, Tile>,
    /// What each carrier decided in an enemy flag room.
    captures: BTreeMap<u16, (Tile, Capture)>,
    /// Attackers gathering at an enemy mouth: the room, and since when.
    rallies: BTreeMap<u16, (Tile, u32)>,
    /// The last stretch: attackers regrouping since, or rushing until.
    rushes: BTreeMap<u16, (Tile, bool, u32)>,
    /// Whom the planner chose to defend, and where.
    defenders: BTreeMap<u16, Tile>,
    /// Which base each pilot guards while his team has every flag.
    guarding: BTreeMap<u16, Tile>,
    /// Lines for the session log; the runner takes them.
    pub events: Vec<String>,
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

/// How far before the flag room (tiles of corridor) the outer guards stand.
const OUTER_POST: f32 = 35.0;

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

/// The radar square (A1-T20) a tile lies in.
fn square(t: Tile) -> String {
    let part = |v: i64| (v.clamp(0, 1023) * 20 / 1024) as u8;
    format!("{}{}", (b'A' + part(t.0)) as char, part(t.1) + 1)
}

/// What a pilot is doing, the way a team mate would say it.
fn in_words(role: Option<Role>, name: &dyn Fn(u16) -> String) -> String {
    match role {
        None | Some(Role::Reserve) => "Free, looking for a fight.".into(),
        Some(Role::Deposit(at)) => format!("Taking flags to our base at {}.", square(at)),
        Some(Role::EnterBase(at)) => format!("Carrying flags to the base at {}.", square(at)),
        Some(Role::AwaitBase) => "Carrying flags, no safe base yet.".into(),
        Some(Role::Defend(at)) => format!("Holding {}.", square(at)),
        Some(Role::Collect(_, at)) => format!("Getting the flag in {}.", square(at)),
        Some(Role::Attack(_, at) | Role::Assault(at, _) | Role::Anchor(at, _)) => {
            format!("Attacking their base at {}.", square(at))
        }
        Some(Role::AssaultMouth(_, at)) => format!("On my way to attack {}.", square(at)),
        Some(Role::Stage(at)) => format!("Regrouping in {} before we go in.", square(at)),
        Some(Role::Intercept(id)) => format!("Going after {}.", name(id)),
        Some(Role::Escort(id)) => format!("Covering {}.", name(id)),
        Some(Role::Attach(id) | Role::Reinforce(id, ..) | Role::Rejoin(id, ..)) => {
            format!("Attaching to {}.", name(id))
        }
        Some(Role::Ride(id)) => format!("Riding with {}.", name(id)),
        Some(Role::Detach(_)) => "Detaching.".into(),
    }
}

impl Live {
    /// A human told this pilot to attach or let go, not long ago.
    pub fn told_to_attach(&self, id: u16) -> bool {
        self.orders
            .get(&id)
            .is_some_and(|o| matches!(o.role, Role::Attach(_) | Role::Detach(_)))
    }

    /// The flag room team `freq` calls home.
    pub fn home_of(&self, freq: u16) -> Option<Tile> {
        self.homes.get(&freq).copied()
    }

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
        let name = |id: u16| {
            if id == sender {
                return "you".to_owned();
            }
            friendly
                .iter()
                .chain(enemies)
                .find(|p| p.0 == id)
                .map_or_else(|| "that pilot".to_owned(), |p| p.1.to_owned())
        };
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
                    return vec![(reply_id, format!("Got it, our base is {}.", square(at)))];
                }
                return vec![(reply_id, "I don't know a flag room in that square.".into())];
            }
            Ok(Some(Message::Report(report))) => {
                self.reports.insert((freq, sender), (world.tick, report));
                self.last_tick = None;
                return Vec::new();
            }
            Ok(None) => return Vec::new(),
            Err(e) => {
                use crate::warzone::ParseError::*;
                let text = match e {
                    UnknownPilot => "I don't know a pilot by that name.",
                    AmbiguousPilot => "More than one pilot fits that name, which one?",
                    InvalidGrid => "That isn't a square on the map (A1 to T20).",
                };
                return vec![(reply_id, text.into())];
            }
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
                replies.push((p.id, in_words(self.role(p.id), &name)));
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
                    let text = if p.ship.flags > 0 {
                        "Can't, I'm carrying flags."
                    } else {
                        "Can't, I'm needed at our base."
                    };
                    replies.push((p.id, text.into()));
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
                replies.push((p.id, in_words(Some(role), &name)));
                if !matches!(
                    order,
                    Order::Attach | Order::Detach | Order::DefendBase | Order::PushBase
                ) {
                    break;
                }
            } else if recipient.is_some() {
                replies.push((p.id, "Can't do that right now.".into()));
            }
        }
        if replies.is_empty() {
            replies.push((reply_id, "Nobody is free for that right now.".into()));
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
                        self.events.push(format!(
                            "Warzone player {id}: entrance reached, routing to {home:?}"
                        ));
                    }
                }
            }
        }
        if let Some(Role::Reinforce(parent, _, room)) = self.role(id) {
            if world.players[id as usize].attached_to == Some(parent) {
                self.assault_entered.insert(id, room);
                self.roles.insert(id, Role::Ride(parent));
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
        if matches!(self.role(id), Some(Role::Detach(_) | Role::Ride(_))) {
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
                // Ride in on the anchor, then launch off him.
                let ride = self
                    .bound
                    .get(&id)
                    .is_some_and(|&room| tree::keep_riding(world, &self.survey, room, id));
                return Some(if ride {
                    Role::Ride(parent)
                } else {
                    Role::Detach(parent)
                });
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
        self.bound.remove(&id);
        self.captures.remove(&id);
        self.anchors.retain(|_, pilot| *pilot != id);
    }

    /// The marked or found base whose flag room is `room`.
    fn mouth_of(&self, room: Tile) -> Option<Tile> {
        self.candidates
            .iter()
            .find(|b| (i64::from(b.room.0), i64::from(b.room.1)) == room)
            .map(|b| (i64::from(b.entrance.0), i64::from(b.entrance.1)))
    }

    /// In `room`'s base: past its mouth, or by the flags.
    fn in_base(&self, world: &World, room: Tile, id: u16) -> bool {
        let p = &world.players[id as usize];
        distance(tile(p), room) <= 40 || self.survey.inside(room, tree::position(p))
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
            self.captures.clear();
            self.rallies.clear();
            self.rushes.clear();
            self.guarding.clear();
            self.defenders.clear();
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
        // Survey the corridors in play (all of them on a marked map).
        let rooms: Vec<Tile> = self
            .candidates
            .iter()
            .map(|b| (i64::from(b.room.0), i64::from(b.room.1)))
            .collect();
        for &room in &rooms {
            if rooms.len() <= 6
                || self.homes.values().any(|&h| h == room)
                || self.attack_rooms.values().any(|&r| r == room)
            {
                if let Some(mouth) = self.mouth_of(room) {
                    self.survey.learn(world, room, mouth);
                }
            }
        }
        self.captures
            .retain(|&id, _| world.players[id as usize].ship.flags > 0);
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
                    // Our own carriers there: fought over, not lost.
                    && !bots.iter().any(|b| b.carrying && distance(b.tile, home) <= 40)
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
                    self.events.push(format!(
                        "Warzone frequency {freq}: lost base {lost:?}, switching to recovery"
                    ));
                }
                self.entered
                    .retain(|id, _| !bots.iter().any(|p| p.id == *id));
                self.anchors.remove(&freq);
            }
            // Flags in hand in an enemy flag room: take the base over, or
            // carry them home?
            for b in bots.iter().filter(|b| b.carrying) {
                let Some(&room) = rooms.iter().find(|&&r| distance(b.tile, r) <= 40) else {
                    continue;
                };
                let home = self.homes.get(&freq).copied();
                if home == Some(room) {
                    continue;
                }
                let decided = tree::after_capture(world, freq, room, home);
                let choice = self.captures.entry(b.id).or_insert((room, decided));
                // With every flag in hand they decide again, all alike.
                if choice.0 != room || decided == Capture::TakeOver || tree::every_flag(world, freq)
                {
                    *choice = (room, decided);
                }
                if choice.1 == Capture::TakeOver {
                    let home_flags = home.is_some_and(|h| {
                        owned.iter().any(|&f| distance(f, h) <= 40)
                            || bots.iter().any(|q| q.carrying && distance(q.tile, h) <= 40)
                    });
                    if !home_flags {
                        self.events.push(format!(
                            "Warzone frequency {freq}: takes over the base at {room:?}"
                        ));
                        self.homes.insert(freq, room);
                    }
                }
            }
            let home = self.homes.get(&freq).copied();
            // Other bases we hold flags in, or are about to.
            let held: Vec<Tile> = rooms
                .iter()
                .copied()
                .filter(|&r| home != Some(r))
                .filter(|&r| {
                    owned.iter().any(|&f| distance(f, r) <= 40)
                        || bots.iter().any(|b| {
                            b.carrying && self.captures.get(&b.id) == Some(&(r, Capture::TakeOver))
                        })
                })
                .collect();
            let mut enemies_near_home = 0;
            let mut humans_defending = 0;
            let mut threatened_carriers = Vec::new();
            let mut enemy_carriers = Vec::new();
            for p in world.players.iter().filter(|p| alive(p)) {
                let at = tile(p);
                let near = home.is_some_and(|h| {
                    distance(h, at) <= 60 || self.survey.inside(h, tree::position(p))
                });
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
            // Carriers waiting by the flags guard them too.
            humans_defending += home.map_or(0, |h| {
                bots.iter()
                    .filter(|b| b.carrying && distance(b.tile, h) <= 20)
                    .count()
            });
            // All but won: everyone who can be spared goes for the rest.
            let ours = owned.len()
                + bots
                    .iter()
                    .map(|b| usize::from(world.players[b.id as usize].ship.flags))
                    .sum::<usize>();
            // With every flag there is nothing left to fetch, only to guard.
            let all_ours = !self.flags.is_empty() && ours >= self.flags.len();
            if ours * 4 >= self.flags.len() * 3 && !all_ours {
                humans_defending += 1;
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
            // An enemy flag lying outside every flag room (its carrier died on
            // the way) is there for the taking: one pilot fetches it.
            let to_plan: Vec<_> = objectives
                .iter()
                .map(|&o| match o {
                    crate::warzone::FlagObjective::Recover { flag, tile }
                        if rooms.iter().all(|&r| distance(tile, r) > 40) =>
                    {
                        crate::warzone::FlagObjective::Collect { flag, tile }
                    }
                    o => o,
                })
                .collect();
            let snapshot = Snapshot {
                bots,
                home,
                secured_flags: owned.len(),
                enemies_near_home,
                humans_defending,
                threatened_carriers: &threatened_carriers,
                objectives: &to_plan,
                enemy_carriers: &enemy_carriers,
            };
            // Defenders get posts, or attach on the way: to the planner they
            // are still the ones it chose to defend.
            let mut before = previous_roles.clone();
            for b in bots {
                if let Some(&at) = self.defenders.get(&b.id) {
                    before.insert(b.id, Role::Defend(at));
                }
            }
            let mut assignments = plan(&snapshot, &before);
            for a in &assignments {
                match a.role {
                    Role::Defend(at) => self.defenders.insert(a.pilot, at),
                    _ => self.defenders.remove(&a.pilot),
                };
            }
            // Carriers on the open map gather up to three flags a trip.
            for i in 0..assignments.len() {
                let a = assignments[i];
                let Role::Deposit(room) = a.role else {
                    continue;
                };
                if self.in_base(world, room, a.pilot) {
                    continue;
                }
                let wanted = |k: usize| {
                    assignments.iter().any(|b| {
                        b.pilot != a.pilot && matches!(b.role, Role::Collect(f, _) if f == k)
                    })
                };
                if let Some((flag, at)) = tree::another_flag(world, a.pilot, &rooms, &wanted) {
                    assignments[i].role = Role::Collect(flag, at);
                }
            }
            // Those in a second base we hold keep it: carriers drop there,
            // and enough stay to guard it; the others have work elsewhere.
            let mut room_for: BTreeMap<Tile, usize> =
                held.iter()
                    .map(|&r| {
                        let enemies = world.players.iter().filter(|p| {
                            alive(p) && p.frequency != freq && distance(tile(p), r) <= 60
                        });
                        let carriers = bots
                            .iter()
                            .filter(|b| b.carrying && distance(b.tile, r) <= 20);
                        (r, (2 + enemies.count()).saturating_sub(carriers.count()))
                    })
                    .collect();
            // Those who guarded it already come first.
            assignments.sort_by_key(|a| {
                let before = matches!(previous_roles.get(&a.pilot),
                    Some(&Role::Defend(at)) if held.contains(&at));
                (!before, a.pilot)
            });
            for a in &mut assignments {
                let Some(&room) = held.iter().find(|&&r| self.in_base(world, r, a.pilot)) else {
                    continue;
                };
                let carrying = world.players[a.pilot as usize].ship.flags > 0;
                let staying = self
                    .captures
                    .get(&a.pilot)
                    .is_none_or(|&(_, c)| c == Capture::TakeOver);
                if !carrying {
                    if let Some(left) = room_for.get_mut(&room).filter(|n| **n > 0) {
                        *left -= 1;
                        a.role = Role::Defend(room);
                    }
                } else if staying {
                    a.role = Role::Deposit(room);
                }
            }
            if all_ours {
                let places: Vec<Tile> = home.into_iter().chain(held.iter().copied()).collect();
                let (carriers, free): (Vec<_>, Vec<_>) = assignments
                    .iter()
                    .map(|a| a.pilot)
                    .partition(|&id| world.players[id as usize].ship.flags > 0);
                // Carriers waiting to drop guard the room they are in.
                let guards: Vec<(Tile, usize)> = places
                    .iter()
                    .map(|&r| {
                        let there = carriers.iter().filter(|&&id| self.in_base(world, r, id));
                        (r, there.count())
                    })
                    .collect();
                let free: Vec<(u16, Tile, Option<Tile>)> = free
                    .into_iter()
                    .map(|id| {
                        let before = self.guarding.get(&id).copied();
                        (id, tile(&world.players[id as usize]), before)
                    })
                    .collect();
                self.guarding
                    .retain(|id, _| !free.iter().any(|f| f.0 == *id));
                for (id, room) in tree::guard_all(&free, &guards) {
                    self.guarding.insert(id, room);
                    if let Some(a) = assignments.iter_mut().find(|a| a.pilot == id) {
                        a.role = Role::Defend(room);
                    }
                }
            } else {
                self.guarding
                    .retain(|id, _| !assignments.iter().any(|a| a.pilot == *id));
            }
            // An enemy flag lying in a room we hold: whoever is nearest
            // takes it.
            for (flag, f) in self.flags.iter().enumerate() {
                let FlagState::OnMap { x, y, owner } = *f else {
                    continue;
                };
                let Some(room) = home
                    .iter()
                    .chain(&held)
                    .copied()
                    .find(|&r| owner != Some(freq) && distance((x, y), r) <= 40)
                else {
                    continue;
                };
                let limit = world.arena.flags.carry_limit();
                let nearest = (0..assignments.len())
                    .filter(|&i| {
                        let a = assignments[i];
                        world.players[a.pilot as usize].ship.flags < limit
                            && !matches!(a.role, Role::Collect(..))
                            && self.in_base(world, room, a.pilot)
                    })
                    .min_by_key(|&i| {
                        let id = assignments[i].pilot;
                        (distance(tile(&world.players[id as usize]), (x, y)), id)
                    });
                if let Some(i) = nearest {
                    assignments[i].role = Role::Collect(flag, (x, y));
                }
            }
            assignments.sort_unstable_by_key(|a| a.pilot);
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
                            let room = (i64::from(b.room.0), i64::from(b.room.1));
                            // Once under way he keeps to the one he chose.
                            let mouth = (i64::from(b.entrance.0), i64::from(b.entrance.1));
                            let chosen = previous_roles.get(&a.pilot).is_some_and(|&r| {
                                r == Role::Deposit(room) || r == Role::EnterBase(mouth)
                            });
                            (!chosen, distance(tile(p), room))
                        })
                    {
                        let room = (i64::from(base.room.0), i64::from(base.room.1));
                        // Not home until we take it.
                        a.role = Role::Deposit(room);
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
                    if distance(tile(p), mouth) <= 2 || self.in_base(world, room, a.pilot) {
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
                    // Outer posts are on the corridor's last stretch, where help
                    // from the room can reach them.
                    let mouth = self
                        .survey
                        .before(home, OUTER_POST)
                        .unwrap_or((i64::from(base.entrance.0), i64::from(base.entrance.1)));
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
            // Attackers gather at the mouth and go in together.
            let outside: Vec<usize> = (0..assignments.len())
                .filter(|&i| matches!(assignments[i].role, Role::AssaultMouth(..)))
                .collect();
            let anyone_inside = assignments
                .iter()
                .any(|a| matches!(a.role, Role::Assault(..) | Role::Anchor(..)));
            let bound_for = outside.first().map(|&i| assignments[i].role);
            if let Some(Role::AssaultMouth(mouth, room)) = bound_for {
                let there: Vec<usize> = outside
                    .iter()
                    .copied()
                    .filter(|&i| {
                        distance(tile(&world.players[assignments[i].pilot as usize]), mouth)
                            <= tree::RALLY_RANGE as i64
                    })
                    .collect();
                let since = match self.rallies.get(&freq) {
                    Some(&(r, t)) if r == room => t,
                    _ => world.tick,
                };
                if there.is_empty() {
                    self.rallies.remove(&freq);
                } else {
                    self.rallies.insert(freq, (room, since));
                }
                let waited = world.tick.wrapping_sub(since);
                if tree::rally(there.len(), outside.len(), anyone_inside, waited) {
                    for i in there {
                        self.bound.insert(assignments[i].pilot, room);
                        assignments[i].role = Role::Stage(mouth);
                    }
                }
            }
            // The last stretch: regroup short of the flag room, then rush it.
            let target = assignments.iter().find_map(|a| match a.role {
                Role::Assault(room, _) | Role::Anchor(room, _) => Some(room),
                _ => None,
            });
            match target.and_then(|room| {
                self.survey
                    .before(room, tree::REGROUP_AT)
                    .map(|spot| (room, spot))
            }) {
                None => {
                    self.rushes.remove(&freq);
                }
                Some((room, spot)) => {
                    let near = |id: u16, d: f32| {
                        let at = tree::position(&world.players[id as usize]);
                        self.survey.inside(room, at)
                            && self.survey.to_go(room, at).is_some_and(|t| t <= d)
                    };
                    let team = assignments
                        .iter()
                        .filter(|a| {
                            matches!(
                                a.role,
                                Role::Assault(..) | Role::Anchor(..) | Role::AssaultMouth(..)
                            )
                        })
                        .count();
                    let front: Vec<usize> = (0..assignments.len())
                        .filter(|&i| {
                            matches!(assignments[i].role, Role::Assault(..) | Role::Anchor(..))
                                && near(assignments[i].pilot, tree::REGROUP_AT + 30.0)
                        })
                        .collect();
                    let defenders = world
                        .players
                        .iter()
                        .filter(|p| alive(p) && p.frequency != freq && near(p.id, 45.0))
                        .count();
                    let state = self.rushes.get(&freq).copied().filter(|s| s.0 == room);
                    let rushing = matches!(state, Some((_, true, until))
                        if (until.wrapping_sub(world.tick) as i32) > 0 && !front.is_empty());
                    if !rushing {
                        let since = match state {
                            Some((_, false, since)) if !front.is_empty() => since,
                            _ => world.tick,
                        };
                        let waited = world.tick.wrapping_sub(since);
                        if tree::rush(front.len(), team, defenders, waited) {
                            self.events.push(format!(
                                "Warzone frequency {freq}: {} of {team} rush {room:?} against {defenders}",
                                front.len()
                            ));
                            self.rushes
                                .insert(freq, (room, true, world.tick + tree::RUSH_TICKS));
                        } else {
                            self.rushes.insert(freq, (room, false, since));
                            for i in front {
                                self.bound.insert(assignments[i].pilot, room);
                                if matches!(assignments[i].role, Role::Assault(..)) {
                                    assignments[i].role = Role::Stage(spot);
                                }
                            }
                        }
                    }
                }
            }
            // Getting there: attach to whoever is furthest along the
            // corridor (attackers, defenders and carriers alike).
            let mut seats: BTreeMap<u16, usize> = BTreeMap::new();
            let anchor = self.anchors.get(&freq).copied();
            for a in &mut assignments {
                let (room, attacking) = match a.role {
                    Role::Assault(room, _) | Role::AssaultMouth(_, room) => (room, true),
                    Role::Deposit(room) => (room, false),
                    Role::Defend(at) => match held.iter().find(|&&r| r == at).copied().or(home) {
                        Some(room) => (room, false),
                        None => continue,
                    },
                    _ => continue,
                };
                self.bound.insert(a.pilot, room);
                if anchor == Some(a.pilot) {
                    continue;
                }
                let Some(mouth) = self.mouth_of(room) else {
                    continue;
                };
                let taken = |q: u16| seats.get(&q).copied().unwrap_or(0);
                if let Some(lead) = tree::lead_for(world, &self.survey, room, a.pilot, &taken) {
                    *seats.entry(lead).or_default() += 1;
                    a.role = if attacking {
                        Role::Reinforce(lead, mouth, room)
                    } else {
                        Role::Rejoin(lead, mouth, room)
                    };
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
                        if distance(at, mouth) <= 2 || self.in_base(world, home, a.pilot) {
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
    fn a_fought_over_room_does_not_change_hands_every_moment() {
        // With carriers of both teams in one flag room the planner lost and
        // took the base twice a second (25-minute match on Redstar).
        let (mut world, mut live) = two_teams();
        for (id, x) in [(0, 398), (1, 402)] {
            world.players[id].ship.x = x * UNITS_PER_TILE;
            world.players[id].ship.y = 100 * UNITS_PER_TILE;
            world.players[id].ship.flags = 1;
        }
        world.flag_game.flags = vec![
            FlagState::Carried { player: 0 },
            FlagState::Carried { player: 1 },
        ];
        live.homes.insert(0, (400, 100));
        live.homes.insert(1, (700, 100));
        for _ in 0..6 {
            world.tick += 50;
            live.refresh(&world, &[0, 1]);
            assert_eq!(live.homes.get(&0), Some(&(400, 100)));
        }
        assert!(
            !live.events.iter().any(|e| e.contains("lost base")),
            "{:?}",
            live.events
        );
        // Killed there, with his flags gone: now it is lost.
        world.players[0].ship.flags = 0;
        world.players[0].ship.y = 900 * UNITS_PER_TILE;
        world.flag_game.flags[0] = FlagState::Carried { player: 1 };
        world.tick += 50;
        live.refresh(&world, &[0, 1]);
        assert_ne!(live.homes.get(&0), Some(&(400, 100)));
    }

    #[test]
    fn a_team_with_every_flag_guards_every_base() {
        // Captured flags are carried for minutes before they count. Teams
        // holding all eight left the other base to one guard or none, and
        // lost it each time (two 30-minute matches on Redstar).
        let (mut world, mut live) = two_teams();
        let mut ids = vec![0, 1];
        for i in 0..7 {
            let id = world.add_player(sim::settings::ShipKind::Warbird, 0);
            let p = &mut world.players[id as usize];
            p.in_game = true;
            p.ship.x = (690 + i * 3) * UNITS_PER_TILE;
            p.ship.y = 103 * UNITS_PER_TILE;
            ids.push(id);
        }
        // Flags on the ground at home, the captured one in hand at 700.
        world.players[0].ship.flags = 1;
        world.players[0].ship.x = 700 * UNITS_PER_TILE;
        world.players[0].ship.y = 100 * UNITS_PER_TILE;
        live.homes.insert(0, (400, 100));
        let ground = FlagState::OnMap {
            x: 400,
            y: 101,
            owner: Some(0),
        };
        world.flag_game.flags = vec![ground, FlagState::Carried { player: 0 }];
        let mut sent = Vec::new();
        for _ in 0..4 {
            world.tick += 50;
            live.refresh(&world, &ids);
            let there: Vec<u16> = ids[2..]
                .iter()
                .copied()
                .filter(|&id| match live.role(id) {
                    Some(Role::Defend(at) | Role::Rejoin(_, _, at)) => {
                        distance(at, (400, 100)) < 60
                    }
                    _ => false,
                })
                .collect();
            sent.push(there);
        }
        assert_eq!(sent[3].len(), 4, "half of all eight: {sent:?}");
        assert!(
            sent.windows(2).all(|w| w[0] == w[1]),
            "no swapping: {sent:?}"
        );
    }

    #[test]
    fn defenders_and_attackers_do_not_trade_places() {
        // Eight pilots shuttled in one corridor for nine minutes: whoever
        // got nearer home became a defender, and the other way round.
        let (mut world, mut live) = two_teams();
        let mut ids = vec![0, 1];
        for i in 0..7 {
            let id = world.add_player(sim::settings::ShipKind::Warbird, 0);
            let p = &mut world.players[id as usize];
            p.in_game = true;
            p.ship.x = (540 + i * 6) * UNITS_PER_TILE;
            p.ship.y = 100 * UNITS_PER_TILE;
            ids.push(id);
        }
        live.homes.insert(0, (400, 100));
        live.homes.insert(1, (700, 100));
        world.players[0].ship.x = 580 * UNITS_PER_TILE;
        world.players[0].ship.y = 100 * UNITS_PER_TILE;
        world.players[1].ship.x = 700 * UNITS_PER_TILE;
        world.players[1].ship.y = 100 * UNITS_PER_TILE;
        let on = |x, owner| FlagState::OnMap {
            x,
            y: 101,
            owner: Some(owner),
        };
        world.flag_game.flags = vec![on(400, 0), on(700, 1)];
        let defending = |live: &Live| -> Vec<u16> {
            ids.iter()
                .copied()
                .filter(|&id| match live.role(id) {
                    Some(Role::Defend(_)) => id != 1,
                    Some(Role::Rejoin(_, _, room)) => room == (400, 100) && id != 1,
                    _ => false,
                })
                .collect()
        };
        live.refresh(&world, &ids);
        let first = defending(&live);
        assert!(!first.is_empty());
        for _ in 0..6 {
            world.tick += 50;
            // The attackers are for a moment nearer home than the defenders.
            for &id in ids.iter().filter(|&&id| id != 1) {
                let x = if first.contains(&id) { 590 } else { 530 };
                world.players[id as usize].ship.x = x * UNITS_PER_TILE;
            }
            live.refresh(&world, &ids);
            assert_eq!(defending(&live), first);
        }
    }

    #[test]
    fn carriers_leave_a_captured_base_together() {
        // One carrier had decided to stay before the last flag was taken,
        // the other went home: the team split, and lost the home base.
        let (mut world, mut live) = two_teams();
        let mate = world.add_player(sim::settings::ShipKind::Warbird, 0);
        let friend = world.add_player(sim::settings::ShipKind::Warbird, 0);
        for id in [0, mate, friend] {
            let p = &mut world.players[id as usize];
            p.in_game = true;
            p.ship.x = 700 * UNITS_PER_TILE;
            p.ship.y = 100 * UNITS_PER_TILE;
        }
        world.players[0].ship.flags = 1;
        world.players[0].ship.flag_timer = 23_000;
        live.homes.insert(0, (400, 100));
        let on = |x, owner| FlagState::OnMap {
            x,
            y: 101,
            owner: Some(owner),
        };
        world.flag_game.flags = vec![on(400, 0), FlagState::Carried { player: 0 }, on(700, 1)];
        let ids = [0, 1, mate, friend];
        live.refresh(&world, &ids);
        assert_eq!(live.captures[&0].1, Capture::TakeOver, "one left to take");
        world.players[mate as usize].ship.flags = 1;
        world.players[mate as usize].ship.flag_timer = 24_000;
        world.flag_game.flags[2] = FlagState::Carried { player: mate };
        world.tick += 50;
        live.refresh(&world, &ids);
        for id in [0, mate] {
            assert_eq!(live.captures[&id].1, Capture::CarryHome, "pilot {id}");
            assert_eq!(
                live.role(id),
                Some(Role::EnterBase((400, 130))),
                "pilot {id}"
            );
        }
    }

    /// A whole team in a second base it holds, with an enemy flag there.
    fn sitting_in_a_second_base() -> (World, Live, Vec<u16>) {
        let (mut world, mut live) = two_teams();
        let mut ids = vec![0, 1];
        for _ in 0..7 {
            ids.push(world.add_player(sim::settings::ShipKind::Warbird, 0));
        }
        for &id in ids.iter().filter(|&&id| id != 1) {
            let p = &mut world.players[id as usize];
            p.in_game = true;
            p.ship.x = 700 * UNITS_PER_TILE;
            p.ship.y = 100 * UNITS_PER_TILE;
        }
        live.homes.insert(0, (400, 100));
        let on = |x, y, owner| FlagState::OnMap {
            x,
            y,
            owner: Some(owner),
        };
        world.flag_game.flags = vec![on(400, 101, 0), on(700, 101, 0), on(705, 104, 1)];
        (world, live, ids)
    }

    #[test]
    fn a_second_base_does_not_swallow_the_team() {
        // Both teams sat in the other's base, all eight of them, for ten
        // minutes (30-minute match on Redstar).
        let (world, mut live, ids) = sitting_in_a_second_base();
        live.refresh(&world, &ids);
        let staying = ids
            .iter()
            .filter(|&&id| live.role(id) == Some(Role::Defend((700, 100))))
            .count();
        assert!((1..=3).contains(&staying), "{staying} stay");
    }

    #[test]
    fn an_enemy_flag_in_our_room_is_picked_up() {
        // ...with two of the enemy's flags lying a few tiles away.
        let (world, mut live, ids) = sitting_in_a_second_base();
        live.refresh(&world, &ids);
        let fetching = ids
            .iter()
            .filter(|&&id| live.role(id) == Some(Role::Collect(2, (705, 104))))
            .count();
        assert_eq!(fetching, 1);
    }

    #[test]
    fn orders_are_answered_in_plain_words() {
        // Owner's team got debug text: "Order accepted: Defend((230, 230))".
        let (mut world, mut live) = two_teams();
        let bot = world.add_player(sim::settings::ShipKind::Warbird, 0);
        let p = &mut world.players[bot as usize];
        p.in_game = true;
        p.ship.x = 500 * UNITS_PER_TILE;
        p.ship.y = 500 * UNITS_PER_TILE;
        let mut say = |text: &str| {
            let r = live.command(&world, 0, &[(bot, "Rogue")], &[(1, "Viper")], text);
            assert_eq!(r.len(), 1, "{text}: {r:?}");
            assert_eq!(r[0].0, bot);
            r[0].1.clone()
        };
        assert_eq!(say("rogue, hold e5"), "Holding E5.");
        assert_eq!(say("rogue cover me"), "Covering you.");
        assert_eq!(say("focus viper"), "Going after Viper.");
        assert_eq!(
            say("rog, hold z9"),
            "That isn't a square on the map (A1 to T20)."
        );
        for text in ["report in", "attach", "get the flag", "defend base"] {
            let answer = say(text);
            assert!(!answer.contains(['(', '{', '_']), "{answer}");
        }
    }

    #[test]
    fn a_homeless_carrier_heads_for_a_base_without_claiming_it() {
        // With the enemy in both bases, a carrier's team claimed one and
        // "lost" it again every half second (15-minute match on Redstar).
        let (mut world, mut live) = two_teams();
        let enemy = |x| FlagState::OnMap {
            x,
            y: 101,
            owner: Some(1),
        };
        world.flag_game.flags = vec![FlagState::Carried { player: 0 }, enemy(400), enemy(700)];
        world.players[0].ship.flags = 1;
        world.players[0].ship.x = 520 * UNITS_PER_TILE;
        let mut headed = Vec::new();
        for step in 0..8 {
            world.tick += 50;
            // Past the halfway point and back: he keeps to his choice.
            world.players[0].ship.x = (520 + step % 2 * 60) * UNITS_PER_TILE;
            live.refresh(&world, &[0, 1]);
            headed.push(live.role(0));
        }
        assert!(
            headed
                .iter()
                .all(|&r| r == Some(Role::EnterBase((400, 130)))),
            "{headed:?}"
        );
        assert!(
            !live.events.iter().any(|e| e.contains("lost base")),
            "{:?}",
            live.events
        );
    }

    #[test]
    fn somebody_fetches_the_enemys_stray_flag() {
        // A team held 7 of 8 flags for seven minutes while the last lay in a
        // corridor where its carrier had died: nobody went for it.
        let (mut world, mut live) = two_teams();
        let flag = |x, y, owner| FlagState::OnMap {
            x,
            y,
            owner: Some(owner),
        };
        world.flag_game.flags = vec![flag(400, 101, 0), flag(550, 400, 1), flag(700, 101, 1)];
        world.players[0].ship.y = 480 * UNITS_PER_TILE;
        let second = world.add_player(sim::settings::ShipKind::Warbird, 0);
        let third = world.add_player(sim::settings::ShipKind::Warbird, 0);
        for id in [second, third] {
            let p = &mut world.players[id as usize];
            p.in_game = true;
            p.ship.x = 420 * UNITS_PER_TILE;
            p.ship.y = 120 * UNITS_PER_TILE;
        }
        live.refresh(&world, &[0, 1, second, third]);
        let fetching = [0, second, third]
            .into_iter()
            .filter(|&id| live.role(id) == Some(Role::Collect(1, (550, 400))))
            .count();
        assert_eq!(fetching, 1);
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
