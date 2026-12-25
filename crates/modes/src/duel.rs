//! Base Duel rules (owner, 2026-12-10): `.startbd`, a 10-second countdown,
//! a random base, both teams warped in; a round is won by touching the
//! other team's warp-in tile or by wiping them out; first to 5 points,
//! ahead by 2. Runs once per world tick, after `World::step`, like the
//! turf rounds (the zone bot's part, played by the game locally).

use crate::baseduel::BaseDuelRules;
use crate::baseduel::GraphicSlot;
use crate::turf::{Out, SOUND_GOAL, SOUND_VICTORY_BELL};
use sim::map::TILE_SAFE;
use sim::rng::VieRng;
use sim::world::World;
use sim::{UNITS_PER_PIXEL, UNITS_PER_TILE};

/// Points to win a match, and the lead needed (owner: first to 5, by 2).
pub const WIN_POINTS: u32 = 5;
pub const WIN_LEAD: u32 = 2;
/// Countdown before a match's first round, and before every next one
/// (ticks).
pub const FIRST_COUNTDOWN: u32 = 1000;
pub const NEXT_COUNTDOWN: u32 = 500;
/// How long a round's result shows before the next countdown (ticks).
pub const RESULT_TIME: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Waiting for `.startbd`.
    Idle,
    /// Counting down to the next warp-in (ticks left).
    Countdown(u32, GraphicSlot),
    /// A round is on.
    Playing,
    /// A round's result shows (ticks left).
    Between(u32),
}

/// What bots are told: the base number, freq 0's and freq 1's warp-in
/// tiles, and whether a round is on.
pub type BotView = (Option<u32>, Option<[(i64, i64); 2]>, bool);

/// A match as others may see it, for computers that only watch it (LAN).
/// The clock goes on by itself there ([`Duel::watch`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Show {
    /// 0: waiting for `.startbd`, 1: first countdown, 2: next countdown,
    /// 3: a round is on, 4: its result shows.
    pub phase: u8,
    pub score: [u32; 2],
    /// The base being played (index into the rules' bases).
    pub base: Option<u16>,
    /// Ticks the round has run, or are left of the wait.
    pub ticks: u32,
}

/// A Base Duel match in progress, or waiting for `.startbd`.
#[derive(Clone, Debug)]
pub struct Duel {
    rules: BaseDuelRules,
    state: State,
    score: [u32; 2],
    /// The base being played (index into the rules' bases), and the last.
    base: Option<usize>,
    round: u32,
    /// The current base's two regions (map region indices), when the map
    /// has them.
    pads: Option<[u16; 2]>,
    /// Players who were dead at the warp-in: warped in when they come back,
    /// and counted as in the base until then (no free point at the warp).
    pending: Vec<u16>,
    /// Ticks the current round has run.
    round_ticks: u32,
}

impl Duel {
    pub fn new(rules: BaseDuelRules) -> Duel {
        Duel {
            rules,
            state: State::Idle,
            score: [0, 0],
            base: None,
            round: 0,
            pads: None,
            pending: Vec::new(),
            round_ticks: 0,
        }
    }

    pub fn shown(&self) -> Show {
        let (phase, ticks) = match self.state {
            State::Idle => (0, 0),
            State::Countdown(t, GraphicSlot::MatchStartCountdown) => (1, t),
            State::Countdown(t, _) => (2, t),
            State::Playing => (3, self.round_ticks),
            State::Between(t) => (4, t),
        };
        Show {
            phase,
            score: self.score,
            base: self.base.map(|b| b as u16),
            ticks,
        }
    }

    /// Take over what the computer that runs the match shows.
    pub fn show(&mut self, s: &Show) {
        self.state = match s.phase {
            1 => State::Countdown(s.ticks, GraphicSlot::MatchStartCountdown),
            2 => State::Countdown(s.ticks, GraphicSlot::NextRoundCountdown),
            3 => State::Playing,
            4 => State::Between(s.ticks),
            _ => State::Idle,
        };
        self.round_ticks = if s.phase == 3 { s.ticks } else { 0 };
        self.score = s.score;
        self.base = (s.base.map(usize::from)).filter(|b| *b < self.rules.bases.len());
    }

