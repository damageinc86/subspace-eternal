//! Team versus (owner, 2026-12-30): two teams, a few lives each, items
//! that don't come back before the next life, and substitutes. The rules
//! are those of Gigamon's public 4 v 4, read there and written anew.
//! Bots take the seats nobody sits in.
//!
//! A **seat** has the lives, the ship and the items; pilots come and go.
//! This module never makes a bot: it says which seats want one
//! ([`Versus::bot_seats`]) and is told who came ([`Versus::bot_came`]).

use crate::baseduel::GraphicSlot;
use crate::matchmaking::{Groups, Queue};
use crate::rating::{self, Rating};
use crate::turf::{Out, SOUND_GOAL, SOUND_VICTORY_BELL};
use crate::versus_stats::Recorder;
use crate::wire::{Reader, Writer};
use sim::map::TileMap;
use sim::rng::VieRng;
use sim::settings::{ArenaSettings, ShipKind};
use sim::ship::ENERGY_UNITS;
use sim::world::{Event, World};

/// Over a network, a ship is looked at so long after it was put in its place.
const LOOK: u32 = 60;
/// Of what one computer tells the others; no other mode begins so.
pub const VERSION: u8 = 101;
/// How long the result shows before everybody flies freely again (ticks).
const RESULT_TIME: u32 = 500;

/// The rules; times in seconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersusRules {
    /// Pilots in each team.
    pub size: u32,
    pub lives: u32,
    /// 0: no limit.
    pub time_limit: u32,
    /// 0: a draw when the time is up.
    pub overtime: u32,
    /// Points a team must be ahead when the time is up.
    pub ahead: u32,
    /// To turn or fire before a match begins.
    pub ready: u32,
    pub countdown: u32,
    /// Between a death and the look at who has won.
    pub result_delay: u32,
    /// To come back before a seat is open to others.
    pub come_back: u32,
    /// Leaving so often, one can't come back.
    pub outs: u32,
    /// Who leaves before a match begins, or isn't ready in time, can't wait
    /// for the next one so long (over a network).
    pub left_wait: u32,
    pub late_wait: u32,
    pub change_time: u32,
    pub changes: u32,
    /// Whether bots take empty seats, and how long the first one waits
    /// for people.
    pub bots: bool,
    pub bots_after: u32,
}

impl Default for VersusRules {
    fn default() -> Self {
        VersusRules {
            size: 4,
            lives: 3,
            time_limit: 1800,
            overtime: 300,
            ahead: 2,
            ready: 15,
            countdown: 5,
            result_delay: 2,
            come_back: 30,
            outs: 3,
            left_wait: 300,
            late_wait: 180,
            change_time: 60,
            changes: 2,
            bots: true,
            bots_after: 20,
        }
    }
}

impl VersusRules {
    /// A line of a mode file, `None` if it isn't one of these.
    pub fn set(&mut self, key: &str, value: &str) -> Option<Result<(), String>> {
        if key == "bots" {
            return Some(match &value.to_ascii_lowercase()[..] {
                "yes" => {
                    self.bots = true;
                    Ok(())
                }
                "no" => {
                    self.bots = false;
                    Ok(())
                }
                _ => Err("bots must be yes or no".into()),
            });
        }
        let day = 86_400;
        let (field, least, most) = match key {
            "pilots per team" => (&mut self.size, 1, 8),
            "lives" => (&mut self.lives, 1, 99),
            "time limit" => (&mut self.time_limit, 0, day),
            "overtime" => (&mut self.overtime, 0, day),
            "points ahead" => (&mut self.ahead, 1, 99),
            "ready time" => (&mut self.ready, 1, 600),
            "countdown" => (&mut self.countdown, 0, 60),
            "result delay" => (&mut self.result_delay, 0, 60),
            "time to come back" => (&mut self.come_back, 0, 600),
            "times out" => (&mut self.outs, 1, 99),
            "wait after leaving" => (&mut self.left_wait, 0, day),
            "wait after being late" => (&mut self.late_wait, 0, day),
            "ship change time" => (&mut self.change_time, 0, 600),
            "ship changes" => (&mut self.changes, 0, 99),
            "bots after" => (&mut self.bots_after, 0, 600),
            _ => return None,
        };
        Some(match value.parse::<u32>() {
            Ok(v) if (least..=most).contains(&v) => {
                *field = v;
                Ok(())
            }
            _ => Err(format!(
                "{key} must be a whole number from {least} to {most}"
            )),
        })
    }
}

/// "12:41" of ticks.
pub fn clock(ticks: u32) -> String {
    format!("{}:{:02}", ticks / 6000, ticks / 100 % 60)
}

/// Repels, bursts, decoys, thors, bricks, rockets, portals.
type Items = [u8; 7];

fn items(w: &World, id: u16) -> Items {
    let s = &w.players[id as usize].ship;
    [
        s.repels, s.bursts, s.decoys, s.thors, s.bricks, s.rockets, s.portals,
    ]
}

/// No more of each than this.
pub fn limit_items(w: &mut World, id: u16, most: &Items) {
    let s = &mut w.players[id as usize].ship;
    let all = [
        &mut s.repels,
        &mut s.bursts,
        &mut s.decoys,
        &mut s.thors,
        &mut s.bricks,
        &mut s.rockets,
        &mut s.portals,
    ];
    for (has, most) in all.into_iter().zip(most) {
        *has = (*has).min(*most);
    }
}

fn rating_of(all: &[(u16, Rating)], id: u16) -> Rating {
    let known = all.iter().find(|r| r.0 == id);
    known.map_or_else(Rating::default, |r| r.1)
}

fn alive(w: &World, id: u16) -> bool {
    (w.players.get(id as usize))
        .is_some_and(|p| p.in_game && !p.left && !p.spectating && !p.is_dead())
}

fn here(w: &World, id: u16) -> bool {
    w.players.get(id as usize).is_some_and(|p| !p.left)
}

fn full_energy(w: &World, id: u16) -> bool {
    let p = &w.players[id as usize];
    // (Of a ship flown elsewhere only its energy is told.)
    let full = match p.remote {
        Some(_) => u32::from(w.ships[p.kind.index()].initial_energy) * ENERGY_UNITS,
        None => p.ship.max_energy,
    };
    alive(w, id) && p.ship.energy >= full
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    /// Left, by the clock at that time.
    Nobody(u32),
    Person(u16),
    /// A bot, once it is in.
    Bot(Option<u16>),
}

#[derive(Clone, Debug)]
struct Seat {
    team: u16,
    holder: Holder,
    /// Whose seat it is besides: he may take it back, also when he left the
    /// arena and is back (`None` until then).
    owner: Option<u16>,
    owner_name: String,
    lives: u32,
    ship: ShipKind,
    /// What is left of this life's items; `None`: all of them.
    items: Option<Items>,
    /// What the ship may have when it appears next; `None`: a full set.
    limit: Option<Items>,
    /// Whoever sits here came in the middle of this life.
    sat: bool,
    /// Times its owner left it.
    outs: u32,
    /// He asked to be replaced, at that time.
    asked: Option<u32>,
    /// Who waits to sit down here.
    next: Option<u16>,
    /// To the start spot as soon as the ship is there.
    place: bool,
    /// Which way he looked when the ready check began, and whether he is
    /// ready.
    looked: Option<i64>,
    /// Over a network it is looked at a moment later: his ship is moved by
    /// his own computer.
    look_in: u32,
    ready: bool,
    /// Dead until he is seen alive again.
    dead: bool,
    /// Until when he may change ship, and how often he did.
    change_until: u32,
    changes: u32,
    /// The ship he wants for his next life.
    wish: Option<ShipKind>,
    /// When a pilot without lives goes to watch.
    leaves_at: Option<u32>,
    /// It was said that it is open.
    told_open: bool,
    /// Everybody who sat here, for `?matchinfo`.
    names: Vec<String>,
}

impl Seat {
    /// Before a match; without a person it wants a bot.
    fn new(team: u16, person: Option<u16>, lives: u32, ship: ShipKind) -> Seat {
        Seat {
            team,
            holder: person.map_or(Holder::Bot(None), Holder::Person),
            owner: person,
            owner_name: String::new(),
            lives,
            ship,
            items: None,
            limit: None,
            sat: false,
            outs: 0,
            asked: None,
            next: None,
            place: true,
            looked: None,
            look_in: 0,
            ready: false,
            dead: false,
            change_until: 0,
            changes: 0,
            wish: None,
            leaves_at: None,
            told_open: false,
            names: Vec::new(),
        }
    }

    fn id(&self) -> Option<u16> {
        match self.holder {
            Holder::Person(id) | Holder::Bot(Some(id)) => Some(id),
            _ => None,
        }
    }

    fn person(&self) -> Option<u16> {
        match self.holder {
            Holder::Person(id) => Some(id),
            _ => None,
        }
    }

    fn out_of_lives(&self) -> bool {
        self.lives == 0
    }

