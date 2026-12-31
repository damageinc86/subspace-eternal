//! A Killer Wasp match: who is what, lives, rounds and the three wins.

use super::cargo::{Cargo, CargoNews, Place};
use super::freighter::{Freighter, FreighterNews, HALF_LONG};
use super::rules::WaspRules;
use super::scan::{self, Layout, Upgrade};
use super::station::{station_centre, upgrade, Gear, Inside, StationNews, Stations};
use super::{alive, has, place, team, tile_of, warrior, PIXEL, QUEEN, WORKER};
use crate::baseduel::GraphicSlot;
use crate::turf::{Out, SOUND_INCONCEIVABLE, SOUND_OHHHH};
use sim::duty::StrikeKind;
use sim::map::TileMap;
use sim::remote::Role as Computer;
use sim::settings::ShipKind;
use sim::world::{Event, World};

/// A match nobody plays any more ends after this long.
const ABANDONED: u32 = 1000;
/// How long everybody has to pick a role, and how long the finished roster
/// shows (with its music).
const CHOOSE: u32 = 6000;
const CONFIRMED: u32 = 350;
const FIRST_COUNTDOWN: u32 = 1000;
const NEXT_COUNTDOWN: u32 = 500;
const RESULT: u32 = 300;
/// The doors of a queen's pod take this long to open.
const POD_OPENS: u32 = 60;
/// Before a round she is out this long before the hives open (owner,
/// 2026-12-30: her first life begins behind the locked doors).
const POD_EARLY: u32 = 300;
const POD_EARLY_NEXT: u32 = 200;
/// The longest a ship is safe at home after coming back.
pub(super) const SAFE: u32 = 500;

