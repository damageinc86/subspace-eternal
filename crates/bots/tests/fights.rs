//! Whole fights on the real SVS map: same seeds give the same fight, bots
//! kill and respawn, and 32 bots fit the time budget.

use bots::lineup::BringIn;
use bots::runner::Runner;
use bots::set::{builtin_sets, BotSet, BotSpec, Freq};
use bots::{behaviours::Behaviour, skill::Skill};
use sim::map::TileMap;
use sim::settings::ShipKind;
use sim::ship::Input;
use sim::world::{Event, World};

const SVS_LVL: &[u8] = include_bytes!("../../../testdata/svs/svs.lvl");

/// The SVS arena with one idle human (id 0) on freq 0, greens seeded.
fn arena(seed: i32) -> World {
    let mut w = World::new(TileMap::from_lvl(SVS_LVL).unwrap());
    w.greens.set_seed(seed);
    w.add_player(ShipKind::Warbird, 0);
    w
}

/// One tick: the runner manages, bots think, everyone steps.
fn tick(w: &mut World, r: &mut Runner) {
    r.manage(w, &[0]);
    let mut inputs = vec![Input::NONE; w.players.len()];
    for (id, i) in r.inputs(w) {
        inputs[id as usize] = i;
    }
    w.step(&inputs);
}

fn runner_with(set: &BotSet, seed: i32) -> Runner {
    let mut r = Runner::new(seed);
    r.lineup.load(set);
    r.lineup.dispersal.bring_in = BringIn::AllAtOnce;
    r.lineup.deploy_all = true;
    r
}

#[test]
fn same_seed_same_fight() {
    let snapshot = |seed: i32| {
        let mut w = arena(seed);
        let mut r = runner_with(&builtin_sets()[0], seed);
        let mut out = Vec::new();
        for t in 0..6000 {
            tick(&mut w, &mut r);
            if t % 100 == 0 {
                out.push(
                    w.players
                        .iter()
                        .map(|p| {
                            (
                                p.ship.x,
                                p.ship.y,
                                p.ship.vx,
                                p.ship.vy,
                                p.ship.rotation,
                                p.ship.energy,
                            )
                        })
                        .collect::<Vec<_>>(),
                );
            }
        }
        out
    };
    assert_eq!(snapshot(11), snapshot(11));
}

/// Without a round the King of the Hill set flies as the SVS set does, key
/// for key (owner, 2026-12-30: a copy; the SVS set stays as it is).
#[test]
fn king_bots_without_crowns_are_the_svs_bots() {
    let sets = builtin_sets();
    let king = sets.iter().find(|s| s.name == bots::set::KING_SET).unwrap();
    let play = |set: &BotSet| {
        let mut w = arena(5);
        let mut r = runner_with(set, 5);
        for _ in 0..20_000 {
            tick(&mut w, &mut r);
        }
        (w.players.iter())
            .map(|p| (p.ship.x, p.ship.y, p.ship.energy, p.points, p.losses))
            .collect::<Vec<_>>()
    };
    assert_eq!(play(king), play(&sets[0]));
}

#[test]
fn two_v_two_has_kills_and_respawns() {
    let bot = |name: &str, freq: u16| BotSpec {
        name: name.into(),
        ship: ShipKind::Warbird,
        freq: Freq::Fixed(freq),
        skill: Skill::Normal,
        behaviour: Behaviour::PubFighter,
    };
    let set = BotSet {
        name: "2v2".into(),
        bots: vec![bot("A1", 1), bot("A2", 1), bot("B1", 2), bot("B2", 2)],
    };
    let mut w = arena(5);
    // The human watches from far away in spectator-like idleness: put him
    // out of the way by removing him (bots fight each other only).
    w.remove_player(0);
    let mut r = runner_with(&set, 5);
    let mut kills = 0;
    let mut died = [false; 5];
    let mut back = [false; 5];
    for _ in 0..18_000 {
        tick(&mut w, &mut r);
        for e in &w.events {
            if let Event::Killed { player: killed, .. } = e {
                kills += 1;
                died[*killed as usize] = true;
            }
        }
        for id in 0..w.players.len() {
            if died[id] && w.players[id].in_game && !w.players[id].is_dead() {
                back[id] = true;
            }
        }
    }
    // The human's slot was freed, so the bots are players 0-3.
    let bots: Vec<usize> = (0..w.players.len())
        .filter(|&i| r.name_of(i as u16).is_some())
        .collect();
    assert_eq!(bots.len(), 4);
    println!("kills: {kills}, died: {died:?}, back: {back:?}");
    assert!(kills >= 4, "only {kills} kills in 3 minutes");
    assert!(
        bots.iter().all(|&i| back[i]),
        "every bot should die and come back: {back:?}"
    );
}

#[test]
#[ignore = "timing: run with --release -- --ignored"]
fn thirty_two_bots_timing() {
    let bots: Vec<BotSpec> = (0..32)
        .map(|i| BotSpec {
            name: format!("Bot {i}"),
            ship: bots::set::SHIPS[i % 8],
            freq: Freq::Fixed((i % 2) as u16),
            skill: Skill::ALL[i % 3],
            behaviour: Behaviour::ALL[i % 2],
        })
        .collect();
    let set = BotSet {
        name: "32".into(),
        bots,
    };
    let mut w = arena(9);
    let mut r = runner_with(&set, 9);
    // Warm up: bots appear, map knowledge gets built.
    for _ in 0..200 {
        tick(&mut w, &mut r);
    }
    let mut spent = std::time::Duration::ZERO;
    for _ in 0..1000 {
        let start = std::time::Instant::now();
        r.manage(&mut w, &[0]);
        let inputs = r.inputs(&w);
        spent += start.elapsed();
        let mut all = vec![Input::NONE; w.players.len()];
        for (id, i) in inputs {
            all[id as usize] = i;
        }
        w.step(&all);
    }
    let per_tick = spent / 1000;
    println!("32 bots: {per_tick:?} per tick");
    assert!(
        per_tick.as_micros() < 2000,
        "{per_tick:?} per tick is over the 2 ms budget"
    );
}