    /// Somebody plays on here.
    fn plays(&self) -> bool {
        !self.out_of_lives() && !matches!(self.holder, Holder::Nobody(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Everybody flies as he likes.
    Free,
    /// Ticks left to get ready.
    Ready(u32),
    Countdown(u32),
    Playing,
    /// The result shows (ticks left).
    Over(u32),
}

/// A seat that wants a bot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotSeat {
    pub seat: usize,
    pub team: u16,
    /// The ship it must take; `None`: its own.
    pub ship: Option<ShipKind>,
    /// Who sits there already.
    pub id: Option<u16>,
}

/// What bots know of the match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BotView {
    /// It is on; before and after, bots wait.
    pub playing: bool,
    /// Lives by player number (0: not in it).
    pub lives: Vec<u32>,
}

/// What becomes of a pilot's wish for a ship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShipAnswer {
    /// The mode has nothing against it.
    Free,
    Refused(String),
    /// Done already.
    Done,
}

/// The match of an arena, and who waits for the next.
#[derive(Clone, Debug)]
pub struct Versus {
    pub rules: VersusRules,
    phase: Phase,
    /// Ticks since the arena began.
    now: u32,
    queue: Queue<u16>,
    groups: Groups<u16>,
    /// People's ratings, where a record book keeps them.
    ratings: Vec<(u16, Rating)>,
    /// Who must wait before he may queue, by name, and until when.
    barred: Vec<(String, u32)>,
    /// Who goes back into the queue after each match.
    again: Vec<u16>,
    seats: Vec<Seat>,
    score: [u32; 2],
    /// Ticks of the match, and when the time is up.
    ticks: u32,
    end: Option<u32>,
    overtime: bool,
    /// When to look who has won.
    look_at: Option<u32>,
    /// A team without anybody in its seats: since when.
    empty: Option<u32>,
    /// Whom the match made spectators.
    benched: Vec<u16>,
    starts: [(i64, i64); 2],
    pub stats: Recorder,
    /// Whose kill was the last.
    last_kill: Option<u16>,
    /// Who left the arena before the match began, by name.
    quit: Vec<String>,
    /// Somebody else's computer runs the match: how many wait there.
    waiting: Option<usize>,
}

type Name<'a> = &'a dyn Fn(u16) -> String;

fn all(text: String) -> Out {
    Out::Message { text, sound: None }
}

fn tell(player: u16, text: impl Into<String>) -> Out {
    Out::Private {
        player,
        text: text.into(),
    }
}

fn lives(n: u32) -> String {
    format!("{n} {}", if n == 1 { "life" } else { "lives" })
}

/// "Ann has", but "You have".
fn has(name: &str) -> &'static str {
    if name == "You" {
        "have"
    } else {
        "has"
    }
}

const WELCOME: &str =
    "Type ?next to wait for a match. Bots take empty seats. More: [Game mode details].";
/// What a command to another computer begins with; and the wish for a ship.
const TOLD: &str = ".tv ";
const SHIP: &str = "?ship ";

/// The chat lines the match answers.
pub const COMMANDS: [&str; 15] = [
    "?rating",
    "?next",
    "?group",
    "?cancelnext",
    "?cnext",
    "?return",
    "?sub",
    "?cancelsub",
    "?csub",
    "?requestsub",
    "?rsub",
    "?sc",
    "?items",
    "?matchinfo",
    "?freqinfo",
];

/// Where the two teams may start: the map's regions `tv0_1`, `tv0_2`, ...
/// and `tv1_1`, ... (their first tiles), else the teams' `[Spawn]` spots.
pub fn start_spots(map: &TileMap, arena: &ArenaSettings) -> Result<[Vec<(i64, i64)>; 2], String> {
    let mut spots = [Vec::new(), Vec::new()];
    for r in map.regions() {
        let name = r.name.to_ascii_lowercase();
        let of = ["tv0_", "tv1_"].iter().position(|p| name.starts_with(p));
        if let (Some(t), Some(s)) = (of, r.spans.first()) {
            spots[t].push((i64::from(s.x0), i64::from(s.y)));
        }
    }
    let marked = spots.iter().any(|s| !s.is_empty());
    if !marked {
        for (t, s) in arena.spawns.iter().take(2).enumerate() {
            if (s.x, s.y, s.radius) != (0, 0, 0) {
                let at = |v: i16| {
                    if v < 0 {
                        1024 + i64::from(v)
                    } else {
                        i64::from(v)
                    }
                };
                let at = (at(s.x), at(s.y));
                spots[t].push(if at == (0, 0) { (512, 512) } else { at });
            }
        }
    }
    if spots.iter().any(Vec::is_empty) {
        return Err(if marked {
            "the map marks start spots for one team only (regions tv0_1 and tv1_1 are needed)"
        } else {
            "Team versus needs a start spot for each team: map regions tv0_1 and tv1_1, or \
             Team0 and Team1 under [Spawn] in the settings file"
        }
        .into());
    }
    let fits =
        |&(x, y): &(i64, i64)| !(-1..=1).any(|a| (-1..=1).any(|b| map.is_solid(x + a, y + b)));
    for (t, s) in spots.iter_mut().enumerate() {
        s.retain(fits);
        if s.is_empty() {
            return Err(format!("the start spots of freq {t} are inside walls"));
        }
    }
    Ok(spots)
}

impl Versus {
    pub fn new(rules: VersusRules) -> Versus {
        Versus {
            rules,
            phase: Phase::Free,
            now: 0,
            queue: Queue::default(),
            groups: Groups::default(),
            ratings: Vec::new(),
            barred: Vec::new(),
            again: Vec::new(),
            seats: Vec::new(),
            score: [0, 0],
            ticks: 0,
            end: None,
            overtime: false,
            look_at: None,
            empty: None,
            benched: Vec::new(),
            starts: [(512, 512); 2],
            stats: Recorder::default(),
            last_kill: None,
            quit: Vec::new(),
            waiting: None,
        }
    }

    /// A command as it goes to the computer that runs the match.
    pub fn for_host(text: &str) -> String {
        format!("{TOLD}{}", text.trim_start_matches('?'))
    }

    /// The same for the wish to fly a ship.
    pub fn ship_wish(kind: ShipKind) -> String {
        Versus::for_host(&format!("{SHIP}{}", kind.index() + 1))
    }

    /// Whether this chat line is one of the mode's commands.
    pub fn is_command(text: &str) -> bool {
        let word = text.split_whitespace().next().unwrap_or_default();
        COMMANDS.iter().any(|c| c.eq_ignore_ascii_case(word))
    }

    fn seat_of(&self, id: u16) -> Option<usize> {
        self.seats.iter().position(|s| s.id() == Some(id))
    }

    /// The seat he left and may take back.
    fn left_seat(&self, id: u16) -> Option<usize> {
        let open = |s: &Seat| s.owner == Some(id) && s.person() != Some(id) && !s.out_of_lives();
        self.seats.iter().position(open)
    }

    /// A match is being played, or is about to begin.
    pub fn on(&self) -> bool {
        self.phase != Phase::Free
    }

    pub fn command(
        &mut self,
        world: &mut World,
        player: u16,
        text: &str,
        name: Name,
    ) -> Option<Vec<Out>> {
        // (From another computer it comes as ".tv next".)
        let text = match text.strip_prefix(TOLD) {
            Some(t) => &format!("?{}", t.trim_start())[..],
            None => text,
        };
        if let Some(n) = text.strip_prefix(SHIP) {
            let n = n.trim().parse::<usize>().ok();
            let kind = n.and_then(|n| ShipKind::ALL.get(n.wrapping_sub(1)))?;
            let (answer, mut out) = self.take_ship(world, player, *kind, name);
            if let ShipAnswer::Refused(t) = answer {
                out.push(tell(player, t));
            }
            return Some(out);
        }
        if !Self::is_command(text) {
            return None;
        }
        let mut words = text.trim().splitn(2, char::is_whitespace);
        let word = words.next().unwrap_or_default().to_ascii_lowercase();
        let arg = words.next().unwrap_or_default().trim();
        let mut out = Vec::new();
        match &word[..] {
            "?next" => self.next(world, player, arg, name, &mut out),
            "?rating" => self.tell_rating(world, player, arg, name, &mut out),
            "?group" => self.group(world, player, arg, name, &mut out),
            "?cancelnext" | "?cnext" => {
                self.again.retain(|a| *a != player);
                let had = self.queue.remove(&player);
                out.push(tell(
                    player,
                    if had {
                        "You no longer wait for a match."
                    } else {
                        "You weren't waiting for a match."
                    },
                ));
            }
            "?return" => match self.left_seat(player) {
                Some(i) => self.come_back(world, i, player, name, &mut out),
                None => out.push(tell(player, "You have no seat in this match to return to.")),
            },
            "?sub" => self.sub(world, player, arg, name, &mut out),
            "?cancelsub" | "?csub" => {
                let mut had = false;
                for s in self.seats.iter_mut().filter(|s| s.next == Some(player)) {
                    s.next = None;
                    had = true;
                }
                out.push(tell(
                    player,
                    if had {
                        "You no longer wait for a seat."
                    } else {
                        "You weren't waiting for a seat."
                    },
                ));
            }
            "?requestsub" | "?rsub" => self.request(player, name, &mut out),
            "?sc" => {
                let kind = ShipKind::ALL.iter().enumerate().find(|(i, k)| {
                    k.section_name().eq_ignore_ascii_case(arg) || arg == (i + 1).to_string()
                });
                let text = match (kind, self.seat_of(player)) {
                    (None, _) => "Which ship? ?sc and a number from 1 to 9, or its name.".into(),
                    (Some((_, k)), _) if !world.allows_ship(*k) => {
                        "That ship is not enabled in this arena's settings.".into()
                    }
                    (_, None) => "You have no seat in a match.".into(),
                    (Some((_, k)), Some(i)) => {
                        self.seats[i].wish = Some(*k);
                        format!("Your next life will be in a {}.", k.section_name())
                    }
                };
                out.push(tell(player, text));
            }
            "?items" => self.tell_items(world, player, name, &mut out),
            _ => self.tell_match(player, name, &mut out),
        }
        Some(out)
    }