    /// One tick of only watching.
    pub fn watch(&mut self) {
        match &mut self.state {
            State::Countdown(t, _) | State::Between(t) => *t = t.saturating_sub(1).max(1),
            State::Playing => self.round_ticks = self.round_ticks.saturating_add(1),
            State::Idle => {}
        }
    }

    /// A chat line; `None` if it isn't a Base Duel command.
    pub fn command(
        &mut self,
        world: &mut World,
        player: u16,
        text: &str,
        name: &dyn Fn(u16) -> String,
    ) -> Option<Vec<Out>> {
        if !text.trim().eq_ignore_ascii_case(".startbd") {
            return None;
        }
        let say = |t: &str| Out::Message {
            text: t.to_owned(),
            sound: None,
        };
        if self.state != State::Idle {
            return Some(vec![say("A match is already running.")]);
        }
        if team(world, 0).is_empty() && team(world, 1).is_empty() {
            return Some(vec![say("Nobody is on freq 0 or freq 1.")]);
        }
        if self.rules.bases.is_empty() {
            return Some(vec![say("This Base Duel mode has no bases.")]);
        }
        self.score = [0, 0];
        self.round = 0;
        self.base = None;
        self.state = State::Countdown(FIRST_COUNTDOWN, GraphicSlot::MatchStartCountdown);
        Some(vec![
            say(&format!(
                "{} started a Base Duel match: first to {WIN_POINTS}, ahead by {WIN_LEAD}.",
                name(player)
            )),
            Out::DuelCountdown {
                slot: GraphicSlot::MatchStartCountdown,
                seconds: FIRST_COUNTDOWN / 100,
            },
        ])
    }

    /// Player `id` died before he could obey the warp into the base: he goes
    /// in when he is back, like those who were dead already.
    pub fn missed_warp(&mut self, id: u16) {
        if self.state == State::Playing && !self.pending.contains(&id) {
            self.pending.push(id);
        }
    }

    /// Run one tick.
    pub fn tick(&mut self, world: &mut World, name: &dyn Fn(u16) -> String) -> Vec<Out> {
        let mut out = Vec::new();
        match self.state {
            State::Idle => {}
            State::Countdown(t, slot) => {
                let t = t.saturating_sub(1);
                if t == 0 {
                    self.warp_in(world, &mut out);
                } else {
                    if t.is_multiple_of(100) {
                        out.push(Out::DuelCountdown {
                            slot,
                            seconds: t / 100,
                        });
                    }
                    self.state = State::Countdown(t, slot);
                }
            }
            State::Between(t) => {
                let t = t.saturating_sub(1);
                if t == 0 {
                    self.state = State::Countdown(NEXT_COUNTDOWN, GraphicSlot::NextRoundCountdown);
                    out.push(Out::DuelCountdown {
                        slot: GraphicSlot::NextRoundCountdown,
                        seconds: NEXT_COUNTDOWN / 100,
                    });
                } else {
                    self.state = State::Between(t);
                }
            }
            State::Playing => self.play(world, name, &mut out),
        }
        out
    }

    /// Pick a base (never the last one when there are two or more) and
    /// warp both teams in, ships starting over.
    fn warp_in(&mut self, world: &mut World, out: &mut Vec<Out>) {
        let n = self.rules.bases.len();
        let mut rng = VieRng::new((world.tick ^ 0x0BA5_ED0E) as i32);
        let pick = match self.base {
            Some(last) if n >= 2 => {
                let i = rng.next() as usize % (n - 1);
                if i >= last {
                    i + 1
                } else {
                    i
                }
            }
            _ => rng.next() as usize % n,
        };
        self.base = Some(pick);
        self.round += 1;
        let b = self.rules.bases[pick].clone();
        let elvl = world.map.elvl.clone();
        self.pads = match (
            elvl.region_named(&b.region_name(0)),
            elvl.region_named(&b.region_name(1)),
        ) {
            (Some(a), Some(c)) => Some([a, c]),
            _ => None,
        };
        self.pending.clear();
        self.round_ticks = 0;
        for f in 0..2u16 {
            let (x, y) = b.warp[f as usize];
            for id in team(world, f) {
                if alive(world, id) {
                    world.warp_to_tile(id, x, y, true);
                } else {
                    self.pending.push(id);
                }
            }
        }
        self.state = State::Playing;
        out.push(Out::RoundStarted);
        out.push(Out::Message {
            text: format!("Round {}: base {}.", self.round, b.number),
            sound: Some(SOUND_GOAL),
        });
    }