pub const TEAMS: [&str; 2] = ["Orange", "Blue"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for `.startkw`.
    #[default]
    Idle,
    /// Everybody picks a role (owner, 2026-12-29); ticks left.
    Choosing(u32),
    /// The roster is complete; ticks left.
    Confirmed(u32),
    /// Everybody waits in his hive. Ticks left; whether it is a match's first round.
    Countdown(u32, bool),
    /// Ticks the round has run.
    Playing(u32),
    /// Its result shows; ticks left.
    Between(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Worker,
    Queen,
    Warrior(Upgrade),
}

impl Role {
    pub(super) fn kind(self) -> ShipKind {
        match self {
            Role::Worker => WORKER,
            Role::Queen => QUEEN,
            Role::Warrior(u) => warrior(u),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreighterView {
    pub x: i64,
    pub y: i64,
    /// Which of the 40 directions leads to freq 1's finish.
    pub facing: u8,
    /// Thousandths of the way from freq 0's finish line to freq 1's.
    pub along: u32,
    pub dock: [Option<u16>; 2],
    /// Each dock's heat, in thousandths.
    pub heat: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StationView {
    pub x: i64,
    pub y: i64,
    pub owner: Option<u16>,
    /// Left and right (or upper and lower).
    pub sides: [Upgrade; 2],
    /// The direction (of 40) from the first side to the second.
    pub across: u8,
    /// Who is inside, and how far he is.
    pub inside: Option<Inside>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodView {
    Lying(i64, i64),
    /// And whether it was knocked away, so that nobody can catch it.
    Flying(i64, i64, bool),
    Carried(u16),
}

/// A queen's pod (owner, 2026-12-30): each is one of her lives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NestState {
    /// Shut; its turn is still to come.
    #[default]
    Waiting,
    /// She grows in there; how far, in thousandths.
    Growing(u32),
    /// Its doors open; how far, in thousandths.
    Opening(u32),
    /// She has left it.
    Open,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NestView {
    /// Where a ship is in there.
    pub x: i64,
    pub y: i64,
    pub state: NestState,
}

/// Everything a screen shows of the mode. (The shields and strikes are the
/// world's: `World::duties`.)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub phase: Phase,
    pub lives: [u32; 2],
    pub filled: [Vec<bool>; 2],
    pub rounds: [u32; 2],
    pub freighter: Option<FreighterView>,
    pub stations: Vec<StationView>,
    pub pods: Vec<PodView>,
    /// Each queen's pods.
    pub nests: [Vec<NestView>; 2],
    pub roles: Vec<Role>,
    pub gear: Vec<Gear>,
    /// Who sits where, by team; the first seat is the queen's.
    pub seats: [Vec<Option<u16>>; 2],
    pub bots: Vec<u16>,
}

#[derive(Clone, Debug)]
pub struct Wasp {
    pub(super) rules: WaspRules,
    /// `None`: the map lacks something.
    pub(super) layout: Option<Layout>,
    /// Where each team's ships come back.
    pub(super) homes: [Vec<(i64, i64)>; 2],
    pub(super) phase: Phase,
    pub(super) lives: [u32; 2],
    pub(super) rounds: [u32; 2],
    pub(super) cargo: Cargo,
    pub(super) stations: Stations,
    pub(super) freighter: Freighter,
    /// By player id.
    pub(super) roles: Vec<Role>,
    pub(super) gear: Vec<Gear>,
    pub(super) teams: Vec<Option<u16>>,
    pub(super) safe: Vec<u32>,
    /// Whose death is counted already.
    pub(super) dead: Vec<bool>,
    pub(super) queen: [Option<u16>; 2],
    pub(super) seats: [Vec<Option<u16>>; 2],
    /// Each queen's pods, by number.
    pub(super) nests: [Vec<NestState>; 2],
    /// The cargo as every round begins with it.
    pub(super) laid_out: Cargo,
    /// By player: the queen's dashes in a row, and ticks since the last.
    pub(super) dashes: Vec<(u32, u32)>,
    /// Ticks without anybody on either team.
    pub(super) empty: u32,
    /// Which players are bots: nobody waits for them to pick.
    pub bots: Vec<u16>,
    /// The enemy to practise on (`.kw enemy`).
    pub(super) dummy: Option<u16>,
    /// Where he is to appear.
    pub(super) put_dummy: Option<(i64, i64)>,
    /// What the session log should say.
    pub(super) log: Vec<String>,
    /// How many shields each player got from a station, for his own computer.
    pub(super) given: Vec<u8>,
    /// A player's own computer: what holds his ship, and how many shields it
    /// knows of ([`Wasp::watch`]).
    pub(super) own: super::net::Own,
    /// Who has just taken a place, and for how many ticks that counts.
    pub(super) comes: Vec<(u16, u32)>,
    /// Bots whose places people took: they go.
    pub(super) relieved: Vec<u16>,
    /// What everybody did.
    pub stats: super::stats::Recorder,
}

fn say(text: impl Into<String>) -> Out {
    Out::Message {
        text: text.into(),
        sound: None,
    }
}
fn call(text: impl Into<String>, sound: u8) -> Out {
    Out::Message {
        text: text.into(),
        sound: Some(sound),
    }
}

/// The same start for both teams: if one hive is the other's mirror image, so
/// are its spots; else the first of each is the one nearest to the freighter.
fn even(homes: &mut [Vec<(i64, i64)>; 2], bases: &[scan::Tiles; 2], freighter: (i64, i64)) {
    let to = tile_of(freighter);
    for h in homes.iter_mut() {
        h.sort_by_key(|t| ((t.0 - to.0).pow(2) + (t.1 - to.1).pow(2), t.1, t.0));
    }
    let ends = |b: &scan::Tiles, of: fn(&(i64, i64)) -> i64| {
        b.iter().map(of).min().zip(b.iter().map(of).max())
    };
    let sums = |of| match (ends(&bases[0], of), ends(&bases[1], of)) {
        (Some(a), Some(b)) => (a.0 + b.1, b.0 - a.0),
        _ => (0, 0),
    };
    let ((sx, dx), (sy, dy)) = (sums(|t| t.0), sums(|t| t.1));
    // Left to right, top to bottom, and both.
    for flip in [(true, false), (false, true), (true, true)] {
        let image = |t: &(i64, i64)| {
            (
                if flip.0 { sx - t.0 } else { t.0 + dx },
                if flip.1 { sy - t.1 } else { t.1 + dy },
            )
        };
        if bases[0].len() == bases[1].len() && bases[0].iter().all(|t| has(&bases[1], image(t))) {
            homes[1] = homes[0].iter().map(image).collect();
            return;
        }
    }
}

impl Wasp {
    pub fn new(rules: WaspRules, map: &TileMap) -> Wasp {
        let layout = scan::scan(map).layout;
        let mut homes = match &layout {
            Some(l) => [0, 1].map(|f| {
                // Not in or beside a cargo bay.
                let near = |t: &(i64, i64)| {
                    let pod =
                        |p: &scan::QueenPod| (p.seat.0 - t.0).abs() <= 3 && t.1 <= p.seat.1 + 4;
                    l.pods.iter().flatten().any(pod)
                        || l.bays.iter().flatten().any(|b| {
                            b.iter()
                                .any(|b| (b.0 - t.0).abs().max((b.1 - t.1).abs()) <= 1)
                        })
                };
                let open: Vec<_> = l.bases[f].iter().copied().filter(|t| !near(t)).collect();
                let all = if open.is_empty() { &l.bases[f] } else { &open };
                scan::spread(map, all, 8)
            }),
            None => Default::default(),
        };
        if let Some(l) = &layout {
            even(&mut homes, &l.bases, l.track.at(l.track.length / 2));
        }
        let mut w = Wasp {
            lives: [rules.lives; 2],
            rules,
            homes,
            layout,
            phase: Phase::Idle,
            rounds: [0, 0],
            cargo: Cargo::default(),
            stations: Stations::default(),
            freighter: Freighter::default(),
            roles: Vec::new(),
            gear: Vec::new(),
            teams: Vec::new(),
            safe: Vec::new(),
            dead: Vec::new(),
            queen: [None, None],
            seats: Default::default(),
            nests: Default::default(),
            laid_out: Cargo::default(),
            dashes: Vec::new(),
            empty: 0,
            bots: Vec::new(),
            dummy: None,
            put_dummy: None,
            log: Vec::new(),
            given: Vec::new(),
            own: Default::default(),
            comes: Vec::new(),
            relieved: Vec::new(),
            stats: Default::default(),
        };
        if let Some(l) = &w.layout {
            w.laid_out = Cargo::new(l, &w.rules, map);
        }
        w.fresh();
        w
    }

    /// Cargo, stations and freighter as at the start of a round.
    fn fresh(&mut self) {
        if let Some(l) = &self.layout {
            self.cargo = self.laid_out.clone();
            self.stations = Stations::new(l);
            self.freighter = Freighter::new(&l.track);
        }
        self.lives = [self.rules.lives; 2];
        self.gear.fill(Gear::default());
    }

    pub fn layout(&self) -> Option<&Layout> {
        self.layout.as_ref()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    pub fn view(&self) -> View {
        let Some(l) = &self.layout else {
            return View::default();
        };
        let f = &self.freighter;
        let (x, y) = l.track.at(f.along);
        let way = (l.track.length - 2 * HALF_LONG).max(1);
        View {
            phase: self.phase,
            lives: self.lives,
            filled: self.cargo.filled.clone(),
            rounds: self.rounds,
            freighter: Some(FreighterView {
                x,
                y,
                facing: l.track.facing(f.along),
                along: ((f.along - HALF_LONG).clamp(0, way) * 1000 / way) as u32,
                dock: f.dock,
                heat: [f.heat(0), f.heat(1)],
            }),
            stations: l
                .stations
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let (x, y) = station_centre(s);
                    StationView {
                        x,
                        y,
                        owner: self.stations.owner[i],
                        sides: [s.sides[0].0, s.sides[1].0],
                        across: s.across(),
                        inside: self.stations.inside[i],
                    }
                })
                .collect(),
            pods: self
                .cargo
                .pods
                .iter()
                .filter_map(|p| match p.place {
                    Place::Lying { x, y } => Some(PodView::Lying(x, y)),
                    Place::Flying { x, y, loose, .. } => Some(PodView::Flying(x, y, loose)),
                    Place::Carried(id) => Some(PodView::Carried(id)),
                    Place::Used(_) => None,
                })
                .collect(),
            nests: [0, 1].map(|f| {
                (l.pods[f].iter().zip(&self.nests[f]))
                    .map(|(p, &state)| {
                        let (x, y) = super::middle(p.seat);
                        NestView { x, y, state }
                    })
                    .collect()
            }),
            roles: self.roles.clone(),
            gear: self.gear.clone(),
            seats: self.seats.clone(),
            bots: self.bots.clone(),
        }
    }

    /// Which of team `f`'s pods its queen comes out of, or came out of last:
    /// one for each life.
    fn nest(&self, f: u16) -> Option<usize> {
        let n = self.layout.as_ref()?.pods[f as usize].len();
        let left = self.lives[f as usize].max(1);
        (n > 0).then(|| (self.rules.lives.saturating_sub(left)) as usize % n)
    }

    fn nest_seat(&self, f: u16) -> Option<(i64, i64)> {
        Some(self.layout.as_ref()?.pods[f as usize][self.nest(f)?].seat)
    }

    /// The tile player `id` comes back on for team `f`: a queen in her pod.
    pub(super) fn home(&self, id: u16, f: u16) -> Option<(i64, i64)> {
        if self.roles.get(id as usize) == Some(&Role::Queen) {
            if let Some(at) = self.outside_first_pod(id, f) {
                return Some(at);
            }
            if let Some(seat) = self.nest_seat(f) {
                return Some(seat);
            }
        }
        let homes = &self.homes[f as usize];
        homes.get(self.spot(id) % homes.len().max(1)).copied()
    }

    /// Where a dead queen's pod is, once her explosion is over: her screen
    /// waits there (owner, 2026-12-30).
    pub fn waits_at(&self, world: &World, id: u16) -> Option<(i64, i64)> {
        let p = world.players.get(id as usize)?;
        let f = (0..2).find(|&f| self.queen[f as usize] == Some(id))?;
        let round = matches!(self.phase, Phase::Playing(_));
        if !round || !p.is_dead() || p.explosion_ticks > 0 || self.lives[f as usize] == 0 {
            return None;
        }
        self.nest_seat(f).map(super::middle)
    }

    /// What the pods do on this tick.
    pub(super) fn hatch(&mut self, world: &mut World) {
        for f in 0..2u16 {
            let i = f as usize;
            let (Some(now), Some(l)) = (self.nest(f), &self.layout) else {
                continue;
            };
            let grows = |left: u32, long: u32| {
                if left <= POD_OPENS {
                    NestState::Opening(1000 - left * 1000 / POD_OPENS)
                } else {
                    let all = long.saturating_sub(POD_OPENS).max(1);
                    NestState::Growing(1000 - ((left - POD_OPENS) * 1000 / all).min(1000))
                }
            };
            let queen = self.queen[i].map(|id| &world.players[id as usize]);
            let state = match self.phase {
                _ if queen.is_none_or(|p| p.left || p.spectating) => NestState::Waiting,
                Phase::Countdown(t, first) => {
                    let (long, early) = if first {
                        (FIRST_COUNTDOWN, POD_EARLY)
                    } else {
                        (NEXT_COUNTDOWN, POD_EARLY_NEXT)
                    };
                    match t.saturating_sub(early) {
                        0 => NestState::Open,
                        left => grows(left, long - early),
                    }
                }
                Phase::Playing(_) if self.lives[i] > 0 => match queen {
                    Some(p) if p.is_dead() => {
                        let long = world.arena.enter_delay.max(0) as u32;
                        grows(p.enter_delay, long + sim::player::EXPLOSION_TICKS)
                    }
                    _ => NestState::Open,
                },
                Phase::Playing(_) | Phase::Between(_) => NestState::Open,
                _ => NestState::Waiting,
            };
            let waiting = matches!(
                self.phase,
                Phase::Idle | Phase::Choosing(_) | Phase::Confirmed(_)
            );
            self.nests[i] = (0..l.pods[i].len())
                .map(|k| match k.cmp(&now) {
                    _ if waiting => NestState::Waiting,
                    std::cmp::Ordering::Less => NestState::Open,
                    std::cmp::Ordering::Equal => state,
                    std::cmp::Ordering::Greater => NestState::Waiting,
                })
                .collect();
            // Until it opens she waits in it, nose down. (On a map whose hives
            // don't close, `keep_in` holds her there on.)
            let shut = state != NestState::Open || !l.gated;
            if let (Phase::Countdown(..), Some(id)) = (self.phase, self.queen[i]) {
                let (x, y) = super::middle(l.pods[i][now].seat);
                let hold = shut.then_some(sim::duty::Hold {
                    x,
                    y,
                    direction: 20,
                });
                if alive(world, id) {
                    if let Some(d) = world.duty_mut(id) {
                        d.hold = hold;
                    }
                }
            }
        }
    }

    /// Player `id` gets a shield, as from a station.
    pub fn give_shield(&mut self, world: &mut World, id: u16) {
        let i = id as usize;
        upgrade(world, id, Upgrade::Shield, &mut self.gear[i]);
        self.given[i] = self.given[i].wrapping_add(1);
    }

    /// Whether a round is on.
    pub fn playing(&self) -> bool {
        matches!(self.phase, Phase::Playing(_))
    }

    /// Rounds won so far.
    pub fn score(&self) -> [u32; 2] {
        self.rounds
    }

    /// Player `id` did something for his line in the stats.
    fn did(
        &mut self,
        id: u16,
        name: &dyn Fn(u16) -> String,
        what: impl FnOnce(&mut super::stats::Line),
    ) {
        // (The one to practise with doesn't count.)
        if self.dummy == Some(id) {
            return;
        }
        if let Some(Some(team)) = self.teams.get(id as usize).copied() {
            what(self.stats.round.line(id, team, name));
        }
    }

    /// Where each team's ship is when it is docked.
    pub fn docks(&self) -> Option<[(i64, i64); 2]> {
        let l = self.layout.as_ref()?;
        Some([0, 1].map(|f| {
            let h = self.freighter.dock_place(&l.track, f);
            (h.x, h.y)
        }))
    }

    /// The round's running time.
    pub fn round_clock(&self) -> Option<String> {
        match self.phase {
            Phase::Playing(t) => Some(format!("{:02}:{:02}", t / 6000, t / 100 % 60)),
            _ => None,
        }
    }

    /// One line for `?time`.
    pub fn status(&self) -> String {
        let score = format!("Orange {} - {} Blue", self.rounds[0], self.rounds[1]);
        match (&self.phase, self.layout.is_some()) {
            (_, false) => "This map has no Killer Wasp regions.".into(),
            (Phase::Idle, _) => "Killer Wasp: type .startkw to start a match.".into(),
            (Phase::Choosing(t), _) => {
                format!("Pick your role ({} seconds left).", t.div_ceil(100))
            }
            _ => score,
        }
    }

    pub fn command(
        &mut self,
        world: &mut World,
        player: u16,
        text: &str,
        name: &dyn Fn(u16) -> String,
    ) -> Option<Vec<Out>> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words[..] {
            [".startkw"] => Some(self.start_match(world, player, name)),
            [".kwpick", team, seat] => {
                let (team, seat) = (team.parse().ok()?, seat.parse().ok()?);
                Some(self.pick(world, player, team, seat, name))
            }
            [".kwjoin", team, seat] => {
                let place = (team.parse().ok()?, seat.parse().ok()?);
                Some(self.join(world, player, place, name))
            }
            [".kw", ref rest @ ..] if world.role == Computer::Alone => {
                Some(vec![self.practise(world, player, rest)])
            }
            _ => None,
        }
    }

    fn start_match(
        &mut self,
        world: &mut World,
        player: u16,
        name: &dyn Fn(u16) -> String,
    ) -> Vec<Out> {
        if self.layout.is_none() {
            return vec![say("This map isn't ready for Killer Wasp.")];
        }
        if self.phase != Phase::Idle {
            return vec![say("A match is already running.")];
        }
        if team(world, 0).is_empty() && team(world, 1).is_empty() {
            return vec![say("Nobody is on freq 0 or freq 1.")];
        }
        self.remove_dummy(world);
        self.empty = 0;
        self.rounds = [0, 0];
        let size = self.rules.team_size as usize;
        self.seats = [vec![None; size], vec![None; size]];
        self.phase = Phase::Choosing(CHOOSE);
        self.stats.match_begins();
        self.log.push(format!("match started by {}", name(player)));
        vec![say(format!(
            "{} started a Killer Wasp match: first to {} rounds. Click your role.",
            name(player),
            self.rules.rounds
        ))]
    }

    /// A bot that makes room for a person on a team that is more than full:
    /// one without a place first, the queen last.
    pub fn too_many(&self, world: &World) -> Option<u16> {
        if let Some(&b) = self.relieved.first() {
            return Some(b);
        }
        let size = self.rules.team_size as usize;
        (0..2u16).find_map(|f| {
            // (Who comes into a match is about to watch.)
            let mut all = team(world, f);
            all.retain(|&id| self.may_enter() || self.bots.contains(&id) || self.seated(id));
            let busy = |id: u16| {
                let role = self.roles.get(id as usize).copied().unwrap_or(Role::Worker);
                (
                    self.queen[f as usize] == Some(id),
                    self.seated(id),
                    matches!(role, Role::Warrior(_)),
                    std::cmp::Reverse(id),
                )
            };
            (all.len() > size)
                .then(|| all.into_iter().filter(|id| self.bots.contains(id)))?
                .min_by_key(|&id| busy(id))
        })
    }

    pub(super) fn unseat(&mut self, id: u16) {
        for seat in self.seats.iter_mut().flatten() {
            if *seat == Some(id) {
                *seat = None;
            }
        }
    }

    /// Which of his hive's spots a player starts from: his seat's.
    fn spot(&self, id: u16) -> usize {
        (self.seats.iter())
            .find_map(|t| t.iter().position(|s| *s == Some(id)))
            .unwrap_or(id as usize / 2)
    }

    pub(super) fn seated(&self, id: u16) -> bool {
        self.seats.iter().flatten().any(|s| *s == Some(id))
    }

    /// Player `id` clicks a seat: he takes it, or leaves it if it is his.
    fn pick(
        &mut self,
        world: &mut World,
        id: u16,
        team: usize,
        seat: usize,
        name: &dyn Fn(u16) -> String,
    ) -> Vec<Out> {
        if !matches!(self.phase, Phase::Choosing(_)) {
            return Vec::new();
        }
        let p = &world.players[id as usize];
        if p.left {
            return Vec::new();
        }
        // (Who watches comes in with his pick.)
        let from = (!p.spectating).then_some(p.frequency);
        match self.seats.get(team).and_then(|t| t.get(seat)).copied() {
            None => return Vec::new(),
            Some(Some(who)) if who == id => {
                self.unseat(id);
                return Vec::new();
            }
            Some(Some(who)) => {
                return vec![say(format!("{} has that place.", name(who)))];
            }
            Some(None) => {}
        }
        if from != Some(team as u16) {
            match from {
                Some(_) => world.assign(id, team as u16),
                None => world.enter(id, team as u16),
            }
            if let Some(t) = self.teams.get_mut(id as usize) {
                *t = Some(team as u16);
            }
        }
        self.unseat(id);
        self.seats[team][seat] = Some(id);
        self.log
            .push(format!("{} picked team {team} seat {seat}", name(id)));
        Vec::new()
    }

    /// Everybody without a place gets one, on his own team if he can; who
    /// finds none watches.
    fn seat_rest(&mut self, world: &mut World) {
        for f in 0..2u16 {
            let (bots, people): (Vec<u16>, Vec<u16>) =
                (team(world, f).into_iter()).partition(|id| self.bots.contains(id));
            for id in people.into_iter().chain(bots) {
                if self.seated(id) {
                    continue;
                }
                let own = f as usize;
                let place = [own, 1 - own].into_iter().find_map(|t| {
                    // From the back: the queen's place comes last.
                    let free = self.seats[t].iter().rposition(Option::is_none)?;
                    Some((t, free))
                });
                match place {
                    Some((t, seat)) => {
                        if t != own {
                            world.assign(id, t as u16);
                            self.teams[id as usize] = Some(t as u16);
                        }
                        self.seats[t][seat] = Some(id);
                    }
                    // (He makes room by himself.)
                    None if self.bots.contains(&id) => {}
                    None => world.bench(id),
                }
            }
        }
        // A team of two or more has a queen: bots first.
        for f in 0..2 {
            if self.seats[f][0].is_some() {
                continue;
            }
            let all: Vec<usize> = (1..self.seats[f].len())
                .filter(|&s| self.seats[f][s].is_some())
                .collect();
            let bot = all
                .iter()
                .copied()
                .find(|&s| self.seats[f][s].is_some_and(|id| self.bots.contains(&id)));
            let one = all.get(world.tick as usize % all.len().max(1)).copied();
            if let (Some(s), true) = (bot.or(one), all.len() > 1) {
                self.seats[f][0] = self.seats[f][s].take();
            }
        }
    }

    /// Whether everybody who must has picked, and no team made of two or more
    /// people lacks a queen.
    fn all_picked(&self, world: &World) -> bool {
        let bots = |f: u16| {
            team(world, f)
                .iter()
                .filter(|id| self.bots.contains(id))
                .count()
        };
        let people: Vec<u16> = (0..2)
            .flat_map(|f| team(world, f))
            .filter(|id| !self.bots.contains(id))
            .collect();
        let full = self.seats.iter().flatten().all(Option::is_some);
        let queens = (0..2u16).all(|f| {
            let s = &self.seats[f as usize];
            s[0].is_some() || bots(f) > 0 || s.iter().flatten().count() < 2
        });
        // (Only bots: nobody to wait for.)
        if people.is_empty() && bots(0) + bots(1) > 0 {
            return true;
        }
        !people.is_empty() && queens && (full || people.iter().all(|&id| self.seated(id)))
    }

    /// Trying things out alone.
    fn practise(&mut self, world: &mut World, me: u16, words: &[&str]) -> Out {
        const HELP: &str = "To try things alone: .kw queen, worker, laser, mace, sword, speed or \
                            shield changes you; .kw claim gives your team all stations; .kw pod \
                            gives you a pod; .kw enemy (or friend) puts a worker in front of you; \
                            .kw block lets him dock; .kw clear takes him away; .kw die kills you.";
        let [word] = words else { return say(HELP) };
        if !matches!(self.phase, Phase::Playing(_)) {
            return say("Type .startkw first and wait for the round to start.");
        }
        let f = world.players[me as usize].frequency;
        if f > 1 || !alive(world, me) {
            return say("You must be flying for freq 0 or freq 1.");
        }
        let i = me as usize;
        match *word {
            "queen" | "worker" => {
                let queen = *word == "queen";
                self.set_free(world, me);
                if let Some(d) = world.duty_mut(me) {
                    d.shield = 0;
                }
                if queen {
                    if let Some(old) = self.queen[f as usize].filter(|&q| q != me) {
                        self.roles[old as usize] = Role::Worker;
                    }
                    self.queen[f as usize] = Some(me);
                } else if self.queen[f as usize] == Some(me) {
                    self.queen[f as usize] = None;
                }
                self.roles[i] = if queen { Role::Queen } else { Role::Worker };
                self.gear[i] = Gear::default();
                world.refit(me, self.roles[i].kind());
                say(format!("You are a {word} now."))
            }
            "claim" => {
                self.stations.owner.fill(Some(f));
                say("All stations are your team's.")
            }
            "pod" => {
                let lying = |p: &&mut super::cargo::Pod| matches!(p.place, Place::Lying { .. });
                if self.cargo.carried_by(me).is_some() || self.roles[i] != Role::Worker {
                    return say("Only a worker without a pod can take one.");
                }
                match self.cargo.pods.iter_mut().find(lying) {
                    Some(p) => {
                        p.place = Place::Carried(me);
                        say("You have a pod.")
                    }
                    None => say("There are no pods left."),
                }
            }
            w @ ("enemy" | "friend") => {
                self.remove_dummy(world);
                let s = world.players[i].ship;
                let id = world.add_player(WORKER, if w == "enemy" { 1 - f } else { f });
                self.dummy = Some(id);
                let (dx, dy) = sim::trig::scaled(s.direction(), 5 * 16);
                self.put_dummy = Some((s.x + dx * PIXEL, s.y + dy * PIXEL));
                say(if w == "enemy" {
                    "An enemy worker is in front of you."
                } else {
                    "A worker of your team is in front of you."
                })
            }
            "block" => {
                let Some(l) = &self.layout else {
                    return say(HELP);
                };
                let h = self.freighter.dock_place(&l.track, 1 - f);
                if self.dummy.is_none() {
                    self.dummy = Some(world.add_player(WORKER, 1 - f));
                }
                self.put_dummy = Some((h.x, h.y));
                say("The enemy worker docks. (If nobody pushes, he does.)")
            }
            "die" => {
                world.kill(i, me);
                say("You are dead.")
            }
            "clear" => {
                self.remove_dummy(world);
                say("The enemy is gone.")
            }
            w => match Upgrade::from_name(w) {
                Some(u) => {
                    if self.roles[i] == Role::Queen {
                        return say("A queen has no upgrades: type .kw worker first.");
                    }
                    self.set_free(world, me);
                    upgrade(world, me, u, &mut self.gear[i]);
                    if u.is_weapon() {
                        self.roles[i] = Role::Warrior(u);
                    }
                    say(format!("You have the {w} now."))
                }
                None => say(HELP),
            },
        }
    }

    fn set_free(&mut self, world: &mut World, id: u16) {
        if let Some(d) = world.duty_mut(id) {
            (d.hold, d.strike) = (None, None);
            (d.ready_in, d.open) = (0, 0);
        }
    }

    fn remove_dummy(&mut self, world: &mut World) {
        if let Some(id) = self.dummy.take() {
            world.remove_player(id);
        }
        self.put_dummy = None;
    }

    pub fn tick(&mut self, world: &mut World, name: &dyn Fn(u16) -> String) -> Vec<Out> {
        let mut out = Vec::new();
        if self.layout.is_none() {
            return out;
        }
        world.greens = Default::default();
        if self.phase == Phase::Idle && world.map.doors_closed != 0 {
            world.set_doors(0);
        }
        self.arrivals(world);
        self.crew(world, &mut out);
        if self.phase != Phase::Idle {
            let dummy = self.dummy;
            let there = |f| team(world, f).iter().any(|&id| dummy != Some(id));
            self.empty = if there(0) || there(1) {
                0
            } else {
                self.empty + 1
            };
            if self.empty >= ABANDONED {
                self.abandon(world, &mut out);
            }
        }
        match self.phase {
            Phase::Idle => {}
            Phase::Choosing(t) => {
                if self.all_picked(world) || t <= 1 {
                    self.seat_rest(world);
                    self.phase = Phase::Confirmed(CONFIRMED);
                    self.log.push(format!("roster: {:?}", self.seats));
                } else {
                    self.phase = Phase::Choosing(t - 1);
                }
            }
            Phase::Confirmed(t) if t <= 1 => {
                self.phase = Phase::Countdown(FIRST_COUNTDOWN, true);
                self.line_up(world);
                out.push(Out::DuelCountdown {
                    slot: GraphicSlot::MatchStartCountdown,
                    seconds: FIRST_COUNTDOWN / 100,
                });
            }
            Phase::Confirmed(t) => self.phase = Phase::Confirmed(t - 1),
            Phase::Countdown(t, first) => {
                let t = t - 1;
                if t == 0 {
                    self.start_round(world, &mut out);
                } else {
                    if t.is_multiple_of(100) {
                        out.push(Out::DuelCountdown {
                            slot: if first {
                                GraphicSlot::MatchStartCountdown
                            } else {
                                GraphicSlot::NextRoundCountdown
                            },
                            seconds: t / 100,
                        });
                    }
                    self.phase = Phase::Countdown(t, first);
                    self.keep_in(world);
                }
            }
            Phase::Between(t) if t <= 1 => {
                self.phase = Phase::Countdown(NEXT_COUNTDOWN, false);
                self.line_up(world);
                out.push(Out::DuelCountdown {
                    slot: GraphicSlot::NextRoundCountdown,
                    seconds: NEXT_COUNTDOWN / 100,
                });
            }
            Phase::Between(t) => self.phase = Phase::Between(t - 1),
            Phase::Playing(t) => {
                self.phase = Phase::Playing(t + 1);
                self.play(world, name, &mut out);
            }
        }
        self.hatch(world);
        out
    }

    /// Everybody has a role, a ship that goes with it, and a home.
    fn crew(&mut self, world: &mut World, out: &mut Vec<Out>) {
        let n = world.players.len();
        self.roles.resize(n, Role::Worker);
        self.gear.resize(n, Gear::default());
        self.given.resize(n, 0);
        self.teams.resize(n, None);
        self.safe.resize(n, 0);
        self.dead.resize(n, false);
        self.dashes.resize(n, (0, 0));
        for d in &mut self.dashes {
            d.1 = d.1.saturating_add(1);
        }
        let playing = matches!(self.phase, Phase::Playing(_));
        let on = self.phase != Phase::Idle;
        let mut crowd = Vec::new();
        // Who is gone makes room before anybody new looks for a place.
        for id in 0..n as u16 {
            if world.players[id as usize].left {
                self.unseat(id);
            }
        }
        for id in 0..n as u16 {
            let i = id as usize;
            let p = &world.players[i];
            let f = (p.frequency < 2 && !p.left && !p.spectating).then_some(p.frequency);
            // (Another player in the place of one who left has no duty yet.)
            let new = world.duty(id).is_none();
            if p.left {
                world.on_duty(id, false);
            } else {
                world.on_duty(id, true);
            }
            if self.teams[i] != f || new {
                // New here, on another team, or gone.
                self.teams[i] = f;
                self.roles[i] = Role::Worker;
                self.gear[i] = Gear::default();
                for q in &mut self.queen {
                    if *q == Some(id) {
                        *q = None;
                    }
                }
                self.unseat(id);
                // (Somebody new in his place, even on the same team.)
                self.stats.gone(id, f.filter(|_| !new));
                if let (Some(f), true) = (f, new && on && alive(world, id)) {
                    let homes = &self.homes[f as usize];
                    if let Some(&(x, y)) = homes.get(self.spot(id) % homes.len().max(1)) {
                        world.warp_to_tile(id, x, y, true);
                    }
                }
                // A bot who comes into a running match takes a free place; a
                // person watches until he joins.
                let person = !self.bots.contains(&id) && self.dummy != Some(id);
                if let (Some(_), false, true) = (f, self.may_enter(), person) {
                    crowd.push(id);
                } else if let (Some(f), false) = (f, self.may_enter()) {
                    let seats = &mut self.seats[f as usize];
                    // (The queen's comes last: she is chosen below.)
                    let free = (1..seats.len()).chain([0]).find(|&s| seats[s].is_none());
                    if let Some(s) = free {
                        seats[s] = Some(id);
                    }
                }
            }
            let p = &world.players[i];
            let far = p.frequency >= 2 && !p.left && !p.spectating && p.in_game;
            if far && !self.may_enter() && !crowd.contains(&id) {
                crowd.push(id);
            }
            let tight = matches!(self.roles[i], Role::Worker);
            let at = tile_of(place(world, id));
            let thick = self.layout.as_ref().is_some_and(|l| has(&l.molasses, at));
            if let Some(d) = world.duty_mut(id) {
                d.tight = tight;
                d.through = self.rules.laser_walls == 1;
                d.thick = if thick { self.rules.molasses } else { 0 };
            }
            let homes = [0, 1].map(|f| self.home(id, f));
            if let Some(d) = world.duty_mut(id) {
                d.homes = homes;
            }
        }
        for id in crowd {
            world.events.push(Event::Notice {
                player: id,
                text: super::join::WATCH.into(),
            });
            world.bench(id);
        }
        for f in 0..2u16 {
            let all = team(world, f);
            if on && !playing {
                // The seats decide.
                let queen = self.seats[f as usize][0];
                self.queen[f as usize] = queen;
                for &id in &all {
                    self.roles[id as usize] = if queen == Some(id) {
                        Role::Queen
                    } else {
                        Role::Worker
                    };
                }
            } else if playing {
                // A round goes on with a queen, if there is anybody.
                // (The one to practise with doesn't count.)
                let all: Vec<u16> = all.into_iter().filter(|&p| self.dummy != Some(p)).collect();
                let up: Vec<u16> = all.iter().copied().filter(|&p| alive(world, p)).collect();
                if self.queen[f as usize].is_none() && all.len() > 1 {
                    // A bot first, then a worker, then a warrior.
                    let rank = |&id: &u16| {
                        let warrior = matches!(self.roles[id as usize], Role::Warrior(_));
                        (!self.bots.contains(&id), warrior)
                    };
                    let best = up.iter().map(rank).min();
                    let up: Vec<u16> = up.into_iter().filter(|q| Some(rank(q)) == best).collect();
                    if let Some(&who) = up.get(world.tick as usize % up.len().max(1)) {
                        if let Some(d) = world.duty_mut(who) {
                            d.shield = 0;
                        }
                        // (Who sits there gets hers.)
                        let seats = &mut self.seats[f as usize];
                        if let Some(old) = seats.iter().position(|s| *s == Some(who)) {
                            seats.swap(0, old);
                        } else {
                            seats[0] = Some(who);
                        }
                        self.crown(who, f);
                        self.gear[who as usize] = Gear::default();
                        out.push(say(format!("{} has a new queen.", TEAMS[f as usize])));
                    }
                }
            } else {
                // Between matches everybody is a worker (owner, 2026-12-31: no
                // ship changes): roles come with the match.
                self.queen[f as usize] = None;
                for &id in &all {
                    self.roles[id as usize] = Role::Worker;
                }
            }
        }
        for id in 0..n as u16 {
            let i = id as usize;
            if !alive(world, id) {
                self.safe[i] = 0;
                continue;
            }
            let kind = self.roles[i].kind();
            if world.players[i].kind != kind {
                world.refit(id, kind);
            }
            // Safe at home for a while.
            if world.duty(id).is_some_and(|d| d.protected) {
                self.safe[i] += 1;
                let at = tile_of(place(world, id));
                let inside = self.teams[i].is_some_and(|f| {
                    self.layout
                        .as_ref()
                        .is_some_and(|l| has(&l.bases[f as usize], at))
                });
                if playing && (!inside || self.safe[i] >= SAFE) {
                    if let Some(d) = world.duty_mut(id) {
                        d.protected = false;
                    }
                    self.safe[i] = 0;
                }
            }
        }
        if let (Some(id), Some((x, y))) = (self.dummy, self.put_dummy) {
            if alive(world, id) {
                self.put_dummy = None;
                let s = &mut world.players[id as usize].ship;
                (s.x, s.y, s.vx, s.vy) = (x, y, 0, 0);
                if let Some(d) = world.duty_mut(id) {
                    d.protected = false;
                }
            }
        }
    }

    fn crown(&mut self, id: u16, f: u16) {
        self.queen[f as usize] = Some(id);
        self.roles[id as usize] = Role::Queen;
    }

    /// Everybody at home in the ship that goes with his role, behind closed
    /// doors; the map as new.
    fn line_up(&mut self, world: &mut World) {
        self.remove_dummy(world);
        self.fresh();
        world.weapons.list.clear();
        for f in 0..2u16 {
            for id in team(world, f) {
                self.release(world, id);
                if !alive(world, id) {
                    continue;
                }
                world.refit(id, self.roles[id as usize].kind());
                if let Some((x, y)) = self.home(id, f) {
                    world.warp_to_tile(id, x, y, true);
                }
                if let Some(d) = world.duty_mut(id) {
                    d.protected = true;
                }
            }
        }
        world.set_doors(0xFF);
    }

    fn start_round(&mut self, world: &mut World, out: &mut Vec<Out>) {
        self.phase = Phase::Playing(0);
        self.stats.round_begins();
        self.safe.fill(0);
        world.set_doors(0);
        for id in 0..world.players.len() as u16 {
            if let Some(d) = world.duty_mut(id) {
                d.hold = None;
            }
        }
        let round = self.rounds[0] + self.rounds[1] + 1;
        self.log.push(format!(
            "round {round} started, queens {:?}, {} pods",
            self.queen,
            self.cargo.pods.len()
        ));
        out.push(Out::RoundStarted);
        // (With its own sound, played by the client.)
        out.push(say(format!("Round {round}: go!")));
    }

    /// On a map whose doors don't close the hives, ships are held at home
    /// until the round starts.
    fn keep_in(&mut self, world: &mut World) {
        if self.layout.as_ref().is_some_and(|l| l.gated) {
            return;
        }
        for id in 0..world.players.len() as u16 {
            let Some(f) = self.teams[id as usize].filter(|_| alive(world, id)) else {
                continue;
            };
            let direction = world.players[id as usize].ship.direction() as u8;
            if let Some(d) = world.duty_mut(id) {
                if let Some((x, y)) = d.homes[f as usize].map(super::middle) {
                    d.hold = Some(sim::duty::Hold { x, y, direction });
                }
            }
        }
    }

    /// Nothing holds, drives or protects this ship any more.
    pub(super) fn release(&self, world: &mut World, id: u16) {
        if let Some(d) = world.duty_mut(id) {
            d.clear();
        }
    }

    fn play(&mut self, world: &mut World, name: &dyn Fn(u16) -> String, out: &mut Vec<Out>) {
        let Some(l) = self.layout.clone() else { return };
        self.stats.round.ticks += 1;
        if self.stats.round.ticks.is_multiple_of(100) {
            self.stats.sum();
        }
        for id in 0..world.players.len() as u16 {
            self.did(id, name, |l| l.ticks += 1);
        }
        if let super::freighter::State::Pushed(f) = self.freighter.state {
            if let Some(id) = self.freighter.dock[f as usize] {
                self.did(id, name, |l| l.pushed += 1);
            }
        }
        for e in &world.events {
            if let Event::Killed { player, killer } = *e {
                // Over a bad connection the word that he is back and that he
                // died again come at once: that is a death, too.
                if world.players[player as usize].remote.is_some() {
                    self.dead[player as usize] = false;
                }
                let team = |id: u16| self.teams.get(id as usize).copied().flatten();
                let queen = self.queen.contains(&Some(player));
                if team(player).is_some() && team(killer).is_some() && team(player) != team(killer)
                {
                    self.did(killer, name, |l| {
                        l.kills += 1;
                        l.queens += u32::from(queen);
                    });
                }
            }
        }
        for id in 0..world.players.len() as u16 {
            let dead = world.players[id as usize].is_dead();
            if dead && !self.dead[id as usize] {
                self.died(id, name, out);
            }
            // Out of her pod she comes nose down.
            let back = std::mem::replace(&mut self.dead[id as usize], dead) && !dead;
            if back && world.players[id as usize].remote.is_some() {
                if let Some(d) = world.duty_mut(id) {
                    d.protected = true;
                }
            }
            if back && self.roles[id as usize] == Role::Queen {
                let f = world.players[id as usize].frequency;
                if f < 2 && self.nest(f).is_some() {
                    world.players[id as usize].ship.rotation = 20_000;
                }
            }
        }
        for e in world.events.clone() {
            match e {
                Event::Struck { player, by, kind } => {
                    self.log.push(format!("{kind:?} of {by} hit {player}"));
                    // A dash that kills is paid back: no pause after it.
                    if kind == StrikeKind::Dash && self.rules.dash_reward > 0 {
                        if let Some(d) = world.duty_mut(by) {
                            d.ready_in = 0;
                        }
                        self.dashes[by as usize].0 = 0;
                    }
                }
                Event::ShieldHit { player, by, left } => {
                    self.log
                        .push(format!("shield of {player} stopped {by}, {left} left"));
                }
                Event::Clash { a, b } => self.log.push(format!("{a} and {b} clashed")),
                Event::Trigger { player, .. } => self.attack(world, player),
                _ => {}
            }
        }
        for n in self
            .stations
            .tick(world, &l, &mut self.cargo, &mut self.gear)
        {
            self.log.push(format!("station {n:?}"));
            match n {
                StationNews::Claimed { by, .. } => self.did(by, name, |l| l.claims += 1),
                StationNews::Upgraded { player, .. } => {
                    self.did(player, name, |l| l.upgrades += 1);
                }
                _ => {}
            }
            match n {
                StationNews::Claimed { team, .. } => out.push(say(format!(
                    "{}'s queen claimed a station.",
                    TEAMS[team as usize]
                ))),
                StationNews::Upgraded { player, upgrade } => {
                    if upgrade == Upgrade::Shield {
                        let n = &mut self.given[player as usize];
                        *n = n.wrapping_add(1);
                    }
                    if upgrade.is_weapon() {
                        self.roles[player as usize] = Role::Warrior(upgrade);
                    }
                    world.events.push(Event::Notice {
                        player,
                        text: format!("You have the {} upgrade.", upgrade.name()),
                    });
                }
                StationNews::PutOut(player) => world.events.push(Event::Notice {
                    player,
                    text: "The enemy's queen took the station.".into(),
                }),
                StationNews::Entered { .. } => {}
            }
        }
        for n in self.cargo.tick(world, &l) {
            self.log.push(format!("cargo {n:?}"));
            if let CargoNews::Delivered { player, team, .. }
            | CargoNews::ThrownIn { player, team, .. } = n
            {
                let own = self.teams.get(player as usize) == Some(&Some(team));
                let thrown = matches!(n, CargoNews::ThrownIn { .. });
                self.did(player, name, |l| match (own, thrown) {
                    (false, _) => l.gifts += 1,
                    (true, true) => l.thrown += 1,
                    (true, false) => l.delivered += 1,
                });
            }
            let f = match n {
                CargoNews::Delivered { player, team, .. }
                | CargoNews::ThrownIn { player, team, .. } => {
                    if world.players[player as usize].frequency != team {
                        out.push(say(format!(
                            "{} put a pod into {}'s hive: it counts for them!",
                            name(player),
                            TEAMS[team as usize]
                        )));
                    }
                    Some(team as usize)
                }
                _ => None,
            };
            if let Some(f) = f {
                let left = self.cargo.filled[f].iter().filter(|b| !**b).count();
                if (1..=3).contains(&left) {
                    out.push(call(
                        format!(
                            "{} has {left} empty bay{} left!",
                            TEAMS[f],
                            if left == 1 { "" } else { "s" }
                        ),
                        SOUND_INCONCEIVABLE,
                    ));
                }
            }
        }
        let mut finished = None;
        let news = self
            .freighter
            .tick(world, &l.track, &self.gear, self.rules.push_time);
        for n in news {
            self.log.push(format!("freighter {n:?}"));
            if let FreighterNews::Blocked(id) = n {
                self.did(id, name, |l| l.blocks += 1);
            }
            let side = |id: u16| TEAMS[(world.players[id as usize].frequency % 2) as usize];
            match n {
                FreighterNews::Blocked(id) => out.push(call(
                    format!("{} blocks the freighter!", side(id)),
                    SOUND_OHHHH,
                )),
                FreighterNews::Saved(id) => out.push(say(format!(
                    "{}'s blocker is saved and takes the freighter.",
                    side(id)
                ))),
                FreighterNews::Finished(f) => finished = Some(f),
                FreighterNews::Docked(_) | FreighterNews::Released(_) | FreighterNews::Burnt(_) => {
                }
            }
        }
        // Military, then cargo, then the freighter.
        let full =
            |f: usize| !self.cargo.filled[f].is_empty() && self.cargo.filled[f].iter().all(|b| *b);
        let won = if self.lives.contains(&0) {
            // Both queens gone in one tick: nobody's round.
            match self.lives {
                [0, 0] => {
                    self.nobody(world, out, "Both queens are gone: nobody wins the round.");
                    return;
                }
                [0, _] => Some((1, "killed the queen three times")),
                _ => Some((0, "killed the queen three times")),
            }
        } else if full(0) || full(1) {
            Some((u16::from(!full(0)), "filled all cargo bays"))
        } else {
            finished.map(|f| (f, "brought the freighter home"))
        };
        let won = match (won, self.phase) {
            (None, Phase::Playing(t))
                if self.rules.time_limit > 0 && t >= self.rules.time_limit * 100 =>
            {
                let score = |f: usize| {
                    let bays = self.cargo.filled[f].iter().filter(|b| **b).count();
                    (bays, self.lives[f])
                };
                match score(0).cmp(&score(1)) {
                    std::cmp::Ordering::Greater => Some((0, "was ahead when time ran out")),
                    std::cmp::Ordering::Less => Some((1, "was ahead when time ran out")),
                    std::cmp::Ordering::Equal => {
                        self.nobody(world, out, "Time is up: nobody wins the round.");
                        return;
                    }
                }
            }
            (w, _) => w,
        };
        if let Some((f, how)) = won {
            let how = match how {
                "killed the queen three times" if self.rules.lives != 3 => "killed the queen",
                h => h,
            };
            self.win(world, f, how, out);
        }
    }

    fn died(&mut self, id: u16, name: &dyn Fn(u16) -> String, out: &mut Vec<Out>) {
        let i = id as usize;
        let role = self.roles.get(i).copied().unwrap_or_default();
        self.log.push(format!("{} ({role:?}) died", name(id)));
        self.did(id, name, |l| l.deaths += 1);
        self.gear[i] = Gear::default();
        let Some(f) = self.teams[i] else { return };
        if role == Role::Queen {
            let lives = &mut self.lives[f as usize];
            *lives = lives.saturating_sub(1);
            let left = *lives;
            if left > 0 {
                let s = if left == 1 { "life" } else { "lives" };
                out.push(call(
                    format!("{}'s queen is down! {left} {s} left.", TEAMS[f as usize]),
                    SOUND_OHHHH,
                ));
            }
        } else {
            self.roles[i] = Role::Worker;
        }
    }

    /// The fire key of player `id` is down.
    pub(super) fn attack(&mut self, world: &mut World, id: u16) {
        let i = id as usize;
        let fast = self.gear[i].speed;
        let pick = |slow: u32, quick: u32| if fast { quick } else { slow };
        // (Who flies elsewhere attacks there, and tells.)
        if self.teams[i].is_none() || world.players[i].remote.is_some() {
            return;
        }
        match self.roles[i] {
            Role::Worker => {}
            Role::Queen => {
                // As many as she may one right after the other, then a rest.
                let (long, r) = (StrikeKind::Dash.ticks(), &self.rules);
                let (n, since) = self.dashes[i];
                let n = if since >= long + r.dash_rest {
                    1
                } else {
                    n + 1
                };
                let (n, wait) = if n >= r.dashes {
                    (0, r.dash_rest.max(r.dash_pause))
                } else {
                    (n, r.dash_pause)
                };
                if world.strike(id, StrikeKind::Dash, long + wait) {
                    self.dashes[i] = (n, 0);
                }
            }
            Role::Warrior(Upgrade::Mace) => {
                world.strike(id, StrikeKind::Mace, pick(60, 50));
            }
            Role::Warrior(Upgrade::Sword) => {
                world.strike(id, StrikeKind::Sword, pick(40, 30));
            }
            Role::Warrior(_) => {
                world.strike(id, StrikeKind::Laser, pick(400, 280));
            }
        }
    }

    /// Nobody plays any more: back to how it was before `.startkw`.
    fn abandon(&mut self, world: &mut World, out: &mut Vec<Out>) {
        self.end_round(world);
        self.stats.match_ends(None);
        self.remove_dummy(world);
        self.phase = Phase::Idle;
        self.seats = Default::default();
        world.set_doors(0);
        self.log.push("match given up: nobody is left".into());
        out.push(say(
            "Nobody is left: the match is over. Type .startkw for another.",
        ));
    }

    fn end_round(&mut self, world: &mut World) {
        for id in 0..world.players.len() as u16 {
            self.release(world, id);
        }
        self.freighter.dock = [None, None];
        self.stations.inside.fill(None);
        world.weapons.list.clear();
        self.gear.fill(Gear::default());
        for r in &mut self.roles {
            if let Role::Warrior(_) = r {
                *r = Role::Worker;
            }
        }
        self.phase = Phase::Between(RESULT);
    }

    fn nobody(&mut self, world: &mut World, out: &mut Vec<Out>, text: &str) {
        self.log.push(text.to_owned());
        self.stats.round_ends(None);
        self.end_round(world);
        out.push(call(text, SOUND_OHHHH));
        out.push(Out::Announce {
            slot: GraphicSlot::RoundResult,
            text: "Nobody wins the round".into(),
        });
    }

    fn win(&mut self, world: &mut World, f: u16, how: &str, out: &mut Vec<Out>) {
        let t = TEAMS[f as usize];
        self.stats.round_ends(Some(f));
        self.end_round(world);
        self.rounds[f as usize] += 1;
        let [a, b] = self.rounds;
        self.log.push(format!("{t} {how}; rounds {a} - {b}"));
        let over = self.rounds[f as usize] >= self.rules.rounds;
        out.push(Out::RoundWon { team: f });
        let text = format!("{t} {how} and wins the round. {a} - {b}");
        // (Rounds and matches have their own sounds, played by the client.)
        out.push(say(text));
        if over {
            self.stats.match_ends(Some(f));
            self.phase = Phase::Idle;
            self.seats = Default::default();
            out.push(Out::MatchWon { team: f });
            out.push(say(format!(
                "{t} wins the match! Type .startkw for another."
            )));
            out.push(Out::Announce {
                slot: GraphicSlot::MatchVictory,
                text: format!("{t} wins the match!"),
            });
        } else {
            out.push(Out::Announce {
                slot: GraphicSlot::RoundResult,
                text: format!("{t} wins the round!"),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{arena, put, step};
    use super::*;

    struct Test {
        w: World,
        g: Wasp,
        out: Vec<Out>,
        kinds: Vec<ShipKind>,
    }
    fn name(id: u16) -> String {
        format!("P{id}")
    }
    /// Queens 0 and 1, workers 2 and 3; even ids for team 0.
    fn begin() -> Test {
        begin_with(WaspRules::default(), &[QUEEN, QUEEN, WORKER, WORKER])
    }
    fn begin_with(r: WaspRules, kinds: &[ShipKind]) -> Test {
        let at: Vec<_> = kinds
            .iter()
            .enumerate()
            .map(|(i, &k)| (i as u16 % 2, k, 50 + 4 * i as i64, 120))
            .collect();
        let (mut w, _) = arena(&at);
        w.arena.ship_count = 9;
        let g = Wasp::new(r, &w.map);
        Test {
            w,
            g,
            out: Vec::new(),
            kinds: kinds.to_vec(),
        }
    }
    impl Test {
        fn run(&mut self, n: u32, keys: &[u16]) {
            for _ in 0..n {
                step(&mut self.w, keys);
                self.out.extend(self.g.tick(&mut self.w, &name));
            }
        }
        fn type_(&mut self, id: u16, text: &str) -> Option<String> {
            let out = self.g.command(&mut self.w, id, text, &name)?;
            match out.first()? {
                Out::Message { text, .. } => Some(text.clone()),
                o => panic!("{o:?}"),
            }
        }
        /// Everybody picks: who flies the queen's ship is one.
        fn pick_all(&mut self) {
            for id in 0..self.w.players.len() as u16 {
                let queen = (id < 2) && self.kinds[id as usize] == QUEEN;
                let seat = if queen { 0 } else { 1 + id / 2 };
                let c = format!(".kwpick {} {seat}", id % 2);
                self.g.command(&mut self.w, id, &c, &name).unwrap();
            }
        }
        /// Into the first round.
        fn go(&mut self) {
            self.type_(0, ".startkw").unwrap();
            self.run(1, &[]);
            self.pick_all();
            self.run(1 + 350 + 1000, &[]);
            assert_eq!(self.g.phase, Phase::Playing(0));
            self.out.clear();
        }
        fn said(&self, text: &str) -> bool {
            self.out
                .iter()
                .any(|o| matches!(o, Out::Message { text: t, .. } if t.contains(text)))
        }
        fn kind(&self, id: u16) -> ShipKind {
            self.w.players[id as usize].kind
        }
    }

    #[test]
    fn both_teams_start_from_the_same_spots() {
        // On the built-in map, whose sides mirror each other.
        let map = TileMap::from_lvl(include_bytes!("../../../../assets/maps/killer-wasp.lvl"));
        let map = map.unwrap();
        let g = Wasp::new(WaspRules::default(), &map);
        assert_eq!(g.homes[0].len(), 8);
        for (a, b) in g.homes[0].iter().zip(&g.homes[1]) {
            assert_eq!((a.0 + b.0, a.1), (1023, b.1));
            assert!(!map.is_solid(b.0, b.1));
        }
        // Hives of different shapes: the first is the nearest to the freighter.
        let mut homes = [vec![(1, 1), (5, 1)], vec![(20, 1), (12, 1), (30, 1)]];
        let bases = [homes[0].clone(), homes[1].clone()];
        even(&mut homes, &bases, super::super::middle((9, 1)));
        assert_eq!(
            homes,
            [vec![(5, 1), (1, 1)], vec![(12, 1), (20, 1), (30, 1)]]
        );
    }

    /// A queen and a worker each on the built-in map, in the first round.
    fn with_pods() -> Test {
        let mut t = begin();
        let map = TileMap::from_lvl(include_bytes!("../../../../assets/maps/killer-wasp.lvl"));
        t.w.map = map.unwrap();
        t.g = Wasp::new(WaspRules::default(), &t.w.map);
        t.type_(0, ".startkw").unwrap();
        t.run(1, &[]);
        t.pick_all();
        t.run(1 + CONFIRMED, &[]);
        t
    }
    fn state(t: &Test, f: usize, k: usize) -> NestState {
        t.g.view().nests[f][k].state
    }

    #[test]
    fn the_first_pod_opens_behind_the_locked_doors() {
        use NestState::*;
        let mut t = with_pods();
        t.run(1, &[]);
        assert!(matches!(t.g.phase, Phase::Countdown(..)));
        assert!(matches!(state(&t, 0, 0), Growing(0..=20)));
        assert_eq!((state(&t, 0, 1), state(&t, 0, 2)), (Waiting, Waiting));
        let seat = super::super::middle(t.g.layout().unwrap().pods[0][0].seat);
        assert_eq!(place(&t.w, 0), seat);
        assert_eq!(t.w.players[0].ship.direction(), 20);
        assert!(t.w.duty(0).unwrap().hold.is_some());
        // Out and free while the hive is still shut.
        t.run(FIRST_COUNTDOWN - POD_EARLY - 30, &[]);
        assert!(matches!(state(&t, 0, 0), Opening(_)));
        t.run(40, &[]);
        assert_eq!(state(&t, 0, 0), Open);
        assert!(t.w.duty(0).unwrap().hold.is_none());
        assert_eq!(t.w.map.doors_closed, 0xFF);
        // A worker never sits in one.
        assert_ne!(place(&t.w, 2), seat);
    }

    #[test]
    fn a_dead_queen_comes_out_of_her_next_pod_and_watches_it() {
        use NestState::*;
        let mut t = with_pods();
        t.run(FIRST_COUNTDOWN + 5, &[]);
        assert!(matches!(t.g.phase, Phase::Playing(_)));
        for life in 1..3 {
            let seat = super::super::middle(t.g.layout().unwrap().pods[1][life].seat);
            t.w.kill(1, 0);
            t.run(5, &[]);
            assert_eq!(t.g.waits_at(&t.w, 1), None, "her explosion first");
            assert_eq!(state(&t, 1, life - 1), Open);
            assert!(matches!(state(&t, 1, life), Growing(_)));
            t.run(100, &[]);
            assert_eq!(t.g.waits_at(&t.w, 1), Some(seat));
            assert_eq!(t.g.waits_at(&t.w, 0), None);
            let left = t.w.players[1].enter_delay;
            t.run(left - 20, &[]);
            assert!(matches!(state(&t, 1, life), Opening(500..)));
            t.run(22, &[]);
            assert!(alive(&t.w, 1));
            assert_eq!(state(&t, 1, life), Open);
            assert_eq!(t.g.waits_at(&t.w, 1), None);
            assert_eq!(place(&t.w, 1), seat);
            assert_eq!(t.w.players[1].ship.direction(), 20);
            t.w.duty_mut(1).unwrap().protected = false;
        }
        // The third death is the last.
        t.w.kill(1, 0);
        t.run(3, &[]);
        assert_eq!(t.g.rounds, [1, 0]);
        t.run(RESULT + 5, &[]);
        assert!(matches!(state(&t, 1, 0), Growing(_)));
        assert_eq!(state(&t, 1, 1), Waiting);
    }

    #[test]
    fn a_map_without_pods_plays_as_before() {
        let mut t = begin();
        t.go();
        assert!(t.g.view().nests.iter().all(Vec::is_empty));
        t.w.kill(0, 1);
        t.run(100, &[]);
        assert_eq!(t.g.waits_at(&t.w, 0), None);
    }

    #[test]
    fn a_seat_is_taken_left_and_never_shared() {
        let mut t = begin();
        t.type_(0, ".startkw").unwrap();
        t.run(1, &[]);
        t.type_(0, ".kwpick 0 0");
        assert_eq!(t.g.view().seats[0][0], Some(0));
        // Somebody else's seat stays his.
        assert!(t.type_(2, ".kwpick 0 0").unwrap().contains("P0 has that"));
        assert_eq!(t.g.view().seats[0][0], Some(0));
        // Another seat gives up the first, also on the other team.
        t.type_(0, ".kwpick 1 3");
        assert_eq!(t.g.view().seats[0][0], None);
        assert_eq!(t.g.view().seats[1][3], Some(0));
        assert_eq!(t.w.players[0].frequency, 1);
        // Clicked again: left. Nonsense does nothing.
        t.type_(0, ".kwpick 1 3");
        t.type_(0, ".kwpick 7 99");
        assert!(t.g.view().seats.iter().flatten().all(Option::is_none));
    }

    #[test]
    fn who_does_not_pick_gets_a_place_and_each_team_a_queen() {
        let mut t = begin();
        t.type_(0, ".startkw").unwrap();
        t.run(1, &[]);
        t.type_(0, ".kwpick 0 2");
        t.run(CHOOSE + 5, &[]);
        assert!(matches!(t.g.phase, Phase::Confirmed(_)));
        t.run(CONFIRMED + 1000, &[]);
        let v = t.g.view();
        for seats in &v.seats {
            assert!(seats[0].is_some());
            assert_eq!(seats.iter().flatten().count(), 2);
        }
        let queens = (0..4).filter(|&id| t.kind(id) == QUEEN).count();
        assert_eq!(queens, 2);
    }

    #[test]
    fn a_workers_afterburner_is_for_turning() {
        let mut t = begin();
        t.go();
        assert!(!t.w.duty(0).unwrap().tight);
        assert!(t.w.duty(2).unwrap().tight);
    }

    #[test]
    fn a_match_everybody_left_ends() {
        let mut t = begin();
        t.go();
        for id in 0..4 {
            t.w.spectate(id, true);
        }
        t.run(ABANDONED - 10, &[]);
        assert!(matches!(t.g.phase, Phase::Playing(_)));
        t.run(20, &[]);
        assert_eq!(t.g.phase, Phase::Idle);
        assert!(t.said("Nobody is left"));
        // Also behind closed doors.
        let mut t = begin();
        t.type_(0, ".startkw").unwrap();
        t.run(1, &[]);
        t.pick_all();
        t.run(500, &[]);
        assert_eq!(t.w.map.doors_closed, 0xFF);
        for id in 0..4 {
            t.w.spectate(id, true);
        }
        t.run(ABANDONED + 10, &[]);
        assert_eq!((t.g.phase, t.w.map.doors_closed), (Phase::Idle, 0));
    }

    #[test]
    fn who_changes_team_watches_and_a_bot_starts_in_its_hive() {
        let mut t = begin();
        t.go();
        t.w.change_frequency(2, 1);
        let new = t.w.add_player(WORKER, 0);
        t.g.bots = vec![new];
        t.run(300, &[]);
        assert!(t.w.players[2].spectating);
        let l = t.g.layout().unwrap().clone();
        assert!(has(&l.bases[0], tile_of(place(&t.w, new))));
    }

    #[test]
    fn a_new_queen_is_a_bot_first_then_a_worker_and_has_no_shield() {
        for bots in [vec![], vec![4]] {
            let mut t = begin_with(
                WaspRules::default(),
                &[QUEEN, QUEEN, WORKER, WORKER, WORKER, WORKER],
            );
            t.g.bots = bots.clone();
            t.go();
            for id in [2, 4] {
                t.w.duty_mut(id).unwrap().shield = 4;
            }
            if bots.is_empty() {
                t.g.roles[4] = Role::Warrior(Upgrade::Mace);
            }
            t.w.remove_player(0);
            t.run(2, &[]);
            let queen = if bots.is_empty() { 2 } else { 4 };
            assert_eq!(t.kind(queen), QUEEN);
            assert_eq!(t.w.duty(queen).unwrap().shield, 0);
        }
    }

    #[test]
    fn nobody_waits_for_the_practice_enemy_to_pick() {
        let mut t = begin_with(WaspRules::default(), &[WORKER]);
        t.go();
        t.type_(0, ".kw enemy").unwrap();
        t.run(400, &[]);
        t.g.phase = Phase::Idle;
        t.type_(0, ".startkw").unwrap();
        t.run(2, &[]);
        t.type_(0, ".kwpick 0 1");
        t.run(2, &[]);
        assert!(matches!(t.g.phase, Phase::Confirmed(_)));
    }

    #[test]
    fn who_watches_comes_in_with_his_pick() {
        let mut t = begin();
        t.w.spectate(2, true);
        t.type_(0, ".startkw").unwrap();
        t.run(1, &[]);
        assert_eq!(t.type_(2, ".kwpick 1 2"), None);
        t.run(3, &[]);
        let p = &t.w.players[2];
        assert!(!p.spectating && p.frequency == 1);
        assert_eq!(t.g.seats[1][2], Some(2));
    }

    #[test]
    fn startkw_begins_after_ten_seconds() {
        let mut t = begin();
        assert!(t.type_(0, ".startkwx").is_none());
        assert!(t.type_(0, " .StartKW ").unwrap().starts_with("P0 started"));
        assert_eq!(
            t.type_(0, ".startkw").unwrap(),
            "A match is already running."
        );
        // Everybody picks; the roster shows; then ten seconds in the hive.
        t.run(1, &[]);
        t.pick_all();
        t.run(1, &[]);
        assert_eq!(t.g.phase, Phase::Confirmed(CONFIRMED));
        t.run(350, &[]);
        assert_eq!(t.g.phase, Phase::Countdown(1000, true));
        assert_eq!(t.w.map.doors_closed, 0xFF);
        t.run(999, &[]);
        assert_eq!(t.g.phase, Phase::Countdown(1, true));
        assert_eq!(t.w.map.doors_closed, 0xFF);
        let counts: Vec<u32> = t
            .out
            .iter()
            .filter_map(|o| match o {
                Out::DuelCountdown { seconds, .. } => Some(*seconds),
                _ => None,
            })
            .collect();
        assert_eq!(counts, (1..=10).rev().collect::<Vec<_>>());
        t.run(1, &[]);
        assert_eq!(t.g.phase, Phase::Playing(0));
        assert_eq!(t.w.map.doors_closed, 0);
        // Everybody at home, in the ship that goes with him, safe there.
        for id in 0..4u16 {
            let l = t.g.layout().unwrap();
            assert!(has(&l.bases[id as usize % 2], tile_of(place(&t.w, id))));
            assert_eq!(t.kind(id), if id < 2 { QUEEN } else { WORKER });
            assert!(t.w.duty(id).unwrap().protected);
        }
    }

    #[test]
    fn one_team_alone_may_start_and_a_bad_map_may_not() {
        let mut t = begin_with(WaspRules::default(), &[WORKER]);
        t.go();
        assert_eq!(t.g.queen, [None, None]);
        let mut t = begin();
        t.g = Wasp::new(WaspRules::default(), &TileMap::empty());
        assert_eq!(
            t.type_(0, ".startkw").unwrap(),
            "This map isn't ready for Killer Wasp."
        );
        t.run(10, &[]);
    }

    #[test]
    fn three_queen_deaths_win() {
        let mut t = begin();
        t.go();
        for left in [2, 1] {
            t.w.kill(1, 0);
            t.run(1, &[]);
            assert_eq!(t.g.lives, [3, left]);
            assert!(t.said("Blue's queen is down!"));
            let wait = t.w.arena.enter_delay as u32 + 80;
            t.run(wait, &[]);
            assert!(alive(&t.w, 1));
            assert_eq!(t.kind(1), QUEEN);
        }
        t.w.kill(1, 0);
        t.run(1, &[]);
        assert!(t.said("Orange killed the queen three times and wins the round. 1 - 0"));
        assert!(t.out.contains(&Out::RoundWon { team: 0 }));
        // A worker's death costs nothing.
        t.run(900, &[]);
        t.w.kill(3, 0);
        t.run(1, &[]);
        assert_eq!(t.g.lives, [3, 3]);
    }

    #[test]
    fn all_bays_full_win_and_the_finish_line_wins() {
        let mut t = begin();
        t.go();
        t.g.cargo.filled[1] = vec![true; 12];
        t.run(1, &[]);
        assert!(t.said("Blue filled all cargo bays"));
        let mut t = begin();
        t.go();
        let l = t.g.layout().unwrap().clone();
        t.g.freighter.along = HALF_LONG + 500;
        let h = t.g.freighter.dock_place(&l.track, 0);
        let s = &mut t.w.players[2].ship;
        (s.x, s.y) = (h.x, h.y);
        t.run(20, &[]);
        assert!(t.said("Orange brought the freighter home"), "{:?}", t.out);
    }

    #[test]
    fn at_once_military_then_cargo_then_freighter() {
        let mut t = begin();
        t.go();
        t.g.lives = [3, 1];
        t.g.cargo.filled[1] = vec![true; 12];
        t.w.kill(1, 0);
        t.run(1, &[]);
        assert_eq!(t.g.rounds, [1, 0]);
        let mut t = begin();
        t.go();
        t.g.lives = [1, 1];
        t.w.kill(1, 0);
        t.w.kill(0, 1);
        t.run(1, &[]);
        assert_eq!(t.g.rounds, [0, 0]);
        assert!(t.said("Both queens are gone"));
        assert!(matches!(t.g.phase, Phase::Between(_)));
    }

    #[test]
    fn between_matches_everybody_is_a_worker() {
        let mut t = begin();
        t.run(3, &[]);
        assert!((0..4).all(|id| t.kind(id) == WORKER));
        // Whatever he takes.
        t.w.change_ship(0, QUEEN);
        t.w.change_ship(1, ShipKind::Shark);
        t.run(3, &[]);
        assert!((0..4).all(|id| t.kind(id) == WORKER) && t.g.queen == [None, None]);
        // Nobody wants to be queen: the match appoints one.
        t.type_(0, ".startkw").unwrap();
        t.run(1, &[]);
        t.type_(0, ".kwpick 0 1");
        t.run(CHOOSE + CONFIRMED + FIRST_COUNTDOWN + 10, &[]);
        let q = t.g.queen[0].unwrap();
        assert_eq!(t.kind(q), QUEEN);
        // Over: workers again.
        let mut out = Vec::new();
        t.g.abandon(&mut t.w, &mut out);
        t.run(2, &[]);
        assert_eq!(t.kind(q), WORKER);
    }

    /// Three on each team, the last ones bots, in a round.
    fn with_bots() -> Test {
        let mut t = begin_with(
            WaspRules {
                team_size: 3,
                ..WaspRules::default()
            },
            &[QUEEN, QUEEN, WORKER, WORKER, WORKER, WORKER],
        );
        t.g.bots = vec![1, 4, 5];
        t.go();
        assert!(t.g.seats.iter().flatten().all(Option::is_some));
        t
    }

    /// Somebody comes into the arena.
    fn comer(t: &mut Test, f: u16) -> u16 {
        let id = t.w.add_player(ShipKind::Shark, f);
        t.run(3, &[]);
        id
    }

    #[test]
    fn who_comes_into_a_match_watches() {
        let mut t = with_bots();
        let id = comer(&mut t, 0);
        assert!(t.w.players[id as usize].spectating && !t.g.seated(id));
        // And no bot makes room for him.
        assert_eq!(t.g.too_many(&t.w), None);
        // A free place isn't his either before he joins.
        t.w.remove_player(4);
        t.run(2, &[]);
        assert!(t.w.players[id as usize].spectating);
        let free = t.g.seats[0].iter().position(Option::is_none).unwrap();
        t.g.command(&mut t.w, id, &format!(".kwjoin 0 {free}"), &name);
        t.run(3, &[]);
        assert_eq!(t.g.seats[0][free], Some(id));
        assert!(!t.w.players[id as usize].spectating && t.kind(id) == WORKER);
        assert_eq!(t.w.players[id as usize].frequency, 0);
    }

    /// Whoever's place it is, whatever that bot is doing.
    #[test]
    fn a_bots_place_is_his_at_once() {
        for (queen, armed, dead) in [
            (false, false, false),
            (false, true, false),
            (false, false, true),
            (true, false, false),
            (true, false, true),
        ] {
            let mut t = with_bots();
            let id = comer(&mut t, 0);
            let bot = if queen { 1 } else { 5 };
            if armed {
                t.g.roles[5] = Role::Warrior(Upgrade::Mace);
            }
            if dead {
                t.w.kill(bot as usize, 0);
                t.run(20, &[]);
            }
            let lives = t.g.lives;
            let seat = t.g.seats[1].iter().position(|s| *s == Some(bot)).unwrap();
            let out =
                t.g.command(&mut t.w, id, &format!(".kwjoin 1 {seat}"), &name);
            assert!(matches!(out.unwrap()[..], [Out::Message { .. }]));
            // The bot is the one to go.
            assert_eq!(t.g.too_many(&t.w), Some(bot));
            t.w.remove_player(bot);
            t.g.bots.retain(|b| *b != bot);
            t.run(3, &[]);
            assert!(alive(&t.w, id), "in play at once");
            assert_eq!(t.g.too_many(&t.w), None);
            assert_eq!(t.w.players[id as usize].frequency, 1);
            assert_eq!(t.g.seats[1][seat], Some(id));
            assert_eq!(t.kind(id), if queen { QUEEN } else { WORKER });
            assert_eq!((t.g.queen[1] == Some(id), t.g.lives), (queen, lives));
            assert!(t.w.duty(id).unwrap().protected);
            let l = t.g.layout().unwrap();
            assert!(has(&l.bases[1], tile_of(place(&t.w, id))), "in his hive");
        }
    }

    #[test]
    fn a_queen_who_takes_over_starts_outside_the_first_pod() {
        for lost in 0..2 {
            let mut t = with_pods();
            t.run(FIRST_COUNTDOWN + 5, &[]);
            assert!(t.g.playing());
            t.g.bots = vec![1];
            t.g.lives[1] -= lost;
            let id = comer(&mut t, 0);
            t.g.command(&mut t.w, id, ".kwjoin 1 0", &name).unwrap();
            t.w.remove_player(1);
            t.g.bots.clear();
            t.run(3, &[]);
            let (x, y) = t.g.layout().unwrap().pods[1][0].seat;
            let at = tile_of(place(&t.w, id));
            assert!(
                at.0 == x && (y + 5..y + 12).contains(&at.1),
                "{at:?} {x} {y}"
            );
            assert_eq!(t.kind(id), QUEEN);
            // After a death she comes out of the next pod, as ever.
            t.w.kill(id as usize, 0);
            t.run(t.w.arena.enter_delay as u32 + 80, &[]);
            assert_eq!(tile_of(place(&t.w, id)), t.g.nest_seat(1).unwrap());
        }
    }

    #[test]
    fn between_rounds_he_lines_up_with_the_others() {
        let mut t = with_bots();
        let id = comer(&mut t, 0);
        let mut out = Vec::new();
        t.g.win(&mut t.w, 0, "won", &mut out);
        t.g.command(&mut t.w, id, ".kwjoin 1 0", &name).unwrap();
        t.w.remove_player(1);
        t.run(2, &[]);
        assert_eq!((t.g.seats[1][0], t.g.queen[1]), (Some(id), Some(id)));
        t.run(RESULT + NEXT_COUNTDOWN + 5, &[]);
        assert!(t.g.playing() && t.kind(id) == QUEEN && alive(&t.w, id));
    }

    #[test]
    fn what_can_not_be_joined() {
        let mut t = with_bots();
        let a = comer(&mut t, 0);
        let ask = |t: &mut Test, id, c: &str| {
            let out = t.g.command(&mut t.w, id, c, &name).unwrap();
            match out.first() {
                Some(Out::Private { player, text }) if *player == id => text.clone(),
                o => panic!("{o:?}"),
            }
        };
        // A person's place, one by somebody who flies, one that isn't there.
        let of = |t: &Test, who| t.g.seats[0].iter().position(|s| *s == Some(who)).unwrap();
        let taken = format!(".kwjoin 0 {}", of(&t, 0));
        assert!(ask(&mut t, a, &taken).contains("has that place"));
        assert!(ask(&mut t, 0, ".kwjoin 1 0").contains("a role already"));
        assert_eq!(t.g.command(&mut t.w, a, ".kwjoin 9 9", &name), Some(vec![]));
        t.g.phase = Phase::Idle;
        assert!(ask(&mut t, a, ".kwjoin 1 0").contains("No match is on"));
    }

    #[test]
    fn in_a_round_nobody_changes_role() {
        let mut t = begin();
        t.go();
        t.w.change_ship(2, QUEEN);
        t.run(3, &[]);
        assert_eq!(t.kind(2), WORKER);
        // The queen leaves: another takes over, the lives stay.
        t.g.lives[0] = 2;
        t.w.remove_player(0);
        let id = t.w.add_player(WORKER, 0);
        assert_eq!(id, 0);
        t.g.bots = vec![id];
        t.run(3, &[]);
        assert!(t.said("Orange has a new queen."));
        assert_eq!(t.g.lives[0], 2);
        assert_eq!(t.kind(t.g.queen[0].unwrap()), QUEEN);
    }

    #[test]
    fn the_dead_come_back_in_their_base_as_workers() {
        let mut t = begin();
        t.go();
        assert_eq!(t.type_(2, ".kw sword").unwrap(), "You have the sword now.");
        t.type_(2, ".kw speed");
        t.type_(2, ".kw shield");
        assert_eq!(t.kind(2), ShipKind::Warbird);
        t.w.kill(2, 1);
        let wait = t.w.arena.enter_delay as u32 + 80;
        t.run(wait, &[]);
        assert!(alive(&t.w, 2));
        assert_eq!((t.kind(2), t.g.gear[2]), (WORKER, Gear::default()));
        assert_eq!(t.w.duty(2).unwrap().shield, 0);
        // Safe at home, not outside, and not for ever.
        assert!(t.w.duty(2).unwrap().protected);
        put(&mut t.w, 2, (50, 100));
        t.run(1, &[]);
        assert!(!t.w.duty(2).unwrap().protected);
        t.w.kill(2, 1);
        t.run(wait + 500, &[]);
        assert!(alive(&t.w, 2) && !t.w.duty(2).unwrap().protected);
    }

    #[test]
    fn a_new_round_starts_clean() {
        let mut t = begin();
        t.go();
        // One docked, one in a station, one dead, a dash on.
        let l = t.g.layout().unwrap().clone();
        let h = t.g.freighter.dock_place(&l.track, 0);
        let s = &mut t.w.players[2].ship;
        (s.x, s.y) = (h.x, h.y);
        t.type_(3, ".kw claim");
        t.type_(3, ".kw pod");
        put(&mut t.w, 3, tile_of(station_centre(&l.stations[0])));
        t.run(5, &[0]);
        assert!(t.g.freighter.dock[0].is_some() && t.g.stations.inside[0].is_some());
        t.w.kill(1, 0);
        t.g.lives[1] = 1;
        t.run(1, &[]);
        assert_eq!(t.g.rounds, [1, 0]);
        for id in 0..4 {
            let d = t.w.duty(id).unwrap();
            assert!(d.hold.is_none() && d.strike.is_none());
        }
        t.run(300 + 500, &[]);
        assert_eq!(t.g.phase, Phase::Playing(0));
        let v = t.g.view();
        assert_eq!((v.lives, v.pods.len()), ([3, 3], 48));
        assert_eq!(v.freighter.unwrap().along, 500);
        assert!(v
            .stations
            .iter()
            .all(|s| s.owner.is_none() && s.inside.is_none()));
        assert_eq!(v.filled[0], vec![false; 12]);
    }

    #[test]
    fn three_rounds_win_the_match_then_idle() {
        let mut t = begin();
        t.go();
        for n in 1..=3 {
            t.g.cargo.filled[1] = vec![true; 12];
            t.run(1, &[]);
            assert_eq!(t.g.rounds, [0, n]);
            if n < 3 {
                t.run(800, &[]);
            }
        }
        assert_eq!(t.g.phase, Phase::Idle);
        assert!(t.out.contains(&Out::MatchWon { team: 1 }));
        assert!(t.type_(0, ".startkw").unwrap().contains("started"));
        assert_eq!(t.g.rounds, [0, 0]);
    }

    #[test]
    fn weapons_fire_at_their_own_rate() {
        // How many attacks in 1,000 ticks with the key held.
        let count = |words: &[&str]| {
            let mut t = begin_with(WaspRules::default(), &[WORKER]);
            t.go();
            for w in words {
                t.type_(0, &format!(".kw {w}")).unwrap();
            }
            let (mut n, mut before) = (0, false);
            for _ in 0..1000 {
                t.run(1, &[0]);
                let s = t.w.duty(0).unwrap().strike.as_ref().map(|s| s.age);
                n += usize::from(s == Some(0) && !before);
                before = s == Some(0);
            }
            n
        };
        assert_eq!(count(&["laser"]), 3);
        assert_eq!(count(&["speed", "laser"]), 4);
        assert_eq!(count(&["sword"]), 25);
        assert_eq!(count(&["speed", "sword"]), 34);
        assert_eq!(count(&["mace"]), 17);
        // A dash of 30 and a pause of 30, over and over.
        assert_eq!(count(&["queen"]), 17);
        assert_eq!(count(&["worker"]), 0);
    }

    #[test]
    fn molasses_slows_whoever_is_in_it() {
        let mut t = begin_with(WaspRules::default(), &[WORKER]);
        t.go();
        put(&mut t.w, 0, (42, 72));
        t.run(1, &[]);
        assert_eq!(t.w.duty(0).unwrap().thick, 35);
        put(&mut t.w, 0, (42, 78));
        t.run(1, &[]);
        assert_eq!(t.w.duty(0).unwrap().thick, 0);
    }

    #[test]
    fn a_dash_that_kills_is_followed_by_another_at_once() {
        for reward in [0, 1] {
            let rules = WaspRules {
                dash_reward: reward,
                ..Default::default()
            };
            let mut t = begin_with(rules, &[WORKER, WORKER]);
            t.go();
            t.type_(0, ".kw queen").unwrap();
            // Two enemies one after the other, ten tiles apart.
            t.type_(0, ".kw enemy").unwrap();
            put(&mut t.w, 0, (50, 100));
            t.w.players[0].ship.rotation = 10_000;
            t.run(4, &[]);
            let foe = t.g.dummy.unwrap();
            put(&mut t.w, foe, (54, 100));
            // Held down: the next one comes as soon as it may.
            let mut starts = Vec::new();
            for n in 0..130 {
                t.run(1, &[0]);
                if t.w
                    .duty(0)
                    .unwrap()
                    .strike
                    .as_ref()
                    .is_some_and(|s| s.age == 0)
                {
                    starts.push(n);
                }
            }
            assert!(t.w.players[foe as usize].is_dead());
            let gaps: Vec<i32> = starts.windows(2).map(|w| w[1] - w[0]).collect();
            // The kill's gap is a dash long; after a miss there is the pause.
            assert!((60..=61).contains(&gaps[1]), "{gaps:?}");
            let first = if reward > 0 { 30..=31 } else { 60..=61 };
            assert!(first.contains(&gaps[0]), "{gaps:?}");
        }
    }

    #[test]
    fn a_rest_forgets_the_dashes_before_it() {
        let rules = WaspRules {
            dashes: 3,
            dash_pause: 5,
            dash_rest: 90,
            ..Default::default()
        };
        let mut t = begin_with(rules, &[WORKER]);
        t.go();
        t.type_(0, ".kw queen").unwrap();
        for _ in 0..3 {
            // Two dashes with a break after them never need the long rest.
            for _ in 0..2 {
                t.run(1, &[0]);
                assert!(t.w.duty(0).unwrap().strike.is_some());
                t.run(36, &[]);
            }
            t.run(120, &[]);
        }
    }

    #[test]
    fn practising_alone() {
        let mut t = begin_with(WaspRules::default(), &[WORKER]);
        assert!(t
            .type_(0, ".kw sword")
            .unwrap()
            .starts_with("Type .startkw"));
        t.go();
        assert!(t.type_(0, ".kw").unwrap().starts_with("To try things"));
        assert!(t
            .type_(0, ".kw banana")
            .unwrap()
            .starts_with("To try things"));
        t.type_(0, ".kw pod");
        t.run(1, &[]);
        assert!(t.g.view().pods.contains(&PodView::Carried(0)));
        t.type_(0, ".kw claim");
        assert!(t.g.view().stations.iter().all(|s| s.owner == Some(0)));
        // Thrown to a friend.
        put(&mut t.w, 0, (50, 100));
        t.w.players[0].ship.rotation = 0;
        t.type_(0, ".kw friend");
        t.run(4, &[]);
        assert_eq!(t.kind(0), WORKER);
        let friend = t.g.dummy.unwrap();
        t.run(1, &[0]);
        t.run(60, &[]);
        assert!(t.g.view().pods.contains(&PodView::Carried(friend)));
        t.type_(0, ".kw clear");
        t.run(2, &[]);
        // An enemy in front, killed with the sword.
        put(&mut t.w, 0, (50, 100));
        t.run(1, &[]);
        t.type_(0, ".kw enemy");
        t.run(4, &[]);
        let id = t.g.dummy.unwrap();
        let far = (place(&t.w, 0).1 - place(&t.w, id).1) / 1000;
        assert!((79..=81).contains(&far), "{far}");
        t.type_(0, ".kw sword");
        put(&mut t.w, id, (50, 97));
        t.run(45, &[0]);
        assert!(t.w.players[id as usize].is_dead());
        t.type_(0, ".kw clear");
        t.run(2, &[]);
        assert!(t.w.players[id as usize].left);
        // Blocked by him.
        t.type_(0, ".kw worker");
        let l = t.g.layout().unwrap().clone();
        let h = t.g.freighter.dock_place(&l.track, 0);
        let s = &mut t.w.players[0].ship;
        (s.x, s.y, s.vx, s.vy) = (h.x, h.y, 0, 0);
        t.run(5, &[]);
        t.type_(0, ".kw block");
        t.run(10, &[]);
        assert!(
            t.g.view().freighter.unwrap().heat[1] > 0,
            "{:?}",
            t.g.freighter
        );
        t.run(460, &[]);
        assert!(t.said("blocks the freighter"));
        // Not in a zone with others.
        t.w.role = Computer::Host;
        assert!(t.type_(0, ".kw sword").is_none());
    }

    #[test]
    fn a_time_limit_decides_by_what_was_done() {
        let r = WaspRules {
            time_limit: 2,
            ..Default::default()
        };
        let mut t = begin_with(r, &[QUEEN, QUEEN]);
        t.go();
        t.g.cargo.filled[1][3] = true;
        t.run(200, &[]);
        assert!(t.said("Blue was ahead when time ran out"));
        t.run(800 + 200, &[]);
        assert!(t.said("Time is up: nobody wins the round."));
    }

    #[test]
    fn the_same_keys_give_the_same_match() {
        let play = || {
            let mut t = begin();
            t.go();
            for n in 0..15_000u32 {
                let input: Vec<sim::ship::Input> = (0..4u32)
                    .map(|i| sim::ship::Input {
                        forward: (n / 40 + i) % 5 != 0,
                        left: (n / 60 + i * 7) % 3 == 0,
                        right: (n / 90 + i) % 4 == 0,
                        bullet: (n / 20 + i) % 3 == 0,
                        ..sim::ship::Input::NONE
                    })
                    .collect();
                t.w.step(&input);
                t.out.extend(t.g.tick(&mut t.w, &name));
            }
            (t.g.view(), t.w.players, t.out)
        };
        let (a, b) = (play(), play());
        assert_eq!(a.0, b.0);
        assert!(a == b);
        // And something happened.
        assert!(a.0.pods.len() < 48 || a.0.stations.iter().any(|s| s.owner.is_some()));
    }
}
