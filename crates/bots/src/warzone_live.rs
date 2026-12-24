//! Runtime adapter for the Warzone planner.
use crate::warzone_captain::{self as captain, Board, Captain, News, Play};
use crate::warzone_items::Situation;
use crate::warzone_lines::{self as lines, Defence};
use crate::warzone_map::{scan, BaseCandidate};
use crate::warzone_nav::Survey;
use crate::warzone_team::{plan, Pilot, Role, Snapshot, Tile};
use crate::warzone_tree::{self as tree, Capture};
use crate::zero::math::{v2, Vector2f};
use sim::flaggame::FlagState;
use sim::map::TileMap;
use sim::player::Player;
use sim::world::World;
use sim::UNITS_PER_TILE;
use std::collections::{BTreeMap, BTreeSet};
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
    /// The last stretch: attackers regrouping since, or rushing until.
    rushes: BTreeMap<u16, (Tile, bool, u32)>,
    /// Whom the planner chose to defend, and where.
    defenders: BTreeMap<u16, Tile>,
    /// Which base each pilot guards while his team has every flag.
    guarding: BTreeMap<u16, Tile>,
    /// How each base's defence in depth stands, by team and flag room.
    defences: BTreeMap<(u16, Tile), Defence>,
    /// The line each of its pilots holds, and his post.
    line_posts: BTreeMap<u16, (usize, Tile)>,
    /// What pilots say on team chat: team, who, what (`<id>`: a callsign).
    pub calls: Vec<(u16, u16, String)>,
    /// When a team last said anything, and each kind of thing.
    said: BTreeMap<(u16, &'static str), u32>,
    situations: BTreeMap<u16, Situation>,
    /// How each team attacks (`warzone_captain`).
    captains: BTreeMap<u16, Captain>,
    /// Where attackers meet before going into a base.
    meeting: BTreeMap<Tile, Tile>,
    /// Attackers dug in short of the enemy: until when, and where.
    dug_in: BTreeMap<u16, (u32, Tile)>,
    /// The cloaked ship after the flags.
    thieves: BTreeSet<u16>,
    /// Defenders coming in behind the attackers: since when.
    flankers: BTreeMap<u16, u32>,
    /// Who looks after each flag room.
    keepers: BTreeMap<(u16, Tile), u16>,
    /// Since when a base has looked lost, and no enemy been near it.
    slipping: BTreeMap<u16, u32>,
    quiet: BTreeMap<u16, u32>,
    /// Attackers just back from the dead, picking up greens before they go
    /// in again: since when.
    greening: BTreeMap<u16, u32>,
    dead: BTreeSet<u16>,
    /// Out to lay a mine: where.
    mining: BTreeMap<u16, Tile>,
    /// Every place to make a stand in a base's corridor.
    stands: BTreeMap<Tile, Vec<f32>>,
    /// Recharging behind the others.
    resting: BTreeSet<u16>,
    /// After an enemy who slipped past.
    hunting: BTreeMap<u16, u16>,
    /// Off to the enemy's base while he is in ours: since when.
    raiders: BTreeMap<u16, u32>,
    /// Who keeps antiwarp up, by team and base.
    antiwarp: BTreeMap<(u16, Tile), u16>,
    /// What each team sees (`None`: everything).
    pub sight: Option<crate::warzone_sense::Sight>,
    /// How far short of the flag room each one's line is.
    stops: BTreeMap<u16, f32>,
    /// Where pilots on their posts look: up the corridor.
    watching: BTreeMap<u16, Vector2f>,
    /// Pilots a human told to attach: his from then on, until he says
    /// "detach". By pilot: the human, since when, and whether he got on.
    with_human: BTreeMap<u16, (u16, u32, bool)>,
    /// How each fetcher gets on: the flag, his nearest yet, since when.
    fetching: BTreeMap<u16, (Tile, i64, u32)>,
    /// Flags given up as out of reach, until.
    out_of_reach: BTreeMap<Tile, u32>,
    /// How many flags each team had last, and since when.
    standing: BTreeMap<u16, (usize, u32)>,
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

/// Carriers this near the mouth of their base (tiles) are coming home.
const COMING_HOME: i64 = 140;
/// The flags unchanged for this long (ticks) is a deadlock.
const DEADLOCK: u32 = 18_000;
/// A fetcher no nearer his flag after this long can't get there; it is left
/// alone for so long (ticks).
const NO_NEARER: u32 = 2500;
const LEFT_ALONE: u32 = 9000;

/// The start area, and so far round it (tiles), is no place for warps,
/// portals and antiwarp (owner, 2026-12-23).
const SPAWN_ZONE: f32 = 70.0;

pub fn in_spawn_zone(at: Vector2f) -> bool {
    at.distance(v2(512.0, 512.0)) <= SPAWN_ZONE
}

/// A flag this far off (tiles) can wait for somebody nearer.
const FAR_FLAG: i64 = 150;

/// A base looks lost for this long (ticks) before it is given up.
const SLIPPING: u32 = 300;
/// Attackers dig in for this long (ticks), and not again for so long.
const DIG_IN: u32 = 900;
const DIG_REST: u32 = 1800;
/// Coming in behind the enemy may take this long (ticks).
const FLANK_TICKS: u32 = 3000;

/// Where attackers meet: 55-85 tiles from the enemy's entrance, on the side
/// of the map's middle, with a clear flight to it. The entrance itself when
/// there is no such place.
fn meeting_place(world: &World, mouth: Tile, inside: impl Fn(Tile) -> bool) -> Tile {
    let to = ((512 - mouth.1) as f32).atan2((512 - mouth.0) as f32);
    for turn in 0..24 {
        let side = if turn % 2 == 0 { 1.0 } else { -1.0 };
        let angle = to + side * ((turn + 1) / 2) as f32 * 0.13;
        for far in [70.0, 60.0, 80.0, 55.0, 85.0f32] {
            let at = (
                mouth.0 + (angle.cos() * far) as i64,
                mouth.1 + (angle.sin() * far) as i64,
            );
            let px = |t: Tile| (t.0 * 16 + 8, t.1 * 16 + 8);
            if (8..1016).contains(&at.0)
                && (8..1016).contains(&at.1)
                && !inside(at)
                && sim::spawn::can_fit(&world.map, at.0 as u16, at.1 as u16, 40)
                && crate::reach::ship_line_clear(&world.map, px(mouth), px(at), 14)
            {
                return at;
            }
        }
    }
    mouth
}

/// Greening after a death takes this long at most (ticks).
const GREEN_TICKS: u32 = 2000;

/// A raid is given this long (ticks).
const RAID_TICKS: u32 = 6000;

/// A team says one thing at a time, this far apart (ticks).
const CALL_GAP: u32 = 250;

/// A pilot told to attach keeps trying for this long (ticks).
const ATTACH_WITHIN: u32 = 3000;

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

fn enemies(n: usize) -> String {
    match n {
        1 => "One enemy".into(),
        n => format!("{n} enemies"),
    }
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
        Some(Role::Line(at)) => format!("Holding the corridor at {}.", square(at)),
        Some(Role::FallBack(at)) => format!("Falling back to {}.", square(at)),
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
        self.with_human.contains_key(&id)
            || self
                .orders
                .get(&id)
                .is_some_and(|o| matches!(o.role, Role::Attach(_) | Role::Detach(_)))
    }

    /// The bases' corridors, for the forecast.
    pub fn corridors(&self) -> Vec<std::sync::Arc<Vec<Vector2f>>> {
        self.survey.lines()
    }

    /// Where a pilot on his post should look.
    pub fn watch(&self, id: u16) -> Option<Vector2f> {
        self.watching.get(&id).copied()
    }

    /// Told to attach to a human, and not on yet: who he goes to.
    fn wanted_by(&self, id: u16) -> Option<u16> {
        self.with_human.get(&id).map(|w| w.0)
    }

    /// Keep or let go of the pilots humans took with them.
    fn keep_with_human(&mut self, world: &World, id: u16) {
        let Some(&(human, since, on)) = self.with_human.get(&id) else {
            return;
        };
        let p = &world.players[id as usize];
        let over = world.players.get(human as usize).is_none_or(|h| {
            h.left || h.spectating || h.frequency != p.frequency || (on && h.is_dead())
        }) || p.left
            || p.ship.flags > 0
            // Shaken off, or killed at his gun.
            || (on && p.attached_to != Some(human))
            || (!on && world.tick.wrapping_sub(since) > ATTACH_WITHIN);
        if over {
            self.with_human.remove(&id);
        } else if !on && p.attached_to == Some(human) {
            self.with_human.insert(id, (human, since, true));
        }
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
        // Singled out by name to attach: no job comes before that, only
        // flags in hand (owner, 2026-12-22).
        if let (Order::Attach, Some(id)) = (&order, recipient) {
            return vec![(id, self.attach_to_human(world, sender, id))];
        }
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
                    Some(
                        Role::Deposit(_)
                            | Role::EnterBase(_)
                            | Role::AwaitBase
                            | Role::Defend(_)
                            | Role::Line(_)
                            | Role::FallBack(_)
                    )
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
            if order == Order::Attach {
                if seats_left(world, sender) > self.promised(world, sender)
                    && p.attached_to != Some(sender)
                {
                    replies.push((p.id, self.attach_to_human(world, sender, p.id)));
                }
                continue;
            }
            if order == Order::Detach {
                self.with_human.remove(&p.id);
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
                Order::Detach if p.attached_to == Some(sender) => Some(Role::Detach(sender)),
                _ => None,
            };
            if let Some(role) = role {
                let duration = if order == Order::Help {
                    500
                } else if order == Order::Detach {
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
                if !matches!(order, Order::Detach | Order::DefendBase | Order::PushBase) {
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

    /// Seats on `human` promised to pilots not on yet.
    fn promised(&self, world: &World, human: u16) -> usize {
        self.with_human
            .iter()
            .filter(|(&q, w)| w.0 == human && world.players[q as usize].attached_to != Some(human))
            .count()
    }

    /// Give pilot `id` to `human` as a turret; what he answers.
    fn attach_to_human(&mut self, world: &World, human: u16, id: u16) -> String {
        let p = &world.players[id as usize];
        if p.ship.flags > 0 {
            return "Can't, I'm carrying flags.".into();
        }
        if p.attached_to == Some(human) {
            self.with_human.insert(id, (human, world.tick, true));
            return "Staying with you.".into();
        }
        if world.players[human as usize].attached_to.is_some() {
            return "You're attached to somebody yourself.".into();
        }
        if !self.with_human.contains_key(&id) {
            let kind = world.players[human as usize].kind;
            if world.ships[kind.index()].weapons.turret_limit == 0 {
                return "Your ship can't carry anybody.".into();
            }
            if seats_left(world, human) <= self.promised(world, human) {
                return "Your ship is full.".into();
            }
        }
        self.orders.remove(&id);
        self.with_human.insert(id, (human, world.tick, false));
        if p.is_dead() {
            return "Attaching to you as soon as I'm back.".into();
        }
        "Attaching to you.".into()
    }

    /// "How is base?" and the like: one short, true answer.
    pub fn status(&self, world: &World, freq: u16, line: &str) -> Option<(u16, String)> {
        let asked: String = line
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect();
        let known = [
            "how is base",
            "hows base",
            "how is our base",
            "base status",
            "what is base status",
            "who is at base",
            "whos at base",
            "status",
        ];
        if !known.contains(&asked.trim()) {
            return None;
        }
        let speaker = || {
            self.roles.keys().copied().find(|id| {
                world
                    .players
                    .get(*id as usize)
                    .is_some_and(|p| alive(p) && p.frequency == freq)
            })
        };
        let Some(home) = self.home_of(freq) else {
            return Some((speaker()?, "We have no base right now.".into()));
        };
        let there = |own: bool| -> Vec<&Player> {
            world
                .players
                .iter()
                .filter(|p| alive(p) && (p.frequency == freq) == own)
                .filter(|p| own || self.knows(freq, p.id))
                .filter(|p| self.in_base(world, home, p.id))
                .collect()
        };
        let (ours, theirs) = (there(true), there(false));
        let by = ours
            .iter()
            .map(|p| p.id)
            .find(|id| self.roles.contains_key(id))
            .or_else(speaker)?;
        let flags: u32 = ours.iter().map(|p| u32::from(p.ship.flags)).sum::<u32>()
            + self
                .flags
                .iter()
                .filter(|f| {
                    matches!(**f, FlagState::OnMap { x, y, owner }
                    if owner == Some(freq) && distance((x, y), home) <= 40)
                })
                .count() as u32;
        let state = match (theirs.len(), ours.len()) {
            (0, _) => "clear",
            (t, o) if t > o => "red alert",
            _ => "yellow alert",
        };
        let place = self
            .stands
            .get(&home)
            .zip(self.defences.get(&(freq, home)))
            .and_then(|(s, d)| Some((s.get(d.fallen)?, self.survey.length(home)?)))
            .map_or(String::new(), |(&d, l)| {
                format!(", holding {}", lines::name(l, d))
            });
        Some((
            by,
            format!(
                "Base {}: {state}, {} attackers, {} of us, {flags} flags{place}.",
                square(home),
                theirs.len(),
                ours.len()
            ),
        ))
    }

    pub fn effective_role(&mut self, world: &World, id: u16) -> Option<Role> {
        if (id as usize) < world.players.len() {
            self.keep_with_human(world, id);
        }
        if !world.players.get(id as usize).is_some_and(alive) {
            self.assault_entered.remove(&id);
            self.entered.remove(&id);
            self.anchors.retain(|_, pilot| *pilot != id);
            return None;
        }
        let on = world.players[id as usize].attached_to;
        if let Some(human) = self.wanted_by(id) {
            let role = match on {
                Some(q) if q == human => Role::Ride(human),
                Some(q) => Role::Detach(q),
                None => Role::Attach(human),
            };
            self.roles.insert(id, role);
            return Some(role);
        }
        // Nobody can attach with riders of his own: off, then.
        if let Some(parent) = on.filter(|&q| self.wanted_by(q).is_some()) {
            return Some(Role::Detach(parent));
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
                let ride = self.bound.get(&id).is_some_and(|&room| {
                    let stop = self.stops.get(&id).copied();
                    // Not along with somebody who gives ground, or who has
                    // business further in.
                    let leaving = stop.is_some()
                        && self
                            .survey
                            .inside(room, tree::position(&world.players[id as usize]))
                        && matches!(
                            self.role(parent),
                            Some(
                                Role::FallBack(_)
                                    | Role::Collect(..)
                                    | Role::Intercept(_)
                                    | Role::Escort(_)
                            )
                        );
                    !leaving && tree::keep_riding(world, &self.survey, room, stop, id)
                });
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
        if matches!(automatic, Some(Role::Defend(home) | Role::Line(home) | Role::FallBack(home)) if world.players.iter().any(|p| alive(p) && p.frequency != order.frequency && distance(tile(p), home) <= 60))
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
        self.line_posts.remove(&id);
        self.fetching.remove(&id);
        self.watching.remove(&id);
        self.with_human.retain(|&q, w| q != id && w.0 != id);
        self.anchors.retain(|_, pilot| *pilot != id);
    }

    /// Is a pilot sent for a flag getting any nearer to it?
    fn watch_fetcher(&mut self, world: &World, id: u16, role: Role) {
        let Role::Collect(_, at) = role else {
            self.fetching.remove(&id);
            return;
        };
        let d = distance(tile(&world.players[id as usize]), at);
        let entry = self.fetching.entry(id).or_insert((at, d, world.tick));
        if entry.0 != at || d + 3 < entry.1 {
            *entry = (at, d, world.tick);
        } else if world.tick.wrapping_sub(entry.2) > NO_NEARER {
            self.fetching.remove(&id);
            self.out_of_reach
                .insert(at, world.tick.wrapping_add(LEFT_ALONE));
            self.events.push(format!(
                "Warzone player {id}: can't get to the flag at {at:?}, left for now"
            ));
        }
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
        for p in &world.players {
            if p.is_dead() {
                self.dead.insert(p.id);
                self.greening.remove(&p.id);
            } else if self.dead.remove(&p.id) {
                self.greening.insert(p.id, world.tick);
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
            self.rushes.clear();
            self.guarding.clear();
            self.defenders.clear();
            self.fetching.clear();
            self.out_of_reach.clear();
            self.standing.clear();
            self.defences.clear();
            self.line_posts.clear();
            self.stops.clear();
            self.situations.clear();
            self.captains.clear();
            self.dug_in.clear();
            self.thieves.clear();
            self.flankers.clear();
            self.keepers.clear();
            self.slipping.clear();
            self.quiet.clear();
            self.mining.clear();
            self.greening.clear();
            self.dead.clear();
            self.stands.clear();
            self.resting.clear();
            self.hunting.clear();
            self.raiders.clear();
            self.antiwarp.clear();
            self.watching.clear();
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
        self.out_of_reach
            .retain(|_, until| (until.wrapping_sub(world.tick) as i32) > 0);
        let previous_roles = std::mem::take(&mut self.roles);
        let mut teams: BTreeMap<u16, Vec<Pilot>> = BTreeMap::new();
        for &id in ids {
            let Some(p) = world.players.get(id as usize).filter(|p| alive(p)) else {
                continue;
            };
            // Out with a human: no part of the team's plan.
            if self.with_human.contains_key(&id) {
                continue;
            }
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
            // (A moment's look of it is not enough: they claimed and lost the
            // same base every few seconds.)
            let captured = if captured {
                let since = *self.slipping.entry(freq).or_insert(world.tick);
                world.tick.wrapping_sub(since) >= SLIPPING
            } else {
                self.slipping.remove(&freq);
                false
            };
            if captured {
                self.slipping.remove(&freq);
                if let Some(lost) = self.homes.remove(&freq) {
                    self.events.push(format!(
                        "Warzone frequency {freq}: lost base {lost:?}, switching to recovery"
                    ));
                    let text = format!("We lost our base at {}!", square(lost));
                    self.call(world, freq, "lost", 3000, bots[0].id, text);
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
                    // Not while they are the stronger there: a claim that is
                    // gone again in a moment only confuses everybody.
                    let there = |ours: bool| {
                        world
                            .players
                            .iter()
                            .filter(|p| alive(p) && (p.frequency == freq) == ours)
                            .filter(|p| distance(tile(p), room) <= 60)
                            .count()
                    };
                    if !home_flags && (home.is_none() || there(true) >= there(false)) {
                        self.events.push(format!(
                            "Warzone frequency {freq}: takes over the base at {room:?}"
                        ));
                        let text = format!("Their base at {} is ours, set up here.", square(room));
                        self.call(world, freq, "taken", 3000, b.id, text);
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
            let all_ours = tree::every_flag(world, freq);
            if ours * 4 >= self.flags.len() * 3 && !all_ours {
                humans_defending += 1;
            }
            // Nothing has changed for minutes: a guard more goes out, to
            // break the deadlock.
            let had = self.standing.entry(freq).or_insert((ours, world.tick));
            if had.0 != ours {
                *had = (ours, world.tick);
            } else if !all_ours && world.tick.wrapping_sub(had.1) > DEADLOCK {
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
            // One nobody could get to is left alone for a while.
            let to_plan: Vec<_> = objectives
                .iter()
                .filter(|o| match o {
                    crate::warzone::FlagObjective::Collect { tile, .. } => {
                        !self.out_of_reach.contains_key(tile)
                    }
                    _ => true,
                })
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
                        // The one already on it stays on it.
                        let on_it = matches!(previous_roles.get(&id),
                            Some(&Role::Collect(_, at)) if at == (x, y));
                        let d = distance(tile(&world.players[id as usize]), (x, y));
                        (d - if on_it { 30 } else { 0 }, id)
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
                if !all_ours {
                    self.send_raid(world, freq, home, room, mouth, &mut assignments);
                }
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
                let mut after: BTreeMap<u16, i64> = BTreeMap::new();
                for a in &mut assignments {
                    self.assault_entered.remove(&a.pilot);
                    if a.role != Role::Reserve {
                        continue;
                    }
                    let p = &world.players[a.pilot as usize];
                    // One each, as far as they go round.
                    if let Some(enemy) = world
                        .players
                        .iter()
                        .filter(|q| alive(q) && q.frequency != freq)
                        .min_by_key(|q| {
                            let n = after.get(&q.id).copied().unwrap_or(0);
                            distance(tile(p), tile(q)) + 120 * n
                        })
                    {
                        *after.entry(enemy.id).or_insert(0) += 1;
                        a.role = Role::Intercept(enemy.id);
                    } else if let Some(base) = self.candidates.iter().min_by_key(|b| {
                        distance(tile(p), (i64::from(b.entrance.0), i64::from(b.entrance.1)))
                    }) {
                        a.role =
                            Role::Stage((i64::from(base.entrance.0), i64::from(base.entrance.1)));
                    }
                }
            }
            // Every flag ours: hold the corridors in depth.
            let mut line_stops: BTreeMap<u16, (Tile, f32)> = BTreeMap::new();
            if all_ours {
                for room in home.into_iter().chain(held.iter().copied()) {
                    self.hold_in_depth(world, freq, room, true, &mut assignments, &mut line_stops);
                }
            }
            // Flags on their way home, or waited on there: a few watch the
            // way in from now on. Flags lying there: the guards do.
            let setting_up = home.is_some_and(|h| {
                let mouth = self.mouth_of(h);
                world.players.iter().any(|p| {
                    alive(p)
                        && p.frequency == freq
                        && p.ship.flags > 0
                        && (self.in_base(world, h, p.id)
                            || mouth.is_some_and(|m| distance(tile(p), m) <= COMING_HOME))
                })
            });
            let settled = home.is_some_and(|h| owned.iter().any(|&f| distance(f, h) <= 40));
            let watching = !all_ours && (setting_up || settled);
            if let Some(room) = home.filter(|_| watching) {
                let free = bots.iter().filter(|b| !b.carrying).count();
                let few = if setting_up { lines::watch(free) } else { 0 };
                let near = world.players.iter().any(|p| {
                    alive(p)
                        && p.frequency != freq
                        && self.knows(freq, p.id)
                        && self
                            .survey
                            .to_go(room, tree::position(p))
                            .zip(self.survey.length(room))
                            .is_some_and(|(d, l)| d <= l + 60.0)
                });
                if near {
                    self.quiet.remove(&freq);
                }
                let quiet = world
                    .tick
                    .wrapping_sub(*self.quiet.entry(freq).or_insert(world.tick));
                let carriers = bots
                    .iter()
                    .filter(|b| b.carrying && distance(b.tile, room) <= 30)
                    .count();
                let few = captain::light_guard(few, carriers, quiet);
                self.pick_watch(world, room, few, &mut assignments);
                self.hold_in_depth(world, freq, room, false, &mut assignments, &mut line_stops);
                for id in line_stops.keys() {
                    self.assault_entered.remove(id);
                }
            }
            self.defences.retain(|&(f, r), _| {
                f != freq
                    || (all_ours && (home == Some(r) || held.contains(&r)))
                    || (watching && home == Some(r))
            });
            self.stops.retain(|id, _| !bots.iter().any(|b| b.id == *id));
            self.stops
                .extend(line_stops.iter().map(|(&id, &(_, stop))| (id, stop)));
            for b in bots {
                if !line_stops.contains_key(&b.id) {
                    self.line_posts.remove(&b.id);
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
            // How they attack is the captain's.
            self.lead_attack(world, freq, &mut assignments);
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
                        if tree::rush(front.len(), team, defenders, waited)
                            || (!front.is_empty() && tree::last_chance(world, freq))
                        {
                            self.events.push(format!(
                                "Warzone frequency {freq}: {} of {team} rush {room:?} against {defenders}",
                                front.len()
                            ));
                            let by = assignments[front[0]].pilot;
                            let text = format!("Going in now, {} of us.", front.len());
                            self.call(world, freq, "rush", 2500, by, text);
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
            self.assess(world, freq, home, &held, &assignments);
            for a in &mut assignments {
                let line = line_stops.get(&a.pilot).copied();
                let (room, attacking) = match a.role {
                    Role::Line(_) | Role::FallBack(_) => match line {
                        Some((room, _)) => (room, false),
                        None => continue,
                    },
                    Role::Assault(room, _) | Role::AssaultMouth(_, room) => (room, true),
                    Role::Deposit(room) => (room, false),
                    Role::Defend(at) => match held.iter().find(|&&r| r == at).copied().or(home) {
                        Some(room) => (room, false),
                        None => continue,
                    },
                    _ => continue,
                };
                self.bound.insert(a.pilot, room);
                if attacking && self.green_up(world, freq, a.pilot) {
                    if let Some(s) = self.situations.get_mut(&a.pilot) {
                        s.green_up = true;
                    }
                    continue;
                }
                if anchor == Some(a.pilot) {
                    continue;
                }
                let Some(mouth) = self.mouth_of(room) else {
                    continue;
                };
                // The centre holds: one or two come in behind them instead.
                if let (Role::Line(_), Some(enemy)) =
                    (a.role, self.flank(world, freq, room, a.pilot))
                {
                    a.role = Role::Intercept(enemy);
                    continue;
                }
                let taken = |q: u16| seats.get(&q).copied().unwrap_or(0);
                if let Some(lead) = tree::lead_for(
                    world,
                    &self.survey,
                    room,
                    line.map_or(0.0, |l| l.1),
                    a.pilot,
                    &taken,
                )
                .filter(|&q| {
                    // To a post in the corridor: never by way of somebody
                    // further in than the post, and never to run from it.
                    line.is_none_or(|(_, stop)| {
                        let left = |id: u16| {
                            let at = tree::position(&world.players[id as usize]);
                            self.survey.to_go(room, at).unwrap_or(0.0)
                        };
                        let me = tree::position(&world.players[a.pilot as usize]);
                        left(q) >= stop - 25.0
                            && !(self.survey.inside(room, me)
                                && (left(a.pilot) >= stop || stop - left(a.pilot) < 150.0))
                    })
                }) {
                    *seats.entry(lead).or_default() += 1;
                    a.role = if attacking {
                        Role::Reinforce(lead, mouth, room)
                    } else {
                        // Not in reach yet: on to his post, or the room.
                        let to = match a.role {
                            Role::Line(at) | Role::FallBack(at) => at,
                            _ => room,
                        };
                        Role::Rejoin(lead, mouth, to)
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
                self.watch_fetcher(world, a.pilot, a.role);
                // On his post he looks up the corridor.
                self.watching.remove(&a.pilot);
                if matches!(a.role, Role::Defend(_) | Role::Line(_) | Role::Stage(_)) {
                    let at = tree::position(&world.players[a.pilot as usize]);
                    let room = self.bound.get(&a.pilot).copied().or(home);
                    if let Some(to) = room.and_then(|room| {
                        let left = self.survey.to_go(room, at)?;
                        // Attackers look the other way: at the room.
                        let to = if matches!(a.role, Role::Stage(_)) {
                            left - 15.0
                        } else {
                            left + 15.0
                        };
                        self.survey.before(room, to)
                    }) {
                        self.watching
                            .insert(a.pilot, v2(to.0 as f32 + 0.5, to.1 as f32 + 0.5));
                    }
                }
                self.roles.insert(a.pilot, a.role);
            }
        }
    }

    /// Who watches the way in: those told to defend `room`, and up to `few`
    /// in all of those who are best placed. Whoever is relieved of guarding
    /// takes over the other's job.
    fn pick_watch(
        &mut self,
        world: &World,
        room: Tile,
        few: usize,
        assignments: &mut [crate::warzone_team::Assignment],
    ) {
        let Some(length) = self.survey.length(room) else {
            return;
        };
        let guards: Vec<usize> = (0..assignments.len())
            .filter(|&i| assignments[i].role == Role::Defend(room))
            .collect();
        let few = few.max(guards.len());
        // How far each is from where he is needed: anywhere from the mouth to
        // the middle.
        let away = |id: u16| {
            let p = &world.players[id as usize];
            self.survey
                .to_go(room, tree::position(p))
                .map_or(i64::MAX, |d| {
                    (d - length).max(length * 0.5 - d).max(0.0) as i64
                })
        };
        let mut best: Vec<(bool, i64, usize)> = (0..assignments.len())
            .filter(|&i| !self.raiders.contains_key(&assignments[i].pilot))
            .filter(|&i| world.players[assignments[i].pilot as usize].ship.flags == 0)
            .filter(|&i| match assignments[i].role {
                Role::Assault(..) | Role::Anchor(..) => {
                    self.line_posts.contains_key(&assignments[i].pilot)
                }
                // Off for a flag far away, and still here.
                Role::Collect(_, flag) => {
                    let id = assignments[i].pilot;
                    distance(tile(&world.players[id as usize]), flag) > FAR_FLAG
                        && (self.line_posts.contains_key(&id) || away(id) <= 60)
                }
                _ => true,
            })
            .map(|i| {
                let id = assignments[i].pilot;
                (!self.line_posts.contains_key(&id), away(id), i)
            })
            .collect();
        best.sort_unstable();
        let chosen: Vec<usize> = best.iter().take(few).map(|b| b.2).collect();
        let mut spare: Vec<Role> = Vec::new();
        for &i in &chosen {
            if assignments[i].role != Role::Defend(room) {
                spare.push(assignments[i].role);
                assignments[i].role = Role::Defend(room);
            }
            self.defenders.insert(assignments[i].pilot, room);
        }
        for i in guards.into_iter().filter(|i| !chosen.contains(i)) {
            self.defenders.remove(&assignments[i].pilot);
            if let Some(role) = spare.pop() {
                assignments[i].role = role;
            }
        }
    }

    /// The attack: who waits where, who goes ahead, and when they all go.
    fn lead_attack(
        &mut self,
        world: &World,
        freq: u16,
        assignments: &mut [crate::warzone_team::Assignment],
    ) {
        let ours = |id: &u16| world.players[*id as usize].frequency == freq;
        self.thieves.retain(|id| !ours(id));
        // The one sent ahead is not called off for something else.
        let ahead = self
            .captains
            .get(&freq)
            .and_then(|c| c.attack)
            .filter(|a| a.go.is_none())
            .and_then(|a| a.lead.map(|id| (id, a.room)));
        if let Some((id, room)) = ahead {
            let free = world.players[id as usize].ship.flags == 0;
            self.raiders.remove(&id);
            if let (true, Some(mouth), Some(a)) = (
                free && self.attack_rooms.get(&freq) == Some(&room),
                self.mouth_of(room),
                assignments.iter_mut().find(|a| a.pilot == id),
            ) {
                if !matches!(a.role, Role::Assault(..) | Role::Anchor(..)) {
                    a.role = Role::AssaultMouth(mouth, room);
                }
                self.line_posts.remove(&id);
                self.stops.remove(&id);
            }
        }
        let team: Vec<usize> = (0..assignments.len())
            .filter(|&i| {
                matches!(
                    assignments[i].role,
                    Role::Assault(..) | Role::Anchor(..) | Role::AssaultMouth(..)
                )
            })
            .filter(|&i| !self.raiders.contains_key(&assignments[i].pilot))
            .collect();
        let target = team.iter().find_map(|&i| match assignments[i].role {
            Role::Assault(room, mouth) | Role::Anchor(room, mouth) => Some((room, mouth)),
            Role::AssaultMouth(mouth, room) => Some((room, mouth)),
            _ => None,
        });
        let Some((room, mouth)) = target else {
            return;
        };
        let Some(length) = self.survey.length(room) else {
            return;
        };
        let meet = match self.meeting.get(&room) {
            Some(&at) => at,
            None => {
                let at = meeting_place(world, mouth, |t| self.survey.inside(room, tree::centre(t)));
                self.meeting.insert(room, at);
                at
            }
        };
        let here = |i: usize| &world.players[assignments[i].pilot as usize];
        let fit = |p: &Player| p.ship.energy * 10 >= p.ship.max_energy * 7;
        let inside: Vec<usize> = team
            .iter()
            .copied()
            .filter(|&i| self.in_base(world, room, assignments[i].pilot))
            .collect();
        let mut captain = self.captains.remove(&freq).unwrap_or_default();
        if captain.attack.is_some_and(|a| a.room != room) {
            captain.attack = None;
        }
        let lead = captain.attack.and_then(|a| a.lead);
        let lead_alive = lead.filter(|id| team.iter().any(|&i| assignments[i].pilot == *id));
        let foes = |p: &&Player| alive(p) && p.frequency != freq;
        let board = Board {
            tick: world.tick,
            team: team.len(),
            inside: inside.len(),
            gathered: team
                .iter()
                .filter(|&&i| distance(tile(here(i)), meet) <= 25 && fit(here(i)))
                .count(),
            guards: world
                .players
                .iter()
                .filter(foes)
                .filter(|p| self.in_base(world, room, p.id))
                .count(),
            flags: tree::flags_of(world, freq),
            lead: lead_alive.map(|id| {
                let at = tree::position(&world.players[id as usize]);
                let seen =
                    world.players.iter().filter(foes).any(|e| {
                        self.knows(e.frequency, id) && tree::position(e).distance(at) <= 45.0
                    });
                (
                    self.survey.to_go(room, at).unwrap_or(length * 2.0) / length,
                    seen,
                )
            }),
            hurry: tree::last_chance(world, freq),
        };
        let say = |id: u16| format!("<{id}>");
        if captain.attack.is_none() {
            // Those who can carry the others in, or take the flags alone.
            let best = |want: u8, seats: bool| {
                team.iter()
                    .copied()
                    .filter(|&i| {
                        let p = here(i);
                        (want == 0 || p.ship.capability & want != 0)
                            && (!seats || world.ships[p.kind.index()].weapons.turret_limit > 0)
                    })
                    .min_by_key(|&i| {
                        let p = here(i);
                        let hides = p.ship.capability
                            & (sim::ship::flags::CLOAK | sim::ship::flags::STEALTH)
                            != 0;
                        (!hides, distance(tile(p), mouth), p.id)
                    })
                    .map(|i| assignments[i].pilot)
            };
            let caller = best(0, true);
            let thief = best(sim::ship::flags::CLOAK, false);
            let mut possible = vec![Play::Rush];
            // (Some are in there already: they need help, not a plan.)
            if inside.is_empty() && !board.hurry && team.len() >= 2 {
                possible.push(Play::Wave);
                if caller.is_some() {
                    possible.push(Play::Caller);
                }
                if thief.is_some() && team.len() >= 3 && board.guards > 0 {
                    possible.push(Play::Thief);
                }
                if board.guards > 0 {
                    // An open door only is rushed.
                    possible.remove(0);
                }
            }
            let play = captain.choose(&possible, world.tick ^ (u32::from(freq) << 9));
            let lead = match play {
                Play::Caller => caller,
                Play::Thief => thief,
                _ => None,
            };
            captain.begin(play, room, lead, &board);
            self.events.push(format!(
                "Warzone frequency {freq}: attack on {room:?}: {play:?}, {} pilots, {} guards, lead {lead:?}",
                team.len(),
                board.guards
            ));
            let by = assignments[team[0]].pilot;
            let base = square(room);
            let text = match (play, lead) {
                (Play::Rush, _) => format!("Hitting {base} now, come on!"),
                (Play::Wave, _) => format!("Meet at {}, we hit {base} together.", square(meet)),
                (Play::Caller, Some(id)) => {
                    format!(
                        "{} sneaks into {base}, get ready to attach to him.",
                        say(id)
                    )
                }
                (_, Some(id)) => format!(
                    "Make some noise at the door of {base}, {} goes for the flags.",
                    say(id)
                ),
                _ => String::new(),
            };
            self.call(world, freq, "plan", 1500, by, text);
        } else if let Some(news) = captain.follow(&board) {
            let by = lead_alive.unwrap_or(assignments[team[0]].pilot);
            let what = captain.attack.map(|a| a.play);
            self.events.push(format!(
                "Warzone frequency {freq}: attack on {room:?}: {what:?} {news:?}, {} of {} inside, {} guards",
                board.inside, board.team, board.guards
            ));
            match (news, what) {
                (News::Go, Some(Play::Caller)) => {
                    let text = format!("I'm in {}! Attach to me now!", square(room));
                    self.call(world, freq, "go", 600, by, text);
                }
                (News::Go, _) => {
                    let text = match board.guards {
                        0 => format!("Nobody home at {}, go go go!", square(room)),
                        n => format!("Go! {} in there, {} of us.", enemies(n), board.team),
                    };
                    self.call(world, freq, "go", 600, by, text);
                }
                (News::Failed(_), _) => {
                    let text = "That didn't work. Regroup, we try something else.".to_owned();
                    self.call(world, freq, "failed", 2000, by, text);
                }
                (News::Won, _) => (),
            }
        }
        if let Some(a) = captain.attack.as_mut().filter(|a| a.go.is_none()) {
            // The one ahead is dead: somebody else.
            if a.lead.is_some() && a.since != world.tick && lead_alive.is_none() {
                let id = a.lead.unwrap_or(0);
                let p = &world.players[id as usize];
                self.events.push(format!(
                    "Warzone frequency {freq}: {:?} is off, player {id} is gone (alive {}, flags {}, job {:?})",
                    a.play,
                    alive(p),
                    p.ship.flags,
                    assignments.iter().find(|b| b.pilot == id).map(|b| b.role)
                ));
                a.play = Play::Wave;
                a.lead = None;
            }
            // At the door they can be seen, further off they can't.
            let wait = if a.play == Play::Thief { mouth } else { meet };
            for &i in &team {
                let id = assignments[i].pilot;
                if a.lead == Some(id) {
                    if a.play == Play::Thief {
                        self.thieves.insert(id);
                    }
                } else if !inside.contains(&i) {
                    assignments[i].role = Role::Stage(wait);
                }
            }
        } else {
            self.dig_in(
                world,
                freq,
                room,
                &inside,
                team.len() - inside.len(),
                assignments,
            );
        }
        self.captains.insert(freq, captain);
    }

    /// Outnumbered in there with others on the way: back round the corner,
    /// hold it, and go on together.
    fn dig_in(
        &mut self,
        world: &World,
        freq: u16,
        room: Tile,
        inside: &[usize],
        coming: usize,
        assignments: &mut [crate::warzone_team::Assignment],
    ) {
        let until = self.dug_in.get(&freq).copied();
        let on = until.is_some_and(|(t, _)| (t.wrapping_sub(world.tick) as i32) > 0);
        if !on {
            let rested = until.is_none_or(|(t, _)| world.tick.wrapping_sub(t) >= DIG_REST);
            let left = |id: u16| {
                let at = tree::position(&world.players[id as usize]);
                self.survey.to_go(room, at)
            };
            let Some(head) = inside
                .iter()
                .filter_map(|&i| left(assignments[i].pilot))
                .min_by(f32::total_cmp)
            else {
                return;
            };
            let strength = |own: bool| -> f32 {
                world
                    .players
                    .iter()
                    .filter(|p| alive(p) && (p.frequency == freq) == own)
                    .filter(|p| self.survey.inside(room, tree::position(p)))
                    .filter(|p| left(p.id).is_some_and(|d| (d - head).abs() <= 60.0))
                    .map(|p| lines::power(p.ship.energy as f32 / p.ship.max_energy.max(1) as f32))
                    .sum()
            };
            // Alone in there against three or more, and nobody coming: out
            // again, to come back with the others.
            if coming == 0
                && inside.len() <= 2
                && !tree::last_chance(world, freq)
                && strength(false) > strength(true) * 2.5
                && head > 60.0
            {
                if let Some(mouth) = self.mouth_of(room) {
                    self.dug_in.insert(freq, (world.tick + DIG_IN, mouth));
                    for &i in inside {
                        self.bound.insert(assignments[i].pilot, room);
                        assignments[i].role = Role::Stage(mouth);
                    }
                }
                return;
            }
            if !rested
                || tree::last_chance(world, freq)
                || !captain::dig_in(strength(true), strength(false), coming)
            {
                return;
            }
            let Some(at) = self
                .survey
                .before(room, self.survey.corner(room, head + 45.0))
            else {
                return;
            };
            self.dug_in.insert(freq, (world.tick + DIG_IN, at));
            let by = assignments[inside[0]].pilot;
            let text = format!(
                "Too many of them. Holding a corner at {}, get here!",
                square(at)
            );
            self.call(world, freq, "dig", 1500, by, text);
        }
        if let Some(&(_, at)) = self.dug_in.get(&freq) {
            for &i in inside {
                self.bound.insert(assignments[i].pilot, room);
                assignments[i].role = Role::Stage(at);
            }
        }
    }

    /// Back at the start with a bare ship: a few greens before he goes in
    /// again (both guides: a half-greened ship only dies again). Not when
    /// it can't wait.
    fn green_up(&mut self, world: &World, freq: u16, id: u16) -> bool {
        let p = &world.players[id as usize];
        let Some(&since) = self.greening.get(&id) else {
            return false;
        };
        let start = world.ships[p.kind.index()].weapons.initial_bounty;
        let on = world.tick.wrapping_sub(since) < GREEN_TICKS
            && start < crate::warzone_greens::BARE
            && p.ship.bounty < crate::warzone_greens::GREENED
            && tree::position(p).distance(v2(512.0, 512.0)) < 110.0
            && !tree::last_chance(world, freq);
        if !on {
            self.greening.remove(&id);
        }
        on
    }

    /// Whom `id`, still outside his own base, should fall on from behind:
    /// only while the others hold without him.
    fn flank(&mut self, world: &World, freq: u16, room: Tile, id: u16) -> Option<u16> {
        let me = tree::position(&world.players[id as usize]);
        self.flankers.retain(|q, since| {
            world.tick.wrapping_sub(*since) < FLANK_TICKS && alive(&world.players[*q as usize])
        });
        let front = *self
            .stands
            .get(&room)?
            .get(self.defences.get(&(freq, room))?.fallen)?;
        let in_there = |own: bool| -> Vec<(u16, f32, f32)> {
            world
                .players
                .iter()
                .filter(|p| alive(p) && (p.frequency == freq) == own)
                .filter(|p| own || self.knows(freq, p.id))
                .filter(|p| self.survey.inside(room, tree::position(p)))
                .filter_map(|p| {
                    let d = self.survey.to_go(room, tree::position(p))?;
                    let e = p.ship.energy as f32 / p.ship.max_energy.max(1) as f32;
                    Some((p.id, d, lines::power(e)))
                })
                .collect()
        };
        let (ours, theirs) = (in_there(true), in_there(false));
        let power = |who: &[(u16, f32, f32)]| who.iter().map(|m| m.2).sum::<f32>();
        // The last of them: the one furthest out.
        let last = theirs.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        let already = self.flankers.contains_key(&id);
        let fits = theirs.len() >= 2
            && front > 90.0
            && power(&ours) >= power(&theirs) * 0.8
            && (already || (!self.survey.inside(room, me) && self.flankers.len() < 2));
        if !fits {
            self.flankers.remove(&id);
            return None;
        }
        if !already {
            self.flankers.insert(id, world.tick);
            let text = format!("Hold them, I'm coming in behind them at {}.", square(room));
            self.call(world, freq, "flank", 2500, id, text);
        }
        Some(last.0)
    }

    /// Where a guard with nothing else to do lays a mine: a little up the
    /// corridor from his post, where none of ours lies yet.
    fn mine_spot(
        &mut self,
        world: &World,
        freq: u16,
        a: &crate::warzone_team::Assignment,
    ) -> Option<Tile> {
        let id = a.pilot;
        let p = &world.players[id as usize];
        let (Role::Line(_), Some(&stop)) = (a.role, self.stops.get(&id)) else {
            self.mining.remove(&id);
            return None;
        };
        let room = self.bound.get(&id).copied().or(self.home_of(freq))?;
        let weapons = &world.ships[p.kind.index()].weapons;
        let own =
            |b: &sim::weapon::Weapon| b.kind.bomb().is_some_and(|k| k.mine) && b.frequency == freq;
        let laid = world
            .weapons
            .list
            .iter()
            .filter(|b| own(b) && b.owner == id)
            .count();
        let quiet = self
            .quiet
            .get(&freq)
            .is_some_and(|&t| world.tick.wrapping_sub(t) >= 300)
            && self.defences.get(&(freq, room)).is_some_and(|d| !d.support);
        if !quiet
            || p.ship.bombs == 0
            || p.ship.energy * 10 < p.ship.max_energy * 8
            // One kept back for when somebody comes.
            || laid + 1 >= weapons.max_mines as usize
        {
            self.mining.remove(&id);
            return None;
        }
        let free =
            |t: Tile| {
                !world.weapons.list.iter().any(|b| {
                    own(b) && distance((b.x / UNITS_PER_TILE, b.y / UNITS_PER_TILE), t) < 10
                })
            };
        if let Some(&at) = self.mining.get(&id).filter(|&&t| free(t)) {
            return Some(at);
        }
        self.mining.remove(&id);
        let near =
            tree::position(p).distance(tree::centre(self.survey.before(room, stop)?)) <= 25.0;
        let at = (0..4)
            .filter_map(|k| {
                // In front of the post, never where they fall back to.
                let ahead = stop + 14.0 + ((u32::from(id) * 7 + k * 11) % 40) as f32;
                self.survey.before(room, ahead)
            })
            .find(|&t| free(t) && !self.mining.values().any(|&o| distance(o, t) < 10))
            .filter(|_| near)?;
        self.mining.insert(id, at);
        Some(at)
    }

    /// Who goes after which enemy in the corridor, by place in
    /// `assignments`: one for each who slipped past the front (two when
    /// there is nobody else to fight), and whoever finds himself behind them.
    fn hunters(
        &self,
        world: &World,
        assignments: &[crate::warzone_team::Assignment],
        mine: &[usize],
        enemies: &[(u16, f32, f32)],
        mates: &[(u16, f32, f32)],
        front: f32,
    ) -> Vec<(usize, u16)> {
        let mut out: Vec<(usize, u16)> = Vec::new();
        let left = |i: usize| {
            mates
                .iter()
                .find(|m| m.0 == assignments[i].pilot)
                .map(|m| m.1)
        };
        let past: Vec<&(u16, f32, f32)> =
            enemies.iter().filter(|e| lines::past(front, e.1)).collect();
        let each = if past.len() == enemies.len() { 2 } else { 1 };
        for e in &past {
            for _ in 0..each {
                // Always leave somebody at the front.
                if out.len() + 1 >= mine.len() {
                    break;
                }
                let next = mine
                    .iter()
                    .copied()
                    .filter(|&i| !out.iter().any(|o| o.0 == i))
                    .filter_map(|i| Some((i, (left(i)? - e.1).abs())))
                    .filter(|&(i, d)| {
                        let p = &world.players[assignments[i].pilot as usize];
                        d <= 160.0 && p.ship.energy * 3 > p.ship.max_energy
                    })
                    .min_by(|a, b| {
                        let cost = |x: &(usize, f32)| {
                            let was = self.hunting.get(&assignments[x.0].pilot) == Some(&e.0);
                            x.1 - if was { 40.0 } else { 0.0 }
                        };
                        cost(a).total_cmp(&cost(b))
                    });
                if let Some((i, _)) = next {
                    out.push((i, e.0));
                }
            }
        }
        // (Half of them at most, one to an enemy: six went after the same
        // one, and the stand was gone.)
        for &i in mine {
            if out.iter().any(|o| o.0 == i) {
                continue;
            }
            if 2 * (out.len() + 1) > mine.len().max(2) {
                break;
            }
            let Some(d) = left(i).filter(|&d| d > front + 25.0) else {
                continue;
            };
            let between = enemies
                .iter()
                .filter(|e| e.1 > front - 25.0 && e.1 < d - 5.0)
                .filter(|e| !out.iter().any(|o| o.1 == e.0))
                .max_by(|a, b| {
                    // The one he is after already, if it can be.
                    let on =
                        |e: &(u16, f32, f32)| self.hunting.get(&assignments[i].pilot) == Some(&e.0);
                    on(a).cmp(&on(b)).then(a.1.total_cmp(&b.1))
                });
            if let Some(e) = between {
                out.push((i, e.0));
            }
        }
        out
    }

    /// Most of the enemy is in our base: a few slip out to his (owner,
    /// 2026-12-23). Best those who are outside anyway, then ships that can
    /// hide, then whoever has nobody to fight and can warp out.
    fn send_raid(
        &mut self,
        world: &World,
        freq: u16,
        home: Option<Tile>,
        room: Tile,
        mouth: Tile,
        assignments: &mut [crate::warzone_team::Assignment],
    ) {
        let of_ours = |id: &u16| assignments.iter().any(|a| a.pilot == *id);
        self.raiders.retain(|id, since| {
            let p = &world.players[*id as usize];
            p.frequency != freq
                || (of_ours(id)
                    && p.ship.flags == 0
                    && world.tick.wrapping_sub(*since) < RAID_TICKS)
        });
        let Some(home) = home.filter(|&h| h != room) else {
            self.raiders
                .retain(|id, _| world.players[*id as usize].frequency != freq);
            return;
        };
        let foes: Vec<&Player> = world
            .players
            .iter()
            .filter(|p| alive(p) && p.frequency != freq)
            .collect();
        let near_mouth = |p: &Player| {
            self.mouth_of(home)
                .is_some_and(|m| distance(tile(p), m) <= 45)
        };
        let here: Vec<&Player> = foes
            .iter()
            .copied()
            .filter(|p| self.knows(freq, p.id))
            .filter(|p| self.in_base(world, home, p.id) || near_mouth(p))
            .collect();
        let guards = foes
            .iter()
            .filter(|p| self.in_base(world, room, p.id))
            .count();
        let free: Vec<usize> = (0..assignments.len())
            .filter(|&i| world.players[assignments[i].pilot as usize].ship.flags == 0)
            .collect();
        let want = lines::raid(free.len(), here.len(), foes.len(), guards);
        // Those on their way there anyway come first, and stay on it.
        let going = |role: Role| matches!(role, Role::Attack(..) | Role::Reserve);
        let on_it = free
            .iter()
            .filter(|&&i| self.raiders.contains_key(&assignments[i].pilot))
            .count();
        let ahead = self.captains.get(&freq).and_then(|c| c.attack?.lead);
        let mut order: Vec<(bool, bool, bool, i64, usize)> = free
            .iter()
            .copied()
            .filter(|&i| !self.raiders.contains_key(&assignments[i].pilot))
            .filter(|&i| ahead != Some(assignments[i].pilot))
            .filter(|&i| !matches!(assignments[i].role, Role::Collect(..) | Role::Escort(_)))
            .filter_map(|i| {
                let id = assignments[i].pilot;
                let p = &world.players[id as usize];
                let inside = self.in_base(world, home, id);
                if inside {
                    let at = tree::position(p);
                    let engaged = here.iter().any(|e| tree::position(e).distance(at) <= 60.0);
                    if engaged || world.warp_off || world.antiwarped(id as usize) {
                        return None;
                    }
                }
                let hides =
                    p.ship.capability & (sim::ship::flags::CLOAK | sim::ship::flags::STEALTH) != 0;
                let on_the_way = !inside && going(assignments[i].role);
                Some((!on_the_way, inside, !hides, distance(tile(p), mouth), i))
            })
            .collect();
        order.sort_unstable();
        let mut sent: Vec<u16> = Vec::new();
        for (.., i) in order.into_iter().take(want.saturating_sub(on_it)) {
            sent.push(assignments[i].pilot);
            self.raiders.insert(assignments[i].pilot, world.tick);
        }
        for a in assignments.iter_mut() {
            if self.raiders.contains_key(&a.pilot) {
                a.role = Role::Attack(0, room);
                self.defenders.remove(&a.pilot);
                self.line_posts.remove(&a.pilot);
            }
        }
        if sent.is_empty() {
            return;
        }
        self.events.push(format!(
            "Warzone frequency {freq}: {} of {} enemies are in our base, {} guard theirs: {sent:?} raid {room:?}",
            here.len(),
            foes.len(),
            guards
        ));
        let names: Vec<String> = sent.iter().map(|id| format!("<{id}>")).collect();
        let by = assignments
            .iter()
            .map(|a| a.pilot)
            .find(|id| !sent.contains(id))
            .unwrap_or(sent[0]);
        let text = format!(
            "{} of them are in our base! {}, sneak into theirs at {}.",
            here.len(),
            names.join(" and "),
            square(room)
        );
        self.call(world, freq, "sneak in", 2000, by, text);
    }

    /// Say something on team chat: not the same thing again within `every`
    /// ticks, and never two things at once.
    fn call(
        &mut self,
        world: &World,
        freq: u16,
        kind: &'static str,
        every: u32,
        by: u16,
        text: String,
    ) {
        let ago = |s: &Self, k| s.said.get(&(freq, k)).map(|&t| world.tick.wrapping_sub(t));
        if ago(self, kind).is_some_and(|t| t < every) || ago(self, "").is_some_and(|t| t < CALL_GAP)
        {
            return;
        }
        self.said.insert((freq, kind), world.tick);
        self.said.insert((freq, ""), world.tick);
        self.calls.push((freq, by, text));
    }

    pub fn situation(&self, id: u16) -> Situation {
        self.situations.get(&id).copied().unwrap_or_default()
    }

    /// What matters to each pilot's gear, and the calls that go with it.
    fn assess(
        &mut self,
        world: &World,
        freq: u16,
        home: Option<Tile>,
        held: &[Tile],
        assignments: &[crate::warzone_team::Assignment],
    ) {
        let near = |s: &Self, room: Tile, ours: bool, d: f32| -> usize {
            world
                .players
                .iter()
                .filter(|p| alive(p) && (p.frequency == freq) == ours)
                .filter(|p| ours || s.knows(freq, p.id))
                .filter(|p| {
                    let at = tree::position(p);
                    s.survey.inside(room, at) && s.survey.to_go(room, at).is_some_and(|t| t <= d)
                })
                .count()
        };
        // The last lines are going, or the flag room is short of pilots.
        let raiders = home.map_or(0, |h| near(self, h, false, 130.0));
        let raided = home.is_some_and(|h| {
            raiders > 0
                && (raiders >= near(self, h, true, 130.0)
                    || self.defences.get(&(freq, h)).is_some_and(|d| {
                        self.stands
                            .get(&h)
                            .is_some_and(|s| d.fallen * 4 >= s.len() * 3)
                    }))
        });
        if let Some(h) = home {
            let there = |p: &&Player| {
                alive(p)
                    && self.survey.inside(h, tree::position(p))
                    && (p.frequency == freq || self.knows(freq, p.id))
            };
            let ours = assignments
                .iter()
                .map(|a| &world.players[a.pilot as usize])
                .find(there)
                .map(|p| p.id);
            let sneak = world
                .players
                .iter()
                .filter(there)
                .find(|p| p.frequency != freq && p.ship.status & sim::ship::flags::CLOAK != 0)
                .map(|p| format!("{:?}", p.kind));
            if let (true, Some(by)) = (raided, ours) {
                let text = format!("{} in our base at {}, help!", enemies(raiders), square(h));
                self.call(world, freq, "raid", 3000, by, text);
            } else if let (Some(ship), Some(by)) = (sneak, ours) {
                let text = format!("Cloaked {ship} in our base at {}!", square(h));
                self.call(world, freq, "sneak", 12000, by, text);
            }
        }
        // One pilot keeps antiwarp up where there is something to keep in or
        // out: our bases with enemies in them, and theirs once we are in.
        let mut places: Vec<(Tile, bool)> = home
            .into_iter()
            .chain(held.iter().copied())
            .map(|r| (r, near(self, r, false, 160.0) > 0))
            .collect();
        if let Some(&r) = self.attack_rooms.get(&freq) {
            places.push((r, near(self, r, true, 50.0) >= 2));
        }
        let mut keepers: Vec<u16> = Vec::new();
        for (room, needed) in places {
            let able = |id: u16| {
                let p = &world.players[id as usize];
                let at = tree::position(p);
                alive(p)
                    && p.ship.capability & sim::ship::flags::ANTIWARP != 0
                    && p.attached_to.is_none()
                    && p.ship.energy * 2 > p.ship.max_energy
                    && self.survey.inside(room, at)
                    && !in_spawn_zone(at)
            };
            let far = |id: u16| {
                let at = tree::position(&world.players[id as usize]);
                self.survey.to_go(room, at).map_or(i64::MAX, |d| d as i64)
            };
            let keeper = self
                .antiwarp
                .get(&(freq, room))
                .copied()
                .filter(|&id| assignments.iter().any(|a| a.pilot == id))
                .filter(|&id| needed && able(id))
                .or_else(|| {
                    assignments
                        .iter()
                        .map(|a| a.pilot)
                        .filter(|&id| needed && able(id))
                        .min_by_key(|&id| (far(id), id))
                });
            match keeper {
                Some(id) => {
                    self.antiwarp.insert((freq, room), id);
                    keepers.push(id);
                }
                None => {
                    self.antiwarp.remove(&(freq, room));
                }
            }
        }
        let every_flag = tree::every_flag(world, freq);
        for a in assignments {
            let p = &world.players[a.pilot as usize];
            let at = tree::position(p);
            let mine_at = self.mine_spot(world, freq, a);
            let left = |room| {
                self.survey
                    .inside(room, at)
                    .then(|| self.survey.to_go(room, at))
                    .flatten()
            };
            let at_home = home.and_then(left);
            let leaving = !every_flag
                && match a.role {
                    // About to drop, and then off for more.
                    Role::Deposit(_) => p.ship.flags > 0 && p.ship.flag_timer < 1000,
                    Role::Defend(_) | Role::Line(_) | Role::FallBack(_) => false,
                    _ => true,
                };
            let attacking = matches!(a.role, Role::Assault(..) | Role::Stage(_))
                .then(|| self.attack_rooms.get(&freq).copied())
                .flatten()
                .and_then(left);
            // Out of our base, to attack or to fetch: warped, like anybody
            // would, not flown (a minute and more down a long corridor).
            let outward = self.raiders.contains_key(&a.pilot)
                || matches!(
                    a.role,
                    Role::AssaultMouth(..)
                        | Role::Assault(..)
                        | Role::Stage(_)
                        | Role::Collect(..)
                        | Role::Reinforce(..)
                );
            let leave = outward
                && p.ship.flags == 0
                && attacking.is_none()
                && at_home
                    .zip(home.and_then(|h| self.survey.length(h)))
                    .is_some_and(|(d, length)| length - d > 120.0);
            self.situations.insert(
                a.pilot,
                Situation {
                    home: home.map(tree::centre),
                    antiwarp: keepers.contains(&a.pilot),
                    // Not with their flag room in reach.
                    raided: raided && attacking.is_none_or(|d| d > 60.0),
                    // Where a way back is worth having: our flag room, and
                    // a safe stretch short of theirs.
                    lay_portal: (leaving && !leave && at_home.is_some_and(|d| d <= 30.0))
                        || attacking.is_some_and(|d| (60.0..140.0).contains(&d)),
                    left: at_home,
                    green_up: false,
                    sneak: self.thieves.contains(&a.pilot),
                    mine_at,
                    leave,
                },
            );
        }
        // The last half minute.
        if every_flag {
            let carriers = || {
                world
                    .players
                    .iter()
                    .filter(|p| alive(p) && p.frequency == freq && p.ship.flags > 0)
            };
            let last = carriers().map(|p| p.ship.flag_timer).max().unwrap_or(0);
            let by = carriers()
                .map(|p| p.id)
                .find(|id| assignments.iter().any(|a| a.pilot == *id));
            if let (true, Some(by)) = ((2000..=3000).contains(&last), by) {
                let text = format!("{} seconds and we win, hold them!", last / 100);
                self.call(world, freq, "win", 6000, by, text);
            }
        }
        if tree::last_chance(world, freq) {
            if let Some(a) = assignments.first() {
                let text = "They're about to win, everybody in now!".to_owned();
                self.call(world, freq, "last", 6000, a.pilot, text);
            }
        }
    }

    /// Does the team know where enemy `id` is?
    fn knows(&self, freq: u16, id: u16) -> bool {
        self.sight.as_ref().is_none_or(|s| s.sees(freq, id))
    }

    /// Every flag is `freq`'s: spread those told to defend `room` over the
    /// lines of its corridor (`warzone_lines`). One stays in the room when
    /// no carrier is there. Not `full`: some flags are missing yet, and only
    /// those `pick_watch` left on it do. `stops`: where each is bound, for
    /// attaching.
    fn hold_in_depth(
        &mut self,
        world: &World,
        freq: u16,
        room: Tile,
        full: bool,
        assignments: &mut [crate::warzone_team::Assignment],
        stops: &mut BTreeMap<u16, (Tile, f32)>,
    ) {
        let Some(length) = self.survey.length(room).filter(|&l| l >= lines::SHORTEST) else {
            return;
        };
        let stands = self
            .stands
            .entry(room)
            .or_insert_with(|| lines::stands(length, &|d| self.survey.corner(room, d)))
            .clone();
        let to_go = |p: &Player| self.survey.to_go(room, tree::position(p));
        let inside = |ours: bool| -> Vec<(u16, f32, f32)> {
            world
                .players
                .iter()
                .filter(|p| alive(p) && (p.frequency == freq) == ours)
                .filter(|p| ours || self.knows(freq, p.id))
                .filter(|p| self.survey.inside(room, tree::position(p)))
                .filter_map(|p| {
                    let energy = p.ship.energy as f32 / p.ship.max_energy.max(1) as f32;
                    Some((p.id, to_go(p)?, lines::power(energy)))
                })
                .collect()
        };
        let men = |who: &[(u16, f32, f32)]| -> Vec<lines::Man> {
            who.iter().map(|&(_, d, power)| (d, power)).collect()
        };
        let (enemies, mates) = (inside(false), inside(true));
        let known = self.defences.get(&(freq, room)).copied();
        if known.is_none_or(|d| d.full != full) {
            self.events.push(if full {
                format!("Warzone frequency {freq}: has every flag, holds {room:?} in depth")
            } else {
                format!("Warzone frequency {freq}: flags coming home, watching {room:?}")
            });
        }
        // Begun with the enemy already inside: where most of us are, not
        // wherever the entrance happens to be.
        let mut defence = known.unwrap_or_else(|| {
            let mut at: Vec<f32> = mates.iter().map(|m| m.1).collect();
            at.sort_by(f32::total_cmp);
            let middle = at.get(at.len() / 2).copied().unwrap_or(0.0);
            let fallen = if enemies.is_empty() {
                0
            } else {
                stands
                    .iter()
                    .position(|&s| s <= middle + 10.0)
                    .unwrap_or(stands.len() - 1)
            };
            let mut d = lines::Defence::default();
            d.fallen = fallen;
            d
        });
        defence.full = full;
        let before = defence.fallen;
        // Those after us, outside.
        let coming = world
            .players
            .iter()
            .filter(|p| alive(p) && p.frequency != freq && self.knows(freq, p.id))
            .filter(|p| !self.survey.inside(room, tree::position(p)))
            .filter(|p| to_go(p).is_some_and(|d| d <= length + 45.0))
            .count();
        defence.update(&stands, &men(&enemies), coming, &men(&mates), world.tick);
        let front_at = stands[defence.fallen];
        if defence.fallen != before {
            self.events.push(format!(
                "Warzone frequency {freq}: {} stand {} of {} ({}, {front_at:.0} tiles before the flags), {} enemies {} of ours inside",
                if defence.fallen > before { "falls back to" } else { "moves up to" },
                defence.fallen + 1,
                stands.len(),
                lines::name(length, front_at),
                enemies.len(),
                mates.len(),
            ));
        }
        let helped = known.is_some_and(|d| d.support);
        self.defences.insert((freq, room), defence);
        let mut mine: Vec<usize> = (0..assignments.len())
            .filter(|&i| assignments[i].role == Role::Defend(room))
            .collect();
        let carrier_there = world.players.iter().any(|p| {
            alive(p) && p.frequency == freq && p.ship.flags > 0 && distance(tile(p), room) <= 20
        });
        if !carrier_there {
            // The nearest one looks after the room itself.
            // (And goes on doing so: two of them swapped every half second.)
            let before = self.keepers.get(&(freq, room)).copied();
            if let Some(k) = (0..mine.len()).min_by_key(|&k| {
                let id = assignments[mine[k]].pilot;
                let d = distance(tile(&world.players[id as usize]), room);
                (d - if before == Some(id) { 150 } else { 0 }, id)
            }) {
                self.keepers
                    .insert((freq, room), assignments[mine[k]].pilot);
                mine.remove(k);
            }
        }
        // Enemies past the front are hunted down, those on their way back
        // to it with enemies in between fall on them from behind. The
        // others stand.
        let hunters = self.hunters(world, assignments, &mine, &enemies, &mates, front_at);
        for &(i, enemy) in &hunters {
            assignments[i].role = Role::Intercept(enemy);
            stops.insert(assignments[i].pilot, (room, front_at));
        }
        mine.retain(|i| !hunters.iter().any(|h| h.0 == *i));
        let pilots: Vec<(u16, f32, Option<bool>)> = mine
            .iter()
            .map(|&i| {
                let id = assignments[i].pilot;
                let far = to_go(&world.players[id as usize]).unwrap_or(0.0);
                (
                    id,
                    far,
                    self.line_posts.get(&id).map(|l| l.0 == lines::FRONT),
                )
            })
            .collect();
        // Posts must be free whatever the doors do.
        let mut shut = world.map.clone();
        shut.doors_closed = !0;
        let spacing = (world.arena.weapons.bomb_explode_pixels as i64 / 16).max(5);
        let mut taken: Vec<Tile> = Vec::new();
        let mut order = lines::posts(&pilots, defence.fallen);
        if defence.support {
            for o in &mut order {
                if o.1 == lines::MIDDLE {
                    o.1 = lines::SUPPORT;
                }
            }
        }
        // Worn out, with others to hold the line meanwhile: a little back.
        let fighting = enemies
            .iter()
            .any(|&(_, d, _)| (d - front_at).abs() <= lines::STEP);
        let mut front = order.iter().filter(|o| o.1 == lines::FRONT).count();
        for o in &mut order {
            let ship = &world.players[o.0 as usize].ship;
            let energy = ship.energy as f32 / ship.max_energy.max(1) as f32;
            let was = self.resting.contains(&o.0);
            if fighting
                && o.1 == lines::FRONT
                && front >= 3
                && energy < if was { 0.7 } else { 0.25 }
            {
                self.resting.insert(o.0);
                o.1 = lines::REST;
                front -= 1;
            } else {
                self.resting.remove(&o.0);
            }
        }
        // By job: the front, half way, behind the entrance (near enough to
        // shoot past them), and behind the front.
        let half = lines::stops(length)[1];
        let at = [
            front_at,
            half,
            (front_at - 25.0).max(half),
            (front_at - 20.0).max(0.0),
        ];
        // Whoever has a post keeps it before new ones are given out.
        order.sort_by_key(|&(id, line)| {
            (
                self.line_posts.get(&id).map(|l| l.0) != Some(line),
                line,
                id,
            )
        });
        for (id, line) in order {
            let p = &world.players[id as usize];
            let radius = world.ships[p.kind.index()].radius_pixels();
            let fits = |t: Tile| {
                (0..1024).contains(&t.0)
                    && (0..1024).contains(&t.1)
                    && sim::spawn::can_fit(&shut, t.0 as u16, t.1 as u16, radius)
                    && !world.map.is_safe_tile(world.map.get(t.0, t.1))
            };
            let free = |t: &Tile| fits(*t) && taken.iter().all(|&o| distance(*t, o) >= spacing);
            let prior = self
                .line_posts
                .get(&id)
                .filter(|l| l.0 == line)
                .map(|l| l.1)
                .filter(|&(x, y)| {
                    let left = self.survey.to_go(room, tree::centre((x, y)));
                    left.is_some_and(|d| (d - at[line]).abs() <= 30.0)
                })
                .filter(free);
            // Up and down the corridor from the line, nearest first.
            let along = || {
                (0..40i32).filter_map(|k| {
                    let step = ((k + 1) / 2 * if k % 2 == 0 { 1 } else { -1 }) as f32 * 2.0;
                    self.survey.before(room, (at[line] + step).max(0.0))
                })
            };
            let Some(post) = prior
                .or_else(|| along().find(free))
                .or_else(|| along().find(|&t| fits(t)))
            else {
                continue;
            };
            taken.push(post);
            stops.insert(id, (room, at[line]));
            self.line_posts.insert(id, (line, post));
            let far = to_go(p).unwrap_or(0.0);
            let inside = self.survey.inside(room, tree::position(p));
            if let Some(a) = assignments.iter_mut().find(|a| a.pilot == id) {
                a.role = if defence.fallen > 0 && inside && far > at[line] + 25.0 {
                    Role::FallBack(post)
                } else {
                    Role::Line(post)
                };
            }
        }
        // Say so: who is where, what is coming, what is lost.
        let hunted: Vec<(u16, u16)> = hunters
            .iter()
            .map(|&(i, enemy)| (assignments[i].pilot, enemy))
            .filter(|(id, enemy)| self.hunting.get(id) != Some(enemy))
            // (Not those who are behind the enemy themselves.)
            .filter(|(_, enemy)| {
                enemies
                    .iter()
                    .any(|e| e.0 == *enemy && lines::past(front_at, e.1))
            })
            .collect();
        self.hunting
            .retain(|id, _| !assignments.iter().any(|a| a.pilot == *id));
        for &(i, enemy) in &hunters {
            self.hunting.insert(assignments[i].pilot, enemy);
        }
        let on = |line: &[usize]| -> Vec<u16> {
            self.line_posts
                .iter()
                .filter(|(id, l)| stops.contains_key(id) && line.contains(&l.0))
                .map(|(&id, _)| id)
                .collect()
        };
        let front = on(&[lines::FRONT]);
        let middle = on(&[lines::MIDDLE, lines::SUPPORT]);
        let all = on(&[lines::FRONT, lines::MIDDLE, lines::SUPPORT, lines::REST]);
        let Some(&by) = front.first().or(all.first()) else {
            return;
        };
        let names = |ids: &[u16]| -> String {
            let n: Vec<String> = ids.iter().map(|id| format!("<{id}>")).collect();
            n.join(" and ")
        };
        let base = square(room);
        let place = |d: f32| {
            let at = self.survey.before(room, d).unwrap_or(room);
            format!("{} ({})", lines::name(length, d), square(at))
        };
        if known.is_none() && defence.fallen > 0 {
            let text = format!(
                "{} in {base} already, hold at {}!",
                self::enemies(enemies.len()),
                place(front_at)
            );
            self.call(world, freq, "broken", 600, by, text);
        } else if defence.fallen > before {
            let text = format!("Too many! One corner back, stand at {}.", place(front_at));
            self.call(world, freq, "broken", 600, by, text);
        } else if let Some(&(id, _)) = hunted.first() {
            let text = format!("One got past us! <{id}>, get him, the rest hold here.");
            self.call(world, freq, "past", 1000, by, text);
        } else if defence.fallen < before {
            let text = format!("Pushing them back, up to {}.", place(front_at));
            self.call(world, freq, "clear", 1500, by, text);
        } else if defence.support && !helped {
            let many = self::enemies(enemies.len() + coming);
            let text = match middle.is_empty() {
                true => format!("{many} at the entrance of {base}!"),
                false => format!(
                    "{many} at the entrance of {base}! {}, come up.",
                    names(&middle)
                ),
            };
            self.call(world, freq, "contact", 1500, by, text);
        } else if known.is_none_or(|d| d.full != full) && defence.fallen == 0 {
            let others: Vec<u16> = front.iter().copied().filter(|&id| id != by).collect();
            let text = match (front.is_empty(), others.is_empty(), middle.is_empty()) {
                (true, ..) => format!("I'll watch the middle of {base}."),
                (_, true, true) => format!("I've got the entrance of {base}."),
                (_, true, false) => {
                    format!(
                        "I've got the entrance of {base}. Middle: {}.",
                        names(&middle)
                    )
                }
                (_, false, true) => format!("Entrance of {base}: me and {}.", names(&others)),
                (_, false, false) => format!(
                    "Entrance of {base}: me and {}. Middle: {}.",
                    names(&others),
                    names(&middle)
                ),
            };
            self.call(world, freq, "posts", 2500, by, text);
        }
    }
}

/// Free turret seats on `id`'s ship.
fn seats_left(world: &World, id: u16) -> usize {
    let limit = world.ships[world.players[id as usize].kind.index()]
        .weapons
        .turret_limit;
    (limit as usize).saturating_sub(world.turrets_of(id).len())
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

    /// Eight a side; each has flags in its own base, and `here` of team 1
    /// are in team 0's.
    fn under_attack(here: usize) -> (World, Live) {
        let (mut world, mut live) = two_teams();
        for freq in [0, 1] {
            for _ in 0..7 {
                let id = world.add_player(sim::settings::ShipKind::Warbird, freq);
                world.players[id as usize].in_game = true;
            }
        }
        let mut seen = 0;
        for p in &mut world.players {
            let (x, y) = if p.frequency == 0 {
                // Two are on their way back from the start.
                if p.id % 7 < 1 {
                    (512, 500)
                } else {
                    (400, 104)
                }
            } else {
                seen += 1;
                if seen <= here {
                    (404, 110)
                } else {
                    (700, 104)
                }
            };
            p.ship.x = x * UNITS_PER_TILE;
            p.ship.y = y * UNITS_PER_TILE;
        }
        let flag = |x, owner| FlagState::OnMap {
            x,
            y: 100,
            owner: Some(owner),
        };
        world.flag_game.flags = vec![flag(400, 0), flag(402, 0), flag(700, 1), flag(702, 1)];
        live.homes.insert(0, (400, 100));
        live.homes.insert(1, (700, 100));
        (world, live)
    }

    #[test]
    fn while_they_are_all_here_a_few_slip_into_their_base() {
        // Owner: once we attacked, they should have tried to sneak a few
        // scouts into our base, knowing that most of us were in theirs.
        let raid = |live: &Live| -> Vec<u16> { live.raiders.keys().copied().collect() };
        let ours = |world: &World| -> Vec<u16> {
            let of_ours = world.players.iter().filter(|p| p.frequency == 0);
            of_ours.map(|p| p.id).collect()
        };
        let (mut world, mut live) = under_attack(7);
        live.refresh(&world, &ours(&world));
        let gone = raid(&live);
        assert!((1..=3).contains(&gone.len()), "{gone:?} {:?}", live.roles);
        for id in &gone {
            assert!(
                matches!(live.role(*id), Some(Role::AssaultMouth(_, (700, 100)))),
                "{:?}",
                live.role(*id)
            );
        }
        let at_home = live
            .roles
            .iter()
            .filter(|(id, r)| {
                world.players[**id as usize].frequency == 0
                    && matches!(r, Role::Defend(_) | Role::Line(_))
            })
            .count();
        assert!(at_home >= 4, "enough stay: {:?}", live.roles);
        assert!(live.calls.iter().any(|c| c.2.contains("sneak into theirs")));
        // The same ones a while later.
        world.tick += 50;
        live.refresh(&world, &ours(&world));
        assert_eq!(raid(&live), gone);
        // Most of them at home: nothing special.
        let (world, mut live) = under_attack(2);
        live.refresh(&world, &ours(&world));
        assert!(raid(&live).is_empty());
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
        for _ in 0..8 {
            world.tick += 50;
            live.refresh(&world, &[0, 1]);
        }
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

    const ROOM: Tile = (148, 146);
    const MOUTH: Tile = (106, 111);

    /// Freq 0 has every flag: pilot 0 carries them in the flag room, 1-6
    /// wait beside him, and enemy 7 is far away.
    fn waiting_to_drop() -> (World, Live, Vec<u16>) {
        use crate::warzone_nav::testkit::world;
        use sim::settings::ShipKind::*;
        let mut players = vec![(Warbird, 0, (148, 141)); 7];
        players.push((Warbird, 1, (512, 512)));
        let mut w = world(&players);
        for p in &mut w.players {
            p.in_game = true;
        }
        w.players[0].ship.flags = 2;
        w.players[0].ship.flag_timer = 24_000;
        w.flag_game.flags = vec![FlagState::Carried { player: 0 }; 2];
        let live = on_the_map(&w);
        (w, live, (0..8).collect())
    }

    /// The planner, knowing the L-shaped base, team 0's home.
    fn on_the_map(w: &World) -> Live {
        let mut live = Live {
            map: Some(w.map.clone()),
            candidates: vec![BaseCandidate {
                room: (ROOM.0 as u16, ROOM.1 as u16),
                entrance: (MOUTH.0 as u16, MOUTH.1 as u16),
                depth: 80,
                clearance: 4,
            }],
            ..Live::default()
        };
        live.homes.insert(0, ROOM);
        for _ in 0..20_000 {
            live.survey.learn(w, ROOM, MOUTH);
            if live.survey.known(ROOM) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        live
    }

    /// How many hold each line.
    fn on_lines(live: &Live) -> [usize; 5] {
        let mut n = [0; 5];
        for id in 1..7 {
            if matches!(live.role(id), Some(Role::Line(_) | Role::FallBack(_))) {
                n[live.line_posts[&id].0] += 1;
            }
        }
        n
    }

    #[test]
    fn with_every_flag_in_hand_the_base_is_held_in_depth() {
        // Owner: they gathered at the last corner before the flag room.
        let (mut w, mut live, ids) = waiting_to_drop();
        live.refresh(&w, &ids);
        assert_eq!(on_lines(&live), [3, 3, 0, 0, 0], "{:?}", live.roles);
        assert!(matches!(live.role(0), Some(Role::Deposit(_))));
        let posts: BTreeSet<Tile> = live.line_posts.values().map(|l| l.1).collect();
        assert_eq!(posts.len(), 6, "nobody shares a post");
        // An enemy comes in.
        crate::warzone_nav::testkit::place(&mut w, 7, (138, 111));
        w.tick += 50;
        live.refresh(&w, &ids);
        // They hold their ground: one enemy is no reason to give it up.
        assert_eq!(on_lines(&live), [3, 3, 0, 0, 0], "{:?}", live.roles);
        assert_eq!(live.defences[&(0, ROOM)].fallen, 0);
        // Not every flag any more: the watch stays, the others go on.
        w.flag_game.flags.push(FlagState::OnMap {
            x: 500,
            y: 500,
            owner: Some(1),
        });
        w.tick += 50;
        live.refresh(&w, &ids);
        assert_eq!(on_lines(&live).iter().sum::<usize>(), 4, "{:?}", live.roles);
        // No flags coming home at all: the plan as it was.
        w.players[0].ship.flags = 0;
        w.flag_game.flags = vec![
            FlagState::OnMap {
                x: 500,
                y: 500,
                owner: Some(1),
            };
            2
        ];
        w.tick += 50;
        live.refresh(&w, &ids);
        assert_eq!(on_lines(&live), [0; 5], "{:?}", live.roles);
    }

    /// As `waiting_to_drop`, with `held` of eight flags.
    fn holding(held: usize) -> (World, Live, Vec<u16>) {
        let (mut w, live, ids) = waiting_to_drop();
        w.flag_game.flags = vec![FlagState::Carried { player: 0 }; held];
        for i in held..8 {
            w.flag_game.flags.push(FlagState::OnMap {
                x: 500,
                y: 500 + i as i64,
                owner: Some(1),
            });
        }
        (w, live, ids)
    }

    #[test]
    fn flags_coming_home_send_a_few_to_the_entrance_and_middle_at_once() {
        // Owner: everybody followed the carriers into the flag room, and
        // set up the defence only when the flags had dropped.
        let (mut w, mut live, ids) = holding(2);
        live.refresh(&w, &ids);
        assert_eq!(on_lines(&live), [2, 2, 0, 0, 0], "{:?}", live.roles);
        let watch: Vec<u16> = live.line_posts.keys().copied().collect();
        // They say who is where, and one of them says it.
        live.calls.retain(|c| c.0 == 0);
        let said = &live.calls;
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(watch.contains(&said[0].1));
        assert!(said[0].2.contains("Entrance") && said[0].2.contains("Middle"));
        // The others go on, and the same pilots stay.
        assert!((1..7).any(|id| matches!(live.role(id), Some(Role::Collect(..)))));
        for _ in 0..5 {
            w.tick += 50;
            live.refresh(&w, &ids);
            let now: Vec<u16> = live.line_posts.keys().copied().collect();
            assert_eq!(now, watch);
        }
        live.calls.retain(|c| c.0 == 0);
        assert_eq!(live.calls.len(), 1, "said once: {:?}", live.calls);
        // Every flag in hand: they stay, the others join in.
        w.flag_game.flags = vec![FlagState::Carried { player: 0 }; 8];
        w.tick += 50;
        live.refresh(&w, &ids);
        assert_eq!(on_lines(&live), [3, 3, 0, 0, 0], "{:?}", live.roles);
        assert!(watch.iter().all(|id| live.line_posts.contains_key(id)));
    }

    #[test]
    fn a_rider_lets_go_at_his_post() {
        let (mut w, mut live, ids) = holding(2);
        live.refresh(&w, &ids);
        let watch: Vec<u16> = live.line_posts.keys().copied().collect();
        // Everybody rides the carrier, far past the entrance.
        crate::warzone_nav::testkit::place(&mut w, 0, (147, 130));
        for p in &mut w.players[1..7] {
            p.attached_to = Some(0);
        }
        w.tick += 50;
        live.refresh(&w, &ids);
        for id in watch {
            assert!(
                !matches!(live.role(id), Some(Role::Ride(_))),
                "{id}: {:?}",
                live.role(id)
            );
        }
    }

    #[test]
    fn one_enemy_past_them_is_hunted_and_the_rest_stand() {
        // Owner: they didn't hold anything, and retreated to the flag room.
        let (mut w, mut live, ids) = waiting_to_drop();
        live.refresh(&w, &ids);
        for (&id, &(_, at)) in &live.line_posts.clone() {
            crate::warzone_nav::testkit::place(&mut w, id as usize, at);
        }
        let front: Vec<u16> = live
            .line_posts
            .iter()
            .filter(|(_, l)| l.0 == lines::FRONT)
            .map(|(&id, _)| id)
            .collect();
        crate::warzone_nav::testkit::place(&mut w, 7, (148, 119));
        w.tick += 50;
        live.refresh(&w, &ids);
        let hunts = |live: &Live| {
            (1..7)
                .filter(|&id| live.role(id) == Some(Role::Intercept(7)))
                .count()
        };
        assert_eq!(hunts(&live), 2, "{:?}", live.roles);
        assert_eq!(live.defences[&(0, ROOM)].fallen, 0);
        assert!(front
            .iter()
            .any(|&id| matches!(live.role(id), Some(Role::Line(_)))));
    }

    #[test]
    fn a_defender_never_attaches_to_somebody_further_in() {
        // Owner: when they could have made a stand, they attached to a
        // teammate farther into the base and went on retreating.
        let (mut w, mut live, ids) = waiting_to_drop();
        for s in &mut w.ships {
            s.weapons.turret_limit = 3;
        }
        live.refresh(&w, &ids);
        for id in 1..7 {
            crate::warzone_nav::testkit::place(&mut w, id, (112 + 2 * id as i64, 111));
        }
        crate::warzone_nav::testkit::place(&mut w, 7, (107, 111));
        for fallen in 0..live.stands[&ROOM].len() {
            live.defences.get_mut(&(0, ROOM)).unwrap().fallen = fallen;
            w.tick += 50;
            live.refresh(&w, &ids);
            for id in 1..7 {
                assert!(
                    !matches!(live.role(id), Some(Role::Rejoin(..))),
                    "{fallen}: {:?}",
                    live.role(id)
                );
            }
        }
    }

    /// Team 1 (0-4) attacks the base that team 0's carrier 5 and guards 6, 7
    /// hold; the attackers stand at `at`.
    fn attacking(at: Tile) -> (World, Live, Vec<u16>) {
        use crate::warzone_nav::testkit::world;
        use sim::settings::ShipKind::*;
        let mut players = vec![(Terrier, 1, at); 5];
        players.extend([(Warbird, 0, (148, 141)); 3]);
        let mut w = world(&players);
        for s in &mut w.ships {
            s.weapons.turret_limit = 3;
        }
        for p in &mut w.players {
            p.in_game = true;
        }
        w.players[5].ship.flags = 2;
        w.players[5].ship.flag_timer = 24_000;
        w.flag_game.flags = vec![FlagState::Carried { player: 5 }; 2];
        let live = on_the_map(&w);
        (w, live, (0..5).collect())
    }

    #[test]
    fn attackers_follow_the_plan_of_their_captain() {
        let (mut w, mut live, ids) = attacking((60, 111));
        live.refresh(&w, &ids);
        let plan = |live: &Live| live.captains[&1].attack.expect("an attack");
        let first = plan(&live);
        assert_ne!(first.play, Play::Rush, "they are at home");
        assert!(live.calls.iter().any(|c| c.0 == 1));
        let waiting = |live: &Live| {
            (0..5)
                .filter(|&id| matches!(live.role(id), Some(Role::Stage(_))))
                .count()
        };
        // All wait but the one sent ahead, if any.
        let sent = usize::from(first.lead.is_some());
        assert_eq!(waiting(&live), 5 - sent, "{first:?} {:?}", live.roles);
        w.tick += 50;
        live.refresh(&w, &ids);
        assert_eq!(plan(&live).lead, first.lead, "he stays on it");
        // In time they go, all of them.
        for _ in 0..200 {
            w.tick += 50;
            live.refresh(&w, &ids);
            if live.captains[&1].attack.is_some_and(|a| a.go.is_some()) {
                break;
            }
        }
        assert!(plan(&live).go.is_some());
        assert_eq!(waiting(&live), 0, "{:?}", live.roles);
    }

    #[test]
    fn half_of_the_guards_at_most_leave_their_stand_for_enemies() {
        // Owner's match: five to seven went after the same enemy.
        let (mut w, mut live, ids) = waiting_to_drop();
        live.refresh(&w, &ids);
        for id in 1..7 {
            crate::warzone_nav::testkit::place(&mut w, id, (112 + 2 * id as i64, 111));
        }
        // He is behind them all, by the flags.
        crate::warzone_nav::testkit::place(&mut w, 7, (148, 135));
        for _ in 0..6 {
            w.tick += 50;
            live.refresh(&w, &ids);
            let after = (1..7)
                .filter(|&id| live.role(id) == Some(Role::Intercept(7)))
                .count();
            assert!(after <= 3, "{:?}", live.roles);
        }
    }

    #[test]
    fn alone_against_three_he_gets_out_again() {
        let (mut w, mut live, _) = attacking((60, 111));
        for p in &mut w.players[1..5] {
            p.in_game = false;
        }
        // The flags lie in the room, all three guards are up front.
        w.players[5].ship.flags = 0;
        w.flag_game.flags = vec![
            FlagState::OnMap {
                x: ROOM.0,
                y: ROOM.1,
                owner: Some(0),
            };
            2
        ];
        live.refresh(&w, &[0]);
        crate::warzone_nav::testkit::place(&mut w, 0, (120, 111));
        for (k, id) in (5..8).enumerate() {
            crate::warzone_nav::testkit::place(&mut w, id, (126 + 2 * k as i64, 111));
        }
        for _ in 0..3 {
            w.tick += 50;
            live.refresh(&w, &[0]);
        }
        assert_eq!(
            live.role(0),
            Some(Role::Stage((106, 111))),
            "{:?}",
            live.roles
        );
    }

    #[test]
    fn a_bare_ship_greens_up_before_it_goes_back_in() {
        let (mut w, mut live, _) = attacking((60, 111));
        crate::warzone_nav::testkit::place(&mut w, 0, (512, 512));
        w.players[0].ship.bounty = 5;
        live.greening.insert(0, w.tick);
        for s in &mut w.ships {
            s.weapons.initial_bounty = 5;
        }
        assert!(live.green_up(&w, 1, 0));
        w.players[0].ship.bounty = 30;
        assert!(!live.green_up(&w, 1, 0), "enough");
        // Ships that start with plenty go straight back.
        live.greening.insert(0, w.tick);
        w.players[0].ship.bounty = 5;
        for s in &mut w.ships {
            s.weapons.initial_bounty = 40;
        }
        assert!(!live.green_up(&w, 1, 0));
    }

    #[test]
    fn how_is_base_gets_a_true_answer() {
        let (w, mut live, ids) = waiting_to_drop();
        live.refresh(&w, &ids);
        let (_, text) = live.status(&w, 0, "How is base?!").expect("an answer");
        assert!(
            text.contains("clear") && text.contains("0 attackers"),
            "{text}"
        );
        assert!(live.status(&w, 0, "nice base").is_none());
    }

    #[test]
    fn a_human_carrying_the_flags_counts() {
        let (w, mut live, _) = waiting_to_drop();
        // Pilot 0 is the human: not one of the bots.
        live.refresh(&w, &(1..8).collect::<Vec<_>>());
        assert_eq!(on_lines(&live), [3, 3, 0, 0, 0], "{:?}", live.roles);
    }

    #[test]
    fn a_pilot_singled_out_to_attach_does_not_refuse() {
        // Owner: a teammate without a flag must not answer that he is
        // needed at the base.
        let (mut w, mut live, _) = waiting_to_drop();
        for s in &mut w.ships {
            s.weapons.turret_limit = 1;
        }
        let bots: Vec<u16> = (0..6).chain([7]).collect();
        live.refresh(&w, &bots);
        assert!(matches!(live.role(1), Some(Role::Line(_))));
        let mates: Vec<(u16, &str)> = vec![(0, "Viper"), (1, "Rogue"), (2, "Atlas")];
        let r = live.command(&w, 6, &mates, &[], "rogue, attach");
        assert_eq!(r, [(1, "Attaching to you.".to_owned())]);
        assert_eq!(live.effective_role(&w, 1), Some(Role::Attach(6)));
        // The plan goes on without him, and he stays the human's.
        w.tick += 50;
        live.refresh(&w, &bots);
        assert_eq!(live.effective_role(&w, 1), Some(Role::Attach(6)));
        w.players[1].attached_to = Some(6);
        w.players[1].ship.energy = w.players[1].ship.max_energy;
        for _ in 0..100 {
            w.tick += 50;
            live.refresh(&w, &bots);
            assert_eq!(live.effective_role(&w, 1), Some(Role::Ride(6)));
        }
        // One seat: the next is told so. A flag carrier still says no.
        let r = live.command(&w, 6, &mates, &[], "atlas, attach");
        assert_eq!(r, [(2, "Your ship is full.".to_owned())]);
        let r = live.command(&w, 6, &mates, &[], "viper, attach");
        assert_eq!(r, [(0, "Can't, I'm carrying flags.".to_owned())]);
        // Until told to let go.
        let r = live.command(&w, 6, &mates, &[], "rogue, detach");
        assert_eq!(r, [(1, "Detaching.".to_owned())]);
        assert_eq!(live.effective_role(&w, 1), Some(Role::Detach(6)));
        w.players[1].attached_to = None;
        w.tick += 50;
        live.refresh(&w, &bots);
        assert!(!matches!(
            live.effective_role(&w, 1),
            Some(Role::Attach(_) | Role::Ride(_))
        ));
    }

    #[test]
    fn a_flag_nobody_can_reach_is_left_for_a_while() {
        let (mut world, mut live) = two_teams();
        live.refresh(&world, &[0, 1]);
        assert!(matches!(live.role(0), Some(Role::Collect(0, _))));
        // He gets no nearer, for half a minute.
        for _ in 0..60 {
            world.tick += 50;
            live.refresh(&world, &[0, 1]);
        }
        assert!(!matches!(live.role(0), Some(Role::Collect(..))));
        assert!(live.events.iter().any(|e| e.contains("can't get to")));
        // Then it is tried again.
        world.tick += LEFT_ALONE;
        live.refresh(&world, &[0, 1]);
        assert!(matches!(live.role(0), Some(Role::Collect(0, _))));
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