    /// A round on: a tag first, else a wipe.
    fn play(&mut self, world: &mut World, name: &dyn Fn(u16) -> String, out: &mut Vec<Out>) {
        self.round_ticks = self.round_ticks.saturating_add(1);
        // Players dead at the warp-in go in as soon as they are back.
        if let Some(b) = self.base.map(|i| self.rules.bases[i].clone()) {
            let mut still = Vec::new();
            for id in std::mem::take(&mut self.pending) {
                let p = &world.players[id as usize];
                if p.left || p.spectating || p.frequency > 1 {
                    continue;
                }
                if alive(world, id) {
                    let (x, y) = b.warp[p.frequency as usize];
                    world.warp_to_tile(id, x, y, true);
                } else {
                    still.push(id);
                }
            }
            self.pending = still;
        }
        let tagged = self.pads.and_then(|pads| {
            (0..2u16).find_map(|f| {
                let theirs = &world.map.regions()[pads[1 - f as usize] as usize];
                team(world, f)
                    .into_iter()
                    .find(|&id| alive(world, id) && touches(world, id, theirs))
                    .map(|id| (f, id))
            })
        });
        if let Some((f, id)) = tagged {
            out.push(Out::Tag { player: id });
            self.point(f, world, out, GraphicSlot::BaseTag, |s| {
                format!(
                    "{} tagged freq {}'s base! Freq {f} wins the round. {s}",
                    name(id),
                    1 - f
                )
            });
            return;
        }
        for loser in 0..2u16 {
            let players = team(world, loser);
            // Out of the base: dead or home, unless still waiting to be
            // warped in after the warp found him dead.
            let out_of_base =
                |id: &u16| !self.pending.contains(id) && (!alive(world, *id) || home(world, *id));
            if !players.is_empty() && players.iter().all(out_of_base) {
                let w = 1 - loser;
                self.point(w, world, out, GraphicSlot::TeamWipe, |s| {
                    format!("Freq {loser} was wiped out. Freq {w} wins the round. {s}")
                });
                return;
            }
        }
    }

    /// Team `w` wins the round: the point, the result, and the match's end
    /// or the next round.
    fn point(
        &mut self,
        w: u16,
        world: &mut World,
        out: &mut Vec<Out>,
        round_slot: GraphicSlot,
        text: impl Fn(&str) -> String,
    ) {
        self.score[w as usize] += 1;
        let [s0, s1] = self.score;
        let score = format!("{s0} - {s1}");
        out.push(Out::RoundWon { team: w });
        out.push(Out::Message {
            text: text(&score),
            sound: None,
        });
        let (mine, theirs) = (self.score[w as usize], self.score[1 - w as usize]);
        if mine >= WIN_POINTS && mine >= theirs + WIN_LEAD {
            out.push(Out::Message {
                text: format!("Freq {w} wins the match {score}!"),
                sound: Some(SOUND_VICTORY_BELL),
            });
            out.push(Out::Announce {
                slot: GraphicSlot::MatchVictory,
                text: format!("Frequency {w} Wins the Match!"),
            });
            out.push(Out::MatchWon { team: w });
            for f in 0..2 {
                for id in team(world, f) {
                    world.send_to_start(id, true);
                }
            }
            self.state = State::Idle;
            self.pads = None;
        } else {
            out.push(Out::Announce {
                slot: round_slot,
                text: format!("Frequency {w} Wins the round!"),
            });
            self.state = State::Between(RESULT_TIME);
        }
    }