    fn next(&mut self, world: &World, id: u16, arg: &str, name: Name, out: &mut Vec<Out>) {
        if matches!(arg, "-a" | "-auto") {
            let on = !self.again.contains(&id);
            self.again.retain(|a| *a != id);
            if on {
                self.again.push(id);
            }
            out.push(tell(
                id,
                if on {
                    "After each match you wait for the next one."
                } else {
                    "After a match you no longer wait for the next one."
                },
            ));
            if !on || self.queue.has(&id) || self.seat_of(id).is_some() {
                return;
            }
        }
        if self
            .seat_of(id)
            .is_some_and(|i| !self.seats[i].out_of_lives())
            && self.on()
        {
            out.push(tell(id, "You are in this match already."));
            return;
        }
        if let Err(e) = start_spots(&world.map, &world.arena) {
            out.push(tell(id, format!("No match can be played here: {e}.")));
            return;
        }
        if let Some(left) = self.must_wait(&name(id)) {
            let text = "You left a match before it began, or weren't ready in time. You can wait \
                        for the next one in";
            out.push(tell(id, format!("{text} {}.", clock(left))));
            return;
        }
        let who = match self.together(id, name) {
            Ok(who) => who,
            Err(text) => return out.push(tell(id, text)),
        };
        // (One of them may wait alone already.)
        if who.len() > 1 && self.queue.place(&who[0]).is_none() {
            for k in &who {
                self.queue.remove(k);
            }
        }
        let new = self.queue.add(&who, self.now);
        for other in who.iter().filter(|w| new && **w != id) {
            let text = format!("{} waits for a match with your group.", name(id));
            out.push(tell(*other, text));
        }
        let need = 2 * self.rules.size as usize;
        let mut text = format!(
            "{} {} of {need} pilots waiting, you are number {}.",
            if new {
                "You wait for a match:"
            } else {
                "Still waiting:"
            },
            self.queue.len(),
            self.queue.place(&id).unwrap_or(1)
        );
        if self.on() {
            text += " A match is on.";
            if self.free_seat(id, "", name).is_some() {
                text += " It has a free seat: type ?sub to take it.";
            }
        } else if self.rules.bots && self.queue.len() < need {
            let wait = self.wait_for_bots().div_ceil(100);
            text += &format!(" Bots take the empty seats in {wait} s.");
        }
        out.push(tell(id, text));
    }

    /// Ticks until a pilot of that name may queue again.
    fn must_wait(&self, who: &str) -> Option<u32> {
        let b = self.barred.iter().find(|b| b.0 == who)?;
        Some(b.1.wrapping_sub(self.now)).filter(|t| *t as i32 > 0)
    }

    /// He spoilt a match: no other one for so many seconds. (Not alone with
    /// bots.)
    fn bar(&mut self, world: &World, who: String, seconds: u32) {
        // (Who was late is taken out of his seat after that.)
        let had = self.must_wait(&who).is_some();
        if world.role == sim::remote::Role::Alone || seconds == 0 || had {
            return;
        }
        let now = self.now;
        self.barred
            .retain(|b| b.0 != who && b.1.wrapping_sub(now) as i32 > 0);
        self.barred.push((who, now.wrapping_add(seconds * 100)));
    }

    /// Who queues when `id` does: he, or his group. `Err`: why it can't.
    fn together(&self, id: u16, name: Name) -> Result<Vec<u16>, String> {
        let Some(g) = self.groups.of(&id).filter(|g| g.members.len() > 1) else {
            return Ok(vec![id]);
        };
        let (n, size) = (g.members.len(), self.rules.size as usize);
        if g.members[0] != id {
            return Err(format!(
                "{} leads your group: only its leader types ?next. ?group leave to play alone.",
                name(g.members[0])
            ));
        }
        if n < size {
            return Err(format!(
                "Your group has {n} of the {size} pilots it takes: ?group invite NAME."
            ));
        }
        if let Some(m) = (g.members.iter()).find(|m| self.must_wait(&name(**m)).is_some()) {
            return Err(format!("{} can't play yet: he left a match.", name(*m)));
        }
        let plays = |m: &&u16| {
            let i = self.seat_of(**m).or(self.left_seat(**m));
            self.on() && i.is_some_and(|i| !self.seats[i].out_of_lives())
        };
        if let Some(m) = g.members.iter().find(plays) {
            return Err(format!("{} is in this match still.", name(*m)));
        }
        Ok(g.members.clone())
    }

    fn group(&mut self, world: &World, id: u16, arg: &str, name: Name, out: &mut Vec<Out>) {
        let mut words = arg.splitn(2, char::is_whitespace);
        let what = words.next().unwrap_or_default().to_ascii_lowercase();
        let who = words.next().unwrap_or_default().trim().to_lowercase();
        let size = self.rules.size as usize;
        // (Bots join nobody.)
        let people = (world.players.iter())
            .filter(|p| !p.left && p.id != id && p.remote.is_some())
            .map(|p| p.id);
        let find = |all: Vec<u16>| -> Option<u16> {
            let named = |exact: bool| {
                all.iter().copied().find(|p| {
                    let n = name(*p).to_lowercase();
                    n == who || !exact && !who.is_empty() && n.starts_with(&who)
                })
            };
            named(true).or_else(|| named(false))
        };
        let mine = self.groups.of(&id).map(|g| g.members.clone());
        let mates = mine.clone().unwrap_or_default();
        let leads = mates.first() == Some(&id);
        let tell_mates = |out: &mut Vec<Out>, text: String| {
            for m in mates.iter().filter(|m| **m != id) {
                out.push(tell(*m, text.clone()));
            }
        };
        let me = name(id);
        let text = match &what[..] {
            "" => match self.groups.of(&id) {
                Some(g) => {
                    let names = |all: &[u16]| -> String {
                        all.iter().map(|m| name(*m)).collect::<Vec<_>>().join(", ")
                    };
                    let mut t = format!("Your group ({size} make a team): {}", names(&g.members));
                    if !g.invited.is_empty() {
                        t += &format!(". Asked: {}", names(&g.invited));
                    }
                    t + "."
                }
                None => match self.groups.asked(&id).next() {
                    Some(l) => format!("{0} asks you: ?group accept {0}.", name(l)),
                    None => "You have no group. ?group invite NAME begins one.".into(),
                },
            },
            "invite" | "accept" | "decline" | "kick" if who.is_empty() => {
                format!("Whom? ?group {what} NAME.")
            }
            "invite" => match find(people.collect()) {
                None => format!("There is no pilot \"{who}\" here."),
                Some(p) if self.groups.invite(id, p, size) => {
                    out.push(tell(
                        p,
                        format!("{me} asks you into a group: ?group accept {me}."),
                    ));
                    format!("{} is asked.", name(p))
                }
                Some(_) if mine.is_some() && !leads => "Only your group's leader asks.".into(),
                Some(p) if mates.contains(&p) => format!("{} is in your group.", name(p)),
                Some(_) => "Your group is full.".into(),
            },
            "accept" => match find(self.groups.asked(&id).collect()) {
                Some(l) if self.groups.accept(id, l, size) => {
                    self.queue.remove(&id);
                    self.queue.remove(&l);
                    out.push(tell(l, format!("{me} is in your group.")));
                    format!("You are in {}'s group.", name(l))
                }
                Some(_) => "That group is full.".into(),
                None => "Nobody of that name asked you.".into(),
            },
            "decline" => match find(self.groups.asked(&id).collect()) {
                Some(l) if self.groups.decline(&id, &l) => {
                    out.push(tell(l, format!("{me} doesn't want to join your group.")));
                    "Declined.".into()
                }
                _ => "Nobody of that name asked you.".into(),
            },
            "leave" if mine.is_some() => {
                self.queue.remove(&id);
                self.groups.leave(&id);
                tell_mates(out, format!("{me} left your group."));
                "You left the group.".into()
            }
            "kick" if leads => match find(mates.clone()).filter(|p| *p != id) {
                Some(p) => {
                    self.queue.remove(&p);
                    self.groups.leave(&p);
                    out.push(tell(p, format!("{me} took you out of the group.")));
                    format!("{} is out of your group.", name(p))
                }
                None => "Nobody of that name is in your group.".into(),
            },
            "disband" if leads => {
                self.queue.remove(&id);
                self.groups.disband(&id);
                tell_mates(out, format!("{me} disbanded the group."));
                "The group is no more.".into()
            }
            "kick" | "disband" if mine.is_some() => "Only your group's leader can do that.".into(),
            "leave" | "kick" | "disband" => "You have no group.".into(),
            _ => "?group invite, accept, decline, leave, kick or disband; ?group alone lists it."
                .into(),
        };
        out.push(tell(id, text));
    }

