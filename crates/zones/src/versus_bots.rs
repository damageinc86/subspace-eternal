//! Team versus: the match says which seats want a bot, and this moves the
//! line-up's bots in and out for it. Between matches they stay away, and
//! during one so does every other bot.

use bots::behaviours::Behaviour;
use bots::lineup::{BringIn, State};
use bots::runner::Runner;
use bots::set::{builtin_sets, BotSpec, Freq, VERSUS_SET};
use modes::versus::Versus;
use modes::Out;
use sim::world::World;

/// A bot in a seat, and how it was in the line-up before.
#[derive(Clone, Debug)]
struct Sitting {
    seat: usize,
    was: BotSpec,
}

#[derive(Clone, Debug, Default)]
pub struct VersusBots {
    sitting: Vec<Sitting>,
    /// Other bots sent away for the match, by name.
    parked: Vec<String>,
}

impl VersusBots {
    /// Before the line-up is looked at: who is to be in.
    pub fn before(&mut self, bots: &mut Runner, match_: &Versus) {
        let wants = match_.bot_seats();
        let line = &mut bots.lineup;
        // Who no longer sits, or was taken out of the line-up.
        self.sitting.retain(|s| {
            let Some(b) = line.bots.iter_mut().find(|b| b.spec.name == s.was.name) else {
                return false;
            };
            let stays = wants.iter().any(|w| w.seat == s.seat);
            if !stays {
                b.spec = s.was.clone();
                b.held = true;
            }
            stays
        });
        for w in &wants {
            if self.sitting.iter().any(|s| s.seat == w.seat) {
                continue;
            }
            let sits = |n: &str| self.sitting.iter().any(|s| s.was.name == n);
            let free = line.bots.iter().position(|b| {
                b.spec.behaviour == Behaviour::VersusFighter
                    && b.state == State::Waiting
                    && !sits(&b.spec.name)
            });
            let i = free.unwrap_or_else(|| {
                // More seats than bots: some more of the set.
                let set = builtin_sets().into_iter().find(|s| s.name == VERSUS_SET);
                let set = set.map(|s| s.bots).unwrap_or_default();
                let n = line.bots.len();
                let spec = set[n % set.len()].clone();
                line.add(spec)
            });
            let b = &mut line.bots[i];
            self.sitting.push(Sitting {
                seat: w.seat,
                was: b.spec.clone(),
            });
            b.spec.freq = Freq::Fixed(w.team);
            if let Some(ship) = w.ship {
                b.spec.ship = ship;
            }
        }
        for b in &mut line.bots {
            if self.sitting.iter().any(|s| s.was.name == b.spec.name) {
                b.held = false;
            } else if b.spec.behaviour == Behaviour::VersusFighter {
                b.held = true;
            } else if match_.on() {
                if !b.held {
                    b.held = true;
                    self.parked.push(b.spec.name.clone());
                }
            } else if self.parked.contains(&b.spec.name) {
                b.held = false;
            }
        }
        if !match_.on() {
            self.parked.clear();
        }
        if !wants.is_empty() {
            line.deploy_all = true;
            line.dispersal.keep = None;
            line.dispersal.bring_in = BringIn::AllAtOnce;
        }
    }

