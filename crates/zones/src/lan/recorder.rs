//! Watches the arena a beacon runs and writes down what everybody does, for
//! the zone's record book (owner, 2026-12-24). Kills on bots count apart
//! from kills on people. Bots stand in a match's table, but have no record.

use crate::game::Game;
use modes::king::Cause;
use modes::{ModeKind, Out};
use net::player::Id;
use server::arena::News;
use server::chain::{Deed, Party, What};
use server::records::{kings, KING};
use server::records::{Entrant, Head, Match, Number, Period, Record, Stats};
use sim::weapon::Class;
use sim::world::Event;
use std::collections::BTreeMap;

/// Ship and flag time is looked at this often.
const EVERY: u32 = 10;
/// A visit or an unfinished flag game shorter than this, with no kill in
/// it, isn't kept.
const SHORT: u32 = 6000;
/// Lines in a match's table, but for people with a record.
const MOST_LINES: usize = 300;

#[derive(Clone, Debug)]
struct Who {
    /// This stay's own number.
    stay: u32,
    /// A bot's stay in the world: another one in his place has another.
    came: u32,
    key: Option<Id>,
    bot: bool,
    name: String,
    /// Kills since his last death.
    run: u64,
    /// The last hit he took: from whom, of what.
    hit: Option<(u16, Class)>,
    /// What he did since he came in, and since the last score reset.
    all: Stats,
    reset: Stats,
    /// And in this game: also before he left and came back.
    game: Stats,
    /// As last seen: points, and those of them for kills; flags carried;
    /// ship and team.
    points: (i64, i64),
    flags: u64,
    flying: (usize, u16, bool),
    /// Has a crown, for so many ticks now.
    crown: bool,
    reign: u32,
}

/// What is being played.
struct Open {
    kind: &'static str,
    start: u64,
    ticks: u32,
    /// The stays each entrant came for.
    lines: Vec<(Vec<u32>, Entrant)>,
}

#[derive(Default)]
pub struct Recorder {
    /// By player number.
    who: Vec<Option<Who>>,
    stays: u32,
    people: BTreeMap<Id, (String, Record<Id>)>,
    /// What happened to people since the last cut.
    deeds: Vec<Deed<Id>>,
    /// Who left while a game was on: his part of it.
    away: BTreeMap<Id, Stats>,
    open: Option<Open>,
    /// What was done up to where matches ended or began.
    cuts: Vec<News>,
    version: String,
    tick: u32,
    /// A game ended in this tick.
    ended: bool,
}

fn unix_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What a match is in this arena, and whether it begins by itself.
fn kind_of(game: &Game) -> (&'static str, bool) {
    let f = &game.world.arena.flags;
    match game.mode_info.kind {
        ModeKind::BaseDuel(_) => ("Base Duel", false),
        ModeKind::KillerWasp(_) => ("Killer Wasp", false),
        ModeKind::TeamVersus(_) => ("Team versus", false),
        ModeKind::Turf(_) => ("Turf round", false),
        ModeKind::King => (KING, false),
        _ if !game.world.flags_off && f.max_flags > 0 && (0..=1).contains(&f.flag_mode) => {
            ("Flag game", true)
        }
        _ => ("Visit", true),
    }
}

impl Recorder {
    /// `version`: the zone's, noted beside each match.
    pub fn new(version: &str) -> Recorder {
        Recorder {
            version: version.to_owned(),
            ..Default::default()
        }
    }

    fn put(&mut self, id: u16, who: Option<Who>) {
        let i = id as usize;
        if self.who.len() <= i {
            self.who.resize(i + 1, None);
        }
        self.who[i] = who;
    }

    fn new_who(&mut self, name: &str, bot: bool) -> Who {
        self.stays = self.stays.wrapping_add(1);
        Who {
            stay: self.stays,
            came: 0,
            key: None,
            bot,
            name: name.to_owned(),
            run: 0,
            hit: None,
            all: Stats::default(),
            reset: Stats::default(),
            game: Stats::default(),
            points: (0, 0),
            flags: 0,
            flying: (0, 0, false),
            crown: false,
            reign: 0,
        }
    }

