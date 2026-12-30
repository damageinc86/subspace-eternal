//! King of the Hill (owner, 2026-12-30): crowns, as a game mode of its own
//! or switched on in any other arena, on the arena's `[King]` settings.
//!
//! The rules are the original's: the help file of the 1997 disc
//! (`SSOS.html`: "The last player in the zone with a crown is 'king of the
//! hill' and wins the game") and the meaning it gives each setting; from
//! Continuum, that added time never goes above the full time and that a
//! safe zone makes the clock run twice as fast. When rounds start, the
//! messages and how a crown is won back are ported from ASSS's
//! `src/core/koth.c` (GNU GPL 2 or later; changed 2026-12-30: rewritten in
//! Rust, a round ends with one crown left, time as the settings say).

use crate::Out;
use sim::settings::KingSettings;
use sim::world::{Event, World};

/// A round needs this many flying (ASSS `King:MinPlaying`).
pub const MIN_PLAYING: usize = 3;
/// How often it is looked whether a round can start (ASSS: 5 s).
const CHECK: u32 = 500;

/// Why a crown came or went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The round started.
    Start,
    /// Won back.
    Recovered,
    /// Left, or went to spectator.
    Left,
    Deaths,
    Expired,
}

impl Cause {
    pub const ALL: [Cause; 5] = [
        Cause::Start,
        Cause::Recovered,
        Cause::Left,
        Cause::Deaths,
        Cause::Expired,
    ];

    pub fn text(self) -> &'static str {
        match self {
            Cause::Start => "start",
            Cause::Recovered => "won back",
            Cause::Left => "left",
            Cause::Deaths => "died",
            Cause::Expired => "time ran out",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Pilot {
    /// [`sim::player::Player::stay`]: who this is about.
    stay: u32,
    crown: bool,
    /// Ticks left of it.
    time: u32,
    /// Deaths with this crown.
    deaths: u32,
    /// Crowned pilots killed without one.
    kills: u32,
    /// Was dead after the last tick.
    dead: bool,
    /// Had a crown when this tick began.
    had: bool,
}

/// The crowns as one player's screen shows them, for computers that only
/// watch (LAN play: the host runs the round).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Show {
    pub playing: bool,
    /// Who has one.
    pub crowns: Vec<u16>,
    /// The viewer's own.
    pub time: u32,
    pub deaths: u32,
    pub kills: u32,
}

/// The crowns of an arena.
#[derive(Clone, Debug, Default)]
pub struct King {
    /// By player number.
    pilots: Vec<Pilot>,
    playing: bool,
    /// Ticks into the present 5 seconds.
    check: u32,
}

impl King {
    pub fn new() -> King {
        King::default()
    }

    /// Whether a round is on.
    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn has_crown(&self, id: u16) -> bool {
        self.pilots.get(id as usize).is_some_and(|p| p.crown)
    }

    /// Whether he had one when the last tick began (for what happened in it).
    pub fn had_crown(&self, id: u16) -> bool {
        self.pilots.get(id as usize).is_some_and(|p| p.had)
    }

    /// Ticks left of `id`'s crown.
    pub fn time_left(&self, id: u16) -> Option<u32> {
        let p = self.pilots.get(id as usize)?;
        p.crown.then_some(p.time)
    }

    /// Deaths `id` may still die with his crown.
    pub fn deaths_left(&self, k: &KingSettings, id: u16) -> Option<u32> {
        let p = self.pilots.get(id as usize)?;
        p.crown.then(|| k.death_count.saturating_sub(p.deaths))
    }

    /// Crowned pilots `id` must still kill to have one again. `None`: he
    /// has one, there is no round, or they can't be won back.
    pub fn kills_left(&self, k: &KingSettings, id: u16) -> Option<u32> {
        let p = self.pilots.get(id as usize).copied().unwrap_or_default();
        (self.playing && !p.crown && k.recover_kills > 0)
            .then(|| k.recover_kills.saturating_sub(p.kills).max(1))
    }

