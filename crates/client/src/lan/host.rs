//! The game a beacon runs: a whole arena without a screen. People fly their
//! own ships on their own computers; here are the bots and all that belongs
//! to nobody: flags, greens, doors, bricks, the game mode, who rides on whom.
//!
//! A player's id here is his number in the world. After each tick,
//! [`Host::tick`] compares the arena with what everybody was told last and
//! tells the difference.

use super::orders;
use super::recorder::Recorder;
use super::wire::{self, Teller};
use crate::game::Game;
use bots::brain::Reply;
use bots::lineup::Lineup;
use bots::zero::commands::{ChatType, DEFAULT_SECURITY_LEVEL, OPERATOR_LEVEL};
use modes::duel::Show;
use modes::turf::View;
use net::msg::{ChatKind, Flying, Position, ToClient, ToServer, MOST};
use server::arena::{Arena, Out, To};
use server::records::{Period, Stats};
use sim::flaggame::FlagState;
use sim::player::Score;
use sim::remote::Sent;
use sim::weapon::Class;
use sim::UNITS_PER_PIXEL;

struct Person {
    id: u16,
    name: String,
    host: bool,
    /// Whom he rides on, as far as he knows.
    rides: Option<u16>,
    /// The arena's tick when he last laid a brick.
    brick: Option<u32>,
    /// Orders to go to a tile sent to him, and those he obeyed.
    warps: u8,
    obeyed: u8,
}

struct Bot {
    id: u16,
    name: String,
    flying: Flying,
    teller: Teller,
    at: Option<Position>,
}

/// A green everybody knows of: place, prize, and the tick it goes.
type Known = (i64, i64, i32, u32);

pub struct Host {
    pub(super) game: Game,
    people: Vec<Person>,
    bots: Vec<Bot>,
    out: Vec<Out>,
    /// Ticks between the bots' positions.
    wait: u32,
    /// The server's clock at the last tick.
    now: u32,
    // What everybody was told last.
    rides: Vec<Option<u16>>,
    scores: Vec<Score>,
    greens: Vec<Known>,
    flags: Vec<FlagState>,
    doors: Option<u8>,
    round: Option<View>,
    /// Base Duel's match, without its clock.
    duel: Option<Show>,
    /// To the host: the bots, and a note about them.
    lineup: Option<(Lineup, Option<String>)>,
    /// His last order.
    order: u32,
    log: Vec<String>,
    recorder: Recorder,
}

impl Host {
    /// A game made for it ([`super::zone::Zone::host`]).
    /// `version`: the zone's, for the records.
    pub fn new(game: Game, version: &str) -> Host {
        Host {
            wait: wire::position_wait(&game.cfg),
            now: 0,
            game,
            people: Vec::new(),
            bots: Vec::new(),
            out: Vec::new(),
            rides: Vec::new(),
            scores: Vec::new(),
            greens: Vec::new(),
            flags: Vec::new(),
            doors: None,
            round: None,
            duel: None,
            lineup: None,
            order: 0,
            log: Vec::new(),
            recorder: Recorder::new(version),
        }
    }

    fn say(&mut self, to: To, reliable: bool, message: ToClient) {
        self.out.push(Out {
            to,
            reliable,
            message,
        });
    }

    fn all(&mut self, message: ToClient) {
        self.say(To::All, true, message);
    }

    /// Whether `id` is somebody in the arena.
    fn here(&self, id: u16) -> bool {
        (self.game.world.players.get(id as usize)).is_some_and(|p| !p.left)
    }

