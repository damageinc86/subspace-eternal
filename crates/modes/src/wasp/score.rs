//! Killer Wasp's bookkeeping: who did what (owner, 2026-12-31: every number
//! that can be told of a pilot and his team). Only the computer that runs the
//! match keeps it.

use super::cargo::CargoNews;
use super::freighter::{FreighterNews, State};
use super::game::{Role, Wasp};
use super::scan::Upgrade;
use super::station::StationNews;
use super::stats::{How, Stat};
use super::{alive, TILE};
use sim::world::{Event, World};

/// Two kills within these ticks are a double kill.
const DOUBLE: u32 = 300;

pub(super) type Name<'a> = &'a dyn Fn(u16) -> String;

/// What isn't a number yet.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    /// By player: kills in this life, and the round's tick of the last one.
    run: Vec<(u32, Option<u32>)>,
    /// Who killed each team's queen last, and filled its last bay.
    queen_by: [Option<u16>; 2],
    bay_by: [Option<u16>; 2],
    /// Somebody was killed in this round.
    blood: bool,
    /// The freighter's place, and what is left of a tile.
    along: i64,
    rest: i64,
    /// Which team was behind in this match.
    behind: [bool; 2],
}

impl Wasp {
    /// `n` more of that for player `id`.
    pub(super) fn gain(&mut self, id: u16, what: Stat, n: u32, name: Name) {
        // (The one to practise with doesn't count.)
        if n == 0 || self.dummy == Some(id) {
            return;
        }
        if let Some(Some(team)) = self.teams.get(id as usize).copied() {
            self.stats.round.line(id, team, name).gain(what, n);
            self.stats.fresh.push((id, what, n));
        }
    }

    pub(super) fn count_match(&mut self) {
        self.tally = Tally::default();
    }

    pub(super) fn count_round(&mut self) {
        self.tally = Tally {
            behind: self.tally.behind,
            along: self.freighter.along,
            ..Tally::default()
        };
    }

    fn side(&self, id: u16) -> Option<u16> {
        self.teams.get(id as usize).copied().flatten()
    }

    fn role(&self, id: u16) -> Role {
        self.roles.get(id as usize).copied().unwrap_or_default()
    }

    /// At the start of a tick of a round: time, kills, attacks and shields.
    /// Everybody is still what he was when it happened.
    pub(super) fn count_tick(&mut self, world: &World, name: Name) {
        let n = world.players.len();
        self.tally.run.resize(n, (0, None));
        for id in 0..n as u16 {
            let Some(team) = self.side(id).filter(|_| self.dummy != Some(id)) else {
                continue;
            };
            self.stats.round.line(id, team, name).ticks += 1;
            let time = match self.role(id) {
                _ if !alive(world, id) => Stat::DeadTime,
                Role::Queen => Stat::QueenTime,
                Role::Warrior(Upgrade::Laser) => Stat::LaserTime,
                Role::Warrior(Upgrade::Mace) => Stat::MaceTime,
                Role::Warrior(_) => Stat::SwordTime,
                Role::Worker => Stat::WorkerTime,
            };
            self.gain(id, time, 1, name);
            if self.cargo.carried_by(id).is_some() {
                self.gain(id, Stat::PodTime, 1, name);
            }
        }
        for e in &world.events {
            match *e {
                Event::Killed { player, killer } => self.count_kill(player, killer, name),
                Event::Strikes { player, .. } => self.gain(player, Stat::Attacks, 1, name),
                Event::ShieldHit { player, by, .. } => {
                    self.gain(player, Stat::ShieldStops, 1, name);
                    self.gain(by, Stat::Stopped, 1, name);
                }
                _ => {}
            }
        }
    }

