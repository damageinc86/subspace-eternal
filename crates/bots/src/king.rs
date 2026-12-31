//! King of the Hill (owner, 2026-12-30): what the round tells the King
//! fighter and the King duelist, and the choices they make with it. They
//! are copies of the Pub fighter and the Duelist: while no round is on,
//! every part here steps aside and they fly exactly like those.
//!
//! They know what a player's screen shows: their own time, deaths and
//! kills, and who has a crown among the enemies they see or have on radar.

use crate::maths::direction_to;
use crate::nodes::{
    connected, dist2, energy_above_75, go_to_green, hover_leash, keep_target, me, notice, path_to,
    pick_nearest_enemy, pos, seek_aim, target, tiles,
};
use crate::perceive::{is_enemy, visible_enemies};
use crate::tree::{Ctx, Status};
use sim::ship::flags;
use sim::trig::scaled;
use sim::UNITS_PER_PIXEL;
use Status::{Failure, Success};

/// An enemy this near goes first, crown or not (tiles).
const BESIDE: i64 = 8;
/// How far off crowns are hunted (tiles).
const HUNT: i64 = 150;
/// How far a careful bot falls back (pixels).
const BACK: i64 = 30 * 16;

/// The round as a pilot knows it about himself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KingPilot {
    /// Ticks left of his crown; `None`: he has none.
    pub time: Option<u32>,
    /// Deaths he may still die with it.
    pub deaths_left: u32,
    /// Crowned pilots to kill to win one back; `None`: he can't, or
    /// needn't.
    pub kills_left: Option<u32>,
}

/// The King of the Hill round as bots see it (read-only).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KingView {
    /// By player number.
    pub pilots: Vec<KingPilot>,
    /// A crown's full time (ticks), and the bounty worth more time.
    pub full: u32,
    pub min_bounty: u32,
}

impl KingView {
    fn crown(&self, id: u16) -> bool {
        (self.pilots.get(id as usize)).is_some_and(|p| p.time.is_some())
    }
}

fn mine(c: &Ctx) -> Option<KingPilot> {
    (c.cache.king.as_ref()?.pilots.get(c.me as usize)).copied()
}

fn needs_crown(c: &Ctx) -> bool {
    mine(c).is_some_and(|p| p.kills_left.is_some())
}

/// Under a quarter of the time left.
fn short_of_time(c: &Ctx) -> bool {
    let full = c.cache.king.as_ref().map_or(0, |k| k.full);
    mine(c).and_then(|p| p.time).is_some_and(|t| t < full / 4)
}

fn last_life(c: &Ctx) -> bool {
    mine(c).is_some_and(|p| p.time.is_some() && p.deaths_left == 0)
}

/// How much nearer than it is an enemy counts: its distance, divided.
fn pull(c: &Ctx, id: u16) -> i128 {
    let Some(k) = &c.cache.king else { return 1 };
    let bounty = u32::from(c.world.players[id as usize].ship.bounty);
    let eager = needs_crown(c) || short_of_time(c);
    match (k.crown(id), eager) {
        (true, true) => 3,
        (true, false) => 2,
        (false, _) if short_of_time(c) && bounty >= k.min_bounty => 2,
        _ => 1,
    }
}