    /// Ticks until bots fill up a match.
    fn wait_for_bots(&self) -> u32 {
        let waited = (self.queue.first_since()).map_or(0, |s| self.now.wrapping_sub(s));
        (self.rules.bots_after * 100).saturating_sub(waited)
    }

    // ------------------------------------------------- seats and subs

    /// A seat `id` could take: one that is open, else a bot's; with `who`,
    /// that pilot's.
    fn free_seat(&self, id: u16, who: &str, name: Name) -> Option<usize> {
        if self.phase != Phase::Playing {
            return None;
        }
        let fits = |s: &Seat| {
            let named = who.is_empty()
                || (s.id()).is_some_and(|i| {
                    let n = name(i).to_lowercase();
                    n.starts_with(&who.to_lowercase())
                });
            named && !s.out_of_lives() && s.next.is_none_or(|n| n == id)
        };
        let rank = |s: &Seat| match s.holder {
            Holder::Nobody(_) if self.open(s) => Some(0),
            Holder::Person(_) if s.asked.is_some() => Some(1),
            Holder::Bot(_) => Some(2),
            _ => None,
        };
        // Of the bots' the one with the most lives.
        (self.seats.iter().enumerate())
            .filter(|(_, s)| fits(s))
            .filter_map(|(i, s)| Some((rank(s)?, std::cmp::Reverse(s.lives), i)))
            .min()
            .map(|(_, _, i)| i)
    }

    /// Its owner took too long, or left too often.
    fn open(&self, s: &Seat) -> bool {
        match s.holder {
            Holder::Nobody(since) => {
                s.outs >= self.rules.outs
                    || self.now.wrapping_sub(since) >= self.rules.come_back * 100
            }
            _ => false,
        }
    }

    fn sub(&mut self, world: &mut World, id: u16, who: &str, name: Name, out: &mut Vec<Out>) {
        if self
            .seat_of(id)
            .is_some_and(|i| !self.seats[i].out_of_lives())
        {
            out.push(tell(id, "You are in this match already."));
            return;
        }
        if self.seats.iter().any(|s| s.next == Some(id)) {
            out.push(tell(
                id,
                "You wait for a seat already. ?cancelsub stops that.",
            ));
            return;
        }
        // (Who had his last life in this match is out of it.)
        if (self.seats.iter()).any(|s| s.out_of_lives() && s.owner == Some(id)) {
            out.push(tell(
                id,
                "You are out of this match. ?next waits for the next one.",
            ));
            return;
        }
        let Some(i) = self.free_seat(id, who, name) else {
            out.push(tell(id, "There is no free seat now."));
            return;
        };
        self.wait_for(world, i, id, name, out);
    }

    /// `id` sits down in seat `i`, as soon as whoever is in it has full
    /// energy.
    fn wait_for(&mut self, world: &mut World, i: usize, id: u16, name: Name, out: &mut Vec<Out>) {
        self.seats[i].next = Some(id);
        if self.sit_if_can(world, i, name, out) {
            return;
        }
        let Some(who) = self.seats[i].id() else {
            return;
        };
        out.push(tell(
            id,
            format!(
                "You take the seat of {} as soon as that ship has full energy. ?cancelsub stops \
                 it.",
                name(who)
            ),
        ));
        if self.seats[i].person().is_some() {
            out.push(tell(
                who,
                format!(
                    "{} takes your seat as soon as you have full energy.",
                    name(id)
                ),
            ));
        }
    }

    fn sit_if_can(&mut self, world: &mut World, i: usize, name: Name, out: &mut Vec<Out>) -> bool {
        let s = &self.seats[i];
        let Some(id) = s.next.filter(|id| here(world, *id)) else {
            self.seats[i].next = None;
            return false;
        };
        let clear = match s.holder {
            Holder::Nobody(_) | Holder::Bot(None) => true,
            Holder::Person(p) | Holder::Bot(Some(p)) => full_energy(world, p),
        };
        if clear {
            self.sit(world, i, Holder::Person(id), name, out);
        }
        clear
    }

    /// Somebody new in seat `i`, with what is left there.
    fn sit(&mut self, world: &mut World, i: usize, by: Holder, name: Name, out: &mut Vec<Out>) {
        let before = self.seats[i].id();
        if let Some(b) = before {
            self.stats.stands(b, false);
        }
        if let Some(p) = self.seats[i].person() {
            self.bench(world, p);
            out.push(tell(p, "You were replaced. Thank you!"));
        }
        let now = self.now;
        let s = &mut self.seats[i];
        s.holder = by;
        s.limit = s.items;
        s.sat = true;
        s.asked = None;
        s.next = None;
        s.told_open = false;
        s.dead = false;
        s.wish = None;
        s.change_until = now + self.rules.change_time * 100;
        s.changes = 0;
        let Holder::Person(id) = by else {
            return; // (Said when the bot is in.)
        };
        let back = s.owner == Some(id);
        if !back {
            s.owner = Some(id);
            s.owner_name = name(id);
            s.outs = 0;
        }
        self.queue.remove(&id);
        self.benched.retain(|b| *b != id);
        world.spectate(id, false);
        world.change_frequency(id, s.team);
        world.change_ship(id, s.ship);
        world.order(id);
        self.say_who_sits(i, id, back, name, out);
    }

    fn say_who_sits(&mut self, i: usize, id: u16, back: bool, name: Name, out: &mut Vec<Out>) {
        let s = &mut self.seats[i];
        let (new, old) = (name(id), s.names.last().cloned().unwrap_or_default());
        self.stats.sits(id, &new, s.team);
        if !back {
            self.stats.took_over(id);
        }
        let left = lives(s.lives);
        out.push(all(if back {
            format!(
                "{new} returned to the match with {left}. [{}]",
                clock(self.ticks)
            )
        } else {
            format!(
                "{new} in for {old} on freq {} with {left} and what is left of the items. [{}]",
                s.team,
                clock(self.ticks)
            )
        }));
        s.names.retain(|n| *n != new);
        s.names.push(new);
    }

    /// He becomes a spectator because of the match.
    fn bench(&mut self, world: &mut World, id: u16) {
        if here(world, id) && !world.players[id as usize].spectating {
            world.bench(id);
            if !self.benched.contains(&id) {
                self.benched.push(id);
            }
        }
    }

    fn come_back(&mut self, world: &mut World, i: usize, id: u16, name: Name, out: &mut Vec<Out>) {
        if self.seats[i].outs >= self.rules.outs {
            out.push(tell(
                id,
                format!(
                    "You left {} times: you can't come back.",
                    self.seats[i].outs
                ),
            ));
            return;
        }
        if self.seats[i].person().is_some() {
            out.push(tell(id, "Somebody else has your seat now."));
            return;
        }
        self.wait_for(world, i, id, name, out);
    }

    fn request(&mut self, id: u16, name: Name, out: &mut Vec<Out>) {
        let Some(i) = self.seat_of(id).filter(|_| self.phase == Phase::Playing) else {
            out.push(tell(id, "You have no seat in a match that is on."));
            return;
        };
        let s = &mut self.seats[i];
        if s.out_of_lives() {
            return;
        }
        if s.asked.take().is_some() {
            s.next = None;
            out.push(tell(id, "You keep your seat."));
            return;
        }
        s.asked = Some(self.now);
        let who = name(id);
        out.push(all(format!(
            "{who} {} to be replaced. ?sub takes the seat.",
            if who == "You" { "ask" } else { "asks" }
        )));
    }

    /// Somebody wants to fly `kind` (the ship menu), or to stop watching.
    pub fn take_ship(
        &mut self,
        world: &mut World,
        id: u16,
        kind: ShipKind,
        name: Name,
    ) -> (ShipAnswer, Vec<Out>) {
        let mut out = Vec::new();
        if matches!(self.phase, Phase::Free | Phase::Over(_)) {
            let over = self.on();
            return match over {
                true => (
                    ShipAnswer::Refused("One moment: the match is just over.".into()),
                    out,
                ),
                false => (ShipAnswer::Free, out),
            };
        }
        let no = |t: &str| ShipAnswer::Refused(t.to_owned());
        let Some(i) = self.seat_of(id) else {
            if let Some(i) = self.left_seat(id) {
                self.come_back(world, i, id, name, &mut out);
                return (ShipAnswer::Done, out);
            }
            return (
                no("A match is on. Type ?next to play in the next one, or ?sub to take a free seat."),
                out,
            );
        };
        if self.seats[i].out_of_lives() {
            return (
                no("You are out of this match. ?next waits for the next one."),
                out,
            );
        }
        let p = &world.players[id as usize];
        if p.kind == kind && !p.spectating {
            // Nothing happens, as in Continuum; only another ship wished
            // for the next life is forgotten.
            if self.seats[i].wish.take().is_some() {
                let text = format!("Your next life will be in a {}.", kind.section_name());
                out.push(tell(id, text));
            }
            return (ShipAnswer::Done, out);
        }
        if !world.allows_ship(kind) {
            return (
                no("That ship is not enabled in this arena's settings."),
                out,
            );
        }
        let playing = self.phase == Phase::Playing;
        let (now, most) = (self.now, self.rules.changes);
        let s = &mut self.seats[i];
        if playing {
            if s.dead || now >= s.change_until || s.changes >= most {
                s.wish = Some(kind);
                let text = format!(
                    "In a match you can change ship for {} s after a death. Your next life will \
                     be in a {}.",
                    self.rules.change_time,
                    kind.section_name()
                );
                return (ShipAnswer::Refused(text), out);
            }
            if !full_energy(world, id) {
                return (no("Must have full energy to change ship types."), out);
            }
            s.changes += 1;
            // After sitting down, still what was left; after a death all.
            s.limit = s.items.filter(|_| s.sat);
            let who = name(id);
            out.push(all(format!("{who} changed to a {}.", kind.section_name())));
        } else {
            s.place = true;
            s.looked = None;
        }
        s.ship = kind;
        world.change_ship(id, kind);
        world.order(id);
        (ShipAnswer::Done, out)
    }