    /// Bots that came, went, or changed ship or team.
    fn tell_bots(&mut self) {
        let game = &self.game;
        let now: Vec<(u16, String, Flying)> = (game.world.players.iter())
            .filter(|p| !p.left && p.remote.is_none())
            .map(|p| (p.id, game.player_name(p.id), wire::flying(p)))
            .collect();
        let same = |b: &Bot| now.iter().any(|n| n.0 == b.id);
        let mut gone = Vec::new();
        self.bots.retain(|b| {
            let stays = same(b);
            if !stays {
                gone.push(b.id);
            }
            stays
        });
        for id in gone {
            self.all(ToClient::Left { id });
        }
        for (id, name, flying) in now {
            match self.bots.iter_mut().find(|b| b.id == id) {
                Some(b) if b.flying == flying && b.name == name => {}
                // Renamed, or another one came in his place this very tick.
                Some(b) if b.name != name => {
                    b.name.clone_from(&name);
                    b.flying = flying;
                    b.at = None;
                    b.teller.again();
                    self.tell_bot(id, name, flying);
                    self.all(ToClient::Flying { id, flying });
                }
                Some(b) => {
                    b.flying = flying;
                    b.at = None;
                    b.teller.again();
                    self.all(ToClient::Flying { id, flying });
                }
                None => {
                    self.bots.push(Bot {
                        id,
                        name: name.clone(),
                        flying,
                        teller: Teller::default(),
                        at: None,
                    });
                    self.tell_bot(id, name, flying);
                }
            }
        }
    }

    fn tell_bot(&mut self, id: u16, name: String, flying: Flying) {
        self.all(ToClient::Entered {
            id,
            name,
            flying,
            already: true,
            bot: true,
        });
    }

    /// The host sees the bots as they are, for his Zone Admin.
    fn tell_lineup(&mut self) {
        let Some(host) = self.people.iter().find(|p| p.host).map(|p| p.id) else {
            return;
        };
        let bots = &self.game.bots;
        if (self.lineup.as_ref()).is_some_and(|(l, n)| *l == bots.lineup && *n == bots.note) {
            return;
        }
        let m = ToClient::Bots {
            order: self.order,
            bots: orders::message(&bots.lineup, Some),
            note: bots.note.clone().unwrap_or_default(),
        };
        self.lineup = Some((bots.lineup.clone(), bots.note.clone()));
        self.say(To::One(host), true, m);
    }

    /// Shots and deaths of bots, bricks, and where the mode wants people.
    fn tell_sent(&mut self, now: u32) {
        let tick = self.game.world.tick;
        for s in std::mem::take(&mut self.game.world.sent) {
            match s {
                Sent::Shot(s) => {
                    if let Some(shot) = wire::shot(&s, tick, now) {
                        let id = s.player;
                        self.say(To::All, wire::is_mine(&shot), ToClient::Shot { id, shot });
                    }
                }
                Sent::Died {
                    player,
                    killer,
                    tick: at,
                } => {
                    let time = now.wrapping_sub(tick.wrapping_sub(at));
                    let p = &self.game.world.players[player as usize];
                    let death = wire::death(p, killer, time);
                    if let Some(b) = self.bots.iter_mut().find(|b| b.id == player) {
                        b.teller.again();
                        b.at = None;
                    }
                    self.all(ToClient::Killed { id: player, death });
                }
                Sent::Bricks {
                    player,
                    frequency,
                    ticks,
                    tiles,
                } => self.all(ToClient::Bricks {
                    id: player,
                    freq: frequency,
                    until: now.wrapping_add(ticks),
                    tiles: tiles.iter().map(|t| (t.0 as u16, t.1 as u16)).collect(),
                }),
                Sent::Warp {
                    player,
                    x,
                    y,
                    reset,
                } => {
                    let spot = (x.clamp(0, 1023) as u16, y.clamp(0, 1023) as u16);
                    let to = Some(spot);
                    if let Some(p) = self.people.iter_mut().find(|p| p.id == player) {
                        p.warps = p.warps.wrapping_add(1);
                    }
                    self.say(To::One(player), true, ToClient::Warp { to, reset });
                }
                Sent::ToStart { player, reset } => {
                    let m = ToClient::Warp { to: None, reset };
                    self.say(To::One(player), true, m);
                }
                // Only players' computers say these.
                Sent::Picked { .. }
                | Sent::Brick { .. }
                | Sent::DropRider { .. }
                | Sent::Hurt { .. } => {}
            }
        }
    }

