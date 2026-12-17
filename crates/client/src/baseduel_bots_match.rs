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
    /// Play with the bdl league's settings (read from the finals replay,
    /// owner 2026-12-16) instead of SVS.
    static LEAGUE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The bdl league settings seen in the finals replay that matter to the
/// bots: short bullets, long bouncing bombs, a small blast, fast guns, and
/// Terriers and Spiders that start with bombs.
pub fn league_settings(world: &mut World) {
    let a = &mut world.arena.weapons;
    a.bullet_alive_time = 65;
    a.bomb_alive_time = 250;
    a.bomb_explode_pixels = 18;
    for kind in [ShipKind::Terrier, ShipKind::Spider] {
        let s = &mut world.ships[kind as usize];
        s.weapons.bomb_speed = 4300;
        s.weapons.initial_bombs = s.weapons.initial_bombs.max(1);
        s.weapons.max_bombs = s.weapons.max_bombs.max(3);
    }
    // Flying (replay settings): speed, thrust, turning, cheap afterburners.
    for (kind, speed, max_speed, thrust, max_thrust, rot, max_rot) in [
        (ShipKind::Spider, 3000, 3500, 24, 31, 325, 360),
        (ShipKind::Terrier, 2950, 3400, 30, 31, 280, 300),
    ] {
        let s = &mut world.ships[kind as usize];
        s.initial_speed = speed;
        s.maximum_speed = max_speed;
        s.initial_thrust = thrust;
        s.maximum_thrust = max_thrust;
        s.initial_rotation = rot;
        s.maximum_rotation = max_rot;
        s.afterburner_energy = 1;
    }
    let t = &mut world.ships[ShipKind::Terrier as usize];
    t.weapons.bullet_speed = 3200;
    t.weapons.bomb_bounce_count = 3;
    t.maximum_energy = 2800;
    let sp = &mut world.ships[ShipKind::Spider as usize];
    sp.weapons.bullet_speed = 4100;
    sp.weapons.bomb_bounce_count = 2;
    sp.maximum_energy = 2700;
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
    if LEAGUE.with(|l| l.get()) {
        league_settings(&mut world);
    }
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
                let Some(d) = b.brain(p.id).and_then(|br| br.duel.as_ref()) else {
                    continue;
                };
                // The anchor's last stand on its own warp-in tile is meant.
                let holding = d.state.borrow().holding_tile;
                let tile = (p.ship.x / 16000, p.ship.y / 16000);
                if holding {
                    sat.insert(p.id, (tile, t));
                    continue;
                }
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

    /// The numbers measured from the bdl finals replay (owner, 2026-12-16),
    /// for our bots: anchor and rusher distance to the nearest enemy,
    /// rusher gap to the nearest teammate, time still, what the anchors
    /// fire, and time from reappearing to attaching.
    #[test]
    #[ignore = "diagnostic: run with --release -- --ignored --nocapture"]
    fn replay_stats() {
        use sim::weapon::WeaponKind as K;
        let tile = 16000.0f64;
        let mut anchor_enemy = vec![];
        let mut rusher_enemy = vec![];
        let mut rusher_mate = vec![];
        let mut rusher_rusher = vec![];
        let (mut r_free, mut r_fight, mut a_free, mut a_fight) = (vec![], vec![], vec![], vec![]);
        let (mut kills, mut anchor_deaths) = (0, 0);
        LEAGUE.with(|l| l.set(std::env::var("BD_LEAGUE").is_ok()));
        if let Some(seed) = std::env::var("BD_SEED").ok().and_then(|v| v.parse().ok()) {
            SEED.with(|s| s.set(seed));
        }
        let (mut a_still, mut a_n) = (0, 0);
        let mut a_fire: std::collections::BTreeMap<&str, u32> = Default::default();
        let mut r_fire: std::collections::BTreeMap<&str, u32> = Default::default();
        let mut reappeared: std::collections::HashMap<u16, u32> = Default::default();
        let mut was_dead: std::collections::HashSet<u16> = Default::default();
        let mut attach_after = vec![];
        let p = play_match_watched(5, Skill::Normal, HOUR, &mut |t, w, b| {
            let role = |id: u16| {
                b.brain(id)
                    .and_then(|br| br.duel.as_ref())
                    .and_then(|d| d.bb.value::<i32>("bd_role"))
            };
            let centre = |q: &sim::player::Player| {
                ((q.ship.x as f64 / tile - 512.0).hypot(q.ship.y as f64 / tile - 512.0)) < 45.0
            };
            for e in &w.events {
                match e {
                    sim::world::Event::Fired { player, kind } => {
                        let name = match kind {
                            K::Bullet(_) => "bullet",
                            K::BouncingBullet(_) => "bouncebullet",
                            K::Bomb(b) | K::ProximityBomb(b) if b.mine => "mine",
                            K::Bomb(_) | K::ProximityBomb(_) => "bomb",
                            K::Repel => "repel",
                            K::Burst { .. } => "burst",
                            _ => "other",
                        };
                        let m = if role(*player) == Some(1) {
                            &mut a_fire
                        } else {
                            &mut r_fire
                        };
                        *m.entry(name).or_default() += 1;
                    }
                    sim::world::Event::Killed { player, .. } => {
                        kills += 1;
                        if role(*player) == Some(1) {
                            anchor_deaths += 1;
                        }
                    }
                    sim::world::Event::Attached { player, .. } => {
                        if let Some(t0) = reappeared.remove(player) {
                            attach_after.push((t - t0) as f64 / 100.0);
                        }
                    }
                    _ => {}
                }
            }
            for q in w.players.iter().filter(|q| !q.left && !q.spectating) {
                if q.is_dead() {
                    was_dead.insert(q.id);
                    reappeared.remove(&q.id);
                    continue;
                }
                if was_dead.remove(&q.id) && centre(q) {
                    reappeared.insert(q.id, t);
                }
            }
            if std::env::var("BD_DUMP").is_ok() && t % 60_000 == 59_999 {
                for q in w.players.iter().filter(|q| !q.left) {
                    let st = b.brain(q.id).and_then(|br| br.duel.as_ref()).map(|d| {
                        let s = d.state.borrow();
                        (
                            s.target,
                            s.in_sight,
                            s.path.last().map(|v| (v.x as i32, v.y as i32)),
                        )
                    });
                    eprintln!(
                        "t{t} id{} f{} role{:?} pos ({},{}) v ({},{}) dead {} att {:?} safe {} {:?}",
                        q.id, q.frequency, role(q.id), q.ship.x / 16000, q.ship.y / 16000,
                        q.ship.vx / 160, q.ship.vy / 160, q.is_dead(), q.attached_to,
                        w.map.get(q.ship.x / 16000, q.ship.y / 16000) == sim::map::TILE_SAFE,
                        st
                    );
                }
            }
            if t % 20 != 0 {
                return;
            }
            let alive: Vec<_> = w
                .players
                .iter()
                .filter(|q| !q.left && !q.is_dead() && q.attached_to.is_none() && !centre(q))
                .collect();
            for q in &alive {
                let d = |o: &&&sim::player::Player| {
                    ((o.ship.x - q.ship.x) as f64).hypot((o.ship.y - q.ship.y) as f64) / tile
                };
                let enemy = alive
                    .iter()
                    .filter(|o| o.frequency != q.frequency)
                    .map(|o| d(&o))
                    .fold(f64::MAX, f64::min);
                let mate = alive
                    .iter()
                    .filter(|o| o.frequency == q.frequency && o.id != q.id)
                    .map(|o| d(&o))
                    .fold(f64::MAX, f64::min);
                let v = (q.ship.vx as f64).hypot(q.ship.vy as f64) / 160.0;
                let anchor = role(q.id) == Some(1);
                match (anchor, enemy > 40.0) {
                    (true, true) => a_free.push(v),
                    (true, false) => a_fight.push(v),
                    (false, true) => r_free.push(v),
                    (false, false) => r_fight.push(v),
                }
                if anchor {
                    a_n += 1;
                    let speed = v;
                    if speed < 2.0 {
                        a_still += 1;
                    }
                    if enemy < f64::MAX {
                        anchor_enemy.push(enemy);
                    }
                } else {
                    if enemy < f64::MAX {
                        rusher_enemy.push(enemy);
                    }
                    if mate < f64::MAX {
                        rusher_mate.push(mate);
                    }
                    let rr = alive
                        .iter()
                        .filter(|o| {
                            o.frequency == q.frequency && o.id != q.id && role(o.id) != Some(1)
                        })
                        .map(|o| d(&o))
                        .fold(f64::MAX, f64::min);
                    if rr < f64::MAX {
                        rusher_rusher.push(rr);
                    }
                }
            }
        });
        let pct = |v: &mut Vec<f64>, q: f64| {
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if v.is_empty() {
                return f64::NAN;
            }
            v[((v.len() - 1) as f64 * q) as usize]
        };
        eprintln!(
            "league settings {}; kills {} (league ~3300), anchor deaths {} (league 28)\n\
             rounds {:?} winner {:?}\n\
             anchor→enemy median {:.1} p10 {:.1} (league 26-30, p10 14-16); still {:.1}% (league 3-14%)\n\
             rusher→enemy median {:.1} p10 {:.1} (league 18-19, p10 8-9)\n\
             rusher→mate median {:.1} (league 5.4); →nearest rusher {:.1}\n\
             reappear→attach median {:.2}s p90 {:.2}s n {} (league 0.64s, p90 1.58s)\n\
             speed (tiles/s) rusher free {:.1}/p90 {:.1} fight {:.1} (league 14.7/21.7, 10.9); anchor free {:.1}/p90 {:.1} fight {:.1} (league 11.9/19.3, 9.9)\n\
             anchor fires {:?}\nrusher fires {:?}",
            LEAGUE.with(|l| l.get()),
            kills,
            anchor_deaths,
            p.rounds,
            p.winner,
            pct(&mut anchor_enemy, 0.5),
            pct(&mut anchor_enemy, 0.1),
            100.0 * a_still as f64 / a_n.max(1) as f64,
            pct(&mut rusher_enemy, 0.5),
            pct(&mut rusher_enemy, 0.1),
            pct(&mut rusher_mate, 0.5),
            pct(&mut rusher_rusher, 0.5),
            pct(&mut attach_after, 0.5),
            pct(&mut attach_after, 0.9),
            attach_after.len(),
            pct(&mut r_free, 0.5),
            pct(&mut r_free, 0.9),
            pct(&mut r_fight, 0.5),
            pct(&mut a_free, 0.5),
            pct(&mut a_free, 0.9),
            pct(&mut a_fight, 0.5),
            a_fire,
            r_fire,
        );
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