    /// "Base 7   2 - 1" while a match runs.
    pub fn score_line(&self) -> Option<String> {
        if self.state == State::Idle {
            return None;
        }
        let [s0, s1] = self.score;
        let base = self
            .base
            .map_or("-".to_owned(), |b| self.rules.bases[b].number.to_string());
        Some(format!("Base {base}   {s0} - {s1}"))
    }

    /// The current round's running time, "MM:SS" (up to 99:59), while a
    /// round is on.
    pub fn round_clock(&self) -> Option<String> {
        if self.state != State::Playing {
            return None;
        }
        let secs = (self.round_ticks / 100).min(99 * 60 + 59);
        Some(format!("{:02}:{:02}", secs / 60, secs % 60))
    }

    /// What bots need to know (base number, the two warp-in tiles by
    /// freq, round on), reported only while a round is on: between rounds
    /// and before `.startbd` there is no base to play.
    pub fn view(&self) -> BotView {
        match (self.state, self.base) {
            (State::Playing, Some(b)) => {
                let base = &self.rules.bases[b];
                (Some(base.number), Some(base.warp), true)
            }
            _ => (None, None, false),
        }
    }

    /// One line for `?time` and the details window.
    pub fn status(&self) -> String {
        match self.score_line() {
            Some(s) => format!("Base Duel: {s}"),
            None => "Base Duel: type .startbd to start a match.".into(),
        }
    }
}

/// The players of team `f` in the arena (not spectating, not gone).
fn team(world: &World, f: u16) -> Vec<u16> {
    world
        .players
        .iter()
        .filter(|p| p.frequency == f && !p.left && !p.spectating)
        .map(|p| p.id)
        .collect()
}

fn alive(world: &World, id: u16) -> bool {
    let p = &world.players[id as usize];
    p.in_game && !p.is_dead()
}

/// Whether ship `id` touches a tile of `region`: any tile under its box
/// (radius + 1 pixel, as a flag touch).
fn touches(world: &World, id: u16, region: &sim::elvl::Region) -> bool {
    let p = &world.players[id as usize];
    let r = (world.ships[p.kind.index()].radius_pixels() + 1) * UNITS_PER_PIXEL;
    let (x0, x1) = (
        (p.ship.x - r) / UNITS_PER_TILE,
        (p.ship.x + r) / UNITS_PER_TILE,
    );
    let (y0, y1) = (
        (p.ship.y - r) / UNITS_PER_TILE,
        (p.ship.y + r) / UNITS_PER_TILE,
    );
    (y0..=y1).any(|y| (x0..=x1).any(|x| region.contains(x, y)))
}

/// Whether ship `id` is home: inside its team's `[Spawn]` area (owner,
/// 2026-12-10: the settings file's spawn bounds, which a Base Duel zone puts
/// in the middle safe zone), one tile of slack for the ship's size. With no
/// `[Spawn]` area set: on a safe tile that is no base's pad.
fn home(world: &World, id: u16) -> bool {
    let p = &world.players[id as usize];
    let (x, y) = (p.ship.x / UNITS_PER_TILE, p.ship.y / UNITS_PER_TILE);
    if let Some((cx, cy, r)) = sim::spawn::spawn_area(&world.arena, p.frequency) {
        return (x - cx).abs() <= r + 1 && (y - cy).abs() <= r + 1;
    }
    world.map.get(x, y) == TILE_SAFE
        && !world
            .map
            .elvl
            .regions_at(x, y)
            .iter()
            .any(|&r| is_pad(&world.map.regions()[r as usize].name))
}

/// Whether a region name is a Base Duel pad (`..._0` or `..._1`).
fn is_pad(name: &str) -> bool {
    name.ends_with("_0") || name.ends_with("_1")
}

#[cfg(test)]
mod tests {
    use crate::baseduel::{Base, BaseDuelRules, GraphicSlot};
    use crate::turf::Out;
    use crate::{Mode, ModeKind, Runner};
    use sim::elvl::{Elvl, Region};
    use sim::map::{TileMap, TILE_SAFE};
    use sim::settings::{ShipKind, SpawnArea};
    use sim::world::World;
    use sim::UNITS_PER_TILE;