    fn count_kill(&mut self, player: u16, killer: u16, name: Name) {
        let (Some(his), role) = (self.side(player), self.role(player)) else {
            return;
        };
        let by = self.role(killer);
        let enemy = self.side(killer).is_some_and(|t| t != his);
        self.gain(
            player,
            match role {
                Role::Queen => Stat::DeathsQueen,
                Role::Warrior(_) => Stat::DeathsWarrior,
                Role::Worker => Stat::DeathsWorker,
            },
            1,
            name,
        );
        let pod = self.cargo.carried_by(player).is_some();
        self.gain(player, Stat::WithPod, pod.into(), name);
        if let Some(r) = self.tally.run.get_mut(player as usize) {
            r.0 = 0;
        }
        if role == Role::Queen {
            self.tally.queen_by[his as usize] = Some(killer).filter(|_| enemy);
        }
        if !enemy {
            return;
        }
        let from = match by {
            Role::Queen => Stat::ByQueens,
            _ => Stat::ByWarriors,
        };
        self.gain(player, from, 1, name);
        self.gain(
            killer,
            match role {
                Role::Queen => Stat::KilledQueens,
                Role::Warrior(_) => Stat::KilledWarriors,
                Role::Worker => Stat::KilledWorkers,
            },
            1,
            name,
        );
        let with = match by {
            Role::Queen => Some(Stat::KillsDash),
            Role::Warrior(Upgrade::Laser) => Some(Stat::KillsLaser),
            Role::Warrior(Upgrade::Mace) => Some(Stat::KillsMace),
            Role::Warrior(_) => Some(Stat::KillsSword),
            // (He fell himself before word of his kill came.)
            Role::Worker => None,
        };
        if let Some(s) = with {
            self.gain(killer, s, 1, name);
        }
        self.gain(killer, Stat::KilledCarriers, pod.into(), name);
        let dock = self.freighter.dock;
        if dock.contains(&Some(player)) {
            self.gain(killer, Stat::KilledPushers, 1, name);
            let blocked = matches!(self.freighter.state,
                State::Blocked { pusher, .. } if pusher == his);
            // (Who saves himself isn't counted.)
            let mate = dock[1 - his as usize].is_some_and(|m| m != killer);
            self.gain(killer, Stat::Saves, (blocked && mate).into(), name);
        }
        let first = !std::mem::replace(&mut self.tally.blood, true);
        self.gain(killer, Stat::FirstKills, first.into(), name);
        let now = self.stats.round.ticks;
        if let Some(r) = self.tally.run.get_mut(killer as usize) {
            let double = r.1.is_some_and(|t| now.saturating_sub(t) <= DOUBLE);
            *r = (r.0 + 1, Some(now));
            let run = r.0;
            self.gain(killer, Stat::Streak, run, name);
            self.gain(killer, Stat::Doubles, double.into(), name);
        }
    }

    pub(super) fn count_station(&mut self, n: &StationNews, before: &[Option<u16>], name: Name) {
        match *n {
            StationNews::Claimed { by, station, .. } => {
                self.gain(by, Stat::Claims, 1, name);
                let taken = before.get(station).copied().flatten().is_some();
                self.gain(by, Stat::Taken, taken.into(), name);
            }
            StationNews::Upgraded { player, upgrade } => {
                self.gain(player, Stat::upgrade(upgrade), 1, name);
            }
            StationNews::PutOut(id) => self.gain(id, Stat::PutOut, 1, name),
            StationNews::Entered { .. } => {}
        }
    }

    pub(super) fn count_cargo(&mut self, n: &CargoNews, name: Name) {
        match *n {
            CargoNews::Delivered { player, team, .. }
            | CargoNews::ThrownIn { player, team, .. } => {
                let own = self.side(player) == Some(team);
                let what = match n {
                    _ if !own => Stat::Gifts,
                    CargoNews::ThrownIn { .. } => Stat::Thrown,
                    _ => Stat::Delivered,
                };
                self.gain(player, what, 1, name);
                self.tally.bay_by[team as usize] = Some(player);
            }
            CargoNews::Caught { player, by } => {
                self.gain(player, Stat::Catches, 1, name);
                self.gain(by, Stat::Passes, 1, name);
            }
            CargoNews::Deflected { player, .. } => self.gain(player, Stat::Knocked, 1, name),
            CargoNews::Picked(id) => self.gain(id, Stat::Picked, 1, name),
            CargoNews::Dropped(id) | CargoNews::Lost(id) => {
                self.gain(id, Stat::Dropped, 1, name);
            }
        }
    }

