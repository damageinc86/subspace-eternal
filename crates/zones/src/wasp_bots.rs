//! Between Killer Wasp and its bots: what the match tells them, and matches of
//! bots alone, without a window, to measure how they play
//! (`cargo run --release -p zones --example wasp_match`).

use bots::wasp::view::{Dock, Ground, Inside, Role, Upgrade, View};
use bots::zero::math::{v2, Vector2f};
use modes::wasp::game::{self as match_, PodView, Wasp};
use modes::wasp::scan;
use std::sync::Arc;

fn tiles((x, y): (i64, i64)) -> Vector2f {
    let k = sim::UNITS_PER_TILE as f32;
    v2(x as f32 / k, y as f32 / k)
}

fn upgrade(u: scan::Upgrade) -> Upgrade {
    match u {
        scan::Upgrade::Laser => Upgrade::Laser,
        scan::Upgrade::Mace => Upgrade::Mace,
        scan::Upgrade::Sword => Upgrade::Sword,
        scan::Upgrade::Speed => Upgrade::Speed,
        scan::Upgrade::Shield => Upgrade::Shield,
    }
}

/// What never changes, from the map's regions.
fn ground(w: &Wasp, map: &sim::map::TileMap) -> Option<Ground> {
    let l = w.layout()?;
    let middle = |t: &Vec<(i64, i64)>| {
        let (x, y) = scan::middle_tile(map, t).unwrap_or(t[0]);
        v2(x as f32 + 0.5, y as f32 + 0.5)
    };
    let all = || {
        l.track
            .tiles
            .iter()
            .chain(l.bays.iter().flatten().flatten())
            .chain(l.bases.iter().flatten())
            .chain(l.fields.iter().flat_map(|f| &f.tiles))
            .chain(
                l.stations
                    .iter()
                    .flat_map(|s| s.sides.iter().flat_map(|x| &x.1)),
            )
    };
    let (x, y) = (|t: &(i64, i64)| t.0, |t: &(i64, i64)| t.1);
    Some(Ground {
        bays: [0, 1].map(|f| l.bays[f].iter().map(middle).collect()),
        stations: (w.view().stations.iter())
            .map(|s| (tiles((s.x, s.y)), s.sides.map(upgrade)))
            .collect(),
        molasses: l.molasses.clone(),
        from: (all().map(x).min()?, all().map(y).min()?),
        to: (all().map(x).max()?, all().map(y).max()?),
    })
}

/// The match as its bots see it. `before`: the last tick's.
pub fn view(w: &Wasp, map: &sim::map::TileMap, before: Option<&View>) -> Option<View> {
    let ground = match before {
        Some(b) => b.ground.clone(),
        None => Arc::new(ground(w, map)?),
    };
    let v = w.view();
    let f = v.freighter?;
    let docks = w.docks()?;
    let mut carries = vec![false; v.roles.len()];
    let mut pods = Vec::new();
    for p in &v.pods {
        match *p {
            PodView::Lying(x, y) => pods.push(tiles((x, y))),
            PodView::Carried(id) => {
                if let Some(c) = carries.get_mut(id as usize) {
                    *c = true;
                }
            }
            PodView::Flying(..) => {}
        }
    }
    Some(View {
        ground,
        playing: match v.phase {
            match_::Phase::Playing(t) => Some(t),
            _ => None,
        },
        lives: v.lives,
        filled: v.filled,
        along: f.along as f32 / 1000.0,
        docks: [0, 1].map(|t| Dock {
            at: tiles(docks[t]),
            who: f.dock[t],
        }),
        stations: (v.stations.iter())
            .map(|s| {
                let inside = s.inside.map(|i| Inside {
                    player: i.player,
                    pick: i.pick,
                    locked: i.locked,
                });
                (s.owner, inside)
            })
            .collect(),
        pods,
        carries,
        roles: (v.roles.iter())
            .map(|r| match *r {
                match_::Role::Worker => Role::Worker,
                match_::Role::Queen => Role::Queen,
                match_::Role::Warrior(u) => Role::Warrior(upgrade(u)),
            })
            .collect(),
        speed: v.gear.iter().map(|g| g.speed).collect(),
    })
}

/// How a match of bots went.
#[derive(Clone, Debug, Default)]
pub struct Played {
    /// Each round: who won, how (the log's words), and its ticks.
    pub rounds: Vec<(u16, String, u32)>,
    pub over: bool,
    pub log: Vec<(u32, String)>,
    /// Time the bots took, and ticks.
    pub time: std::time::Duration,
    pub ticks: u32,
}