    fn new_bot(&mut self, game: &Game, id: u16) {
        let mut w = self.new_who(&game.player_name(id), true);
        w.came = game.world.players[id as usize].stay;
        self.put(id, Some(w));
    }

    pub fn enter(&mut self, id: u16, name: &str) {
        let w = self.new_who(name, false);
        self.put(id, Some(w));
    }

    pub fn known(&mut self, id: u16, key: Option<Id>) {
        if let Some(Some(w)) = self.who.get_mut(id as usize) {
            w.key = key;
            if let Some(s) = key.and_then(|k| self.away.remove(&k)) {
                w.game.merge(&s);
            }
        }
    }

    /// His score was set from outside: that is nothing he did now.
    pub fn scored(&mut self, id: u16, points: i64, kill_points: i64) {
        if let Some(Some(w)) = self.who.get_mut(id as usize) {
            w.points = (points, kill_points);
        }
    }

    /// `?scorereset`.
    pub fn reset_own(&mut self, id: u16) {
        self.scored(id, 0, 0);
        if let Some(Some(w)) = self.who.get_mut(id as usize) {
            w.reset = Stats::default();
        }
    }

    /// The host reset everybody's scores.
    pub fn reset(&mut self) {
        for id in 0..self.who.len() {
            self.reset_own(id as u16);
        }
    }

    pub fn stats(&self, id: u16, period: Period) -> Stats {
        let of = |w: &Who| match period {
            Period::Forever => w.all.clone(),
            Period::Reset => w.reset.clone(),
            Period::Game => w.game.clone(),
        };
        self.get(id).map(of).unwrap_or_default()
    }

    /// A game is over: `?stats game` begins anew.
    fn game_over(&mut self) {
        self.away.clear();
        for w in self.who.iter_mut().flatten() {
            w.game = Stats::default();
        }
    }

    pub fn leave(&mut self, id: u16) {
        // (ASSS: flags of one who leaves are neutral drops.)
        let flags = self.get(id).map_or(0, |w| w.flags);
        self.add(id, Number::NeutralDrops, flags);
        let crown = self.get(id).is_some_and(|w| w.crown);
        self.add(id, Number::CrownsLeft, crown.into());
        if let Some((k, s)) = self.get(id).and_then(|w| Some((w.key?, w.game.clone()))) {
            self.away.insert(k, s);
        }
        self.put(id, None);
        let anybody = self.who.iter().flatten().any(|w| !w.bot);
        let goes_on = |o: &Open| !matches!(o.kind, "Visit" | "Flag game");
        if !anybody && !self.open.as_ref().is_none_or(goes_on) {
            self.close("not finished");
        }
    }

    /// The beacon ends.
    pub fn end(&mut self) {
        self.close("not finished");
    }

    /// Unless `all`, only when a match began or ended, or something happened
    /// to somebody with a record.
    pub fn take(&mut self, all: bool) -> Vec<News> {
        if !all && self.cuts.is_empty() && self.deeds.is_empty() {
            return Vec::new();
        }
        self.cut(None, None);
        std::mem::take(&mut self.cuts)
    }

    /// What was done until now goes before what comes.
    fn cut(&mut self, end: Option<Option<Match>>, begin: Option<(String, u64)>) {
        let people = std::mem::take(&mut self.people);
        self.cuts.push(News {
            deeds: std::mem::take(&mut self.deeds),
            people: (people.into_iter())
                .map(|(key, (name, r))| (key, name, r))
                .collect(),
            end,
            begin,
        });
    }

    fn get(&self, id: u16) -> Option<&Who> {
        self.who.get(id as usize)?.as_ref()
    }

    /// His own record, if he has one.
    fn record(&mut self, id: u16) -> Option<&mut Record<Id>> {
        let w = self.who.get(id as usize)?.as_ref()?;
        let r = self.people.entry(w.key?).or_default();
        r.0.clone_from(&w.name);
        Some(&mut r.1)
    }