    pub fn crowns(&self) -> Vec<u16> {
        (0..self.pilots.len() as u16)
            .filter(|&i| self.has_crown(i))
            .collect()
    }

    /// The answer to `?crown`.
    pub fn line(&self, k: &KingSettings, id: u16) -> String {
        if k.expire_time == 0 {
            return "No crowns in this arena.".into();
        }
        if !self.playing {
            return "No King of the Hill round is being played.".into();
        }
        if let (Some(t), Some(d)) = (self.time_left(id), self.deaths_left(k, id)) {
            let deaths = match d {
                0 => "it goes with your next death".to_owned(),
                1 => "you may die once and keep it".to_owned(),
                n => format!("you may die {n} times and keep it"),
            };
            return format!("You have a crown for {} more seconds; {deaths}.", t / 100);
        }
        match self.kills_left(k, id) {
            Some(n) => kills_left_line(n),
            None => "A lost crown can't be won back in this arena.".into(),
        }
    }

    /// One line for "Game mode details" and `?time`.
    pub fn status(&self) -> String {
        match (self.playing, self.crowns().len()) {
            (false, _) => "King of the Hill: waiting for the next round.".into(),
            (true, 1) => "King of the Hill: 1 crown left.".into(),
            (true, n) => format!("King of the Hill: {n} crowns left."),
        }
    }

    pub fn shown(&self, id: u16) -> Show {
        let p = self.pilots.get(id as usize).copied().unwrap_or_default();
        Show {
            playing: self.playing,
            crowns: self.crowns(),
            time: p.time,
            deaths: p.deaths,
            kills: p.kills,
        }
    }

    /// Show the host's round from now on, to player `me`.
    pub fn show(&mut self, me: u16, s: &Show) {
        self.playing = s.playing;
        let most = s.crowns.iter().copied().max().unwrap_or(0).max(me) as usize;
        self.pilots.clear();
        self.pilots.resize(most + 1, Pilot::default());
        for &i in &s.crowns {
            self.pilots[i as usize].crown = true;
        }
        let mine = &mut self.pilots[me as usize];
        (mine.time, mine.deaths, mine.kills) = (s.time, s.deaths, s.kills);
    }

    /// One tick of a round shown by [`King::show`]: only our own clock.
    pub fn watch(&mut self, w: &World, me: u16) {
        let safe = safe(w, me);
        if let Some(p) = self.pilots.get_mut(me as usize).filter(|p| p.crown) {
            // (The host says when it is over.)
            p.time = p.time.saturating_sub(1 + u32::from(safe)).max(1);
        }
    }

    /// `?resetkoth`: a new round now, if enough are flying.
    pub fn restart(&mut self, w: &World) -> Vec<Out> {
        let mut out = Vec::new();
        self.look(w, &mut out);
        if flying(w).count() < MIN_PLAYING {
            out.push(Out::Message {
                text: format!("King of the Hill needs {MIN_PLAYING} pilots flying."),
                sound: None,
            });
            return out;
        }
        for (id, p) in self.pilots.iter_mut().enumerate() {
            if std::mem::take(&mut p.crown) {
                out.push(gone(id as u16, Cause::Left));
            }
        }
        self.playing = false;
        self.start(w, &mut out);
        out
    }

    /// Run with this tick's world events (once per world tick, after
    /// `World::step`). `name` gives a player's name for messages.
    pub fn tick(&mut self, w: &mut World, name: &dyn Fn(u16) -> String) -> Vec<Out> {
        let mut out = Vec::new();
        let k = w.arena.king;
        if k.expire_time == 0 {
            // (Changed while a round was on: no crowns, no winner.)
            *self = King::default();
            return out;
        }
        for p in &mut self.pilots {
            p.had = p.crown;
        }
        self.look(w, &mut out);
        self.kills(w, &k, &mut out);
        self.clocks(w, &mut out);
        for (p, there) in self.pilots.iter_mut().zip(&w.players) {
            p.dead = there.is_dead();
        }
        if self.playing {
            self.winner(w, &k, name, &mut out);
        }
        self.check += 1;
        if self.check >= CHECK {
            self.check = 0;
            if !self.playing {
                self.start(w, &mut out);
            }
        }
        out
    }