/// [`pick_nearest_enemy`], with crowns counting as nearer. Every second it
/// looks whether another enemy has become the better one.
pub fn pick_enemy(c: &mut Ctx) -> Status {
    if c.cache.king.is_none() {
        return pick_nearest_enemy(c);
    }
    c.bb.thrifty = true;
    let kept = keep_target(c);
    let look = (c.world.tick.wrapping_add(u32::from(c.me) * 13)).is_multiple_of(100);
    if kept && !look {
        return Success;
    }
    let here = pos(me(c));
    let far = |c: &Ctx, id: u16| dist2(here, pos(&c.world.players[id as usize]));
    let seen: Vec<u16> = visible_enemies(c.world, c.me)
        .into_iter()
        .filter(|&e| connected(c, here, pos(&c.world.players[e as usize])))
        .collect();
    let beside = seen
        .first()
        .copied()
        .filter(|&e| far(c, e) <= tiles(BESIDE));
    let worth = |c: &Ctx, id: u16| {
        let p = pull(c, id);
        far(c, id) / (p * p)
    };
    let best = beside.or_else(|| seen.iter().copied().min_by_key(|&e| worth(c, e)));
    if kept {
        // (Only for one that is clearly better.)
        if let (Some(b), Some(t)) = (best, c.bb.target) {
            if b != t && worth(c, b) * 2 < worth(c, t) {
                c.bb.target = Some(b);
                c.bb.target_seen_tick = c.world.tick;
            }
        }
        return Success;
    }
    notice(c, best)
}

/// On the last life with the crown: away from the target until our energy
/// is up again.
pub fn stay_alive(c: &mut Ctx) -> Status {
    if !last_life(c) || energy_above_75(c) == Success {
        return Failure;
    }
    let Some(t) = target(c) else { return Failure };
    let (tp, mp) = (pos(t), pos(me(c)));
    if dist2(tp, mp) > tiles(35) {
        return Failure;
    }
    let away = direction_to(mp.0 - tp.0, mp.1 - tp.1);
    let (dx, dy) = scaled((away / 1000) as u32, BACK);
    c.bb.wish.move_to = Some((mp.0 + dx * UNITS_PER_PIXEL, mp.1 + dy * UNITS_PER_PIXEL));
    Success
}

/// Without a crown there is nothing to lose: go in as soon as we can fight.
pub fn press_on(c: &mut Ctx) -> Status {
    if needs_crown(c) && energy_above_75(c) == Success {
        seek_aim(c)
    } else {
        Failure
    }
}

/// Keep the usual distance, or what the crown asks for.
pub fn king_distance(c: &mut Ctx) -> Status {
    for part in [stay_alive, press_on, hover_leash] {
        if part(c) == Success {
            return Success;
        }
    }
    Failure
}

/// Nobody in sight: after the nearest crown on our radar, when we need one
/// or our time runs out (then also after somebody with enough bounty).
pub fn hunt(c: &mut Ctx) -> Status {
    let hurry = short_of_time(c);
    if !hurry && !(needs_crown(c) && energy_above_75(c) == Success) {
        return Failure;
    }
    let here = pos(me(c));
    let Some(k) = &c.cache.king else {
        return Failure;
    };
    let near = (c.world.players.iter())
        .filter(|p| is_enemy(c.world, c.me, p.id) && p.ship.status & flags::STEALTH == 0)
        .filter_map(|p| {
            let crown = k.crown(p.id);
            let good = crown || hurry && u32::from(p.ship.bounty) >= k.min_bounty;
            let d = dist2(here, pos(p));
            (good && d <= tiles(HUNT)).then_some((!crown, d, pos(p)))
        })
        .min();
    match near {
        Some((_, _, at)) if connected(c, here, at) => path_to(c, at),
        _ => Failure,
    }
}