    /// After it: who came, and whose bot is gone though the match goes on.
    pub fn after(
        &self,
        bots: &Runner,
        match_: &mut Versus,
        world: &World,
        name: &dyn Fn(u16) -> String,
    ) -> Vec<Out> {
        let mut out = Vec::new();
        for w in match_.bot_seats() {
            let in_play = (self.sitting.iter())
                .find(|s| s.seat == w.seat)
                .and_then(|s| bots.lineup.bots.iter().find(|b| b.spec.name == s.was.name))
                .and_then(|b| match b.state {
                    State::InPlay { id, .. } => Some(id),
                    State::Waiting => None,
                });
            if w.id.is_some() && w.id != in_play {
                match_.bot_went(w.seat);
            }
            if let Some(id) = in_play.filter(|id| w.id != Some(*id)) {
                out.extend(match_.bot_came(world, w.seat, id, name));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use crate::library::Library;
    use sim::settings::ShipKind;
    use sim::ship::Input;

    fn zone() -> Game {
        let lib = Library::builtin();
        let c = crate::zonecrate::parse(&lib.crates["versus"]).unwrap();
        Game::from_crate("versus", &c, &lib, ShipKind::Warbird, None).unwrap()
    }

    fn turn() -> Input {
        Input {
            left: true,
            ..Input::NONE
        }
    }

    /// In a match, with everything said up to its beginning.
    fn begun() -> (Game, Vec<Out>) {
        let mut g = zone();
        assert!(g.mode_command("?next"));
        for _ in 0..4000 {
            g.run_tick(turn());
            if g.mode_out.contains(&Out::RoundStarted) {
                let said = std::mem::take(&mut g.mode_out);
                return (g, said);
            }
        }
        panic!("never began: {:?}", g.mode_out);
    }

    /// Each side's start spots.
    fn spots(g: &Game) -> [Vec<(i64, i64)>; 2] {
        let ship = modes::versus_spots::biggest(&g.world.ships);
        let s = modes::versus_spots::find(&g.world.map, &g.world.arena, ship, false).unwrap();
        assert_eq!(s.from, modes::versus_spots::From::Regions);
        let side = |i: usize| s.pairs.iter().map(move |p| (p.spots[i].x, p.spots[i].y));
        [side(0).collect(), side(1).collect()]
    }

    fn in_play(g: &Game) -> usize {
        g.bots.lineup.in_play()
    }

    #[test]
    fn the_built_in_map_and_file_fit() {
        let g = zone();
        let spots = spots(&g);
        assert_eq!((spots[0].len(), spots[1].len()), (2, 2));
        assert!(g.world.flags_off && !g.world.warp_off);
        // Every ship reaches every spot, and starts with the items promised.
        for s in &g.world.ships {
            let reach = bots::reach::Reach::build(&g.world.map, s.radius_pixels());
            let t = |(x, y): (i64, i64)| (x as u16, y as u16);
            for b in spots.concat() {
                assert!(reach.connected(t(spots[0][0]), t(b)), "{b:?}");
            }
        }
        for (i, s) in g.world.ships.iter().enumerate().take(8) {
            let w = &s.weapons;
            let has = [
                w.initial_repel,
                w.initial_rocket,
                w.initial_decoy,
                w.initial_portal,
                w.initial_thor,
                w.initial_brick,
                w.initial_burst,
            ];
            let brick = u8::from(i == ShipKind::Leviathan.index());
            assert_eq!(has, [2, 3, 2, 2, 1, brick, 0], "ship {i}");
        }
        // No greens but those of killed ships.
        assert_eq!(g.world.arena.weapons.prize_factor, 0);
        assert!(g.world.arena.weapons.death_prize_weights.is_some());
    }

    #[test]
    fn nobody_flies_into_or_out_of_the_square() {
        let g = zone();
        let reach = bots::reach::Reach::build(&g.world.map, 14);
        assert!(!reach.connected((228, 496), (100, 100)));
        assert!(!reach.connected((228, 496), (900, 512)));
    }

    #[test]
    fn bots_come_for_the_match_and_go_after_it() {
        let mut g = zone();
        for _ in 0..300 {
            g.run_tick(Input::NONE);
        }
        assert_eq!(in_play(&g), 0, "nobody before a match");
        let (mut g, _) = begun();
        assert_eq!(in_play(&g), 7);
        let on = |g: &Game, f| {
            let there = |p: &&sim::player::Player| !p.left && !p.spectating && p.frequency == f;
            g.world.players.iter().filter(there).count()
        };
        assert_eq!((on(&g, 0), on(&g, 1)), (4, 4));
        assert_eq!(g.bots.note, None);
        // One is sent out by hand: another comes.
        g.bots.lineup.bots.remove(0);
        for _ in 0..5 {
            g.run_tick(Input::NONE);
        }
        assert_eq!(in_play(&g), 7);
        // We leave: after 30 s a bot has our seat.
        g.toggle_spectate();
        for _ in 0..3010 {
            g.run_tick(Input::NONE);
        }
        assert_eq!(in_play(&g), 8);
        // Taking a ship, as from the menu, asks for it back.
        g.change_ship(ShipKind::Shark);
        // (It comes with the bot's full energy, which a fight can keep from it
        // for minutes, while others lose their last lives: so they have it.)
        for _ in 0..1_000 {
            for p in &mut g.world.players {
                p.ship.energy = p.ship.max_energy;
            }
            g.run_tick(Input::NONE);
            if !g.spectating() {
                break;
            }
        }
        assert!(!g.spectating(), "{:?}", g.mode_out);
        for _ in 0..3 {
            g.run_tick(Input::NONE);
        }
        assert_eq!(in_play(&g), 7);
        assert!(!g.may_change_team());
    }

    /// Crowns can be switched on beside any mode (owner, 2026-12-30), and the
    /// match goes on as without them.
    #[test]
    fn crowns_beside_a_match() {
        let (mut g, _) = begun();
        assert!(g.mode.king().is_none() && !g.king_mode());
        g.set_crowns(true);
        // (This arena's file leaves the time at 0: nobody gets one.)
        g.world.arena.king.expire_time = 30_000;
        for _ in 0..600 {
            g.run_tick(Input::NONE);
        }
        assert!(g.mode.has_crown(g.me), "{}", g.crown_line(g.me));
        assert!(g.mode.versus().is_some_and(|v| v.bot_view().playing));
        assert_eq!(in_play(&g), 7);
        // Their long ways stay cheap, too.
        assert!(g.bots.most_work() < 40_000, "{}", g.bots.most_work());
        g.set_crowns(false);
        g.run_tick(Input::NONE);
        assert!(!g.mode.has_crown(g.me));
        assert!(g.mode.versus().is_some_and(|v| v.bot_view().playing));
    }

    /// "Attach" on team chat: one after the other comes (a ship carries one)
    /// and lets go again.
    #[test]
    fn teammates_attach_when_asked() {
        use bots::zero::commands::ChatType;
        let (mut g, _) = begun();
        let me = g.me;
        let team = g.world.players[me as usize].frequency;
        // Far away from all, on the other start spot of our side.
        let spots = spots(&g);
        let here = g.world.players[me as usize].ship.x / sim::UNITS_PER_TILE;
        let far = |s: &&(i64, i64)| (s.0 - here).abs() > 40;
        let (x, y) = *spots[team as usize].iter().find(far).unwrap();
        g.world.warp_to_tile(me, x, y, false);
        g.run_tick(Input::NONE);
        g.bots.warzone_chat.clear();
        let say = |g: &mut Game, text: &str| {
            let (w, b) = (&g.world, &mut g.bots);
            b.hear(w, Some(me), "You", 0, ChatType::Team, None, text);
        };
        say(&mut g, "attach to me");
        g.run_tick(Input::NONE);
        assert!(
            g.bots.warzone_chat.iter().any(|c| c.0 == team),
            "one answers"
        );
        let mut came = std::collections::BTreeSet::new();
        let mut ridden = 0;
        for _ in 0..1500 {
            g.run_tick(Input::NONE);
            let on = g.world.turrets_of(me);
            // Off at once: a rider hit near a fight takes both down.
            ridden = if on.is_empty() { 0 } else { ridden + 1 };
            assert!(ridden <= 2, "{on:?} stays on");
            came.extend(on);
        }
        // (The third may have an enemy of his own by then.)
        assert!(came.len() >= 2, "one after the other: {came:?}");
        assert!(g.world.turrets_of(me).is_empty(), "and off again");
    }

    /// From either pair of start spots, and with a pilot who stays at his:
    /// the search for the way never makes a tick late (owner's log,
    /// 2026-12-30: 10 frames a second from the second pair).
    #[test]
    fn no_tick_waits_for_the_search_for_a_way() {
        let mut seen = [false; 2];
        for run in 0..12 {
            let mut g = zone();
            for _ in 0..run * 37 {
                g.run_tick(Input::NONE);
            }
            assert!(g.mode_command("?next"));
            while !g.mode_out.contains(&Out::RoundStarted) {
                g.run_tick(turn());
            }
            let me = &g.world.players[g.me as usize].ship;
            let y = me.y / sim::UNITS_PER_TILE;
            let pair = usize::from(!(480..545).contains(&y));
            if std::mem::replace(&mut seen[pair], true) {
                continue;
            }
            let began = std::time::Instant::now();
            for _ in 0..3000 {
                g.run_tick(Input::NONE);
            }
            let most = g.bots.most_work();
            println!("pair {pair}: most {most}, {:?} for 30 s", began.elapsed());
            assert!(
                most < 40_000,
                "pair {pair}: {most} tiles searched in one tick"
            );
        }
        assert_eq!(seen, [true; 2], "both pairs tried");
    }

    /// Whole matches, bots against bots: `cargo test --release -p zones
    /// matches_report -- --ignored --nocapture`.
    #[test]
    #[ignore = "a report, and slow"]
    fn matches_report() {
        let runs = std::env::var("RUNS").map_or(6, |v| v.parse().unwrap());
        for run in 0..runs {
            let (mut g, _) = begun();
            // (Another one each time.)
            for _ in 0..run * 37 {
                g.run_tick(turn());
            }
            g.toggle_spectate();
            let began = std::time::Instant::now();
            let mut still = 0;
            let mut ticks = 0u32;
            let (mut rides, mut calls) = (0, 0);
            let mut longest = std::time::Duration::ZERO;
            while g
                .mode
                .versus()
                .is_some_and(|v| v.stats.last_match.is_none())
            {
                let one = std::time::Instant::now();
                g.run_tick(Input::NONE);
                longest = longest.max(one.elapsed());
                ticks += 1;
                let on = |e: &&sim::world::Event| matches!(e, sim::world::Event::Attached { .. });
                rides += g.events.iter().filter(on).count();
                calls += std::mem::take(&mut g.bots.warzone_chat).len();
                g.events.clear();
                assert!(ticks < 230_000);
                if ticks.is_multiple_of(100) {
                    let slow = |p: &&sim::player::Player| {
                        let v = p.ship.vx.abs() + p.ship.vy.abs();
                        p.in_game && !p.is_dead() && !p.spectating && v < 100
                    };
                    still += g.world.players.iter().filter(slow).count();
                }
            }
            let t = g.mode.versus().unwrap().stats.last_match.clone().unwrap();
            println!(
                "match {run}: {} score {:?} winner {:?}, {:.2} ms/tick, longest {longest:?}, most searched {}, {rides} rides, {calls} calls, {:.1} pilots still",
                modes::versus::clock(t.ticks),
                t.score,
                t.winner,
                began.elapsed().as_secs_f64() * 1000.0 / f64::from(ticks),
                g.bots.most_work(),
                f64::from(still as u32) / f64::from(ticks / 100),
            );
            for l in &t.lines {
                println!(
                    "  {} {:<8} K{} D{} TK{} alone{} as{} fo{} replost{} rklost{} dg{} guns{}% bombs{}% ({})",
                    l.team, l.name, l.kills, l.deaths, l.team_kills, l.alone, l.assists,
                    l.forced, l.repels_lost, l.rockets_lost, l.given, l.accuracy(0),
                    l.accuracy(1), l.shots[1]
                );
            }
        }
    }
}