    const PADS: [(u16, u16); 4] = [(100, 100), (140, 100), (300, 300), (340, 300)];

    fn rules() -> BaseDuelRules {
        BaseDuelRules {
            map: "t.lvl".into(),
            map_size: 0,
            map_check: 0,
            bases: vec![
                Base {
                    number: 1,
                    prefix: "EG".into(),
                    warp: [(100, 100), (140, 100)],
                },
                Base {
                    number: 2,
                    prefix: "EG".into(),
                    warp: [(300, 300), (340, 300)],
                },
            ],
            ..Default::default()
        }
    }

    /// Two bases, a safe middle at 500..=520 where everyone starts; player
    /// 0 on freq 0, player 1 on freq 1.
    fn world() -> World {
        let mut map = TileMap::empty();
        for x in 500..=520 {
            for y in 500..=520 {
                map.set(x, y, TILE_SAFE);
            }
        }
        let names = ["EG1_0", "EG1_1", "EG2_0", "EG2_1"];
        let mut regions = Vec::new();
        for (n, (x, y)) in names.iter().zip(PADS) {
            map.set(x as i64, y as i64, TILE_SAFE);
            regions.push(Region::rect(n, x, y, x, y));
        }
        map.elvl = std::sync::Arc::new(Elvl {
            regions,
            ..Elvl::default()
        });
        let mut w = World::new(map);
        w.arena.spawns = [SpawnArea {
            x: 510,
            y: 510,
            radius: 3,
        }; 4];
        w.add_player(ShipKind::Warbird, 0);
        w.add_player(ShipKind::Warbird, 1);
        w.step(&[]);
        w
    }

    fn runner() -> Runner {
        Runner::new(&Mode {
            name: "BD".into(),
            kind: ModeKind::BaseDuel(rules()),
            details: vec![],
            graphics: None,
            extended: vec![],
        })
    }

    fn name(id: u16) -> String {
        format!("P{id}")
    }