    fn tell_rides(&mut self) {
        let n = self.game.world.players.len();
        self.rides.resize(n, None);
        for i in 0..n {
            let id = i as u16;
            let carrier = self.game.world.players[i].attached_to;
            if self.rides[i] != carrier {
                self.rides[i] = carrier;
                self.say(To::Others(id), true, ToClient::Ride { id, carrier });
            }
        }
        for k in 0..self.people.len() {
            let (id, knows) = (self.people[k].id, self.people[k].rides);
            let carrier = self.game.world.players[id as usize].attached_to;
            if knows == carrier {
                continue;
            }
            self.people[k].rides = carrier;
            // When his carrier or he himself died or left, he knows.
            let up = |id: u16| {
                let p = self.game.world.players.get(id as usize);
                p.is_some_and(|p| p.in_game && !p.is_dead() && !p.left)
            };
            if carrier.is_none() && !(up(id) && knows.is_some_and(up)) {
                continue;
            }
            self.say(To::One(id), true, ToClient::Ride { id, carrier });
        }
    }

    fn tell_positions(&mut self, now: u32) {
        for b in &mut self.bots {
            let p = &self.game.world.players[b.id as usize];
            if let Some(at) = b.teller.tell(p, now, self.wait) {
                b.at = Some(at);
                self.out.push(Out {
                    to: To::All,
                    reliable: at.flash,
                    message: ToClient::Position { id: b.id, at },
                });
            }
        }
    }

    fn tell_greens(&mut self) {
        let w = &self.game.world;
        let tick = w.tick;
        let now: Vec<Known> = (w.greens.list.iter())
            .map(|g| {
                let goes = tick.wrapping_add(g.remaining_ticks);
                (g.px, g.py, g.prize_id, goes)
            })
            .collect();
        if now == self.greens {
            return;
        }
        // Greens only join at the end or drop out: both lists are in order.
        let mut new = now.iter().peekable();
        let mut gone = Vec::new();
        for g in &self.greens {
            if new.peek() == Some(&g) {
                new.next();
            } else if (g.3.wrapping_sub(tick) as i32) > 0 {
                gone.push((g.0, g.1));
            }
        }
        let new: Vec<Known> = new.copied().collect();
        for (x, y) in gone {
            self.all(ToClient::GreenGone {
                x: x as i32,
                y: y as i32,
            });
        }
        for m in greens(&new, tick, self.now) {
            self.all(m);
        }
        self.greens = now;
    }

    fn tell_flags_and_mode(&mut self) {
        let w = &self.game.world;
        if self.doors != Some(w.map.doors_closed) {
            self.doors = Some(w.map.doors_closed);
            let m = ToClient::Doors(w.map.doors_closed);
            self.all(m);
        }
        if self.game.world.flag_game.flags != self.flags {
            self.flags = self.game.world.flag_game.flags.clone();
            let m = ToClient::Flags(self.flags.iter().map(wire::flag).collect());
            self.all(m);
        }
        for e in std::mem::take(&mut self.game.events) {
            if let Some(n) = wire::news(&e) {
                self.all(ToClient::FlagNews(n));
            }
        }
        self.scores
            .resize(self.game.world.players.len(), Score::default());
        for i in 0..self.scores.len() {
            let score = self.game.world.players[i].score();
            if self.scores[i] != score {
                self.scores[i] = score;
                let id = i as u16;
                let score = wire::score(&score);
                self.all(ToClient::Score { id, score });
            }
        }
        let view = self.game.mode.view();
        if view != self.round {
            self.round = view;
            if let Some(v) = view {
                self.all(ToClient::Round(wire::round(&v)));
            }
        }
        self.tell_duel();
        for o in std::mem::take(&mut self.game.mode_out) {
            self.all(ToClient::Says(wire::said(&o)));
        }
    }