/// Greens, unless our crown's time is running out.
pub fn greens(c: &mut Ctx) -> Status {
    if short_of_time(c) {
        Failure
    } else {
        go_to_green(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::MapCache;
    use crate::perceive::tests::world_with;
    use crate::skill::Skill;
    use crate::tree::Blackboard;
    use sim::world::World;

    /// We (0) and enemies 1 and 2 this many tiles to the right.
    fn three(one: i64, two: i64) -> World {
        let at = |x| (8000 + x * 16, 8000);
        let mut w = world_with(&[(0, at(0)), (1, at(one)), (1, at(two))]);
        w.tick = 100;
        w
    }

    fn view(crowns: [Option<u32>; 3], deaths_left: u32) -> KingView {
        KingView {
            pilots: crowns
                .map(|time| KingPilot {
                    time,
                    deaths_left,
                    kills_left: time.is_none().then_some(2),
                })
                .to_vec(),
            full: 30000,
            min_bounty: 75,
        }
    }

    fn run(w: &World, k: Option<KingView>, f: fn(&mut Ctx) -> Status) -> (Status, Blackboard) {
        let mut cache = MapCache::default();
        cache.king = k;
        let mut bb = Blackboard::default();
        let mut rng = sim::rng::VieRng::new(1);
        let mut c = Ctx {
            world: w,
            me: 0,
            bb: &mut bb,
            rng: &mut rng,
            skill: Skill::Hard,
            cache: &mut cache,
        };
        let s = f(&mut c);
        (s, bb)
    }

    fn picks(w: &World, k: Option<KingView>) -> Option<u16> {
        run(w, k, pick_enemy).1.noticed.map(|n| n.0)
    }

    #[test]
    fn crowns_count_as_nearer() {
        let all = [Some(30000); 3];
        let two = [Some(30000), None, Some(30000)];
        assert_eq!(picks(&three(12, 20), None), Some(1), "no round");
        assert_eq!(picks(&three(12, 20), Some(view(all, 1))), Some(1));
        assert_eq!(picks(&three(12, 20), Some(view(two, 1))), Some(2));
        assert_eq!(picks(&three(9, 20), Some(view(two, 1))), Some(1), "too far");
        // More so when we need one, or time is short.
        let mut need = two;
        need[0] = None;
        assert_eq!(picks(&three(9, 20), Some(view(need, 1))), Some(2));
        need[0] = Some(7000);
        assert_eq!(picks(&three(9, 20), Some(view(need, 1))), Some(2));
        // But not past somebody right beside us.
        assert_eq!(picks(&three(6, 9), Some(view(need, 1))), Some(1));
    }

    #[test]
    fn careful_on_the_last_life() {
        let mut w = three(12, 30);
        let crowned = |deaths| Some(view([Some(30000); 3], deaths));
        let with_target = |c: &mut Ctx| {
            c.bb.target = Some(1);
            c.bb.aim = Some(pos(&c.world.players[1]));
            king_distance(c)
        };
        let to = |w: &World, k| run(w, k, with_target).1.wish.move_to.unwrap().0;
        let here = w.players[0].ship.x;
        w.players[0].ship.energy = w.players[0].ship.max_energy / 2;
        assert!(to(&w, crowned(0)) < here, "falls back");
        assert!(
            to(&w, crowned(1)) > here - 20 * 16 * UNITS_PER_PIXEL,
            "one to spare: the usual distance"
        );
        w.players[0].ship.energy = w.players[0].ship.max_energy;
        let near = w.players[1].ship.x;
        assert_eq!(
            to(&w, Some(view([None, Some(9), Some(9)], 0))),
            near,
            "nothing to lose: straight in"
        );
    }

    #[test]
    fn hunting_and_greens() {
        let mut w = three(60, 100);
        let crowned = Some(view([Some(30000); 3], 1));
        assert_eq!(run(&w, crowned, hunt).0, Failure, "plenty of time");
        let mut k = view([None, None, Some(30000)], 1);
        w.players[0].ship.energy = w.players[0].ship.max_energy;
        assert_ne!(run(&w, Some(k.clone()), hunt).0, Failure, "after 2's crown");
        w.players[2].ship.status |= flags::STEALTH;
        assert_eq!(run(&w, Some(k.clone()), hunt).0, Failure, "not on radar");
        k.pilots[0] = KingPilot {
            time: Some(7000),
            ..Default::default()
        };
        assert_eq!(
            run(&w, Some(k.clone()), hunt).0,
            Failure,
            "1 is worth too little"
        );
        w.players[1].ship.bounty = 75;
        assert_ne!(run(&w, Some(k.clone()), hunt).0, Failure);
        assert_eq!(run(&w, Some(k), greens).0, Failure, "no time for greens");
        assert_eq!(run(&w, None, hunt).0, Failure);
    }
}