    /// Who is flying: crowns of others go.
    fn look(&mut self, w: &World, out: &mut Vec<Out>) {
        if self.pilots.len() < w.players.len() {
            self.pilots.resize(w.players.len(), Pilot::default());
        }
        for (there, p) in w.players.iter().zip(&mut self.pilots) {
            let same = there.stay == p.stay;
            if same && !there.left && !there.spectating {
                continue;
            }
            if p.crown {
                out.push(gone(there.id, Cause::Left));
            }
            *p = Pilot {
                stay: there.stay,
                // (Whoever took his place didn't have it.)
                had: p.had && same,
                ..Pilot::default()
            };
        }
    }

    fn kills(&mut self, w: &mut World, k: &KingSettings, out: &mut Vec<Out>) {
        if !self.playing {
            return;
        }
        let killed: Vec<(u16, u16)> = (w.events.iter())
            .filter_map(|e| match *e {
                Event::Killed { player, killer } => Some((player, killer)),
                _ => None,
            })
            .collect();
        for (n, &(player, killer)) in killed.iter().enumerate() {
            // A ship already dead can be hit again: that is no second death.
            // (Another computer's pilot tells each of his own, once.)
            let here = w.players[player as usize].remote.is_none();
            let again = here && killed[..n].iter().any(|e| e.0 == player);
            let Some(dead) = self.pilots.get_mut(player as usize) else {
                continue;
            };
            if again || here && dead.dead {
                continue;
            }
            let crowned = dead.had;
            if dead.crown {
                dead.deaths += 1;
                if dead.deaths > k.death_count {
                    dead.crown = false;
                    dead.kills = 0;
                    out.push(gone(player, Cause::Deaths));
                }
            }
            let flying = (w.players.get(killer as usize)).is_some_and(|p| !p.left && !p.spectating);
            if killer == player || !flying {
                continue;
            }
            let bounty = u32::from(w.players[player as usize].bounty_at_death);
            let Some(by) = self.pilots.get_mut(killer as usize) else {
                continue;
            };
            if by.crown {
                if crowned {
                    by.time = k.expire_time;
                } else if bounty >= k.min_bounty {
                    by.time = by.time.saturating_add(k.adjust_time).min(k.expire_time);
                }
            } else if crowned && !by.had && k.recover_kills > 0 {
                by.kills += 1;
                let left = k.recover_kills.saturating_sub(by.kills);
                let text = if left == 0 {
                    by.crown = true;
                    by.time = k.expire_time;
                    (by.deaths, by.kills) = (0, 0);
                    out.push(Out::Crown {
                        player: killer,
                        on: true,
                        cause: Cause::Recovered,
                    });
                    "You earned back a crown.".to_owned()
                } else {
                    kills_left_line(left)
                };
                out.push(Out::Private {
                    player: killer,
                    text,
                });
            }
        }
    }

    fn clocks(&mut self, w: &World, out: &mut Vec<Out>) {
        for (id, p) in self.pilots.iter_mut().enumerate().filter(|(_, p)| p.crown) {
            let id = id as u16;
            p.time = p.time.saturating_sub(1 + u32::from(safe(w, id)));
            if p.time == 0 {
                p.crown = false;
                p.kills = 0;
                out.push(gone(id, Cause::Expired));
            }
        }
    }