    /// Whether players may choose their team now.
    pub fn may_change_team(&self) -> bool {
        !self.on()
    }

    // ------------------------------------------------------------ bots

    /// The seats that want a bot, or have one.
    pub fn bot_seats(&self) -> Vec<BotSeat> {
        let bot = |(seat, s): (usize, &Seat)| match s.holder {
            // (One without lives stays until his wreck is gone.)
            Holder::Bot(id) if !s.out_of_lives() || s.leaves_at.is_some() => Some(BotSeat {
                seat,
                team: s.team,
                ship: (self.phase == Phase::Playing).then_some(s.ship),
                id,
            }),
            _ => None,
        };
        self.seats.iter().enumerate().filter_map(bot).collect()
    }

    /// Bot `id` came into the arena for `seat`.
    pub fn bot_came(&mut self, world: &World, seat: usize, id: u16, name: Name) -> Vec<Out> {
        let mut out = Vec::new();
        let playing = self.phase == Phase::Playing;
        let Some(s) = self.seats.get_mut(seat) else {
            return out;
        };
        if s.holder != Holder::Bot(None) {
            return out;
        }
        s.holder = Holder::Bot(Some(id));
        // (He may have had the number of one who is out, or be the same.)
        for (i, s) in self.seats.iter_mut().enumerate() {
            if i != seat && s.holder == Holder::Bot(Some(id)) {
                s.holder = Holder::Bot(None);
            }
        }
        let s = &mut self.seats[seat];
        if playing {
            self.say_who_sits(seat, id, false, name, &mut out);
        } else {
            s.ship = world.players[id as usize].kind;
            s.place = true;
            s.ready = true;
            s.names = vec![name(id)];
        }
        out
    }

    /// The bot in `seat` is no longer in the arena: another one is to come.
    pub fn bot_went(&mut self, seat: usize) {
        if let Some(s) = self.seats.get_mut(seat) {
            if let Holder::Bot(Some(id)) = s.holder {
                s.holder = Holder::Bot(None);
                self.stats.stands(id, true);
            }
        }
    }

    pub fn bot_view(&self) -> BotView {
        let mut v = BotView {
            playing: self.phase == Phase::Playing,
            lives: Vec::new(),
        };
        for s in &self.seats {
            if let Some(id) = s.id() {
                if v.lives.len() <= id as usize {
                    v.lives.resize(id as usize + 1, 0);
                }
                v.lives[id as usize] = s.lives;
            }
        }
        v
    }

    // -------------------------------------------------------- the match

    /// Run one tick, after the world's.
    pub fn tick(&mut self, world: &mut World, name: Name) -> Vec<Out> {
        let mut out = Vec::new();
        self.stats.fresh.clear();
        self.now = self.now.wrapping_add(1);
        if self.now == 1 {
            out.push(all(WELCOME.into()));
        }
        if self.on() {
            self.newcomers(world, &mut out);
        }
        self.place(world);
        match self.phase {
            Phase::Free => self.free(world, name, &mut out),
            Phase::Ready(t) => self.get_ready(world, t, name, &mut out),
            Phase::Countdown(t) => {
                if self.somebody_left(world, name, &mut out) {
                    return out;
                }
                let t = t.saturating_sub(1);
                if t == 0 {
                    self.go(world, name, &mut out);
                } else {
                    if t.is_multiple_of(100) {
                        out.push(Out::Countdown(t / 100));
                    }
                    self.phase = Phase::Countdown(t);
                }
            }
            Phase::Playing => self.play(world, name, &mut out),
            Phase::Over(t) if t > 1 => self.phase = Phase::Over(t - 1),
            Phase::Over(_) => self.all_free(world, name, &mut out),
        }
        self.stats.settle();
        out
    }

    fn free(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        let gone: Vec<u16> = (0..world.players.len() as u16)
            .filter(|id| world.players[*id as usize].left)
            .collect();
        for id in gone {
            self.queue.remove(&id);
            self.again.retain(|a| *a != id);
        }
        if self.queue.is_empty() {
            return;
        }
        let bots = (self.rules.bots && self.wait_for_bots() == 0).then_some(rating::START);
        if bots.is_none() && self.queue.len() < 2 * self.rules.size as usize {
            return;
        }
        let spots = match start_spots(&world.map, &world.arena) {
            Ok(s) => s,
            Err(e) => {
                out.push(all(format!("No match can be played here: {e}.")));
                self.queue = Queue::default();
                return;
            }
        };
        let mut rng = VieRng::new(VieRng::xorshift(world.tick ^ 0x7EA3_0F5B) as i32);
        let size = self.rules.size as usize;
        let ratings = &self.ratings;
        let strength = |id: &u16| rating_of(ratings, *id).points;
        let Some(teams) = self.queue.make(size, bots, &strength, &mut rng) else {
            return;
        };
        self.starts = spots.map(|s| s[rng.next() as usize % s.len()]);
        self.seats.clear();
        for (t, people) in teams.iter().enumerate() {
            for i in 0..size {
                let person = people.get(i).copied();
                let ship = person.map_or(ShipKind::Warbird, |p| world.players[p as usize].kind);
                let mut s = Seat::new(t as u16, person, self.rules.lives, ship);
                s.owner_name = person.map(name).unwrap_or_default();
                s.names = person.map(name).into_iter().collect();
                self.seats.push(s);
            }
        }
        for id in 0..world.players.len() as u16 {
            if !here(world, id) {
                continue;
            }
            match self.seat_of(id) {
                Some(i) => {
                    world.spectate(id, false);
                    world.change_frequency(id, self.seats[i].team);
                    world.order(id);
                    let team = self.seats[i].team;
                    out.push(tell(
                        id,
                        format!(
                            "Your match begins: you are on freq {team}. Turn or fire to show \
                             that you are ready ({} s).",
                            self.rules.ready
                        ),
                    ));
                }
                None => self.bench(world, id),
            }
        }
        let bots = 2 * size - teams.concat().len();
        out.push(all(format!(
            "Team versus: {size} v {size}, {} each{}.",
            lives(self.rules.lives),
            match bots {
                0 => String::new(),
                1 => ", 1 bot".into(),
                n => format!(", {n} bots"),
            }
        )));
        self.phase = Phase::Ready(self.rules.ready * 100);
    }

    /// Ships that just appeared: to the start, or with what is left.
    fn place(&mut self, world: &mut World) {
        for s in &mut self.seats {
            let Some(id) = s.id().filter(|id| alive(world, *id)) else {
                continue;
            };
            if s.place {
                s.place = false;
                let (x, y) = self.starts[s.team as usize];
                world.warp_to_tile(id, x, y, false);
                let p = &world.players[id as usize];
                match p.remote {
                    Some(_) => (s.looked, s.look_in) = (None, LOOK),
                    None => s.looked = Some(p.ship.rotation),
                }
            } else if s.look_in > 0 {
                s.look_in -= 1;
                if s.look_in == 0 {
                    s.looked = Some(world.players[id as usize].ship.rotation);
                }
            }
        }
    }

    /// Who comes into the arena while a match is on watches it.
    fn newcomers(&mut self, world: &mut World, out: &mut Vec<Out>) {
        for id in 0..world.players.len() as u16 {
            let p = &world.players[id as usize];
            let flies = p.remote.is_some() && !p.left && !p.spectating;
            if !flies || self.seat_of(id).is_some() {
                continue;
            }
            self.bench(world, id);
            let mut text = "A match is on: you watch.".to_owned();
            text += match self.left_seat(id) {
                Some(_) => " Your seat waits: type ?return.",
                None => " Type ?sub to take a free seat, or ?next for the next match.",
            };
            out.push(tell(id, text));
        }
    }

    /// Player `id` has this rating by the zone's record book.
    pub fn rated(&mut self, id: u16, r: Rating) {
        self.ratings.retain(|x| x.0 != id);
        self.ratings.push((id, r));
    }

