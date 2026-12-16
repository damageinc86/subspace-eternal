//! Base Duel bot teams playing whole matches on the owner's bdeg map, as
//! the game runs them (bots, world, match; `Game::run_tick`'s order).

use bots::behaviours::Behaviour;
use bots::duelview::DuelView;
use bots::lineup::{BringIn, Teams};
use bots::runner::Runner as Bots;
use bots::set::{BotSpec, Freq};
use bots::skill::Skill;
use modes::baseduel::BaseDuelRules;
use modes::turf::Out;
use modes::{Mode, ModeKind, Runner as Match};
use sim::map::TileMap;
use sim::settings::{ShipKind, SpawnArea};
use sim::ship::Input;
use sim::world::World;

pub const BDEG: &[u8] = include_bytes!("../../../testdata/bdeg/bdeg.lvl");

/// What a match produced.
#[derive(Debug, Default)]
pub struct Played {
    pub winner: Option<u16>,
    pub rounds: Vec<u16>,
    pub tags: usize,
    pub ticks: u32,
    pub log: Vec<String>,
    /// Time the bots took (bringing in, thinking), all ticks together.
    pub bot_time: std::time::Duration,
}

/// bdeg with its scan, the middle spawn set (as the owner's bdeg.conf
/// does), and a lineup of `per_team` bots a side (first an anchor in a
/// Lancaster, then rushers in Warbirds). Plays from `.startbd` until a
/// team wins the match or `max_ticks` pass.
pub fn play_match(per_team: usize, skill: Skill, max_ticks: u32) -> Played {
    play_match_seeded(per_team, skill, max_ticks, 11)
}

/// [`play_match`] with the bots' dice seeded by `seed`.
pub fn play_match_seeded(per_team: usize, skill: Skill, max_ticks: u32, seed: i32) -> Played {
    SEED.with(|s| s.set(seed));
    play_match_watched(per_team, skill, max_ticks, &mut |_, _, _| {})
}

thread_local! {
    static SEED: std::cell::Cell<i32> = const { std::cell::Cell::new(11) };
}