/// A match on the built-in map between two teams of `size` bots. `see` is
/// called after every tick.
pub fn play(
    size: usize,
    skills: [bots::skill::Skill; 2],
    seed: i32,
    rules: modes::wasp::rules::WaspRules,
    most: u32,
    see: &mut dyn FnMut(&sim::world::World, &Wasp, &bots::runner::Runner),
) -> Played {
    use bots::lineup::{BringIn, Teams};
    use sim::ship::Input;
    const MAP: &[u8] = include_bytes!("../../../assets/maps/killer-wasp.lvl");
    const SHIPS: &str = include_str!("../../../assets/ships/killer-wasp.conf");
    let map = sim::map::TileMap::from_lvl(MAP).expect("the built-in map");
    let mut world = sim::world::World::new(map);
    world.apply_cfg(&sim::cfg::Cfg::parse(SHIPS));
    let mut game = Wasp::new(rules, &world.map);
    let mut crew = bots::runner::Runner::new(seed);
    let set = bots::set::builtin_sets()
        .into_iter()
        .find(|s| s.name == bots::set::KILLER_WASP_SET)
        .expect("the set");
    // Every other match Blue comes in first, so that neither gains by it.
    for team in [0, 1u16].map(|t| t ^ (seed & 1) as u16) {
        let mine = set
            .bots
            .iter()
            .filter(|b| b.freq == bots::set::Freq::Fixed(team));
        for b in mine.take(size) {
            let mut b = b.clone();
            b.skill = skills[team as usize];
            crew.lineup.add(b);
        }
    }
    crew.lineup.dispersal.bring_in = BringIn::AllAtOnce;
    crew.lineup.dispersal.teams = Teams::AsSet;
    crew.lineup.deploy_all = true;
    let mut played = Played::default();
    let mut last: Option<View> = None;
    let mut began = 0;
    for t in 0..most {
        let start = std::time::Instant::now();
        crew.manage(&mut world, &[]);
        last = view(&game, &world.map, last.as_ref());
        crew.set_wasp(last.clone());
        let mut keys = vec![Input::NONE; world.players.len()];
        for (id, i) in crew.inputs(&world) {
            keys[id as usize] = i;
        }
        played.time += start.elapsed();
        played.ticks = t;
        world.step(&keys);
        let name = |id: u16| crew.name_of(id).unwrap_or("?").to_owned();
        game.bots = crew.ids();
        let out = game.tick(&mut world, &name);
        if t == 100 {
            let me = crew.ids()[0];
            game.command(&mut world, me, ".startkw", &name);
        }
        for line in std::mem::take(&mut crew.events) {
            played.log.push((t, line));
        }
        for line in game.take_log() {
            if line.contains("; rounds ") {
                let team = u16::from(line.starts_with("Blue"));
                let how = line.split(';').next().unwrap_or_default();
                let how = how.split_once(' ').map_or("", |x| x.1).to_owned();
                played.rounds.push((team, how, t - began));
            }
            played.log.push((t, line));
        }
        if !matches!(game.view().phase, match_::Phase::Playing(_)) {
            began = t;
        }
        see(&world, &game, &crew);
        if out
            .iter()
            .any(|o| matches!(o, modes::turf::Out::MatchWon { .. }))
        {
            played.over = true;
            break;
        }
    }
    played
}

#[cfg(test)]
mod tests {
    use super::*;
    use bots::skill::Skill;

    #[test]
    fn bots_play_a_whole_round_by_themselves() {
        let p = play(
            5,
            [Skill::Normal; 2],
            7919,
            Default::default(),
            // Seats, countdown and four minutes.
            27_000,
            &mut |w, g, _| {
                // Nobody has a pod or a dock who mayn't.
                let v = g.view();
                for id in v.freighter.iter().flat_map(|f| f.dock).flatten() {
                    assert!(!w.players[id as usize].left);
                }
            },
        );
        assert!(!p.rounds.is_empty(), "no round ended");
        let seen = |what: &str| p.log.iter().any(|l| l.1.contains(what));
        for what in [
            "station Claimed",
            "station Upgraded",
            "cargo Delivered",
            "freighter Docked",
            "Queen) died",
        ] {
            assert!(seen(what), "never: {what}");
        }
    }

    #[test]
    fn the_same_seed_plays_the_same_match() {
        let play = || {
            let see = &mut |_: &_, _: &_, _: &_| {};
            let r = Default::default();
            play(3, [Skill::Hard, Skill::Easy], 5, r, 4_000, see).log
        };
        assert_eq!(play(), play());
    }
}