    /// One crown left, or the last ones went together.
    fn winner(
        &mut self,
        w: &mut World,
        k: &KingSettings,
        name: &dyn Fn(u16) -> String,
        out: &mut Vec<Out>,
    ) {
        let mut winners = self.crowns();
        if winners.len() > 1 {
            return;
        }
        if winners.is_empty() {
            winners = (0..self.pilots.len() as u16)
                .filter(|&i| self.had_crown(i))
                .filter(|&i| {
                    let p = &w.players[i as usize];
                    !p.left && !p.spectating
                })
                .collect();
        }
        self.playing = false;
        for p in &mut self.pilots {
            (p.crown, p.time, p.deaths, p.kills) = (false, 0, 0, 0);
        }
        if winners.is_empty() {
            // Everybody who had one left at once.
            return;
        }
        let playing = flying(w).count() as i64;
        let points = playing * playing * k.reward_factor / 1000 / winners.len() as i64;
        for &i in &winners {
            let p = &mut w.players[i as usize];
            p.points = p.points.saturating_add(points);
            out.push(Out::Message {
                text: format!("King of the Hill: {} awarded {points} points", name(i)),
                sound: None,
            });
        }
        out.push(Out::KingWon { winners, points });
    }

    fn start(&mut self, w: &World, out: &mut Vec<Out>) {
        let k = &w.arena.king;
        let pilots: Vec<u16> = flying(w).collect();
        if k.expire_time == 0 || pilots.len() < MIN_PLAYING {
            return;
        }
        self.playing = true;
        for &i in &pilots {
            let p = &mut self.pilots[i as usize];
            (p.crown, p.time, p.deaths, p.kills) = (true, k.expire_time, 0, 0);
        }
        out.push(Out::Message {
            text: "King of the Hill game starting".into(),
            sound: None,
        });
        out.push(Out::CrownsGiven { pilots });
    }
}

fn gone(player: u16, cause: Cause) -> Out {
    Out::Crown {
        player,
        on: false,
        cause,
    }
}

fn kills_left_line(n: u32) -> String {
    format!(
        "{n} kill{} left to earn back a crown.",
        if n == 1 { "" } else { "s" }
    )
}

fn flying(w: &World) -> impl Iterator<Item = u16> + '_ {
    (w.players.iter())
        .filter(|p| !p.left && !p.spectating)
        .map(|p| p.id)
}