    /// After a reset, at once: what is gained in the next moment is counted
    /// from nothing.
    fn tell_no_score(&mut self, id: u16) {
        let had = self.scores.get_mut(id as usize).map(std::mem::take);
        if had.is_some_and(|s| s != Score::default()) {
            let score = wire::score(&Score::default());
            self.all(ToClient::Score { id, score });
        }
    }

    /// Base Duel: the match when it changes, its stats when a round ends
    /// and every second of one.
    fn tell_duel(&mut self) {
        let Some(shown) = self.game.mode.duel_shown() else {
            return;
        };
        let still = Some(Show { ticks: 0, ..shown });
        let news = self.duel != still;
        if news {
            self.duel = still;
            self.all(ToClient::Match(wire::duel(&shown)));
        }
        if news || shown.phase == 3 && shown.ticks.is_multiple_of(100) {
            for which in 0..3 {
                // The other two only change with the match.
                if news || which == 1 {
                    let m = self.stats(which);
                    self.all(m);
                }
            }
        }
    }

    fn stats(&self, which: u8) -> ToClient {
        let table = self.game.mode.stats().and_then(|r| match which {
            0 => r.last_match.as_ref(),
            1 => r.this_match.as_ref(),
            _ => r.last_round.as_ref(),
        });
        ToClient::Stats {
            which,
            stats: table.map(wire::stats),
        }
    }

    fn tell_bot_chat(&mut self) {
        for (freq, from, text) in std::mem::take(&mut self.game.bots.warzone_chat) {
            for i in 0..self.people.len() {
                let id = self.people[i].id;
                if self.game.world.players[id as usize].frequency == freq {
                    let m = ToClient::Chat {
                        kind: ChatKind::Team,
                        from,
                        text: text.clone(),
                    };
                    self.say(To::One(id), true, m);
                }
            }
        }
    }

    /// Bots hear what people say, and answer commands (`!behavior`). The
    /// host is their operator, as he is alone.
    fn bots_hear(&mut self, id: u16, kind: ChatKind, to: u16, text: &str) {
        let Some(p) = self.people.iter().find(|p| p.id == id) else {
            return;
        };
        let (kind, to) = match kind {
            ChatKind::Public => (ChatType::Public, None),
            ChatKind::Team => (ChatType::Team, None),
            ChatKind::Private if self.bots.iter().any(|b| b.id == to) => {
                (ChatType::Private, Some(to))
            }
            _ => return,
        };
        let level = if p.host {
            OPERATOR_LEVEL
        } else {
            DEFAULT_SECURITY_LEVEL
        };
        let game = &mut self.game;
        let answers = (game.bots).hear(&game.world, Some(id), &p.name, level, kind, to, text);
        for (from, answer) in answers {
            let (to, kind, text) = match answer {
                Reply::Public(text) => (To::All, ChatKind::Public, text),
                Reply::Private { to, text } => {
                    let who = (self.people.iter()).find(|p| p.name.eq_ignore_ascii_case(&to));
                    let Some(p) = who else { continue };
                    (To::One(p.id), ChatKind::Private, text)
                }
            };
            let text = net::msg::cut(&text, net::msg::MAX_TEXT).to_owned();
            self.say(to, true, ToClient::Chat { kind, from, text });
        }
    }
}

/// Greens as messages, not too many in one.
fn greens(list: &[Known], tick: u32, now: u32) -> Vec<ToClient> {
    let green = |&(x, y, prize, goes): &Known| net::msg::Green {
        x: x as i32,
        y: y as i32,
        prize: prize.clamp(-128, 127) as i8,
        until: goes.wrapping_sub(tick).wrapping_add(now),
    };
    list.chunks(MOST)
        .map(|c| ToClient::Greens(c.iter().map(green).collect()))
        .collect()
}