    /// His line in the match being played.
    fn line(&mut self, id: u16) -> Option<&mut Entrant> {
        let w = self.who.get(id as usize)?.as_ref()?;
        let lines = &mut self.open.as_mut()?.lines;
        // Who comes back goes on in his line.
        let same =
            |l: &(Vec<u32>, Entrant)| l.0.contains(&w.stay) || w.key.is_some() && l.1.key == w.key;
        let i = match lines.iter().position(same) {
            Some(i) => i,
            // (Bots and people without a record can come and go without end.)
            None if w.key.is_none() && lines.len() >= MOST_LINES => return None,
            None => {
                lines.push((
                    Vec::new(),
                    Entrant {
                        key: w.key,
                        bot: w.bot,
                        ..Default::default()
                    },
                ));
                lines.len() - 1
            }
        };
        let (stays, e) = &mut lines[i];
        if !stays.contains(&w.stay) {
            stays.push(w.stay);
        }
        e.name.clone_from(&w.name);
        Some(e)
    }

    fn add(&mut self, id: u16, number: Number, n: u64) {
        if n == 0 {
            return;
        }
        if let Some(Some(w)) = self.who.get_mut(id as usize) {
            for s in [&mut w.all, &mut w.reset, &mut w.game] {
                s.add(number, n);
            }
        }
        if let Some(r) = self.record(id) {
            r.stats.add(number, n);
        }
        if let Some(l) = self.line(id) {
            l.stats.add(number, n);
        }
    }

    fn party(&self, id: u16) -> Party<Id> {
        match self.get(id) {
            Some(w) if w.bot => Party::Bot(w.name.clone()),
            Some(w) => (w.key).map_or_else(|| Party::Other(w.name.clone()), Party::Person),
            None => Party::Other(String::new()),
        }
    }

    /// Written down one by one, if it concerns somebody with a record.
    fn tell(&mut self, what: What<Id>) {
        let of = |p: &Party<Id>| p.person().is_some();
        let concerns = match &what {
            What::Kill { dead, by, .. } => of(dead) || of(by),
            What::Took { who, .. }
            | What::Dropped { who, .. }
            | What::Claimed { who }
            | What::Tag { who } => of(who),
            What::Told(_) => self.open.is_some(),
        };
        if concerns {
            let at = self.open.as_ref().map_or(0, |o| o.ticks / 100);
            self.deeds.push(Deed { at, what });
        }
    }

    /// He used or took one of these on his own computer.
    pub fn used(&mut self, id: u16, what: Number) {
        self.add(id, what, 1);
    }

    /// Hits player `id` took.
    pub fn hurt(&mut self, id: u16, by: u16, weapon: Class, hits: u64, amount: u64) {
        self.add(id, Number::Taken, amount);
        if by != id {
            self.add(by, Number::Given, amount);
            self.add(by, Number::HitsBullet.row(weapon as usize), hits);
        }
        if let Some(Some(w)) = self.who.get_mut(id as usize) {
            w.hit = Some((by, weapon));
        }
    }

    fn killed(&mut self, game: &Game, player: u16, killer: u16) {
        let bot = |r: &Self, id| r.get(id).is_some_and(|w| w.bot);
        let p = |id: u16| game.world.players.get(id as usize);
        let (Some(dead), Some(by)) = (p(player), p(killer)) else {
            return;
        };
        let last = (self.who.get_mut(player as usize))
            .and_then(Option::as_mut)
            .map(|w| {
                w.run = 0;
                w.hit.take()
            });
        let with = last.flatten().filter(|h| h.0 == killer);
        self.tell(What::Kill {
            dead: self.party(player),
            by: self.party(killer),
            weapon: with.map(|h| h.1 as u8),
        });
        self.add(player, Number::DeathsShip1.row(dead.kind.index()), 1);
        if self.get(player).is_some_and(|w| w.flags > 0) {
            self.add(killer, Number::FlagKills, 1);
            self.add(player, Number::FlagDeaths, 1);
        }
        if player == killer {
            self.add(player, Number::DeathsOwn, 1);
            return;
        }
        let (dead_bot, by_bot) = (bot(self, player), bot(self, killer));
        if let Some(k) = game.mode.king() {
            let of = if dead_bot {
                Number::CrownKillsBots
            } else {
                Number::CrownKills
            };
            self.add(killer, of, k.had_crown(player).into());
            self.add(killer, Number::CrownedKills, k.had_crown(killer).into());
        }
        self.add(
            player,
            if by_bot {
                Number::DeathsBots
            } else {
                Number::DeathsPeople
            },
            1,
        );
        if dead.frequency == by.frequency {
            self.add(killer, Number::TeamKills, 1);
            self.add(player, Number::TeamDeaths, 1);
            self.add(killer, Number::TeamKillsBots, dead_bot.into());
            return;
        }
        self.add(
            killer,
            if dead_bot {
                Number::KillsBots
            } else {
                Number::KillsPeople
            },
            1,
        );
        self.add(killer, Number::KillsShip1.row(by.kind.index()), 1);
        if let Some((_, weapon)) = with {
            self.add(killer, Number::WithBullet.row(weapon as usize), 1);
        }
        let run = (self.who.get_mut(killer as usize))
            .and_then(Option::as_mut)
            .map_or(0, |w| {
                w.run += 1;
                w.run
            });
        self.add(killer, Number::Streak, run);
        if let Some(beaten) = self.get(player).and_then(|w| w.key) {
            if let Some(r) = self.record(killer) {
                *r.beaten.entry(beaten).or_default() += 1;
            }
        }
    }

