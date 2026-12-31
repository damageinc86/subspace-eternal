//! Team versus (owner, 2026-12-30): what a pilot with a few lives and a
//! few items does besides fighting like the Pub fighter, whose tree this
//! starts from. The Pub fighter itself stays as it is.
//!
//! They keep together, go for the weakest enemy a teammate is at already,
//! fall back when hurt (sooner on the last life), and spend their items to
//! stay alive.

use crate::maths::direction_to;
use crate::nodes::{
    connected, dist2, dodge_line_of_fire, face_aim, go_to_green, hover_leash, item_ok, me, path_to,
    pos, target, tiles, LEASH_TILES,
};
use crate::perceive::{can_see, is_enemy, visible_enemies};
use crate::tree::{Ctx, Status, Timer};
use sim::ship::flags;
use sim::trig::scaled;
use sim::UNITS_PER_PIXEL;
use Status::{Failure, Success};

/// A teammate this far off is too far (tiles).
const TOGETHER: i64 = 35;
/// He helps against an enemy this near to himself.
const HELPS: i64 = 25;
/// An enemy nearer than this goes first, whoever he is.
const BESIDE: i64 = 8;
/// Ticks a target may be out of sight.
const FORGET: u32 = 300;

/// The match as bots see it (read-only).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersusView {
    pub playing: bool,
    /// Lives by player number.
    pub lives: Vec<u32>,
}

/// Percent of full energy.
fn energy(c: &Ctx, id: u16) -> i128 {
    let s = &c.world.players[id as usize].ship;
    i128::from(s.energy) * 100 / i128::from(s.max_energy.max(1))
}

fn last_life(c: &Ctx) -> bool {
    let lives = c.cache.versus.as_ref().map(|v| &v.lives);
    lives.and_then(|l| l.get(c.me as usize)) == Some(&1)
}

/// Below this he breaks off, and until `sure` he stays off.
fn hurt(c: &Ctx) -> bool {
    let (low, sure) = if last_life(c) { (60, 90) } else { (45, 80) };
    let mine = energy(c, c.me);
    // (Once off, the timer runs until he is well again.)
    mine < low || c.bb.timer(Timer::FallBack) > 0 && mine < sure
}

fn teammates(c: &Ctx) -> Vec<(i128, u16)> {
    let p = me(c);
    let mut v: Vec<(i128, u16)> = (c.world.players.iter())
        .filter(|o| o.id != p.id && o.frequency == p.frequency)
        .filter(|o| o.in_game && !o.left && !o.spectating && !o.is_dead())
        .map(|o| (dist2(pos(p), pos(o)), o.id))
        .collect();
    v.sort_unstable();
    v
}

/// Before and after the match: nothing at all.
pub fn wait(c: &mut Ctx) -> Status {
    match &c.cache.versus {
        Some(v) if !v.playing => Success,
        _ => Failure,
    }
}

/// How good a target: the lower the better.
fn worth(c: &Ctx, e: u16, mates: &[(i128, u16)]) -> i128 {
    let w = c.world;
    let at = pos(&w.players[e as usize]);
    let helped = (mates.iter()).any(|m| dist2(pos(&w.players[m.1 as usize]), at) <= tiles(HELPS));
    let d = dist2(pos(me(c)), at) / 100 * (40 + energy(c, e));
    if helped {
        d / 3
    } else {
        d
    }
}