impl Arena for Host {
    fn enter(&mut self, name: &str, ship: u8, host: bool) -> (u16, Flying) {
        let w = &mut self.game.world;
        let freq = w.entry_frequency(u16::MAX);
        let id = w.add_remote(wire::kind(ship), freq);
        let flying = wire::flying(&w.players[id as usize]);
        self.game.names.retain(|n| n.0 != id);
        self.game.names.push((id, name.to_owned()));
        // He takes the place of somebody who left: nothing told of him yet.
        self.rides.resize(self.game.world.players.len(), None);
        self.scores
            .resize(self.game.world.players.len(), Score::default());
        self.rides[id as usize] = None;
        self.scores[id as usize] = Score::default();
        self.recorder.enter(id, name);
        if host {
            self.game.bots.owner = name.to_owned();
            // He hasn't seen the bots yet, and counts his orders anew.
            self.lineup = None;
            self.order = 0;
        }
        self.people.push(Person {
            id,
            name: name.to_owned(),
            host,
            rides: None,
            brick: None,
            warps: 0,
            obeyed: 0,
        });
        (id, flying)
    }

    fn leave(&mut self, id: u16) {
        self.recorder.leave(id);
        self.people.retain(|p| p.id != id);
        self.game.names.retain(|n| n.0 != id);
        self.game.world.outside(|w| w.remove_player(id));
        if let Some(r) = self.rides.get_mut(id as usize) {
            *r = None;
        }
    }

    fn score(&self, id: u16) -> net::msg::Score {
        let p = self.game.world.players.get(id as usize);
        p.map(|p| wire::score(&p.score())).unwrap_or_default()
    }

    /// (What differs is told to everybody after the next tick.)
    fn set_score(&mut self, id: u16, score: net::msg::Score) {
        if let Some(p) = self.game.world.players.get_mut(id as usize) {
            p.set_score(wire::sim_score(&score));
            self.recorder.scored(id, score.points, score.kill_points);
        }
    }

    fn known(&mut self, id: u16, key: Option<net::player::Id>) {
        self.recorder.known(id, key);
    }

    fn take_news(&mut self, all: bool) -> Vec<server::arena::News> {
        self.recorder.take(all)
    }

    fn end(&mut self) {
        self.recorder.end();
    }

    fn reset_scores(&mut self) {
        for p in self.game.world.players.iter_mut().filter(|p| !p.left) {
            p.set_score(Score::default());
        }
        self.recorder.reset();
        for id in 0..self.scores.len() {
            self.tell_no_score(id as u16);
        }
    }

    fn bot_name(&self, id: u16) -> Option<String> {
        let b = self.bots.iter().find(|b| b.id == id)?;
        Some(b.name.clone())
    }

    fn stats(&self, id: u16, period: Period) -> Stats {
        self.recorder.stats(id, period)
    }

    fn names(&self) -> Vec<String> {
        self.bots.iter().map(|b| b.name.clone()).collect()
    }

    fn show(&mut self, id: u16) -> Vec<ToClient> {
        let mut all = Vec::new();
        for b in &self.bots {
            all.push(ToClient::Entered {
                id: b.id,
                name: b.name.clone(),
                flying: b.flying,
                already: true,
                bot: true,
            });
            if let Some(at) = b.at {
                all.push(ToClient::Position { id: b.id, at });
            }
        }
        all.extend(self.doors.map(ToClient::Doors));
        let w = &self.game.world;
        all.extend(greens(&self.greens, w.tick, self.now));
        // Bricks laid together go together.
        for bricks in (w.map.bricks)
            .chunk_by(|a, b| (a.frequency, a.remaining_ticks) == (b.frequency, b.remaining_ticks))
        {
            all.push(ToClient::Bricks {
                // Laid before his time: nobody's.
                id: u16::MAX,
                freq: bricks[0].frequency,
                until: self.now.wrapping_add(bricks[0].remaining_ticks),
                tiles: bricks.iter().map(|b| (b.x as u16, b.y as u16)).collect(),
            });
        }
        for (i, &carrier) in self.rides.iter().enumerate() {
            if carrier.is_some() {
                let id = i as u16;
                all.push(ToClient::Ride { id, carrier });
            }
        }
        all.push(ToClient::Flags(self.flags.iter().map(wire::flag).collect()));
        for (i, score) in self.scores.iter().enumerate() {
            let i = i as u16;
            if *score != Score::default() && i != id && self.here(i) {
                let score = wire::score(score);
                all.push(ToClient::Score { id: i, score });
            }
        }
        all.extend(self.round.map(|v| ToClient::Round(wire::round(&v))));
        if let Some(s) = self.game.mode.duel_shown() {
            all.push(ToClient::Match(wire::duel(&s)));
            all.extend((0..3).map(|which| self.stats(which)));
        }
        all
    }