    fn took(&mut self, id: u16, count: u32, won: bool) {
        self.tell(What::Took {
            who: self.party(id),
            count,
            won,
        });
    }

    fn event(&mut self, game: &Game, e: &Event) {
        match *e {
            Event::Killed { player, killer } => self.killed(game, player, killer),
            // (A person's own computer tells what hit him.)
            Event::Damaged {
                player,
                amount,
                by,
                weapon,
                ..
            } => {
                let here = game.world.players.get(player as usize);
                if here.is_some_and(|p| p.remote.is_none()) {
                    self.hurt(player, by, weapon, 1, amount.into());
                }
            }
            Event::Fired { player, kind } => {
                match kind {
                    sim::weapon::WeaponKind::Repel => self.add(player, Number::Repels, 1),
                    sim::weapon::WeaponKind::Burst { .. } => self.add(player, Number::Bursts, 1),
                    sim::weapon::WeaponKind::Decoy { .. } => self.add(player, Number::Decoys, 1),
                    _ => {}
                }
                if let Some(c) = Class::of(&kind) {
                    self.add(player, Number::ShotsBullet.row(c as usize), 1);
                }
            }
            // (Of people these three come by themselves: `used`.)
            // (A teammate's green isn't his.)
            Event::PrizeTaken {
                player,
                shared: false,
                ..
            } => self.add(player, Number::Greens, 1),
            Event::RocketStarted { player } => self.add(player, Number::Rockets, 1),
            Event::PortalPlaced { player } => self.add(player, Number::Portals, 1),
            Event::BricksDropped { player, count } => {
                self.add(player, Number::Bricks, (count > 0).into())
            }
            Event::Attached { player, carrier } => {
                self.add(player, Number::Rides, 1);
                self.add(carrier, Number::Riders, 1);
            }
            Event::FlagTaken { player, .. } => {
                self.took(player, 1, false);
                self.add(player, Number::FlagsTaken, 1)
            }
            Event::FlagsTransferred { to, count, .. } => {
                self.took(to, count.into(), true);
                self.add(to, Number::FlagsTaken, count.into());
                self.add(to, Number::FlagsWon, count.into());
            }
            Event::FlagsDropped { player, count } => {
                self.tell(What::Dropped {
                    who: self.party(player),
                    count: count.into(),
                });
                self.add(player, Number::FlagsDropped, count.into());
                // As ASSS (`basicstats.c`): losing them by dying is neither
                // a drop nor a neutral one.
                let p = game.world.players.get(player as usize);
                if let (Some(p), Some(w)) = (p, self.get(player)) {
                    if !p.is_dead() {
                        let same = w.flying == (p.kind.index(), p.frequency, p.spectating);
                        let which = if same {
                            Number::FlagDrops
                        } else {
                            Number::NeutralDrops
                        };
                        self.add(player, which, count.into());
                    }
                }
            }
            Event::FlagClaimed { player, .. } => {
                self.tell(What::Claimed {
                    who: self.party(player),
                });
                self.add(player, Number::FlagsClaimed, 1)
            }
            Event::FlagGameWon { frequency, points } => {
                self.won(game, frequency, Number::GamesWon, Number::GamesLost);
                self.close(&format!("Freq {frequency} won {points} points"));
                self.ended = true;
            }
            Event::FlagGameReset => {
                self.close("nobody won");
                self.ended = true;
            }
            _ => {}
        }
    }