/// Whom to fight. Once a second it looks whether somebody else has become
/// clearly the better one.
pub fn pick_enemy(c: &mut Ctx) -> Status {
    let tick = c.world.tick;
    if let Some(t) = c.bb.target {
        let real = is_enemy(c.world, c.me, t);
        if real && can_see(c.world, c.me, t) {
            c.bb.target_seen_tick = tick;
        }
        if !real || tick.wrapping_sub(c.bb.target_seen_tick) > FORGET {
            c.bb.target = None;
            c.bb.aim = None;
        }
    }
    let look = (tick.wrapping_add(u32::from(c.me) * 13)).is_multiple_of(100);
    if c.bb.target.is_some() && !look {
        return Success;
    }
    let here = pos(me(c));
    let seen: Vec<u16> = visible_enemies(c.world, c.me)
        .into_iter()
        .filter(|&e| connected(c, here, pos(&c.world.players[e as usize])))
        .collect();
    let mates = teammates(c);
    let beside = (seen.first().copied())
        .filter(|&e| dist2(here, pos(&c.world.players[e as usize])) <= tiles(BESIDE));
    let best = beside.or_else(|| seen.iter().copied().min_by_key(|&e| worth(c, e, &mates)));
    if let Some(t) = c.bb.target {
        if let Some(b) = best.filter(|&b| b != t) {
            if worth(c, b, &mates) * 2 < worth(c, t, &mates) {
                c.bb.target = Some(b);
                c.bb.target_seen_tick = tick;
            }
        }
        return Success;
    }
    let Some(e) = best else {
        c.bb.noticed = None;
        return Failure;
    };
    match c.bb.noticed {
        Some((n, since)) if n == e => {
            if tick.wrapping_sub(since) < c.skill.reaction_ticks() {
                return Failure;
            }
            c.bb.target = Some(e);
            c.bb.target_seen_tick = tick;
            c.bb.noticed = None;
            Success
        }
        _ => {
            c.bb.noticed = Some((e, tick));
            Failure
        }
    }
}

/// Hurt: away from the enemy, toward a teammate who isn't near him.
pub fn fall_back(c: &mut Ctx) -> Status {
    if !hurt(c) {
        c.bb.set_timer(Timer::FallBack, 0);
        return Failure;
    }
    c.bb.set_timer(Timer::FallBack, 1500);
    let mp = pos(me(c));
    let Some(tp) = target(c).map(pos) else {
        return Failure;
    };
    if dist2(tp, mp) > tiles(60) {
        // Far enough: let the energy come back here.
        return Success;
    }
    let safer = teammates(c)
        .into_iter()
        .map(|(_, m)| pos(&c.world.players[m as usize]))
        .find(|m| dist2(*m, tp) > dist2(mp, tp) && dist2(*m, mp) > tiles(8));
    if let Some(m) = safer {
        if path_to(c, m) == Success {
            return Success;
        }
    }
    let away = direction_to(mp.0 - tp.0, mp.1 - tp.1);
    let (dx, dy) = scaled((away / 1000) as u32, 30 * 16);
    let to = (mp.0 + dx * UNITS_PER_PIXEL, mp.1 + dy * UNITS_PER_PIXEL);
    // Into a wall: past the enemy's side instead.
    let clear = |a: (i64, i64), b: (i64, i64)| {
        let px = |p: (i64, i64)| (p.0 / UNITS_PER_PIXEL, p.1 / UNITS_PER_PIXEL);
        crate::reach::line_clear(&c.world.map, px(a), px(b))
    };
    let side = (mp.0 - (to.1 - mp.1), mp.1 + (to.0 - mp.0));
    let other = (mp.0 + (to.1 - mp.1), mp.1 - (to.0 - mp.0));
    let way = [to, side, other].into_iter().find(|w| clear(mp, *w));
    c.bb.wish.move_to = Some(way.unwrap_or(to));
    Success
}

/// How far to stay from him (tiles): near to finish him, else where his
/// shots can still be dodged.
const NEAR: i64 = 9;
const FAR: i64 = 22;

/// Away from him, out of his line of fire, or at the distance that suits
/// both energies.
pub fn distance(c: &mut Ctx) -> Status {
    if fall_back(c) == Success {
        return Success;
    }
    let Some(t) = target(c) else { return Failure };
    let ahead = energy(c, c.me) - energy(c, t.id);
    let push = ahead >= 25 && energy(c, c.me) >= 60;
    if !push && dodge_line_of_fire(c) == Success {
        return Success;
    }
    if hover_leash(c) != Success {
        return Failure;
    }
    // (The spot it chose, nearer or further on the same line.)
    if let Some((x, y)) = c.bb.wish.move_to {
        let (tx, ty) = pos(t);
        let want = if push { NEAR } else { FAR };
        let at = |v: i64, of: i64| of + (v - of) * want / LEASH_TILES;
        c.bb.wish.move_to = Some((at(x, tx), at(y, ty)));
    }
    Success
}