    /// `by` killed his enemy `dead`: if both are people, their ratings move.
    fn rate(&mut self, world: &World, by: u16, dead: u16) {
        let person = |id| self.seats.iter().any(|s| s.person() == Some(id));
        if world.role == sim::remote::Role::Alone || !person(by) || !person(dead) {
            return;
        }
        let (mut a, mut b) = (rating_of(&self.ratings, by), rating_of(&self.ratings, dead));
        let n = rating::worth(a, b);
        self.stats.rated(by, dead, n);
        (a.points, b.points) = (a.points + i64::from(n), b.points - i64::from(n));
        (a.seen, b.seen) = (a.seen + 1, b.seen + 1);
        self.rated(by, a);
        self.rated(dead, b);
    }

    fn tell_rating(&self, world: &World, id: u16, who: &str, name: Name, out: &mut Vec<Out>) {
        if world.role == sim::remote::Role::Alone {
            return out.push(tell(id, "Ratings are kept where people play together."));
        }
        let who = who.to_lowercase();
        let of = match who.is_empty() {
            true => Some(id),
            false => (world.players.iter())
                .filter(|p| !p.left && p.remote.is_some())
                .map(|p| p.id)
                .find(|p| name(*p).to_lowercase().starts_with(&who)),
        };
        out.push(tell(
            id,
            match of {
                Some(p) => {
                    let r = rating_of(&self.ratings, p);
                    format!(
                        "{}'s rating is {}, after {} kills and deaths between people.",
                        name(p),
                        r.points,
                        r.seen
                    )
                }
                None => format!("There is no pilot \"{who}\" here."),
            },
        ));
    }

    /// Player `id`, called `name`, came into the arena (over a network).
    pub fn came(&mut self, id: u16, name: &str) -> Vec<Out> {
        let his = |s: &&mut Seat| s.owner.is_none() && s.owner_name == name;
        if let Some(s) = self.seats.iter_mut().find(his) {
            s.owner = Some(id);
        }
        match self.on() {
            true => Vec::new(), // (Told when he is benched.)
            false => vec![tell(id, WELCOME)],
        }
    }

    /// Player `id` left it: somebody else may get his number.
    pub fn went(&mut self, id: u16, name: &str) -> Vec<Out> {
        let mut out = Vec::new();
        self.queue.remove(&id);
        self.groups.forget(&id);
        self.ratings.retain(|r| r.0 != id);
        self.again.retain(|a| *a != id);
        self.benched.retain(|b| *b != id);
        for i in 0..self.seats.len() {
            let s = &mut self.seats[i];
            s.next = s.next.filter(|n| *n != id);
            if s.person() == Some(id) {
                match self.phase {
                    Phase::Playing if !s.out_of_lives() => {
                        self.leaves_seat(i, None, name, &mut out);
                    }
                    Phase::Ready(_) | Phase::Countdown(_) => {
                        s.holder = Holder::Bot(None);
                        s.owner_name.clear();
                        self.quit.push(name.to_owned());
                    }
                    _ => s.holder = Holder::Nobody(self.now),
                }
            }
            let s = &mut self.seats[i];
            s.owner = s.owner.filter(|o| *o != id);
        }
        // (His line stays, but is nobody's any more.)
        self.stats.stands(id, false);
        self.stats.settle();
        self.stats.fresh.retain(|f| f.0 != id);
        out
    }

    /// Points of both teams.
    pub fn score(&self) -> [u32; 2] {
        self.score
    }

    /// Whether player `id` sits in a match that is being played.
    pub fn plays(&self, id: u16) -> bool {
        let s = self.seat_of(id).map(|i| &self.seats[i]);
        self.phase == Phase::Playing && s.is_some_and(Seat::plays)
    }

    /// Before the match begins: who isn't here any more. Bots take the
    /// seats, or the match is called off. True if anybody left.
    fn somebody_left(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) -> bool {
        let mut gone = Vec::new();
        let mut names = std::mem::take(&mut self.quit);
        for s in &mut self.seats {
            if let Some(id) = s.person() {
                if !here(world, id) || world.players[id as usize].spectating {
                    s.holder = Holder::Bot(None);
                    s.owner = None;
                    s.owner_name.clear();
                    gone.push(id);
                    names.push(name(id));
                }
            }
        }
        for id in &gone {
            self.again.retain(|a| a != id);
        }
        let any = !names.is_empty();
        for n in names {
            self.bar(world, n.clone(), self.rules.left_wait);
            out.push(all(format!("{n} left before the match began.")));
        }
        let nobody = self.seats.iter().all(|s| s.person().is_none());
        if any && (nobody || !self.rules.bots) {
            self.call_off(world, name, out);
            return true;
        }
        if any {
            // The bots must come in first.
            self.phase = Phase::Ready(self.rules.ready * 100);
        }
        any
    }

    fn call_off(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        out.push(all("The match was called off.".into()));
        // The others are first in the line again.
        let people: Vec<u16> = self.seats.iter().filter_map(Seat::person).collect();
        let early = self.now.wrapping_sub(self.rules.bots_after * 100);
        for p in people {
            // (A group as one, if it is whole still.)
            let who = self.together(p, name).unwrap_or_default();
            self.queue.add(&who, early);
        }
        self.all_free(world, name, out);
    }

    fn get_ready(&mut self, world: &mut World, t: u32, name: Name, out: &mut Vec<Out>) {
        if self.somebody_left(world, name, out) {
            return;
        }
        for e in &world.events {
            if let Event::Fired { player, .. } = e {
                if let Some(s) = self.seats.iter_mut().find(|s| s.id() == Some(*player)) {
                    s.ready = true;
                }
            }
        }
        for s in &mut self.seats {
            if let (Some(id), Some(was)) = (s.id(), s.looked) {
                s.ready |= world.players[id as usize].ship.rotation != was;
            }
        }
        if self.seats.iter().all(|s| s.ready && s.id().is_some()) {
            self.phase = Phase::Countdown(self.rules.countdown * 100 + 1);
            return;
        }
        if t > 1 {
            self.phase = Phase::Ready(t - 1);
            return;
        }
        // Too late: the seat goes to a bot.
        let late: Vec<u16> = (self.seats.iter().filter(|s| !s.ready))
            .filter_map(Seat::person)
            .collect();
        for id in late {
            out.push(tell(
                id,
                "You didn't turn or fire in time, so you are out of this match. ?next waits for \
                 another.",
            ));
            self.bar(world, name(id), self.rules.late_wait);
            self.bench(world, id);
        }
        // (A bot that can't come in: called off, not waited for.)
        if (self.seats.iter()).any(|s| s.holder == Holder::Bot(None)) {
            self.call_off(world, name, out);
            self.queue = Queue::default();
            out.push(all("The bots couldn't come in.".into()));
        } else {
            self.phase = Phase::Ready(1);
        }
    }

    /// It begins: new ships, at the start spots.
    fn go(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        self.phase = Phase::Playing;
        self.score = [0, 0];
        self.ticks = 0;
        self.overtime = false;
        self.end = (self.rules.time_limit > 0).then_some(self.rules.time_limit * 100);
        self.look_at = None;
        self.empty = None;
        self.stats.begin();
        self.last_kill = None;
        for s in &mut self.seats {
            let Some(id) = s.id() else { continue };
            world.weapons.clear_owner(id);
            let (x, y) = self.starts[s.team as usize];
            if alive(world, id) {
                world.warp_to_tile(id, x, y, true);
            } else {
                world.change_ship(id, s.ship);
                world.order(id);
                s.place = true;
            }
            s.change_until = 0;
            self.stats.sits(id, &name(id), s.team);
        }
        out.push(Out::RoundStarted);
        out.push(Out::Message {
            text: "GO! The last team with a pilot left wins.".into(),
            sound: Some(SOUND_GOAL),
        });
    }

    fn play(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        self.ticks += 1;
        self.stats.tick(world, self.score);
        // Appeared again, or just sat down.
        let now = self.now;
        for s in &mut self.seats {
            let Some(id) = s.id().filter(|id| alive(world, *id)) else {
                continue;
            };
            if std::mem::take(&mut s.dead) {
                s.limit = None;
                s.sat = false;
                s.change_until = now + self.rules.change_time * 100;
                s.changes = 0;
                if let Some(k) = s.wish.take().filter(|k| *k != s.ship) {
                    s.ship = k;
                    world.change_ship(id, k);
                    world.order(id);
                    continue;
                }
            }
            // (Once: a green may give more later.)
            if let Some(most) = s.limit.take() {
                limit_items(world, id, &most);
                world.limit(id, most);
            }
            s.items = Some(items(world, id));
            if s.person().is_none() {
                s.ship = world.players[id as usize].kind;
            }
        }
        let deaths: Vec<(u16, u16)> = (world.events.iter())
            .filter_map(|e| match e {
                Event::Killed { player, killer } => Some((*player, *killer)),
                _ => None,
            })
            .collect();
        for (dead, by) in deaths {
            self.death(world, dead, by, name, out);
        }
        self.leavers(world, name, out);
        self.seats_over_time(world, name, out);
        self.who_has_won(world, out);
    }