    /// Everybody playing won or lost.
    fn won(&mut self, game: &Game, team: u16, won: Number, lost: Number) {
        for p in game
            .world
            .players
            .iter()
            .filter(|p| !p.left && !p.spectating)
        {
            self.add(p.id, if p.frequency == team { won } else { lost }, 1);
        }
    }

    fn mode(&mut self, game: &Game, o: &Out) {
        let duel = game.mode.duel_shown();
        if let Some(v) = game.mode.versus() {
            // (Who won and lost comes with its own numbers: who is out of
            // lives only watches the end.)
            let score = |t: usize| (v.score()[t], v.score()[1 - t]);
            let result = match o {
                Out::RoundStarted => {
                    self.close("not finished");
                    return self.begin(kind_of(game).0);
                }
                Out::MatchWon { team } => {
                    let (a, b) = score(usize::from(*team == 1));
                    format!("Freq {team} won {a} - {b}")
                }
                Out::MatchDrawn => format!("Draw {} - {}", score(0).0, score(0).1),
                // (Crowns switched on beside it.)
                _ => String::new(),
            };
            if !result.is_empty() {
                self.close(&result);
                self.ended = true;
                return;
            }
        }
        if let Some(w) = game.mode.wasp() {
            // A match is one game, rounds and all.
            let name = |t: u16| modes::wasp::game::TEAMS[usize::from(t == 1)];
            match o {
                Out::RoundStarted => {
                    self.begin(kind_of(game).0);
                    return;
                }
                Out::RoundWon { team } => {
                    let last = w.stats.last_round.as_ref();
                    let how = last
                        .and_then(|t| t.rounds.last())
                        .map_or_else(|| format!("{} won the round", name(*team)), |r| r.text());
                    self.tell(What::Told(how));
                    self.won(game, *team, Number::RoundsWon, Number::RoundsLost);
                    return;
                }
                Out::MatchWon { team } => {
                    self.won(game, *team, Number::MatchesWon, Number::MatchesLost);
                    let t = usize::from(*team == 1);
                    let (a, b) = (w.score()[t], w.score()[1 - t]);
                    self.close(&format!("{} won {a} - {b}", name(*team)));
                    self.ended = true;
                    return;
                }
                // (Crowns switched on beside it: as anywhere.)
                _ => {}
            }
        }
        match (o, &duel) {
            (Out::RoundStarted, _) => {
                // A turf round begins anew; a Base Duel goes on.
                if duel.is_none() {
                    self.close("not finished");
                }
                self.begin(kind_of(game).0);
            }
            (Out::RoundWon { team }, Some(_)) => {
                self.tell(What::Told(format!("Freq {team} won the round")));
                self.won(game, *team, Number::DuelsWon, Number::DuelsLost);
            }
            (Out::RoundWon { team }, None) => {
                self.won(game, *team, Number::RoundsWon, Number::RoundsLost);
                self.close(&format!("Freq {team} won"));
                self.ended = true;
            }
            (Out::MatchWon { team }, Some(d)) => {
                self.won(game, *team, Number::MatchesWon, Number::MatchesLost);
                let t = usize::from(*team == 1);
                let (a, b) = (d.score[t], d.score[1 - t]);
                self.close(&format!("Freq {team} won {a} - {b}"));
                self.ended = true;
            }
            (Out::Tag { player }, _) => {
                self.tell(What::Tag {
                    who: self.party(*player),
                });
                self.add(*player, Number::Tags, 1)
            }
            (Out::CrownsGiven { pilots }, _) => {
                // A match of its own, unless another is being played.
                if matches!(kind_of(game).0, KING | "Visit") {
                    self.close("not finished");
                    self.begin(KING);
                }
                for &id in pilots {
                    self.add(id, Number::KingRounds, 1);
                    if let Some(Some(w)) = self.who.get_mut(id as usize) {
                        w.reign = 0;
                    }
                }
            }
            (&Out::Crown { player, on, cause }, _) => self.crown(game, player, on, cause),
            (Out::KingWon { winners, points }, _) => {
                for p in (game.world.players.iter()).filter(|p| !p.left && !p.spectating) {
                    let won = winners.contains(&p.id);
                    self.add(
                        p.id,
                        if won {
                            Number::KingWon
                        } else {
                            Number::KingLost
                        },
                        1,
                    );
                    let points = if won { *points } else { 0 };
                    self.add(p.id, Number::KingPoints, points.max(0) as u64);
                }
                let names = winners.iter().filter_map(|&i| self.get(i));
                let names: Vec<String> = names.map(|w| w.name.clone()).collect();
                let result = kings(&names);
                if self.king_round() {
                    // (The points come after the table is closed otherwise.)
                    self.points(game);
                    self.close(&result);
                    self.ended = true;
                } else {
                    self.tell(What::Told(result));
                }
            }
            _ => {}
        }
    }