/// Running for his life: then the nose goes first, not the guns.
fn runs(c: &Ctx) -> bool {
    let near = target(c).is_some_and(|t| dist2(pos(t), pos(me(c))) <= tiles(40));
    near && hurt(c) && energy(c, c.me) < if last_life(c) { 40 } else { 25 }
}

/// Guns on the enemy, unless he runs.
pub fn face(c: &mut Ctx) -> Status {
    if runs(c) {
        return Success;
    }
    face_aim(c)
}

/// Running with the nose away from the enemy: a rocket, if he has one.
pub fn rocket_away(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    if !item_ok(c) || s.rockets == 0 || s.rocket_ticks > 0 || s.item_cooldown > 0 || !runs(c) {
        return Failure;
    }
    let Some(t) = target(c) else { return Failure };
    let (hx, hy) = scaled(s.direction(), 1000);
    let (dx, dy) = (t.ship.x - s.x, t.ship.y - s.y);
    if i128::from(hx) * i128::from(dx) + i128::from(hy) * i128::from(dy) > 0 {
        return Failure;
    }
    c.bb.wish.press.rocket = true;
    c.bb.set_timer(Timer::Defense, 100);
    Success
}

/// Hard pressed: a decoy to shoot at.
pub fn drop_decoy(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    let near = target(c).is_some_and(|t| dist2(pos(t), pos(me(c))) <= tiles(30));
    if !item_ok(c) || s.decoys == 0 || s.item_cooldown > 0 || !near || !hurt(c) {
        return Failure;
    }
    c.bb.wish.press.decoy = true;
    c.bb.set_timer(Timer::Defense, 400);
    Success
}

/// A bomb's blast reaches this far: not at anybody nearer.
pub fn target_beyond_blast(c: &mut Ctx) -> Status {
    let blast = i64::from(c.world.arena.weapons.bomb_explode_pixels) * i64::from(me(c).ship.bombs);
    let reach = (blast / 16 + 2) * sim::UNITS_PER_TILE;
    let far = target(c)
        .is_some_and(|t| dist2(pos(t), pos(me(c))) > i128::from(reach) * i128::from(reach));
    if far {
        Success
    } else {
        Failure
    }
}

/// A green a killed ship left near by.
pub fn near_green(c: &mut Ctx) -> Status {
    let here = pos(me(c));
    if (c.world.greens.list.iter()).any(|g| dist2(here, (g.px, g.py)) <= tiles(40)) {
        go_to_green(c)
    } else {
        Failure
    }
}

/// Nobody in sight: rest when hurt, join the others when far from them,
/// else go where the nearest enemy is (the big radar shows everybody who
/// has no stealth on).
pub fn advance(c: &mut Ctx) -> Status {
    let here = pos(me(c));
    let mates = teammates(c);
    let first = mates.iter().all(|m| m.1 > c.me);
    if let Some(&(d, m)) = mates.first() {
        if d > tiles(TOGETHER) && (!first || hurt(c)) {
            let at = pos(&c.world.players[m as usize]);
            if connected(c, here, at) {
                return path_to(c, at);
            }
        }
    }
    if hurt(c) {
        return Success;
    }
    let near = (c.world.players.iter())
        .filter(|p| is_enemy(c.world, c.me, p.id) && p.ship.status & flags::STEALTH == 0)
        .map(|p| (dist2(here, pos(p)), pos(p)))
        .min();
    match near {
        Some((_, at)) if connected(c, here, at) => path_to(c, at),
        _ => Failure,
    }
}

/// A target out of sight isn't worth a chase while hurt.
pub fn chase(c: &mut Ctx) -> Status {
    if fall_back(c) == Success {
        return Success;
    }
    crate::nodes::path_to_target(c)
}