    fn death(&mut self, world: &World, dead: u16, by: u16, name: Name, out: &mut Vec<Out>) {
        let Some(i) = self
            .seat_of(dead)
            .filter(|i| !self.seats[*i].out_of_lives())
        else {
            return;
        };
        let team = self.seats[i].team;
        let other = 1 - team;
        let enemy = self
            .seat_of(by)
            .is_some_and(|k| self.seats[k].team == other);
        if enemy {
            self.rate(world, by, dead);
        }
        self.last_kill = enemy.then_some(by);
        // A teammate's kill, or one's own, is the others' point.
        self.score[other as usize] += 1;
        let look = self.ticks + (self.rules.result_delay * 100).max(1);
        self.look_at = Some(look);
        let s = &mut self.seats[i];
        s.lives -= 1;
        s.items = None;
        s.limit = None;
        s.dead = true;
        s.change_until = 0;
        let (d, b) = (name(dead), name(by));
        out.push(all(match (dead == by, enemy) {
            (true, _) => format!("{d} kb {d}"),
            (_, true) => format!("{d} kb {b}"),
            _ => format!("{d} kb {b} (a teammate)"),
        }));
        let at = clock(self.ticks);
        if s.lives > 0 {
            out.push(all(format!(
                "{d} {} {} left. [{at}]",
                has(&d),
                lives(s.lives)
            )));
        } else {
            let verb = if d == "You" { "are" } else { "is" };
            out.push(all(format!("{d} {verb} OUT! [{at}]")));
            self.stats.knocked_out(dead);
            // Not at once: his last shots may still hit.
            let back = u32::try_from(world.arena.enter_delay).unwrap_or(0).max(2);
            let wait = self.rules.result_delay * 100;
            s.leaves_at = Some(now_or(
                self.ticks,
                if wait < back { wait } else { back / 2 },
            ));
            s.asked = None;
            if let Some(n) = s.next.take() {
                out.push(tell(n, "That seat has no lives left."));
            }
        }
        let left = self.left();
        out.push(all(format!(
            "Score: {}-{} {} -- {}v{}",
            self.score[0],
            self.score[1],
            match self.score[0].cmp(&self.score[1]) {
                std::cmp::Ordering::Greater => "Freq 0",
                std::cmp::Ordering::Less => "Freq 1",
                std::cmp::Ordering::Equal => "TIE",
            },
            left[0],
            left[1]
        )));
    }

    /// Seats with lives, by team.
    fn left(&self) -> [usize; 2] {
        [0, 1].map(|t| {
            let of = |s: &&Seat| s.team == t && !s.out_of_lives();
            self.seats.iter().filter(of).count()
        })
    }

    /// Who left his seat, by himself or because he has no lives left.
    fn leavers(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        for i in 0..self.seats.len() {
            if self.seats[i].leaves_at.is_some_and(|t| self.ticks >= t) {
                self.seats[i].leaves_at = None;
                if let Some(p) = self.seats[i].person() {
                    self.bench(world, p);
                }
                continue;
            }
            let s = &mut self.seats[i];
            let Some(id) = s.person().filter(|_| !s.out_of_lives()) else {
                continue;
            };
            if here(world, id) && !world.players[id as usize].spectating {
                continue;
            }
            let who = name(id);
            let there = here(world, id).then_some(id);
            self.leaves_seat(i, there, &who, out);
        }
    }

    /// The pilot of seat `i` gave it up; `there`: he is still in the arena.
    fn leaves_seat(&mut self, i: usize, there: Option<u16>, who: &str, out: &mut Vec<Out>) {
        let (now, wait, most) = (self.now, self.rules.come_back, self.rules.outs);
        let s = &mut self.seats[i];
        let Some(id) = s.person() else { return };
        s.holder = Holder::Nobody(now);
        s.outs += 1;
        s.asked = None;
        let what = match there {
            Some(_) if who == "You" => "now watch",
            Some(_) => "now watches",
            None => "left the arena",
        };
        let stays = s.outs < most;
        out.push(all(if stays {
            format!("{who} {what}, with {wait} s to ?return before the seat is open.")
        } else {
            format!("{who} {what}. The seat is open: ?sub takes it.")
        }));
        s.told_open = !stays;
        self.stats.stands(id, true);
        if let (true, Some(id)) = (stays, there) {
            out.push(tell(id, "Type ?return, or take a ship, to come back."));
        }
    }

    /// Open seats, substitutes who wait, bots who step in.
    fn seats_over_time(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        for i in 0..self.seats.len() {
            if self.seats[i].out_of_lives() {
                continue;
            }
            if self.seats[i].next.is_some() && self.sit_if_can(world, i, name, out) {
                continue;
            }
            let s = &self.seats[i];
            let waited = |since: u32| self.now.wrapping_sub(since) >= self.rules.come_back * 100;
            let bot = match s.holder {
                Holder::Nobody(_) => self.open(s),
                Holder::Person(id) => s.asked.is_some_and(waited) && full_energy(world, id),
                Holder::Bot(_) => false,
            };
            if bot && self.rules.bots && s.next.is_none() {
                self.sit(world, i, Holder::Bot(None), name, out);
            } else if matches!(s.holder, Holder::Nobody(_)) && self.open(s) && !s.told_open {
                let who = s.names.last().cloned().unwrap_or_default();
                self.seats[i].told_open = true;
                out.push(all(format!("The seat of {who} is open: ?sub takes it.")));
            }
        }
    }

    fn who_has_won(&mut self, world: &mut World, out: &mut Vec<Out>) {
        let left = self.left();
        if self.look_at.is_some_and(|t| self.ticks >= t) {
            self.look_at = None;
            match left {
                [0, 0] => return self.finish(world, None, out),
                [_, 0] => return self.finish(world, Some(0), out),
                [0, _] => return self.finish(world, Some(1), out),
                _ if self.overtime => {
                    if let Some(t) = self.ahead() {
                        return self.finish(world, Some(t), out);
                    }
                }
                _ => {}
            }
        }
        // A team that has lives, but nobody to use them.
        let plays = [0, 1].map(|t| self.seats.iter().any(|s| s.team == t && s.plays()));
        if plays == [true, true] || left.contains(&0) {
            self.empty = None;
        } else {
            let since = *self.empty.get_or_insert_with(|| {
                out.push(all(format!(
                    "A team has nobody left in its seats. The match ends in {} s unless somebody \
                     returns.",
                    self.rules.come_back.max(1)
                )));
                self.now
            });
            if self.now.wrapping_sub(since) >= self.rules.come_back.max(1) * 100 {
                let winner = match plays {
                    [true, _] => Some(0),
                    [_, true] => Some(1),
                    _ => None,
                };
                return self.finish(world, winner, out);
            }
        }
        // (A death that is still looked at may decide it.)
        if self.end.is_some_and(|t| self.ticks >= t) && self.look_at.is_none() {
            if let Some(t) = self.ahead() {
                self.finish(world, Some(t), out);
            } else if !self.overtime && self.rules.overtime > 0 {
                self.overtime = true;
                self.end = Some(self.ticks + self.rules.overtime * 100);
                out.push(Out::Message {
                    text: format!(
                        "Overtime: {} more. {} points ahead wins.",
                        clock(self.rules.overtime * 100),
                        self.rules.ahead
                    ),
                    sound: Some(SOUND_GOAL),
                });
            } else {
                self.finish(world, None, out);
            }
        }
    }

    /// The team far enough ahead, if one is.
    fn ahead(&self) -> Option<u16> {
        let [a, b] = self.score;
        match self.rules.ahead {
            n if a >= b + n => Some(0),
            n if b >= a + n => Some(1),
            _ => None,
        }
    }

    fn finish(&mut self, world: &mut World, winner: Option<u16>, out: &mut Vec<Out>) {
        let [a, b] = self.score;
        let score = format!("{}-{}", a.max(b), a.min(b));
        let score = if winner.is_some_and(|w| self.score[w as usize] < a.max(b)) {
            format!("{}-{}", a.min(b), a.max(b))
        } else {
            score
        };
        out.push(Out::Message {
            text: match winner {
                Some(w) => format!("Freq {w} wins the match {score}! [{}]", clock(self.ticks)),
                None => format!("The match is a draw, {score}. [{}]", clock(self.ticks)),
            },
            sound: Some(SOUND_VICTORY_BELL),
        });
        out.push(Out::Announce {
            slot: GraphicSlot::MatchVictory,
            text: match winner {
                Some(w) => format!("Frequency {w} Wins the Match!"),
                None => "The Match is a Draw!".into(),
            },
        });
        let some: Vec<u16> = (self.seats.iter())
            .filter(|s| !s.out_of_lives())
            .filter_map(Seat::id)
            .collect();
        self.stats.end(winner, self.last_kill, &some);
        out.push(match winner {
            Some(team) => Out::MatchWon { team },
            None => Out::MatchDrawn,
        });
        // Shots still in the air hurt nobody any more.
        for id in self.seats.iter().filter_map(Seat::id) {
            world.weapons.clear_owner(id);
        }
        for s in &mut self.seats {
            s.next = None;
            s.asked = None;
        }
        self.phase = Phase::Over(RESULT_TIME);
    }