    fn king_round(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.kind == KING)
    }

    /// A crown came or went during a round.
    fn crown(&mut self, game: &Game, id: u16, on: bool, cause: Cause) {
        let number = match cause {
            Cause::Recovered if on => {
                if let Some(Some(w)) = self.who.get_mut(id as usize) {
                    w.reign = 0;
                }
                Number::CrownsBack
            }
            Cause::Deaths => Number::CrownsDied,
            Cause::Expired => Number::CrownsExpired,
            // (`?resetkoth` takes them too; and who left the arena was
            // counted then, somebody else may have his number.)
            Cause::Left => {
                let out =
                    (game.world.players.get(id as usize)).is_some_and(|p| p.spectating || p.left);
                if !out || !self.get(id).is_some_and(|w| w.crown) {
                    return;
                }
                Number::CrownsLeft
            }
            _ => return,
        };
        self.add(id, number, 1);
    }

    /// Points got since this was last looked at.
    fn points(&mut self, game: &Game) {
        for p in game.world.players.iter().filter(|p| !p.left) {
            let Some(Some(w)) = self.who.get_mut(p.id as usize) else {
                continue;
            };
            let (was, now) = (w.points, (p.points, p.kill_points));
            w.points = now;
            // (Points can only be lost by a reset.)
            let more = |a: i64, b: i64| a.saturating_sub(b).max(0) as u64;
            let flag = |s: (i64, i64)| s.0.saturating_sub(s.1);
            self.add(p.id, Number::KillPoints, more(now.1, was.1));
            self.add(p.id, Number::FlagPoints, more(flag(now), flag(was)));
        }
    }

    fn begin(&mut self, kind: &'static str) {
        if self.open.is_none() {
            let start = unix_time();
            self.cut(None, Some((kind.into(), start)));
            self.open = Some(Open {
                kind,
                start,
                ticks: 0,
                lines: Vec::new(),
            });
        }
    }

    /// What is being played is over.
    fn close(&mut self, result: &str) {
        let Some(o) = self.open.take() else { return };
        let mut entrants: Vec<Entrant> = (o.lines.into_iter())
            .map(|l| l.1)
            .filter(|e| !e.stats.is_empty())
            .collect();
        let played = |e: &&Entrant| !e.bot && e.stats.get(Number::Played) > 0;
        let people = entrants.iter().filter(played).count() as u32;
        let kills = |e: &Entrant| {
            !e.bot && e.stats.get(Number::KillsPeople) + e.stats.get(Number::KillsBots) > 0
        };
        let brief = result == "not finished" && o.ticks < SHORT && !entrants.iter().any(kills);
        if people == 0 || brief {
            return self.cut(Some(None), None);
        }
        entrants.sort_by_key(|e| (e.team, e.bot, std::cmp::Reverse(kills_of(e))));
        let visit = o.kind == "Visit";
        let over = Match {
            head: Head {
                start: o.start,
                seconds: o.ticks / 100,
                version: self.version.clone(),
                kind: o.kind.into(),
                result: if visit { String::new() } else { result.into() },
                people,
                ..Default::default()
            },
            entrants,
            ..Default::default()
        };
        self.cut(Some(Some(over)), None);
    }

    /// After each tick of the arena; `outs`: what its mode said in it.
    pub fn tick(&mut self, game: &Game, outs: &[Out]) {
        self.tick = self.tick.wrapping_add(1);
        for p in &game.world.players {
            let i = p.id;
            let new = self.get(i).is_none();
            if !p.left && p.remote.is_none() && new {
                self.new_bot(game, i);
            }
        }
        for o in outs.iter().filter(|o| **o == Out::RoundStarted) {
            self.mode(game, o);
        }
        for e in &game.world.events {
            self.event(game, e);
        }
        // (Before a match is closed by its end.)
        if let Some(v) = game.mode.versus() {
            for &(id, what, n) in &v.stats.fresh {
                self.add(id, Number::TvMatchesWon.row(what), n);
            }
        }
        if let Some(w) = game.mode.wasp() {
            for &(id, what, n) in &w.stats.fresh {
                self.add(id, wasp_number(what), n.into());
            }
        }
        for o in outs.iter().filter(|o| **o != Out::RoundStarted) {
            self.mode(game, o);
        }
        for p in game.world.players.iter().filter(|p| !p.left) {
            let Some(Some(w)) = self.who.get_mut(p.id as usize) else {
                continue;
            };
            w.flags = p.ship.flags.into();
            w.flying = (p.kind.index(), p.frequency, p.spectating);
            w.crown = game.mode.has_crown(p.id);
            w.reign = if w.crown { w.reign + 1 } else { 0 };
        }
        self.points(game);
        // Another bot may have come in the place of one in this very tick (what
        // happened in it was still the old one's doing). It has a name and
        // numbers of its own; and one that is renamed has the new name.
        for p in &game.world.players {
            let i = p.id;
            let Some(came) = self.get(i).filter(|w| w.bot).map(|w| w.came) else {
                continue;
            };
            if p.left || p.remote.is_some() {
                continue;
            }
            if came != p.stay {
                self.new_bot(game, i);
            } else if let Some(Some(w)) = self.who.get_mut(i as usize) {
                w.name = game.player_name(i);
            }
        }
        // (Only now: a bot that was killed and taken out was still a bot.)
        for p in game.world.players.iter().filter(|p| p.left) {
            if self.get(p.id).is_some_and(|w| w.bot) {
                self.put(p.id, None);
            }
        }
        if self.king_round() && !game.mode.king().is_some_and(|k| k.playing()) {
            // Everybody left, or crowns were switched off.
            self.close("not finished");
        }
        if std::mem::take(&mut self.ended) {
            self.game_over();
        }
        let anybody = self.who.iter().flatten().any(|w| !w.bot);
        let (kind, by_itself) = kind_of(game);
        if anybody && by_itself {
            self.begin(kind);
        }
        if let Some(o) = &mut self.open {
            o.ticks += 1;
        }
        if !self.tick.is_multiple_of(EVERY) || !anybody {
            return;
        }
        for p in game.world.players.iter().filter(|p| !p.left) {
            let (id, t) = (p.id, u64::from(EVERY));
            if p.spectating {
                self.add(id, Number::Watched, t);
                continue;
            }
            self.add(id, Number::Played, t);
            self.add(id, Number::TimeShip1.row(p.kind.index()), t);
            if p.ship.flags > 0 {
                self.add(id, Number::FlagTime, t);
            }
            if let Some(reign) = self.get(id).filter(|w| w.crown).map(|w| w.reign) {
                self.add(id, Number::CrownTime, t);
                self.add(id, Number::Reign, reign.into());
            }
            if let Some(l) = self.line(id) {
                l.team = p.frequency;
            }
        }
    }
}

/// A mode's own number under its name in the book.
pub fn wasp_number(s: modes::wasp::stats::Stat) -> Number {
    Number::KwMatchesWon.row(s as usize)
}

fn kills_of(e: &Entrant) -> u64 {
    e.stats.get(Number::KillsPeople) + e.stats.get(Number::KillsBots)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_book_knows_every_number_of_the_modes() {
        for &s in modes::wasp::stats::Stat::ALL {
            assert_eq!(super::wasp_number(s).name(), s.name());
        }
        for (i, n) in modes::versus_stats::NUMBERS.iter().enumerate() {
            let name = super::Number::TvMatchesWon.row(i).name();
            assert_eq!(name, format!("tv-{}", n.replace(' ', "-")));
        }
    }
}