    fn run(w: &mut World, r: &mut Runner, ticks: u32) -> Vec<Out> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            w.step(&[]);
            out.extend(r.tick(w, &name));
        }
        out
    }

    fn tile(w: &World, id: usize) -> (i64, i64) {
        let s = &w.players[id].ship;
        (s.x / UNITS_PER_TILE, s.y / UNITS_PER_TILE)
    }

    fn wins(out: &[Out]) -> Vec<u16> {
        out.iter()
            .filter_map(|o| match o {
                Out::RoundWon { team } => Some(*team),
                _ => None,
            })
            .collect()
    }

    fn started(out: &[Out]) -> usize {
        out.iter().filter(|o| **o == Out::RoundStarted).count()
    }

    /// `.startbd` and the countdown: returns the base number played.
    fn start(w: &mut World, r: &mut Runner) -> u32 {
        let out = r.command(w, 0, ".startbd", &name).expect("a command");
        assert!(
            out.contains(&Out::DuelCountdown {
                slot: GraphicSlot::MatchStartCountdown,
                seconds: 10
            }),
            "{out:?}"
        );
        let out = run(w, r, 1000);
        assert_eq!(started(&out), 1, "{out:?}");
        base_now(w)
    }

    /// Which base player 0 is in (by his tile).
    fn base_now(w: &World) -> u32 {
        match tile(w, 0) {
            (100, 100) => 1,
            (300, 300) => 2,
            t => panic!("player 0 not on a freq 0 pad: {t:?}"),
        }
    }

    /// Freq `team`'s player flies onto the other team's pad in base `b`.
    fn tag(w: &mut World, team: usize, b: u32) {
        let (x, y) = rules().bases[b as usize - 1].warp[1 - team];
        let s = &mut w.players[team].ship;
        s.x = x * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.y = y * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.vx = 0;
        s.vy = 0;
    }

    /// From a round's end through the next warp-in; returns the new base.
    fn next_round(w: &mut World, r: &mut Runner) -> u32 {
        let out = run(w, r, 800);
        assert_eq!(started(&out), 1, "{out:?}");
        base_now(w)
    }

    #[test]
    fn view_reports_current_base_and_tiles() {
        let (mut w, mut r) = (world(), runner());
        assert_eq!(r.duel_view(), Some((None, None, false)));
        r.command(&mut w, 0, ".startbd", &name).unwrap();
        run(&mut w, &mut r, 500);
        assert_eq!(r.duel_view(), Some((None, None, false)), "countdown");
        run(&mut w, &mut r, 500);
        let b = base_now(&w);
        let tiles = rules().bases[b as usize - 1].warp;
        assert_eq!(r.duel_view(), Some((Some(b), Some(tiles), true)));
    }

    #[test]
    fn startbd_counts_down_then_warps_both_teams() {
        let (mut w, mut r) = (world(), runner());
        w.players[0].ship.energy = 1;
        assert_eq!(r.score_line(), None);
        r.command(&mut w, 0, ".startbd", &name).unwrap();
        let out = run(&mut w, &mut r, 999);
        assert_eq!(started(&out), 0);
        let counts: Vec<u32> = out
            .iter()
            .filter_map(|o| match o {
                Out::DuelCountdown {
                    slot: GraphicSlot::MatchStartCountdown,
                    seconds,
                } => Some(*seconds),
                _ => None,
            })
            .collect();
        assert_eq!(counts, (1..=9).rev().collect::<Vec<_>>());
        let out = run(&mut w, &mut r, 1);
        assert_eq!(started(&out), 1);
        let b = base_now(&w);
        let pads = rules().bases[b as usize - 1].warp;
        assert_eq!((tile(&w, 0), tile(&w, 1)), (pads[0], pads[1]));
        assert!(w.players[0].ship.energy > 1, "ships start over");
        assert_eq!(r.score_line(), Some(format!("Base {b}   0 - 0")));
    }

    #[test]
    fn the_runner_records_stats() {
        let (mut w, mut r) = (world(), runner());
        assert!(r.stats().is_some_and(|s| s.last_round.is_none()));
        let b = start(&mut w, &mut r);
        tag(&mut w, 0, b);
        run(&mut w, &mut r, 1);
        let s = r.stats().unwrap();
        let round = s.last_round.as_ref().unwrap();
        assert_eq!(round.winner, Some(0));
        assert_eq!(round.lines.iter().find(|l| l.id == 0).unwrap().st, 1);
        assert_eq!(round.lines.iter().find(|l| l.id == 0).unwrap().name, "P0");
        assert!(
            Runner::new(&Mode::none()).stats().is_none(),
            "Base Duel only"
        );
    }

    #[test]
    fn a_team_dead_at_the_warp_joins_when_it_respawns() {
        let (mut w, mut r) = (world(), runner());
        r.command(&mut w, 0, ".startbd", &name).unwrap();
        run(&mut w, &mut r, 990);
        w.kill(0, 1);
        let out = run(&mut w, &mut r, 10);
        assert_eq!(started(&out), 1);
        assert!(wins(&out).is_empty(), "no free point at the warp");
        let mut out = Vec::new();
        for _ in 0..600 {
            out.extend(run(&mut w, &mut r, 1));
            if w.players[0].in_game && !w.players[0].is_dead() {
                break;
            }
        }
        out.extend(run(&mut w, &mut r, 1));
        assert!(wins(&out).is_empty(), "{out:?}");
        let b = r.score_line().unwrap();
        let pad = if b.starts_with("Base 1 ") {
            (100, 100)
        } else {
            (300, 300)
        };
        assert_eq!(tile(&w, 0), pad, "warped in once back");
    }

    #[test]
    fn round_clock_runs_only_in_rounds() {
        let (mut w, mut r) = (world(), runner());
        assert_eq!(r.round_clock(), None);
        r.command(&mut w, 0, ".startbd", &name).unwrap();
        run(&mut w, &mut r, 999);
        assert_eq!(r.round_clock(), None, "not during the countdown");
        let b = {
            run(&mut w, &mut r, 1);
            base_now(&w)
        };
        assert_eq!(r.round_clock().as_deref(), Some("00:00"));
        run(&mut w, &mut r, 6_150);
        assert_eq!(r.round_clock().as_deref(), Some("01:01"));
        tag(&mut w, 0, b);
        run(&mut w, &mut r, 1);
        assert_eq!(r.round_clock(), None, "not between rounds");
    }

    #[test]
    fn startbd_spelling() {
        let (mut w, mut r) = (world(), runner());
        assert!(r.command(&mut w, 0, ".startbdx", &name).is_none());
        assert!(r.command(&mut w, 0, "hello", &name).is_none());
        assert!(r.command(&mut w, 0, " .StartBD ", &name).is_some());
    }

    #[test]
    fn startbd_twice_and_with_nobody() {
        let (mut w, mut r) = (world(), runner());
        r.command(&mut w, 0, ".startbd", &name).unwrap();
        let again = r.command(&mut w, 0, ".startbd", &name).unwrap();
        assert!(again.iter().any(
            |o| matches!(o, Out::Message { text, .. } if text == "A match is already running.")
        ));
        let (mut w, mut r) = (world(), runner());
        w.spectate(0, true);
        w.spectate(1, true);
        let none = r.command(&mut w, 0, ".startbd", &name).unwrap();
        assert!(none.iter().any(
            |o| matches!(o, Out::Message { text, .. } if text == "Nobody is on freq 0 or freq 1.")
        ));
        assert_eq!(r.score_line(), None);
    }

    #[test]
    fn a_tag_at_full_speed_scores() {
        let (mut w, mut r) = (world(), runner());
        let b = start(&mut w, &mut r);
        let (x, y) = rules().bases[b as usize - 1].warp[1];
        let s = &mut w.players[0].ship;
        s.x = (x - 3) * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.y = y * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.vx = 6000;
        s.vy = 0;
        let out = run(&mut w, &mut r, 30);
        assert_eq!(wins(&out), vec![0]);
        assert!(out.contains(&Out::Tag { player: 0 }));
        assert_eq!(r.score_line(), Some(format!("Base {b}   1 - 0")));
        assert!(out.iter().any(
            |o| matches!(o, Out::Announce { text, .. } if text == "Frequency 0 Wins the round!")
        ));
    }

    #[test]
    fn a_wipe_scores_and_empty_teams_never_wipe() {
        let (mut w, mut r) = (world(), runner());
        start(&mut w, &mut r);
        w.kill(1, 0);
        let out = run(&mut w, &mut r, 1);
        assert_eq!(wins(&out), vec![0]);
        assert!(out.iter().any(|event| matches!(
            event,
            Out::Announce {
                slot: GraphicSlot::TeamWipe,
                ..
            }
        )));

        // Only freq 0 playing: no wipe of freq 1, no point without a tag.
        let (mut w, mut r) = (world(), runner());
        w.remove_player(1);
        start(&mut w, &mut r);
        assert!(wins(&run(&mut w, &mut r, 2000)).is_empty());
    }

    #[test]
    fn standing_on_a_pad_is_not_home() {
        let (mut w, mut r) = (world(), runner());
        let b = start(&mut w, &mut r);
        // Player 1 waits on the other base's freq 1 pad (a safe tile).
        let (x, y) = rules().bases[2 - b as usize].warp[1];
        let s = &mut w.players[1].ship;
        s.x = x * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.y = y * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        assert!(wins(&run(&mut w, &mut r, 500)).is_empty());
        // Back in the middle: wiped.
        w.send_to_start(1, false);
        assert_eq!(wins(&run(&mut w, &mut r, 1)), vec![0]);
    }

    #[test]
    fn safe_tiles_near_a_pad_are_not_home() {
        let (mut w, mut r) = (world(), runner());
        let b = start(&mut w, &mut r);
        // A safe tile next to freq 1's pad, outside its region.
        let (x, y) = rules().bases[b as usize - 1].warp[1];
        w.map.set(x + 2, y, TILE_SAFE);
        let s = &mut w.players[1].ship;
        s.x = (x + 2) * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.y = y * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        assert!(wins(&run(&mut w, &mut r, 300)).is_empty());
        // Inside the [Spawn] area (510, 510, radius 3): home, so wiped.
        let s = &mut w.players[1].ship;
        s.x = 512 * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.y = 508 * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        assert_eq!(wins(&run(&mut w, &mut r, 1)), vec![0]);
    }

    #[test]
    fn tag_beats_wipe_on_the_same_tick() {
        let (mut w, mut r) = (world(), runner());
        let b = start(&mut w, &mut r);
        tag(&mut w, 0, b);
        w.kill(1, 0);
        let out = run(&mut w, &mut r, 1);
        assert_eq!(wins(&out), vec![0]);
        assert_eq!(r.score_line(), Some(format!("Base {b}   1 - 0")));
    }

    #[test]
    fn rounds_continue_from_where_players_are_and_change_base() {
        let (mut w, mut r) = (world(), runner());
        let b = start(&mut w, &mut r);
        tag(&mut w, 0, b);
        let result = run(&mut w, &mut r, 1);
        assert!(result.iter().any(|event| matches!(
            event,
            Out::Announce {
                slot: GraphicSlot::BaseTag,
                ..
            }
        )));
        let between = run(&mut w, &mut r, 299);
        assert_eq!(started(&between), 0);
        assert!(!between
            .iter()
            .any(|o| matches!(o, Out::DuelCountdown { .. })));
        // The result's 300th tick starts the 5-second countdown.
        let out = run(&mut w, &mut r, 501);
        let counts: Vec<u32> = out
            .iter()
            .filter_map(|o| match o {
                Out::DuelCountdown {
                    slot: GraphicSlot::NextRoundCountdown,
                    seconds,
                } => Some(*seconds),
                _ => None,
            })
            .collect();
        assert_eq!(counts, vec![5, 4, 3, 2, 1]);
        assert_eq!(started(&out), 1);
        assert_ne!(base_now(&w), b, "a different base");
    }

    #[test]
    fn five_by_two_ends_the_match() {
        let (mut w, mut r) = (world(), runner());
        let mut b = start(&mut w, &mut r);
        // 4 - 4, then 5 - 4 (goes on), then 6 - 4 (ends).
        for team in [0, 1, 0, 1, 0, 1, 0, 1, 0] {
            tag(&mut w, team, b);
            assert_eq!(wins(&run(&mut w, &mut r, 1)), vec![team as u16]);
            b = next_round(&mut w, &mut r);
        }
        assert_eq!(r.score_line(), Some(format!("Base {b}   5 - 4")));
        tag(&mut w, 0, b);
        let out = run(&mut w, &mut r, 1);
        assert!(
            out.iter().any(
                |o| matches!(o, Out::Message { text, .. } if text == "Freq 0 wins the match 6 - 4!")
            ),
            "{out:?}"
        );
        assert!(out.contains(&Out::MatchWon { team: 0 }));
        assert!(out.iter().any(|event| matches!(
            event,
            Out::Announce {
                slot: GraphicSlot::MatchVictory,
                text,
            } if text == "Frequency 0 Wins the Match!"
        )));
        assert_eq!(r.score_line(), None);
        for id in 0..2 {
            let (x, y) = tile(&w, id);
            assert!(
                (500..=520).contains(&x) && (500..=520).contains(&y),
                "{id} at {x},{y}"
            );
        }
        assert_eq!(started(&run(&mut w, &mut r, 1000)), 0, "waits for .startbd");
        let b = start(&mut w, &mut r);
        assert_eq!(r.score_line(), Some(format!("Base {b}   0 - 0")));
    }

    #[test]
    fn leaving_a_team_stops_counting() {
        let (mut w, mut r) = (world(), runner());
        let b = start(&mut w, &mut r);
        w.change_frequency(1, 2);
        run(&mut w, &mut r, 2);
        // Now on freq 2 he can't tag, and freq 1 (empty) never wipes.
        let (x, y) = rules().bases[b as usize - 1].warp[0];
        let s = &mut w.players[1].ship;
        s.x = x * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.y = y * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        assert!(wins(&run(&mut w, &mut r, 500)).is_empty());
    }
}