    fn hear(&mut self, id: u16, m: &ToServer, now: u32) -> bool {
        let w = &mut self.game.world;
        let up = {
            let p = &w.players[id as usize];
            p.in_game && !p.is_dead() && !p.spectating
        };
        match m {
            ToServer::Position(at) => {
                // From before the mode sent him elsewhere: it no longer counts.
                if let Some(p) = self.people.iter_mut().find(|p| p.id == id) {
                    if p.warps != at.warps {
                        return true;
                    }
                    p.obeyed = at.warps;
                }
                let age = wire::age(now, at.time);
                w.outside(|w| w.move_remote(id, &wire::state(at), age));
            }
            ToServer::Flying(f) => {
                if !w.allows_ship(wire::kind(f.ship)) {
                    return false;
                }
                w.outside(|w| {
                    w.set_remote(id, wire::kind(f.ship), f.freq, f.spectating, f.entries)
                });
            }
            ToServer::Shot(shot) => {
                let Some(mut s) = wire::sim_shot(id, shot) else {
                    return false;
                };
                s.kind = w.allowed(id, s.kind);
                let mut shot = *shot;
                shot.weapon = wire::weapon(&s.kind).unwrap_or(shot.weapon);
                if let Some(age) = wire::shot_age(now, &shot) {
                    w.outside(|w| w.fire_remote(&s, age));
                }
                self.say(
                    To::Others(id),
                    wire::is_mine(&shot),
                    ToClient::Shot { id, shot },
                );
            }
            ToServer::Died(d) => {
                if w.players[id as usize].is_dead() {
                    return false;
                }
                let mut death = *d;
                if (w.players.get(d.killer as usize)).is_none_or(|k| k.left) {
                    death.killer = id;
                }
                w.outside(|w| w.died_remote(id, death.killer, &wire::dead_state(&death)));
                if (self.people.iter()).any(|p| p.id == id && p.obeyed != p.warps) {
                    self.game.mode.missed_warp(id);
                }
                self.say(To::Others(id), true, ToClient::Killed { id, death });
            }
            ToServer::Picked { x, y } => {
                let at = (i64::from(*x), i64::from(*y));
                let list = &mut w.greens.list;
                if let Some(i) = list.iter().position(|g| (g.px, g.py) == at) {
                    list.remove(i);
                }
            }
            ToServer::Brick { x, y, direction } => {
                // One at a time, and where his ship is.
                let p = &w.players[id as usize];
                let near = |a: i16, b: i64| (i64::from(a) - b / UNITS_PER_PIXEL).abs() < 1000;
                let map = 0..1024 * 16;
                let there = map.contains(x) && map.contains(y);
                let delay = w.ships[p.kind.index()].weapons.bomb_fire_delay as u32;
                let tick = w.tick;
                let me = self.people.iter_mut().find(|p| p.id == id);
                let Some(me) = me else { return false };
                let again = (me.brick).is_some_and(|t| tick.wrapping_sub(t) < delay / 2);
                if up && there && !again && near(*x, p.ship.x) && near(*y, p.ship.y) {
                    me.brick = Some(tick);
                    w.outside(|w| w.brick_for(id, (*x).into(), (*y).into(), *direction));
                }
            }
            ToServer::Ride(carrier) => {
                if let Some(p) = self.people.iter_mut().find(|p| p.id == id) {
                    p.rides = *carrier;
                }
                if carrier.is_none_or(|c| up && w.may_ride(id, c)) {
                    w.outside(|w| w.ride(id, *carrier));
                }
            }
            ToServer::DropRider(rider) => {
                let his = (w.players.get(*rider as usize))
                    .is_some_and(|p| !p.left && p.attached_to == Some(id));
                if his {
                    w.outside(|w| w.drop_rider(*rider));
                }
            }
            ToServer::Bots { order, bots } => {
                let host = self.people.iter().any(|p| p.id == id && p.host);
                let wants = orders::lineup(bots, Some);
                let (Some(wants), true) = (wants, host) else {
                    self.log
                        .push(format!("player {id}: order for bots refused"));
                    return false;
                };
                let had = &mut self.game.bots.lineup;
                let new = orders::merge(had, wants);
                let brief = |l: &Lineup| {
                    let held = l.bots.iter().filter(|b| b.held).count();
                    (l.bots.len(), held, l.deploy_all, l.dispersal)
                };
                if brief(had) != brief(&new) {
                    let (n, held, deploy, how) = brief(&new);
                    self.log.push(format!(
                        "the host's bots: {n}, {held} called back, deploy {deploy}, {how:?}"
                    ));
                }
                *had = new;
                // Always answered, so that he knows it arrived.
                self.order = *order;
                self.lineup = None;
            }
            ToServer::Hurt(list) => {
                let duel = self.game.mode.stats().is_some();
                for h in list.iter().take(64) {
                    let by = h.by;
                    let weapon = Class::ALL.get(h.weapon as usize).copied();
                    let real = (w.players.get(by as usize)).is_some_and(|p| !p.left);
                    let (Some(weapon), true) = (weapon, real) else {
                        continue;
                    };
                    let amount = h.amount.min(100_000);
                    (self.recorder).hurt(id, by, weapon, h.hits.min(200).into(), amount.into());
                    // Base Duel's own stats read it from the arena.
                    if duel {
                        w.outside(|w| {
                            w.events.push(sim::world::Event::Damaged {
                                player: id,
                                bomb: false,
                                amount,
                                by,
                                weapon,
                            })
                        });
                    }
                }
            }
            ToServer::ScoreReset => {
                w.players[id as usize].set_score(Score::default());
                self.recorder.reset_own(id);
                self.tell_no_score(id);
            }
            ToServer::Chat { kind, to, text } => {
                // The mode's own commands first (Base Duel's `.startbd`).
                if *kind != ChatKind::Public || !self.game.mode_command_of(id, text) {
                    self.bots_hear(id, *kind, *to, text);
                }
            }
            ToServer::Hello { .. }
            | ToServer::Look { .. }
            | ToServer::Ask { .. }
            | ToServer::Records(_)
            | ToServer::Stats { .. }
            | ToServer::Signer { .. }
            | ToServer::Signed { .. }
            | ToServer::Differs { .. }
            | ToServer::Remembers(_)
            | ToServer::Whole
            | ToServer::Leaving
            | ToServer::Notes(_)
            | ToServer::Offer(_)
            | ToServer::Gift { .. }
            | ToServer::SyncAsk(_) => {}
        }
        true
    }

    fn tick(&mut self, now: u32) {
        self.now = now;
        let people: Vec<u16> = self.people.iter().map(|p| p.id).collect();
        self.game.host_tick(&people);
        self.recorder.tick(&self.game, &self.game.mode_out);
        self.tell_bots();
        self.tell_sent(now);
        self.tell_rides();
        self.tell_positions(now);
        self.tell_greens();
        self.tell_flags_and_mode();
        self.tell_bot_chat();
        self.tell_lineup();
    }

    fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }
}