fn safe(w: &World, id: u16) -> bool {
    let p = w.players.get(id as usize);
    p.is_some_and(|p| p.in_game && !p.is_dead() && p.ship.safe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;
    use sim::settings::ShipKind;

    /// The disc's KING folder: 2nd death, 5 minutes, 30 s for a bounty of
    /// 75, 2 kills.
    const DISC: &str = "[King]\nDeathCount=1\nExpireTime=30000\nRewardFactor=1000\n\
        NonCrownAdjustTime=3000\nNonCrownMinimumBounty=75\nCrownRecoverKills=2\n";

    struct Game {
        w: World,
        k: King,
        out: Vec<Out>,
    }

    impl Game {
        fn new(pilots: u16, settings: &str) -> Game {
            let mut w = World::new(TileMap::empty());
            w.apply_cfg(&sim::cfg::Cfg::parse(settings));
            for i in 0..pilots {
                w.add_player(ShipKind::Warbird, i % 2);
            }
            let k = King::new();
            Game {
                w,
                k,
                out: Vec::new(),
            }
        }

        /// A round has just started.
        fn started(pilots: u16, settings: &str) -> Game {
            let mut g = Game::new(pilots, settings);
            for _ in 0..CHECK {
                g.tick(&[]);
            }
            assert!(g.k.playing() && g.k.crowns().len() == pilots as usize);
            g.out.clear();
            g
        }

        /// One tick in which these died: (who, by whom, his bounty).
        fn tick(&mut self, deaths: &[(u16, u16, u16)]) {
            self.w.events.clear();
            for &(player, killer, bounty) in deaths {
                self.w.players[player as usize].bounty_at_death = bounty;
                self.w.events.push(Event::Killed { player, killer });
            }
            let out = self.k.tick(&mut self.w, &|i| format!("P{i}"));
            self.out.extend(out);
        }

        fn time(&self, id: u16) -> u32 {
            self.k.time_left(id).unwrap()
        }

        fn won(&self) -> Option<(Vec<u16>, i64)> {
            self.out.iter().find_map(|o| match o {
                Out::KingWon { winners, points } => Some((winners.clone(), *points)),
                _ => None,
            })
        }

        fn private(&self) -> Vec<(u16, &str)> {
            (self.out.iter())
                .filter_map(|o| match o {
                    Out::Private { player, text } => Some((*player, text.as_str())),
                    _ => None,
                })
                .collect()
        }
    }

    #[test]
    fn a_round_starts_with_three_and_within_five_seconds() {
        let mut g = Game::new(2, DISC);
        for _ in 0..CHECK * 3 {
            g.tick(&[]);
        }
        assert!(
            !g.k.playing() && g.out.is_empty(),
            "two are too few, silently"
        );
        g.w.add_player(ShipKind::Warbird, 0);
        let watching = g.w.add_player(ShipKind::Warbird, 0);
        g.w.players[watching as usize].spectating = true;
        for _ in 0..CHECK {
            g.tick(&[]);
        }
        assert_eq!(g.k.crowns(), [0, 1, 2], "not the spectator");
        assert_eq!(g.time(0), 30000);
        assert_eq!(
            g.out,
            [
                Out::Message {
                    text: "King of the Hill game starting".into(),
                    sound: None
                },
                Out::CrownsGiven {
                    pilots: vec![0, 1, 2]
                }
            ]
        );
    }

    #[test]
    fn the_second_death_takes_the_crown_and_svs_the_first() {
        let mut g = Game::started(4, DISC);
        g.tick(&[(1, 0, 70)]);
        assert!(g.k.has_crown(1));
        assert_eq!(g.k.deaths_left(&g.w.arena.king, 1), Some(0));
        g.tick(&[(1, 1, 70)]);
        assert!(!g.k.has_crown(1), "his own doing counts too");
        assert!(g.out.contains(&gone(1, Cause::Deaths)));
        let mut g = Game::started(4, sim::settings::SVS_CFG);
        g.tick(&[(1, 0, 0)]);
        assert!(!g.k.has_crown(1));
    }

    #[test]
    fn one_death_reported_twice_is_one() {
        let mut g = Game::started(4, DISC);
        g.tick(&[(1, 0, 70), (1, 2, 70)]);
        assert_eq!(g.k.deaths_left(&g.w.arena.king, 1), Some(0));
        assert!(g.k.has_crown(1));
    }

    #[test]
    fn time_for_kills() {
        let mut g = Game::started(5, DISC);
        // 4 loses his crown.
        g.tick(&[(4, 4, 0)]);
        g.tick(&[(4, 4, 0)]);
        for _ in 0..5000 {
            g.tick(&[]);
        }
        assert_eq!(g.time(0), 30000 - 5002);
        g.tick(&[(4, 0, 74)]);
        assert_eq!(g.time(0), 30000 - 5003, "his bounty was too small");
        g.tick(&[(4, 0, 75)]);
        assert_eq!(g.time(0), 30000 - 5004 + 3000);
        g.tick(&[(4, 0, 75)]);
        assert_eq!(g.time(0), 30000 - 1, "never above the full time");
        for _ in 0..100 {
            g.tick(&[]);
        }
        g.tick(&[(1, 0, 0)]);
        assert_eq!(
            g.time(0),
            30000 - 1,
            "a crown: full time, whatever his bounty"
        );
    }

    #[test]
    fn two_crowned_kills_win_it_back() {
        let mut g = Game::started(4, DISC);
        g.tick(&[(3, 3, 0)]);
        g.tick(&[(3, 3, 0)]);
        assert!(!g.k.has_crown(3));
        g.out.clear();
        g.tick(&[(0, 3, 0)]);
        assert_eq!(g.private(), [(3, "1 kill left to earn back a crown.")]);
        assert_eq!(
            g.k.line(&g.w.arena.king, 3),
            "1 kill left to earn back a crown."
        );
        g.out.clear();
        g.tick(&[(1, 3, 0)]);
        assert_eq!(g.private(), [(3, "You earned back a crown.")]);
        assert_eq!(g.time(3), 30000 - 1);
        assert_eq!(g.k.deaths_left(&g.w.arena.king, 3), Some(1), "as new");
        assert_eq!(
            g.k.line(&g.w.arena.king, 3),
            "You have a crown for 299 more seconds; you may die once and keep it."
        );
    }

    #[test]
    fn who_comes_later_has_none_but_can_win_one() {
        let mut g = Game::started(3, DISC);
        let late = g.w.add_player(ShipKind::Warbird, 0);
        g.tick(&[]);
        assert!(!g.k.has_crown(late));
        g.tick(&[(0, late, 0), (1, late, 0)]);
        assert!(g.k.has_crown(late));
    }

    #[test]
    fn the_clock_runs_twice_as_fast_in_a_safe_zone() {
        let mut g = Game::started(3, DISC);
        for p in &mut g.w.players {
            p.in_game = true;
        }
        g.w.players[1].ship.safe = true;
        for _ in 0..100 {
            g.tick(&[]);
        }
        assert_eq!((g.time(0), g.time(1)), (30000 - 100, 30000 - 200));
        for _ in 0..14900 {
            g.tick(&[]);
        }
        assert!(!g.k.has_crown(1) && g.k.has_crown(0));
        assert!(g.out.contains(&gone(1, Cause::Expired)));
    }

    #[test]
    fn the_last_crown_wins_at_once() {
        let mut g = Game::started(4, sim::settings::SVS_CFG);
        g.tick(&[(1, 0, 0)]);
        g.tick(&[(2, 1, 0)]);
        assert_eq!(g.won(), None, "0 and 3 have theirs");
        g.tick(&[(3, 1, 0)]);
        assert_eq!(g.won(), Some((vec![0], 16)), "4 x 4 x 1000 / 1000");
        let p = &g.w.players[0];
        assert_eq!((p.points, p.kill_points), (16, 0), "flag points, as ASSS");
        assert!(g.out.contains(&Out::Message {
            text: "King of the Hill: P0 awarded 16 points".into(),
            sound: None
        }));
        assert!(g.k.crowns().is_empty());
        // And the next one follows.
        for _ in 0..CHECK {
            g.tick(&[]);
        }
        assert_eq!(g.k.crowns().len(), 4);
    }

    #[test]
    fn the_last_ones_going_together_share() {
        // Two kill each other.
        let mut g = Game::started(4, sim::settings::SVS_CFG);
        g.tick(&[(2, 0, 0)]);
        g.tick(&[(3, 0, 0)]);
        assert_eq!(g.k.crowns(), [0, 1]);
        g.tick(&[(0, 1, 0), (1, 0, 0)]);
        assert_eq!(g.won(), Some((vec![0, 1], 8)));
        // Nobody fights: all clocks end in one tick.
        let mut g = Game::started(3, "[King]\nExpireTime=700\n");
        for _ in 0..700 {
            g.tick(&[]);
        }
        assert_eq!(g.won(), Some((vec![0, 1, 2], 3)));
    }

    #[test]
    fn a_crown_won_back_by_the_deciding_kill_counts() {
        let one = "[King]\nExpireTime=30000\nCrownRecoverKills=1\n";
        // Killing each other is even, in whichever order it is told.
        for deaths in [[(0, 2, 0), (2, 0, 0)], [(2, 0, 0), (0, 2, 0)]] {
            let mut g = Game::started(3, one);
            g.tick(&[(2, 0, 0)]);
            // 2 takes 1's: 0 and 2 have one, so it goes on.
            g.tick(&[(1, 2, 0)]);
            assert_eq!((g.k.crowns(), g.won()), (vec![0, 2], None));
            g.tick(&deaths);
            assert_eq!(g.won().unwrap().0, [0, 2]);
        }
    }

    #[test]
    fn leaving_and_spectating_lose_it_and_a_new_pilot_has_none() {
        let mut g = Game::started(5, DISC);
        g.w.players[1].spectating = true;
        g.tick(&[]);
        assert!(!g.k.has_crown(1) && g.out.contains(&gone(1, Cause::Left)));
        g.w.players[1].spectating = false;
        g.tick(&[]);
        assert!(!g.k.has_crown(1), "it doesn't come back");
        // His place is taken before the next tick.
        g.w.remove_player(2);
        assert_eq!(g.w.add_player(ShipKind::Spider, 0), 2);
        g.tick(&[]);
        assert!(!g.k.has_crown(2));
        assert_eq!(g.k.kills_left(&g.w.arena.king, 2), Some(2));
        // The rest leave but one.
        g.w.remove_player(3);
        g.w.remove_player(4);
        g.tick(&[]);
        assert_eq!(g.won(), Some((vec![0], 9)), "three are still flying");
    }

    #[test]
    fn everybody_gone_wins_nothing() {
        let mut g = Game::started(3, DISC);
        for i in 0..3 {
            g.w.remove_player(i);
        }
        for _ in 0..CHECK * 2 {
            g.tick(&[]);
        }
        assert!(!g.k.playing() && g.won().is_none());
        assert!(!g.out.iter().any(|o| matches!(o, Out::Message { .. })));
    }

    #[test]
    fn no_time_means_no_crowns() {
        let mut g = Game::started(3, DISC);
        g.w.arena.king.expire_time = 0;
        g.tick(&[]);
        assert!(g.k.crowns().is_empty() && g.won().is_none());
        for _ in 0..CHECK * 2 {
            g.tick(&[]);
        }
        assert!(!g.k.playing());
        assert_eq!(
            g.k.line(&g.w.arena.king, 0),
            "No crowns in this arena.",
            "?crown"
        );
        // A file without [King] plays by ASSS's values: 3 minutes, and a
        // lost crown stays lost.
        let mut g = Game::started(4, "");
        assert_eq!(g.time(0), 18000);
        g.tick(&[(1, 0, 0)]);
        g.tick(&[(2, 1, 0)]);
        assert!(!g.k.has_crown(1));
        assert_eq!(
            g.k.line(&g.w.arena.king, 1),
            "A lost crown can't be won back in this arena."
        );
    }

    #[test]
    fn restart_gives_everybody_a_new_one() {
        let mut g = Game::started(4, sim::settings::SVS_CFG);
        g.tick(&[(1, 0, 0)]);
        let out = g.k.restart(&g.w);
        assert_eq!(g.k.crowns().len(), 4);
        assert!(!out.iter().any(|o| matches!(o, Out::KingWon { .. })));
        assert!(out.contains(&Out::CrownsGiven {
            pilots: vec![0, 1, 2, 3]
        }));
        // With too few for a new one the round goes on.
        for p in &mut g.w.players[2..4] {
            p.spectating = true;
        }
        let out = g.k.restart(&g.w);
        assert_eq!(g.k.crowns(), [0, 1]);
        assert!(g.k.playing() && !out.iter().any(|o| matches!(o, Out::CrownsGiven { .. })));
    }

    #[test]
    fn a_watching_computer_shows_the_same() {
        for me in 0..4u16 {
            let mut g = Game::started(4, DISC);
            g.tick(&[(1, 2, 0)]);
            g.tick(&[(1, 2, 0)]);
            g.tick(&[(3, 1, 0)]);
            let mut seen = King::new();
            seen.show(me, &g.k.shown(me));
            let k = g.w.arena.king;
            assert_eq!(seen.crowns(), g.k.crowns());
            assert_eq!(seen.line(&k, me), g.k.line(&k, me));
            for _ in 0..50 {
                g.tick(&[]);
                seen.watch(&g.w, me);
            }
            assert_eq!(seen.time_left(me), g.k.time_left(me));
        }
    }
}