/// [`play_match`], calling `watch` after every tick.
pub fn play_match_watched(
    per_team: usize,
    skill: Skill,
    max_ticks: u32,
    watch: &mut dyn FnMut(u32, &World, &Bots),
) -> Played {
    let map = TileMap::from_lvl(BDEG).expect("bdeg.lvl");
    let scan = modes::bdscan::scan(&map);
    let rules = BaseDuelRules {
        map: "bdeg.lvl".into(),
        bases: scan.bases,
        ..Default::default()
    };
    let mode = Mode {
        name: "Base Duel - bdeg".into(),
        kind: ModeKind::BaseDuel(rules),
        details: vec![],
        graphics: None,
        extended: vec![],
    };
    let mut world = World::new(map);
    world.arena.spawns = [SpawnArea {
        x: 512,
        y: 508,
        radius: 4,
    }; 4];
    world.flags_off = true;
    world.warp_off = true;
    // A field of greens round the middle (the owner's Base Duel setup, so
    // players prize up to AttachBounty before attaching), seeded as the
    // game seeds them.
    {
        let a = &mut world.arena.weapons;
        a.prize_factor = 8000;
        a.minimum_virtual = 64;
        a.upgrade_virtual = 0;
        a.prize_hide_count = 20;
    }
    world.greens.set_seed(7);
    let mut game = Match::new(&mode);
    let mut bots = Bots::new(SEED.with(|s| s.get()));
    world.greens.set_seed(7 + SEED.with(|s| s.get()));
    let names = [
        "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel",
    ];
    let mut k = 0;
    for team in 0..2u16 {
        for i in 0..per_team {
            bots.lineup.add(BotSpec {
                name: names[k % names.len()].to_string(),
                // The builder's defaults (owner, 2026-12-16).
                ship: if i == 0 {
                    ShipKind::Terrier
                } else {
                    ShipKind::Spider
                },
                freq: Freq::Fixed(team),
                skill,
                behaviour: if i == 0 {
                    Behaviour::BaseDuelAnchor
                } else {
                    Behaviour::BaseDuelRusher
                },
            });
            k += 1;
        }
    }
    bots.lineup.dispersal.bring_in = BringIn::AllAtOnce;
    bots.lineup.dispersal.teams = Teams::AsSet;
    bots.lineup.deploy_all = true;
    let mut played = Played::default();
    let name_of = |bots: &Bots, id: u16| bots.name_of(id).unwrap_or("?").to_string();
    let mut started = false;
    for t in 0..max_ticks {
        let start = std::time::Instant::now();
        bots.manage(&mut world, &[]);
        bots.set_duel(game.duel_view().map(|(base, tiles, playing)| DuelView {
            base,
            tiles,
            playing,
        }));
        let mut inputs = vec![Input::NONE; world.players.len()];
        for (id, i) in bots.inputs(&world) {
            inputs[id as usize] = i;
        }
        played.bot_time += start.elapsed();
        played.log.append(&mut bots.events);
        world.step(&inputs);
        let out = game.tick(&mut world, &|id| name_of(&bots, id));
        watch(t, &world, &bots);
        if !started && t == 200 {
            started = true;
            game.command(&mut world, 0, ".startbd", &|id| name_of(&bots, id));
        }
        for o in out {
            match o {
                Out::RoundWon { team } => played.rounds.push(team),
                Out::Tag { .. } => played.tags += 1,
                Out::MatchWon { team } => {
                    played.winner = Some(team);
                    played.ticks = t;
                    return played;
                }
                _ => {}
            }
        }
    }
    played.ticks = max_ticks;
    played
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "diagnostic: several matches"]
    fn many_matches() {
        for seed in 1..=8 {
            let p = play_match_seeded(3, Skill::Normal, 360_000, seed);
            eprintln!(
                "seed {seed}: winner {:?} rounds {:?} tags {} ticks {}",
                p.winner, p.rounds, p.tags, p.ticks
            );
        }
    }

    #[test]
    #[ignore = "diagnostic: prints bot states"]
    fn watch_a_match() {
        let mut refusals = std::collections::BTreeMap::<String, u32>::new();
        let p = play_match_watched(3, Skill::Normal, 16_000, &mut |t, w, b| {
            for e in &w.events {
                if let sim::world::Event::AttachRefused { reason, .. } = e {
                    *refusals.entry(format!("{reason:?}")).or_default() += 1;
                }
            }
            if t % 1000 != 0 || t < 2000 {
                return;
            }
            let near = w
                .greens
                .list
                .iter()
                .filter(|g| (g.x - 512).abs() < 60 && (g.y - 508).abs() < 60)
                .count();
            eprintln!(
                "--- tick {t} greens {} near middle {near} attach_bounty {:?}",
                w.greens.list.len(),
                w.ships
                    .iter()
                    .map(|s| s.weapons.attach_bounty)
                    .collect::<Vec<_>>()
            );
            for p in w.players.iter().filter(|p| !p.left) {
                let Some(d) = b.brain(p.id).and_then(|br| br.duel.as_ref()) else {
                    continue;
                };
                let st = d.state.borrow();
                eprintln!(
                    "{:8} f{} ({},{}) v=({},{}) dead={} att={:?} e={}/{} tgt={:?} sight={} path={} next={:?} ov={:?} last={} tin={} ein={}",
                    b.name_of(p.id).unwrap_or("?"), p.frequency,
                    p.ship.x / 16000, p.ship.y / 16000, p.ship.vx / 160, p.ship.vy / 160,
                    p.is_dead(), p.attached_to,
                    p.ship.energy / 1000, p.ship.max_energy / 1000, st.target,
                    st.in_sight, st.path.len(), st.path.first().map(|v| (v.x as i32, v.y as i32)), st.ov,
                    st.last_in_base, st.team_in_base, st.enemy_in_base,
                );
            }
        });
        eprintln!("refusals {refusals:?}");
        eprintln!(
            "rounds {:?} tags {} winner {:?}",
            p.rounds, p.tags, p.winner
        );
        for l in p
            .log
            .iter()
            .filter(|l| l.contains("route") || l.contains("touches"))
            .take(30)
        {
            eprintln!("{l}");
        }
    }

    #[test]
    #[ignore = "diagnostic: what a stuck bot is doing"]
    fn stuck_bots() {
        use std::collections::VecDeque;
        let mut hist: std::collections::HashMap<u16, VecDeque<String>> = Default::default();
        let mut done: std::collections::HashSet<u16> = Default::default();
        let mut sat: std::collections::HashMap<u16, ((i64, i64), u32)> = Default::default();
        play_match_watched(3, Skill::Normal, HOUR, &mut |t, w, b| {
            for p in w.players.iter().filter(|p| !p.left) {
                let Some(d) = b.brain(p.id).and_then(|br| br.duel.as_ref()) else {
                    continue;
                };
                let st = d.state.borrow();
                let line = format!(
                    "t{t} {} dir={} delta={:?} role={:?} dead={} pos=({:.1},{:.1}) v=({},{}) att={:?} e={} tgt={:?} sight={} path0={:?} pathN={:?} keys=f{}b{}l{}r{} tin={} ein={} last={}",
                    b.name_of(p.id).unwrap_or("?"), p.ship.direction(), st.steer.delta, d.bb.value::<i32>("bd_role"), p.is_dead(),
                    p.ship.x as f32 / 16000.0, p.ship.y as f32 / 16000.0, p.ship.vx / 160, p.ship.vy / 160,
                    p.attached_to, p.ship.energy / 1000, st.target, st.in_sight,
                    st.path.first().map(|v| (v.x as i32, v.y as i32)), st.path.last().map(|v| (v.x as i32, v.y as i32)),
                    d.bot.input.forward as u8, d.bot.input.backward as u8, d.bot.input.left as u8, d.bot.input.right as u8,
                    st.team_in_base, st.enemy_in_base, st.last_in_base);
                let h = hist.entry(p.id).or_default();
                h.push_back(line);
                if h.len() > 1100 {
                    h.pop_front();
                }
            }
            for p in w.players.iter().filter(|p| !p.left && !p.is_dead()) {
                if b.brain(p.id).and_then(|br| br.duel.as_ref()).is_none() {
                    continue;
                }
                let tile = (p.ship.x / 16000, p.ship.y / 16000);
                let e = sat.entry(p.id).or_insert((tile, t));
                if (e.0 .0 - tile.0).abs() > 1 || (e.0 .1 - tile.1).abs() > 1 {
                    *e = (tile, t);
                }
                if t - e.1 == 1000 && (tile.0 - 512).abs() > 40 && done.insert(p.id) {
                    eprintln!(
                        "== {} still at {:?} since t{}",
                        b.name_of(p.id).unwrap_or("?"),
                        tile,
                        e.1
                    );
                    if let Some(h) = hist.get(&p.id) {
                        for x in h.iter().step_by(50) {
                            eprintln!("  {x}");
                        }
                    }
                }
            }
        });
    }

    #[test]
    #[ignore = "diagnostic: how anchors die"]
    fn anchor_deaths() {
        use std::collections::VecDeque;
        let mut hist: std::collections::HashMap<u16, VecDeque<String>> = Default::default();
        let (mut deaths, mut kills) = (0, 0);
        play_match_watched(5, Skill::Normal, 60_000, &mut |t, w, b| {
            for e in &w.events {
                if let sim::world::Event::Killed { player, killer } = e {
                    let anchor = |id: u16| {
                        b.brain(id)
                            .and_then(|br| br.duel.as_ref())
                            .is_some_and(|d| d.bb.value::<i32>("bd_role") == Some(1))
                    };
                    if anchor(*killer) {
                        kills += 1;
                    }
                    if anchor(*player) {
                        deaths += 1;
                        eprintln!(
                            "== t{t} anchor {} killed by {}",
                            b.name_of(*player).unwrap_or("?"),
                            b.name_of(*killer).unwrap_or("?")
                        );
                        if let Some(h) = hist.get(player) {
                            for l in h.iter().step_by(25) {
                                eprintln!("   {l}");
                            }
                        }
                    }
                }
            }
            for p in w.players.iter().filter(|p| !p.left && !p.is_dead()) {
                let Some(d) = b.brain(p.id).and_then(|br| br.duel.as_ref()) else {
                    continue;
                };
                if d.bb.value::<i32>("bd_role") != Some(1) {
                    continue;
                }
                let st = d.state.borrow();
                let tgt = st.target.and_then(|id| w.players.get(id as usize));
                let dist = tgt.map(|q| {
                    (((q.ship.x - p.ship.x) as f64).hypot((q.ship.y - p.ship.y) as f64) / 16000.0)
                        as i32
                });
                let line = format!("t{t} pos=({},{}) v=({},{}) e={} tgt={:?} d={:?} sight={} path_end={:?} inp=fwd{}bk{}",
                    p.ship.x/16000, p.ship.y/16000, p.ship.vx/160, p.ship.vy/160, p.ship.energy/1000, st.target, dist, st.in_sight,
                    st.path.last().map(|v| (v.x as i32, v.y as i32)), d.bot.input.forward as u8, d.bot.input.backward as u8);
                let h = hist.entry(p.id).or_default();
                h.push_back(line);
                if h.len() > 200 {
                    h.pop_front();
                }
            }
        });
        eprintln!("anchor deaths {deaths} kills {kills}");
    }

    /// 60 minutes of game time.
    const HOUR: u32 = 360_000;

    #[test]
    #[ignore = "timing: run with --release -- --ignored"]
    fn match_budget() {
        // 16 Base Duel bots (8 a side) over a minute of play.
        let p = play_match(8, Skill::Normal, 6_000);
        let per_tick = p.bot_time / p.ticks.max(1);
        println!("16 Base Duel bots: {per_tick:?} per tick");
        assert!(
            per_tick.as_micros() < 2000,
            "{per_tick:?} per tick is over the 2 ms budget"
        );
    }

    #[test]
    fn bots_alone_play_a_match_on_bdeg() {
        // An hour of bot-only play: since the anchors hold beyond enemy
        // gun range (owner, 2026-12-16: anchors died too easily) rounds
        // are long, but they still end, nobody gets stuck, and both sides
        // keep fighting.
        let p = play_match_seeded(3, Skill::Normal, HOUR, 1);
        eprintln!(
            "rounds {:?} tags {} winner {:?}",
            p.rounds, p.tags, p.winner
        );
        assert!(
            !p.rounds.is_empty(),
            "a round ends; log tail {:?}",
            &p.log[p.log.len().saturating_sub(20)..]
        );
        let attaches = p.log.iter().filter(|l| l.contains(" attaches to ")).count();
        assert!(attaches > 50, "bots keep dying and coming back: {attaches}");
        assert!(
            !p.log.iter().any(|l| l.contains(" stuck at ")),
            "{:?}",
            p.log
                .iter()
                .filter(|l| l.contains(" stuck at "))
                .collect::<Vec<_>>()
        );
    }
}