/// Whether the repel would do anything: something is near enough.
pub fn repel_helps(c: &mut Ctx) -> Status {
    let p = me(c);
    let reach = i64::from(c.world.arena.weapons.repel_distance) * UNITS_PER_PIXEL;
    let reach = i128::from(reach) * i128::from(reach);
    let near = (c.world.weapons.list.iter())
        .any(|w| w.frequency != p.frequency && dist2((w.x, w.y), pos(p)) <= reach);
    if near {
        Success
    } else {
        Failure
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

    fn run(w: &World, bb: &mut Blackboard, view: VersusView, f: fn(&mut Ctx) -> Status) -> Status {
        let mut cache = MapCache::default();
        cache.versus = Some(view);
        f(&mut Ctx {
            world: w,
            me: 0,
            bb,
            rng: &mut sim::rng::VieRng::new(3),
            skill: Skill::Hard,
            cache: &mut cache,
        })
    }

    fn on(lives: &[u32]) -> VersusView {
        VersusView {
            playing: true,
            lives: lives.to_vec(),
        }
    }

    /// Us and a teammate, and two enemies.
    fn four() -> World {
        let mut w = world_with(&[
            (0, (8000, 8000)),
            (0, (8600, 8000)),
            (1, (8000, 8400)),
            (1, (8600, 8100)),
        ]);
        w.tick = 100;
        w
    }

    #[test]
    fn they_wait_for_the_beginning() {
        let w = four();
        let mut bb = Blackboard::default();
        assert_eq!(run(&w, &mut bb, VersusView::default(), wait), Success);
        assert_eq!(run(&w, &mut bb, on(&[3; 4]), wait), Failure);
    }

    #[test]
    fn the_enemy_a_teammate_is_at_goes_first() {
        let mut w = four();
        let mut bb = Blackboard::default();
        for t in 0..60 {
            w.tick = 100 + t;
            run(&w, &mut bb, on(&[3; 4]), pick_enemy);
        }
        assert_eq!(bb.target, Some(3));
        // The other one is nearly dead now.
        w.players[2].ship.energy = 1;
        w.tick = 300;
        w.players[3].ship.x += 900 * UNITS_PER_PIXEL;
        run(&w, &mut bb, on(&[3; 4]), pick_enemy);
        assert_eq!(bb.target, Some(2));
    }

    #[test]
    fn hurt_pilots_fall_back_and_sooner_on_the_last_life() {
        let mut w = four();
        w.players[0].ship.energy = w.players[0].ship.max_energy * 45 / 100;
        let mut bb = Blackboard {
            target: Some(2),
            ..Default::default()
        };
        assert_eq!(run(&w, &mut bb, on(&[3; 4]), fall_back), Failure);
        assert_eq!(run(&w, &mut bb, on(&[1; 4]), fall_back), Success);
        assert!(bb.wish.move_to.is_some());
        // Not back in before he is well.
        w.players[0].ship.energy = w.players[0].ship.max_energy * 70 / 100;
        assert_eq!(run(&w, &mut bb, on(&[1; 4]), fall_back), Success);
        w.players[0].ship.energy = w.players[0].ship.max_energy;
        assert_eq!(run(&w, &mut bb, on(&[1; 4]), fall_back), Failure);
    }

    #[test]
    fn items_when_hard_pressed() {
        let mut w = four();
        let mut bb = Blackboard {
            target: Some(2),
            ..Default::default()
        };
        w.players[0].ship.decoys = 1;
        assert_eq!(run(&w, &mut bb, on(&[3; 4]), drop_decoy), Failure);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 5;
        assert_eq!(run(&w, &mut bb, on(&[3; 4]), drop_decoy), Success);
        assert!(bb.wish.press.decoy);
        // A rocket only away from him (he is below us).
        w.players[0].ship.rockets = 1;
        bb.set_timer(Timer::Defense, 0);
        w.players[0].ship.rotation = 20_000;
        assert_eq!(run(&w, &mut bb, on(&[3; 4]), rocket_away), Failure);
        w.players[0].ship.rotation = 0;
        assert_eq!(run(&w, &mut bb, on(&[3; 4]), rocket_away), Success);
    }
}