    /// After the freighter's tick.
    pub(super) fn count_freighter(&mut self, news: &[FreighterNews], name: Name) {
        for n in news {
            let (id, what) = match *n {
                FreighterNews::Docked(id) => (id, Stat::Docked),
                FreighterNews::Blocked(id) => (id, Stat::Blocks),
                FreighterNews::Saved(id) => (id, Stat::Saved),
                FreighterNews::Burnt(id) => (id, Stat::Burnt),
                FreighterNews::Released(_) | FreighterNews::Finished(_) => continue,
            };
            self.gain(id, what, 1, name);
        }
        let went = (self.freighter.along - self.tally.along).abs();
        self.tally.along = self.freighter.along;
        if let State::Pushed(f) = self.freighter.state {
            if let Some(id) = self.freighter.dock[f as usize] {
                self.gain(id, Stat::PushTime, 1, name);
                self.tally.rest += went;
                let tiles = self.tally.rest / TILE;
                self.tally.rest %= TILE;
                self.gain(id, Stat::PushTiles, tiles as u32, name);
            }
        }
    }

    /// Who decided a round that team `f` wins so.
    fn decider(&self, f: u16, how: How) -> Option<u16> {
        match how {
            How::Queen => self.tally.queen_by[1 - f as usize],
            // (Also the enemy who brought it.)
            How::Cargo => self.tally.bay_by[f as usize],
            How::Freighter => self.freighter.dock[f as usize],
            How::Time | How::Nobody => None,
        }
    }

    /// The round is over, before anybody goes home: `f` won it so, or nobody.
    /// Who decided it.
    pub(super) fn count_end(
        &mut self,
        world: &World,
        f: Option<u16>,
        how: How,
        name: Name,
    ) -> Option<String> {
        let by = f.and_then(|f| self.decider(f, how));
        // (With this one the match is won.)
        let over = f.filter(|f| self.rounds[*f as usize] + 1 >= self.rules.rounds);
        for id in 0..world.players.len() as u16 {
            let Some(team) = self.side(id).filter(|_| self.dummy != Some(id)) else {
                continue;
            };
            let queen = self.queen[team as usize] == Some(id);
            let won = f == Some(team);
            let as_what = if queen { Stat::AsQueen } else { Stat::AsWorker };
            self.gain(id, as_what, 1, name);
            let line = self.stats.round.line(id, team, name).clone();
            self.gain(id, Stat::Deathless, (line.deaths() == 0).into(), name);
            let Some((yes, no, part)) = how.stats() else {
                self.gain(id, Stat::Drawn, 1, name);
                continue;
            };
            self.gain(id, if won { yes } else { no }, 1, name);
            if won {
                let as_what = if queen {
                    Stat::WonAsQueen
                } else {
                    Stat::WonAsWorker
                };
                self.gain(id, as_what, 1, name);
                let did = match how {
                    How::Queen => line.get(Stat::KilledQueens),
                    How::Cargo => line.pods(),
                    How::Freighter => line.get(Stat::PushTime),
                    How::Time | How::Nobody => 0,
                };
                if let Some((decided, part)) = part {
                    let his = by == Some(id);
                    self.gain(id, decided, his.into(), name);
                    self.gain(id, part, (did > 0).into(), name);
                    self.gain(
                        id,
                        Stat::MatchesDecided,
                        (his && over.is_some()).into(),
                        name,
                    );
                }
            } else {
                self.gain(id, Stat::GaveAway, (by == Some(id)).into(), name);
                self.gain(id, Stat::LostHer, (queen && how == How::Queen).into(), name);
            }
            if let Some(w) = over {
                let what = if won {
                    Stat::MatchesWon
                } else {
                    Stat::MatchesLost
                };
                self.gain(id, what, 1, name);
                let behind = won && self.tally.behind[w as usize];
                self.gain(id, Stat::FromBehind, behind.into(), name);
            }
        }
        if let Some(f) = f.map(usize::from) {
            // (As it will stand.)
            let mut r = self.rounds;
            r[f] += 1;
            for t in 0..2 {
                self.tally.behind[t] |= r[t] < r[1 - t];
            }
        }
        by.map(name)
    }
}