    /// Everybody may fly again; the bots go.
    fn all_free(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        self.phase = Phase::Free;
        let seated: Vec<u16> = self.seats.iter().filter_map(Seat::person).collect();
        self.seats.clear();
        for id in std::mem::take(&mut self.benched) {
            if here(world, id) && world.players[id as usize].spectating {
                world.spectate(id, false);
                world.order(id);
            }
        }
        for id in seated {
            world.send_to_start(id, true);
        }
        let again: Vec<u16> = (self.again.iter().copied())
            .filter(|id| here(world, *id))
            .collect();
        for id in again {
            // (A group waits again when its leader does.)
            let Ok(who) = self.together(id, name) else {
                continue;
            };
            if self.queue.add(&who, self.now) {
                out.push(tell(
                    id,
                    "You wait for the next match. (?cancelnext stops that.)",
                ));
            }
        }
        if self.queue.is_empty() {
            out.push(all("Type ?next to play another match.".into()));
        }
    }

    // ------------------------------------------------- what players see

    fn tell_items(&self, world: &World, id: u16, name: Name, out: &mut Vec<Out>) {
        let team = match self.seat_of(id) {
            Some(i) => self.seats[i].team,
            None => {
                out.push(tell(id, "You have no seat in a match."));
                return;
            }
        };
        for s in self.seats.iter().filter(|s| s.team == team && s.plays()) {
            if let Some(p) = s.id() {
                let has = items(world, p);
                out.push(tell(
                    id,
                    format!("{}: {} repels, {} rockets", name(p), has[0], has[5]),
                ));
            }
        }
    }

    fn tell_match(&self, id: u16, name: Name, out: &mut Vec<Out>) {
        if !self.on() {
            out.push(tell(id, "No match is on. Type ?next to play one."));
            return;
        }
        for t in 0..2u16 {
            out.push(tell(
                id,
                format!("Freq {t}: {} points", self.score[t as usize]),
            ));
            for s in self.seats.iter().filter(|s| s.team == t) {
                let who = match s.holder {
                    Holder::Nobody(_) => "(empty)".into(),
                    Holder::Bot(None) => "(a bot is coming)".into(),
                    Holder::Person(p) | Holder::Bot(Some(p)) => name(p),
                };
                let mut line = format!("  {who}: {}, {}", s.ship.section_name(), lives(s.lives));
                let before: Vec<&str> = (s.names.iter())
                    .map(String::as_str)
                    .filter(|n| *n != who)
                    .collect();
                if !before.is_empty() {
                    line += &format!(" (before: {})", before.join(", "));
                }
                out.push(tell(id, line));
            }
        }
    }

    /// The lines under the energy bar while a match is on.
    pub fn board(&self) -> Option<[String; 3]> {
        if !matches!(self.phase, Phase::Playing | Phase::Over(_)) {
            return None;
        }
        let [a, b] = self.score;
        let left = self.left();
        let time = match self.end {
            Some(t) => {
                let left = clock(t.saturating_sub(self.ticks) + 99);
                if self.overtime {
                    format!("overtime {left}")
                } else {
                    left
                }
            }
            None => clock(self.ticks),
        };
        Some([
            format!("Freq 0 {a:>3} - {b:<3} Freq 1"),
            format!("{} left     {} left", left[0], left[1]),
            time,
        ])
    }

    fn queued(&self) -> usize {
        self.waiting.unwrap_or(self.queue.len())
    }

    /// Whether player `id` may fly this ship on this team now, as his own
    /// computer says he does.
    pub fn may_fly(&self, world: &World, id: u16, (kind, team): (ShipKind, u16)) -> bool {
        let p = &world.players[id as usize];
        !self.on() || !p.spectating && (p.kind, p.frequency) == (kind, team)
    }

    // ------------------------------------------------- between computers

    /// The match for everybody else. With `still`, clocks are left at
    /// nothing: two such are the same as long as nothing happened.
    pub fn told(&self, still: bool) -> Vec<u8> {
        let mut w = Writer::default();
        let clock = |t: u32| if still { 0 } else { t };
        w.u8(VERSION);
        let (tag, t) = match self.phase {
            Phase::Free => (0, 0),
            Phase::Ready(t) => (1, t),
            Phase::Countdown(t) => (2, t),
            Phase::Playing => (3, 0),
            Phase::Over(t) => (4, t),
        };
        w.u8(tag);
        w.u32(clock(t));
        w.u32(self.score[0]);
        w.u32(self.score[1]);
        w.u32(clock(self.ticks));
        w.u32(self.end.unwrap_or(0));
        w.u8(self.overtime.into());
        w.u16(self.queued() as u16);
        w.u8(self.seats.len() as u8);
        for s in &self.seats {
            w.u8(s.team as u8);
            let (what, id) = match s.holder {
                Holder::Nobody(_) => (0, None),
                Holder::Person(id) => (1, Some(id)),
                Holder::Bot(id) => (2, id),
            };
            w.u8(what);
            w.id(id);
            w.u32(s.lives);
            w.u8(s.ship.index() as u8);
        }
        w.0
    }

    /// What the computer that runs the match said; `here`: its players on
    /// this one. False: not to be understood.
    pub fn hear(&mut self, world: &mut World, b: &[u8], here: &dyn Fn(u16) -> Option<u16>) -> bool {
        let mut r = Reader { left: b, ids: here };
        let mut read = || {
            let mut v = Versus::new(self.rules.clone());
            if r.u8()? != VERSION {
                return None;
            }
            let (tag, t) = (r.u8()?, r.u32()?);
            v.phase = match tag {
                0 => Phase::Free,
                1 => Phase::Ready(t),
                2 => Phase::Countdown(t),
                3 => Phase::Playing,
                4 => Phase::Over(t),
                _ => return None,
            };
            v.score = [r.u32()?, r.u32()?];
            v.ticks = r.u32()?;
            v.end = Some(r.u32()?).filter(|t| *t > 0);
            v.overtime = r.u8()? == 1;
            v.waiting = Some(r.u16()?.into());
            for _ in 0..r.u8()? {
                let team = r.team()?;
                let (what, id) = (r.u8()?, r.id()?);
                let mut s = Seat::new(team, None, 0, ShipKind::Warbird);
                s.holder = match (what, id) {
                    (1, Some(id)) => Holder::Person(id),
                    (2, id) => Holder::Bot(id),
                    _ => Holder::Nobody(0),
                };
                s.lives = r.u32()?;
                s.ship = *ShipKind::ALL.get(r.u8()? as usize)?;
                v.seats.push(s);
            }
            r.left.is_empty().then_some(v)
        };
        let Some(v) = read() else { return false };
        let over = |p: Phase| matches!(p, Phase::Over(_));
        let (began, ended) = (
            v.phase == Phase::Playing && self.phase != Phase::Playing,
            over(v.phase) && !over(self.phase),
        );
        // Shots from before it, or still in the air at its end, count no more.
        if began || ended {
            for id in v.seats.iter().filter_map(Seat::id) {
                world.weapons.clear_owner(id);
            }
        }
        let stats = std::mem::take(&mut self.stats);
        *self = Versus { stats, ..v };
        true
    }

    /// One tick on a computer that only watches the match.
    pub fn watch(&mut self) {
        match &mut self.phase {
            Phase::Playing => self.ticks += 1,
            Phase::Ready(t) | Phase::Countdown(t) | Phase::Over(t) => *t = t.saturating_sub(1),
            Phase::Free => {}
        }
    }

    /// One line for `?time`.
    pub fn status(&self) -> String {
        match self.phase {
            Phase::Free if self.queued() == 0 => "No match is on. Type ?next to play one.".into(),
            Phase::Free => format!("{} waiting for a match.", self.queued()),
            Phase::Ready(_) | Phase::Countdown(_) => "The match is about to begin.".into(),
            Phase::Playing | Phase::Over(_) => {
                let [score, left, time] = self.board().unwrap_or_default();
                let one = |t: String| t.split_whitespace().collect::<Vec<_>>().join(" ");
                format!("{}, {}, {time}", one(score), one(left))
            }
        }
    }

    /// The match in one line for the session log: written whenever it
    /// changes, so nothing in it runs with the clock.
    pub fn log_line(&self) -> String {
        let phase = match self.phase {
            Phase::Free => return format!("no match, {} in the queue", self.queued()),
            Phase::Ready(_) => "getting ready",
            Phase::Countdown(_) => "countdown",
            Phase::Playing if self.overtime => "overtime",
            Phase::Playing => "playing",
            Phase::Over(_) => "over",
        };
        let seats: Vec<String> = (self.seats.iter())
            .map(|s| {
                let who = match s.holder {
                    Holder::Nobody(_) => "empty".into(),
                    Holder::Person(id) => format!("pilot {id}"),
                    Holder::Bot(Some(id)) => format!("bot {id}"),
                    Holder::Bot(None) => "bot".into(),
                };
                format!("freq {}: {who} {:?} {}", s.team, s.ship, lives(s.lives))
            })
            .collect();
        let [a, b] = self.score;
        let queue = self.queued();
        format!(
            "{phase}, {a}-{b}, {queue} in the queue; {}",
            seats.join(", ")
        )
    }
}

fn now_or(now: u32, wait: u32) -> u32 {
    now + wait.max(1)
}

#[cfg(test)]
#[path = "versus_tests.rs"]
mod tests;
