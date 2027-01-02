//! The parts behaviours are built from: checks ("can I see the target?"),
//! movement ("path there") and weapons ("fire if the shot would hit").
//! Ideas from zero's nodes (MIT) and the MERVBot / ASSS turret aiming
//! (facts only), written in our own words.

use crate::maths::{direction_to, lead_time, FULL_TURN};
use crate::perceive::{can_see, is_enemy, visible_enemies, VIEW_HALF_PX};
use crate::reach::{line_clear, Reach};
use crate::tree::{Ctx, Status, Timer};
use crate::zero::map::ZMap;
use crate::zero::steering::{to_tiles, Me, Steering};
use sim::map::TILE_SAFE;
use sim::player::Player;
use sim::settings::{ShipKind, ShipSettings};
use sim::ship::flags;
use sim::trig::scaled;
use sim::weapon::WeaponKind;
use sim::{UNITS_PER_PIXEL, UNITS_PER_TILE};

use Status::{Failure, Running, Success};

/// Ticks a target may stay out of sight before it is forgotten.
const FORGET_TICKS: u32 = 300;
/// Leash: how far from the target a fighter hovers (tiles).
pub(crate) const LEASH_TILES: i64 = 15;
/// How far roaming goes (tiles).
const ROAM_TILES: i64 = 100;

fn ok(b: bool) -> Status {
    if b {
        Success
    } else {
        Failure
    }
}

pub(crate) fn me<'a>(c: &Ctx<'a>) -> &'a Player {
    &c.world.players[c.me as usize]
}

pub(crate) fn settings<'a>(c: &Ctx<'a>, p: &Player) -> &'a ShipSettings {
    &c.world.ships[p.kind.index()]
}

pub(crate) fn target<'a>(c: &Ctx<'a>) -> Option<&'a Player> {
    c.bb.target.and_then(|t| c.world.players.get(t as usize))
}

pub(crate) fn dist2(a: (i64, i64), b: (i64, i64)) -> i128 {
    let (dx, dy) = ((a.0 - b.0) as i128, (a.1 - b.1) as i128);
    dx * dx + dy * dy
}

pub(crate) fn pos(p: &Player) -> (i64, i64) {
    (p.ship.x, p.ship.y)
}

pub(crate) fn tiles(n: i64) -> i128 {
    let u = (n * UNITS_PER_TILE) as i128;
    u * u
}

fn to_px(p: (i64, i64)) -> (i64, i64) {
    (p.0 / UNITS_PER_PIXEL, p.1 / UNITS_PER_PIXEL)
}

/// A tile near position `p` (position units) that a ship of this reach
/// fits on, trying the four tile corners around it.
pub(crate) fn fitting_tile(reach: &Reach, p: (i64, i64)) -> Option<(u16, u16)> {
    let (tx, ty) = (
        p.0.div_euclid(UNITS_PER_TILE),
        p.1.div_euclid(UNITS_PER_TILE),
    );
    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1), (-1, 0), (0, -1)] {
        let (x, y) = (tx + dx, ty + dy);
        if (0..1024).contains(&x)
            && (0..1024).contains(&y)
            && reach.area(x as u16, y as u16).is_some()
        {
            return Some((x as u16, y as u16));
        }
    }
    None
}

fn reach_of<'a>(c: &'a mut Ctx) -> &'a Reach {
    let p = me(c);
    let r = settings(c, p).radius_pixels();
    c.cache.for_radius(&c.world.map, r).0
}

pub(crate) fn connected(c: &mut Ctx, a: (i64, i64), b: (i64, i64)) -> bool {
    let reach = reach_of(c);
    matches!((fitting_tile(reach, a), fitting_tile(reach, b)), (Some(x), Some(y)) if reach.connected(x, y))
}

// ---------------------------------------------------------------- queries

/// Choose whom to fight: keep the current target while it is an enemy and
/// was seen in the last few seconds; otherwise the nearest visible enemy
/// we can reach, after the skill's reaction delay.
pub fn pick_nearest_enemy(c: &mut Ctx) -> Status {
    if keep_target(c) {
        return Success;
    }
    let mine = pos(me(c));
    let candidate = visible_enemies(c.world, c.me)
        .into_iter()
        .find(|&e| connected(c, mine, pos(&c.world.players[e as usize])));
    notice(c, candidate)
}

/// Whether we still have a target: an enemy seen in the last few seconds.
pub(crate) fn keep_target(c: &mut Ctx) -> bool {
    let tick = c.world.tick;
    if let Some(t) = c.bb.target {
        if is_enemy(c.world, c.me, t) {
            if can_see(c.world, c.me, t) {
                c.bb.target_seen_tick = tick;
            }
            if tick.wrapping_sub(c.bb.target_seen_tick) <= FORGET_TICKS {
                return true;
            }
        }
        c.bb.target = None;
        c.bb.aim = None;
    }
    false
}

/// Take `candidate` as the target, after the skill's reaction delay.
pub(crate) fn notice(c: &mut Ctx, candidate: Option<u16>) -> Status {
    let tick = c.world.tick;
    let Some(e) = candidate else {
        c.bb.noticed = None;
        return Failure;
    };
    match c.bb.noticed {
        Some((n, since)) if n == e => {
            if tick.wrapping_sub(since) >= c.skill.reaction_ticks() {
                c.bb.target = Some(e);
                c.bb.target_seen_tick = tick;
                c.bb.noticed = None;
                Success
            } else {
                Failure
            }
        }
        _ => {
            c.bb.noticed = Some((e, tick));
            Failure
        }
    }
}

pub fn has_target(c: &mut Ctx) -> Status {
    ok(target(c).is_some())
}

/// Nothing solid on the straight line to the target.
pub fn target_in_line(c: &mut Ctx) -> Status {
    let Some(t) = target(c) else { return Failure };
    ok(line_clear(&c.world.map, to_px(pos(me(c))), to_px(pos(t))))
}

fn target_within(c: &Ctx, n: i64) -> bool {
    target(c).is_some_and(|t| dist2(pos(me(c)), pos(t)) <= tiles(n))
}

pub fn target_near_10(c: &mut Ctx) -> Status {
    ok(target_within(c, 10))
}
pub fn target_near_15(c: &mut Ctx) -> Status {
    ok(target_within(c, 15))
}
pub fn target_near_20(c: &mut Ctx) -> Status {
    ok(target_within(c, 20))
}
pub fn target_far_35(c: &mut Ctx) -> Status {
    ok(target(c).is_some() && !target_within(c, 35))
}

/// The target is on our screen (half a screen each way).
pub fn target_on_screen(c: &mut Ctx) -> Status {
    let Some(t) = target(c) else { return Failure };
    let (dx, dy) = to_px((t.ship.x - me(c).ship.x, t.ship.y - me(c).ship.y));
    ok(dx.abs() <= VIEW_HALF_PX.0 && dy.abs() <= VIEW_HALF_PX.1)
}

fn energy_above(c: &Ctx, percent: u64) -> bool {
    let s = &me(c).ship;
    s.energy as u64 * 100 > s.max_energy as u64 * percent
}

pub fn energy_above_30(c: &mut Ctx) -> Status {
    ok(energy_above(c, 30))
}
pub fn energy_above_65(c: &mut Ctx) -> Status {
    ok(energy_above(c, 65))
}
pub fn energy_above_75(c: &mut Ctx) -> Status {
    ok(energy_above(c, 75))
}
pub fn energy_above_90(c: &mut Ctx) -> Status {
    ok(energy_above(c, 90))
}

pub fn more_energy_than_target(c: &mut Ctx) -> Status {
    ok(target(c).is_some_and(|t| me(c).ship.energy > t.ship.energy))
}

/// On a safe-zone tile (no firing from there).
pub fn in_safe(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    ok(s.safe || s.tile(&c.world.map) == TILE_SAFE)
}

/// A solid tile within 3 tiles.
pub fn near_wall(c: &mut Ctx) -> Status {
    let (x, y) = pos(me(c));
    let (tx, ty) = (x / UNITS_PER_TILE, y / UNITS_PER_TILE);
    ok((ty - 3..=ty + 3).any(|j| (tx - 3..=tx + 3).any(|i| c.world.map.is_solid(i, j))))
}

pub fn bullet_ready(c: &mut Ctx) -> Status {
    let p = me(c);
    ok(p.ship.bullet_cooldown == 0 && p.ship.guns > 0 && settings(c, p).weapons.bullet_speed != 0)
}

pub fn bomb_ready(c: &mut Ctx) -> Status {
    let p = me(c);
    ok(p.ship.bomb_cooldown == 0 && p.ship.bombs > 0 && settings(c, p).weapons.bomb_speed != 0)
}

pub fn has_repel(c: &mut Ctx) -> Status {
    ok(me(c).ship.repels > 0)
}
pub fn has_burst(c: &mut Ctx) -> Status {
    ok(me(c).ship.bursts > 0)
}
pub fn has_portal(c: &mut Ctx) -> Status {
    ok(me(c).ship.portals > 0)
}
pub fn portal_laid(c: &mut Ctx) -> Status {
    ok(me(c).ship.portal.is_some())
}

/// Damage a weapon would do to us if it hit (1/1000 energy points).
pub(crate) fn weapon_damage(c: &Ctx, kind: &WeaponKind) -> u32 {
    let a = &c.world.arena.weapons;
    let d = match kind {
        WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) => {
            a.bullet_damage_level as i64 + a.bullet_damage_upgrade as i64 * b.level as i64
        }
        WeaponKind::Bomb(_) | WeaponKind::ProximityBomb(_) | WeaponKind::Thor(_) => {
            a.bomb_damage_level as i64
        }
        WeaponKind::Burst { .. } => a.burst_damage_level as i64,
        _ => 0,
    };
    d.max(0) as u32
}

/// Add up enemy weapons that will pass within 4 tiles of us in the next
/// two seconds (zero's "incoming damage"). Success if that could kill us.
pub fn danger(c: &mut Ctx) -> Status {
    let p = me(c);
    let (mx, my, mvx, mvy) = (p.ship.x, p.ship.y, p.ship.vx, p.ship.vy);
    let reach = tiles(4);
    let mut total: u32 = 0;
    for w in &c.world.weapons.list {
        if w.frequency == p.frequency {
            continue;
        }
        let dmg = weapon_damage(c, &w.kind);
        if dmg == 0 {
            continue;
        }
        let horizon = w.remaining_ticks.min(200) as i128;
        let (rx, ry) = ((w.x - mx) as i128, (w.y - my) as i128);
        let (vx, vy) = ((w.vx - mvx) as i128, (w.vy - mvy) as i128);
        let vv = vx * vx + vy * vy;
        let t = if vv == 0 {
            0
        } else {
            (-(rx * vx + ry * vy)).clamp(0, horizon * vv) / vv
        };
        let (cx, cy) = (rx + vx * t, ry + vy * t);
        if cx * cx + cy * cy <= reach {
            total = total.saturating_add(dmg);
        }
    }
    c.bb.incoming = total;
    ok(total > 0 && total >= p.ship.energy)
}

// --------------------------------------------------------------- movement

/// Fly to `goal` (position units) along a path round the walls, as
/// zero's `GoToNode`: the path is rebuilt unless the goal is within 3 tiles
/// of the old one and a point of it is still in clear view, then followed
/// (`FollowPathNode`). Failure when there is no path.
pub(crate) fn path_to(c: &mut Ctx, goal: (i64, i64)) -> Status {
    let Some(m) = Me::read(c.world, c.me) else {
        return Failure;
    };
    let radius_px = settings(c, me(c)).radius_pixels();
    let target = to_tiles(goal.0, goal.1);
    let map = ZMap::new(&c.world.map);
    let tick = c.world.tick;
    // A long way round on a wide map costs up to 17 ms to look for, and a
    // moving target asked for it on every tick: a thrifty bot looks less far,
    // and waits the longer the more its last search cost; the others wait a
    // little too, so that they don't all look at once.
    // (King of the Hill's bots.)
    let thrifty = c.bb.thrifty;
    let early = |next: u32| (next.wrapping_sub(tick) as i32) > 0;
    c.bb.mover.hold = thrifty && (early(c.bb.next_search) || early(c.cache.next_search));
    // Zero's search as it is gives up on Team versus' wide open map: the
    // others there look greedily, and share the work of a tick.
    let far = c.cache.versus.is_some() && !thrifty;
    let may = c.cache.may_search(tick);
    let (graph, search) = c.cache.zero_graph(&c.world.map, radius_px);
    search.begin();
    if thrifty {
        search.thrifty(true);
    }
    let mut st = Steering::default();
    let mover = &mut c.bb.mover;
    let went = if far {
        mover.go_far(&m, map, graph, search, target, tick, may, &mut st)
    } else {
        mover.go_to(&m, map, graph, search, target, tick, &mut st)
    };
    let cost = search.last_expansions();
    if thrifty {
        search.thrifty(false);
        if cost > 0 {
            c.bb.next_search = tick.wrapping_add(cost as u32 / 250);
            c.cache.next_search = tick.wrapping_add(cost as u32 / 5000);
        }
    }
    c.cache.worked(tick, cost);
    if went.is_none() {
        return Failure;
    }
    // The steering stands unless a later node asks to fly elsewhere.
    let mark = (goal.0, goal.1);
    c.bb.wish.away = false;
    c.bb.wish.arrive = None;
    c.bb.wish.move_to = Some(mark);
    c.bb.wish.path_steer = Some((st, mark));
    Success
}

pub fn path_to_target(c: &mut Ctx) -> Status {
    let Some(t) = target(c) else { return Failure };
    path_to(c, pos(t))
}

pub fn path_to_goal(c: &mut Ctx) -> Status {
    let Some(g) = c.bb.goal else { return Failure };
    path_to(c, g)
}

/// Fly at the aim point.
pub fn seek_aim(c: &mut Ctx) -> Status {
    let Some(a) = c.bb.aim else { return Failure };
    c.bb.wish.move_to = Some(a);
    Success
}

/// Stay about `LEASH_TILES` from the target, drifting across its line now
/// and then so we are harder to hit.
pub fn hover_leash(c: &mut Ctx) -> Status {
    let Some(t) = target(c) else { return Failure };
    let (tp, mp) = (pos(t), pos(me(c)));
    let (dx, dy) = (mp.0 - tp.0, mp.1 - tp.1);
    if c.bb.timer(Timer::Spare1) == 0 {
        // Pick a new side step: -1, 0 or +1 eighths of a turn.
        c.bb.timers[Timer::Spare1 as usize] = 150;
        c.bb.timers[Timer::Spare3 as usize] = c.rng.next() % 3;
    }
    let side = c.bb.timer(Timer::Spare3) as i64 - 1;
    let dir = direction_to(dx, dy) + side * FULL_TURN / 16;
    let (ox, oy) = scaled(
        ((dir.rem_euclid(FULL_TURN)) / 1000) as u32,
        LEASH_TILES * 16,
    );
    c.bb.wish.move_to = Some((tp.0 + ox * UNITS_PER_PIXEL, tp.1 + oy * UNITS_PER_PIXEL));
    Success
}

/// Slide out of the target's line of fire (zero's "avoid enemy aimshot"),
/// if the dice say we noticed in time.
pub fn dodge_line_of_fire(c: &mut Ctx) -> Status {
    let Some(t) = target(c) else { return Failure };
    if c.bb.timer(Timer::Dodge) > 0 {
        return match c.bb.dodge_to {
            Some(p) => {
                c.bb.wish.move_to = Some(p);
                Success
            }
            None => Failure,
        };
    }
    c.bb.set_timer(Timer::Dodge, 40);
    c.bb.dodge_to = None;
    let p = me(c);
    let heading = scaled(t.ship.direction(), 1000);
    let (rx, ry) = (p.ship.x - t.ship.x, p.ship.y - t.ship.y);
    // How far we are from the line the target's guns point along.
    let along = rx as i128 * heading.0 as i128 + ry as i128 * heading.1 as i128;
    if along <= 0 {
        return Failure; // it isn't facing us
    }
    let side = rx as i128 * heading.1 as i128 - ry as i128 * heading.0 as i128;
    let radius = settings(c, p).radius_pixels() * UNITS_PER_PIXEL * 2;
    if (side / 1000).abs() > radius as i128 {
        return Failure;
    }
    if c.rng.next() % 100 >= c.skill.dodge_percent() {
        return Failure;
    }
    // Move sideways (away from the line) and back.
    let s = if side >= 0 { 1 } else { -1 };
    let (px, py) = (-heading.1 * s, heading.0 * s);
    let to = (
        p.ship.x + (px + heading.0) * 10 * 16,
        p.ship.y + (py + heading.1) * 10 * 16,
    );
    c.bb.dodge_to = Some(to);
    c.bb.wish.move_to = Some(to);
    Success
}

/// The facing that sends our main gun at the aim point (backward guns
/// face away), with the current aiming mistake.
pub(crate) fn aim_facing(c: &Ctx, aim: (i64, i64)) -> i64 {
    let p = me(c);
    let mut f = direction_to(aim.0 - p.ship.x, aim.1 - p.ship.y) + c.bb.aim_err;
    if settings(c, p).weapons.bullet_speed < 0 {
        f += FULL_TURN / 2;
    }
    f.rem_euclid(FULL_TURN)
}

pub fn face_aim(c: &mut Ctx) -> Status {
    let Some(a) = c.bb.aim else { return Failure };
    c.bb.wish.face = Some(aim_facing(c, a));
    Success
}

/// Turn side-on to the target (dodging while energy comes back).
pub fn face_sideways(c: &mut Ctx) -> Status {
    let Some(t) = target(c) else { return Failure };
    let p = me(c);
    let d = direction_to(t.ship.x - p.ship.x, t.ship.y - p.ship.y);
    c.bb.wish.face = Some((d + FULL_TURN / 4).rem_euclid(FULL_TURN));
    Success
}

pub fn afterburner(c: &mut Ctx) -> Status {
    c.bb.wish.afterburner = true;
    Success
}

/// Turret: stay on the spot where we first stood.
pub fn hold_position(c: &mut Ctx) -> Status {
    let p = me(c);
    let here = pos(p);
    let post = *c.bb.goal.get_or_insert(here);
    if dist2(here, post) > tiles(1) {
        c.bb.wish.move_to = Some(post);
    } else if p.ship.vx != 0 || p.ship.vy != 0 {
        // Brake: thrust against our drift.
        c.bb.wish.move_to = Some((here.0 - p.ship.vx * 50, here.1 - p.ship.vy * 50));
    }
    Success
}

/// Wander to random reachable places (a new one every 10 s or on arrival).
pub fn roam(c: &mut Ctx) -> Status {
    let here = pos(me(c));
    let arrived = c.bb.roam_to.is_some_and(|g| dist2(here, g) <= tiles(3));
    if c.bb.roam_to.is_none() || arrived || c.bb.timer(Timer::Roam) == 0 {
        c.bb.set_timer(Timer::Roam, 1000);
        c.bb.roam_to = None;
        let (tx, ty) = (here.0 / UNITS_PER_TILE, here.1 / UNITS_PER_TILE);
        for _ in 0..20 {
            let x = tx + (c.rng.next() % (2 * ROAM_TILES as u32 + 1)) as i64 - ROAM_TILES;
            let y = ty + (c.rng.next() % (2 * ROAM_TILES as u32 + 1)) as i64 - ROAM_TILES;
            if !(0..1024).contains(&x) || !(0..1024).contains(&y) {
                continue;
            }
            let g = (x * UNITS_PER_TILE, y * UNITS_PER_TILE);
            if connected(c, here, g) {
                c.bb.roam_to = Some(g);
                break;
            }
        }
    }
    let Some(g) = c.bb.roam_to else {
        return Failure;
    };
    path_to(c, g)
}

/// Head for the nearest green we can reach (within roaming range).
pub fn go_to_green(c: &mut Ctx) -> Status {
    let here = pos(me(c));
    let mut best: Option<(i128, (i64, i64))> = None;
    for g in &c.world.greens.list {
        let at = (g.px + 8 * UNITS_PER_PIXEL, g.py + 8 * UNITS_PER_PIXEL);
        let d = dist2(here, at);
        if d <= tiles(ROAM_TILES) && best.is_none_or(|b| d < b.0) {
            best = Some((d, at));
        }
    }
    let Some((_, at)) = best else { return Failure };
    if !connected(c, here, at) {
        return Failure;
    }
    path_to(c, at)
}

// ---------------------------------------------------------------- weapons

/// Where to aim: where the target will be when a bullet fired now
/// reaches it (bullets carry the ship's own speed), plus the skill's
/// aiming mistake (changed every half second).
pub fn compute_aim(c: &mut Ctx) -> Status {
    let Some(t) = target(c) else { return Failure };
    let p = me(c);
    let speed = (settings(c, p).weapons.bullet_speed as i64).abs();
    let rel = (t.ship.x - p.ship.x, t.ship.y - p.ship.y);
    let rel_vel = (t.ship.vx - p.ship.vx, t.ship.vy - p.ship.vy);
    let lead = lead_time(rel, rel_vel, speed).unwrap_or(0).min(500);
    c.bb.aim = Some((t.ship.x + rel_vel.0 * lead, t.ship.y + rel_vel.1 * lead));
    if c.bb.timer(Timer::Spare2) == 0 {
        c.bb.set_timer(Timer::Spare2, 50);
        c.bb.aim_err = c.skill.aim_error(c.rng);
    }
    Success
}

/// Whether a shot fired now (at `speed`, living `life` ticks) passes
/// through the target's box grown by 3 pixels, with no wall on the way.
fn shot_hits(c: &Ctx, speed: i64, life: i64) -> bool {
    let Some(t) = target(c) else { return false };
    let p = me(c);
    let (hx, hy) = scaled(p.ship.direction(), speed);
    let (bvx, bvy) = (p.ship.vx + hx, p.ship.vy + hy);
    // Shot relative to the target.
    let (rx, ry) = ((p.ship.x - t.ship.x) as i128, (p.ship.y - t.ship.y) as i128);
    let (vx, vy) = ((bvx - t.ship.vx) as i128, (bvy - t.ship.vy) as i128);
    let vv = vx * vx + vy * vy;
    if vv == 0 {
        return false;
    }
    let tt = (-(rx * vx + ry * vy)).clamp(0, life.max(0) as i128 * vv) / vv;
    let (cx, cy) = (rx + vx * tt, ry + vy * tt);
    let box_ = ((settings(c, t).radius_pixels() + 3) * UNITS_PER_PIXEL) as i128;
    if cx.abs() > box_ || cy.abs() > box_ {
        return false;
    }
    let hit = (
        t.ship.x + t.ship.vx * tt as i64,
        t.ship.y + t.ship.vy * tt as i64,
    );
    line_clear(&c.world.map, to_px(pos(p)), to_px(hit))
}

pub(crate) fn can_fire_here(c: &mut Ctx) -> bool {
    in_safe(c) == Failure
}

pub fn fire_bullet_if_hits(c: &mut Ctx) -> Status {
    if bullet_ready(c) == Failure || !can_fire_here(c) {
        return Failure;
    }
    let p = me(c);
    let s = settings(c, p);
    let cost = s.weapons.bullet_fire_energy as u64 * p.ship.guns as u64 * 1000;
    if (p.ship.energy as u64) < cost {
        return Failure;
    }
    let life = c.world.arena.weapons.bullet_alive_time as i64;
    if !shot_hits(c, s.weapons.bullet_speed as i64, life) {
        return Failure;
    }
    c.bb.wish.fire_bullet = true;
    Success
}

pub fn fire_bomb_if_hits(c: &mut Ctx) -> Status {
    if bomb_ready(c) == Failure || !can_fire_here(c) {
        return Failure;
    }
    let p = me(c);
    let s = settings(c, p);
    let cost = s.weapons.bomb_fire_energy as u64 * 1000;
    if (p.ship.energy as u64) < cost {
        return Failure;
    }
    let life = c.world.arena.weapons.bomb_alive_time as i64;
    if !shot_hits(c, s.weapons.bomb_speed as i64, life) {
        return Failure;
    }
    c.bb.wish.fire_bomb = true;
    Success
}

pub(crate) fn item_ok(c: &Ctx) -> bool {
    c.skill.uses_items() && c.bb.timer(Timer::Defense) == 0
}

pub fn use_repel(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    if !item_ok(c) || s.repels == 0 || s.repel_cooldown > 0 {
        return Failure;
    }
    c.bb.wish.press.repel = true;
    c.bb.set_timer(Timer::Defense, 100);
    Success
}

pub fn use_burst(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    if !item_ok(c) || s.bursts == 0 || s.item_cooldown > 0 {
        return Failure;
    }
    c.bb.wish.press.burst = true;
    c.bb.set_timer(Timer::Defense, 100);
    Success
}

/// Warp out (to our portal if one is laid).
/// Without a portal it takes full energy and a loaded bomb, as for everybody.
pub fn warp_out(c: &mut Ctx) -> Status {
    let p = me(c);
    let ready = p.ship.portal.is_some()
        || !c.world.as_original()
        || p.ship.bomb_cooldown == 0 && p.ship.is_max_energy();
    if !item_ok(c) || !ready {
        return Failure;
    }
    c.bb.wish.press.warp = true;
    c.bb.set_timer(Timer::Defense, 100);
    Success
}

/// Lay a portal if we have one and none is down.
pub fn lay_portal(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    if !c.skill.uses_items() || s.portals == 0 || s.portal.is_some() || s.item_cooldown > 0 {
        return Failure;
    }
    c.bb.wish.press.portal = true;
    Success
}

/// Multifire on when the target is far (over 15 tiles), off when near.
pub fn multifire_by_range(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    if s.capability & flags::MULTIFIRE == 0 || target(c).is_none() {
        return Failure;
    }
    let want = !target_within(c, 15);
    if s.multifire != want && c.bb.want_multifire != Some(want) {
        c.bb.wish.press.multifire = true;
        c.bb.want_multifire = Some(want);
    } else if s.multifire == want {
        c.bb.want_multifire = None;
    }
    Success
}

/// Antiwarp on while energy is above 75%.
pub fn antiwarp_by_energy(c: &mut Ctx) -> Status {
    let s = &me(c).ship;
    if s.capability & flags::ANTIWARP == 0 {
        return Failure;
    }
    let want = energy_above(c, 75);
    let on = s.status & flags::ANTIWARP != 0;
    if on != want && c.bb.want_antiwarp != Some(want) {
        c.bb.wish.press.antiwarp = true;
        c.bb.want_antiwarp = Some(want);
    } else if on == want {
        c.bb.want_antiwarp = None;
    }
    Success
}

// ---------------------------------------------------------------- basing

/// Tiles between teammates that `spread_from_team` keeps.
const SPREAD_TILES: i64 = 3;

/// Whether we are inside the map's flag room (Failure if it has none).
pub fn in_flag_room(c: &mut Ctx) -> Status {
    let (x, y) = pos(me(c));
    let (tx, ty) = (x / UNITS_PER_TILE, y / UNITS_PER_TILE);
    match c.cache.flag_room(&c.world.map) {
        Some(room) => ok(room.contains(tx, ty)),
        None => Failure,
    }
}

/// Fly to the flag room's flags (Success once inside the room).
pub fn go_to_flag_room(c: &mut Ctx) -> Status {
    if in_flag_room(c) == Success {
        return Success;
    }
    let Some(flag) = c.cache.flag_room(&c.world.map).map(|r| r.flag) else {
        return Failure;
    };
    match path_to(c, (flag.0 * UNITS_PER_TILE, flag.1 * UNITS_PER_TILE)) {
        Success => Running,
        s => s,
    }
}

/// Back away from the nearest teammate closer than `SPREAD_TILES` (zero's
/// basing bots spread out so one bomb can't hit them all). Failure when
/// nobody is that close.
pub fn spread_from_team(c: &mut Ctx) -> Status {
    let p = me(c);
    let here = pos(p);
    let near = c
        .world
        .players
        .iter()
        .filter(|o| {
            o.id != p.id && o.frequency == p.frequency && o.in_game && !o.left && !o.is_dead()
        })
        .filter(|o| o.attached_to.is_none() && p.attached_to != Some(o.id))
        .map(|o| (dist2(here, pos(o)), pos(o)))
        .filter(|&(d, _)| d < tiles(SPREAD_TILES))
        .min_by_key(|&(d, _)| d);
    let Some((_, at)) = near else { return Failure };
    c.bb.wish.move_to = Some(at);
    c.bb.wish.away = true;
    Success
}

/// Ride a teammate's Terrier: press F7 with it selected once we have full
/// energy and the bounty the arena asks for. Success while attached,
/// Running while waiting to, Failure with no Terrier to ride.
pub fn attach_to_terrier(c: &mut Ctx) -> Status {
    let p = me(c);
    if p.attached_to.is_some() {
        return Success;
    }
    let w = c.world;
    let carrier = w.players.iter().find(|o| {
        let limit = w.ships[o.kind.index()].weapons.turret_limit as usize;
        o.id != p.id
            && o.kind == ShipKind::Terrier
            && o.frequency == p.frequency
            && o.in_game
            && !o.left
            && !o.is_dead()
            && o.attached_to.is_none()
            && limit > 0
            && w.turrets_of(o.id).len() < limit
    });
    let Some(carrier) = carrier else {
        return Failure;
    };
    let ready = p.ship.energy >= p.ship.max_energy
        && p.ship.bounty >= w.ships[p.kind.index()].weapons.attach_bounty;
    if ready {
        c.bb.wish.attach = Some(carrier.id);
    }
    Running
}

/// Get off the ship we ride (F7 again). Failure if not riding.
pub fn detach(c: &mut Ctx) -> Status {
    let p = me(c);
    if p.attached_to.is_none() {
        return Failure;
    }
    c.bb.wish.attach = Some(p.id);
    Success
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::MapCache;
    use crate::perceive::tests::world_with;
    use crate::skill::Skill;
    use crate::tree::{Blackboard, Ctx, Status};
    use sim::map::TILE_SAFE;
    use sim::rng::VieRng;
    use sim::ship::Input;
    use sim::world::World;
    use sim::UNITS_PER_PIXEL;

    struct Bot {
        bb: Blackboard,
        rng: VieRng,
        cache: MapCache,
        skill: Skill,
    }

    impl Bot {
        fn new(skill: Skill) -> Self {
            Bot {
                bb: Blackboard::default(),
                rng: VieRng::new(5),
                cache: MapCache::new(),
                skill,
            }
        }
        fn run(&mut self, w: &World, me: u16, f: fn(&mut Ctx) -> Status) -> Status {
            let mut ctx = Ctx {
                world: w,
                me,
                bb: &mut self.bb,
                rng: &mut self.rng,
                skill: self.skill,
                cache: &mut self.cache,
            };
            f(&mut ctx)
        }
    }

    /// Without full energy the key does nothing: no time is lost on it.
    #[test]
    fn warps_out_only_when_it_can() {
        let mut w = duel(0, (8000, 8200));
        let skill = Skill::Hard;
        let me = &mut w.players[0].ship;
        me.energy = me.max_energy;
        assert_eq!(Bot::new(skill).run(&w, 0, warp_out), Status::Success);
        let me = &mut w.players[0].ship;
        me.energy = me.max_energy - 1;
        let mut tired = Bot::new(skill);
        assert_eq!(tired.run(&w, 0, warp_out), Status::Failure);
        assert_eq!(tired.bb.timer(Timer::Defense), 0);
        let me = &mut w.players[0].ship;
        (me.energy, me.bomb_cooldown) = (me.max_energy, 5);
        assert_eq!(Bot::new(skill).run(&w, 0, warp_out), Status::Failure);
    }

    /// Me (id 0, freq 0) at (8000, 8000) px facing `rotation`; enemy (id
    /// 1, freq 1) at `enemy` px.
    fn duel(rotation: i64, enemy: (i64, i64)) -> World {
        let mut w = world_with(&[(0, (8000, 8000)), (1, enemy)]);
        w.players[0].ship.rotation = rotation;
        w
    }

    fn targeting(skill: Skill) -> Bot {
        let mut b = Bot::new(skill);
        b.bb.target = Some(1);
        b
    }

    #[test]
    fn compute_aim_leads_moving_target() {
        let mut w = duel(10_000, (8300, 8000));
        w.players[1].ship.vy = 1000; // moving down at half the bullet speed
        let mut b = targeting(Skill::Hard);
        assert_eq!(b.run(&w, 0, compute_aim), Status::Success);
        let (_, ay) = b.bb.aim.unwrap();
        assert!(
            ay > 8000 * UNITS_PER_PIXEL + 10 * UNITS_PER_PIXEL,
            "aim should lead downward: {ay}"
        );
    }

    #[test]
    fn fires_at_stationary_target_in_front() {
        let w = duel(10_000, (8200, 8000));
        let mut b = targeting(Skill::Normal);
        assert_eq!(b.run(&w, 0, fire_bullet_if_hits), Status::Success);
        assert!(b.bb.wish.fire_bullet);
    }

    #[test]
    fn does_not_fire_when_facing_away() {
        let w = duel(30_000, (8200, 8000));
        let mut b = targeting(Skill::Normal);
        assert_eq!(b.run(&w, 0, fire_bullet_if_hits), Status::Failure);
        assert!(!b.bb.wish.fire_bullet);
    }

    #[test]
    fn never_fires_in_safe() {
        let mut w = duel(10_000, (8200, 8000));
        w.map.set(8000 / 16, 8000 / 16, TILE_SAFE);
        let mut b = targeting(Skill::Normal);
        assert_eq!(b.run(&w, 0, fire_bullet_if_hits), Status::Failure);
        assert_eq!(b.run(&w, 0, in_safe), Status::Success);
    }

    #[test]
    fn never_fires_through_wall() {
        let mut w = duel(10_000, (8200, 8000));
        for y in 495..=505 {
            w.map.set(506, y, 1);
        }
        let mut b = targeting(Skill::Normal);
        assert_eq!(b.run(&w, 0, fire_bullet_if_hits), Status::Failure);
    }

    #[test]
    fn negative_bullet_speed_does_not_panic() {
        // Bullets fly out of the back of the ship.
        let mut w = duel(10_000, (7800, 8000)); // enemy behind (left)
        w.ships[0].weapons.bullet_speed = -2000;
        let mut b = targeting(Skill::Hard);
        assert_eq!(b.run(&w, 0, compute_aim), Status::Success);
        assert_eq!(b.run(&w, 0, fire_bullet_if_hits), Status::Success);
        let w = {
            let mut w = duel(10_000, (8200, 8000)); // in front
            w.ships[0].weapons.bullet_speed = -2000;
            w
        };
        assert_eq!(b.run(&w, 0, fire_bullet_if_hits), Status::Failure);
        // Facing for a backward gun points away from the target.
        let mut b = targeting(Skill::Hard);
        let w2 = {
            let mut w = duel(0, (8200, 8000));
            w.ships[0].weapons.bullet_speed = -2000;
            w
        };
        b.run(&w2, 0, compute_aim);
        b.run(&w2, 0, face_aim);
        let f = b.bb.wish.face.unwrap();
        assert!((f - 30_000).abs() <= 1_000, "{f}");
    }

    #[test]
    fn no_guns_never_presses_bullet() {
        let mut w = duel(10_000, (8200, 8000));
        w.players[0].ship.guns = 0;
        let mut b = targeting(Skill::Normal);
        assert_eq!(b.run(&w, 0, fire_bullet_if_hits), Status::Failure);
        assert!(!b.bb.wish.fire_bullet);
    }

    #[test]
    fn reaction_delay_by_skill() {
        for (skill, delay) in [(Skill::Easy, 60), (Skill::Hard, 10)] {
            let mut w = duel(0, (8200, 8000));
            let mut b = Bot::new(skill);
            let start = w.tick;
            let mut picked = None;
            for t in 0..100 {
                w.tick = start + t;
                if b.run(&w, 0, pick_nearest_enemy) == Status::Success {
                    picked = Some(t);
                    break;
                }
            }
            assert_eq!(picked, Some(delay), "{skill:?}");
            assert_eq!(b.bb.target, Some(1));
        }
    }

    #[test]
    fn danger_counts_bullets_heading_at_us() {
        let mut w = duel(10_000, (8200, 8000));
        w.players[1].ship.rotation = 30_000; // enemy faces us
        let fire = Input {
            bullet: true,
            ..Input::NONE
        };
        w.step(&[Input::NONE, fire]);
        let mut b = Bot::new(Skill::Normal);
        assert_eq!(b.run(&w, 0, danger), Status::Failure);
        assert!(b.bb.incoming > 0);
        w.players[0].ship.energy = 1;
        assert_eq!(b.run(&w, 0, danger), Status::Success);
    }
}

#[cfg(test)]
mod trench_tests {
    use super::*;
    use crate::brain::{Brain, MapCache};
    use crate::skill::Skill;
    use crate::tree::leaf;
    use sim::cfg::Cfg;
    use sim::map::TileMap;
    use sim::settings::{ArenaSettings, ShipKind, ShipSettings};
    use sim::ship::Input;
    use sim::world::World;

    /// The Trench Wars arena on its own map.
    fn trench() -> World {
        let cfg = Cfg::parse(include_str!("../../../assets/ships/trench.conf"));
        let map = TileMap::from_lvl(include_bytes!("../../../assets/maps/trench.lvl")).unwrap();
        let mut w = World::new(map);
        w.arena = ArenaSettings::from_cfg(&cfg);
        w.ships =
            ShipKind::ALL.map(|k| ShipSettings::from_cfg(&cfg, k).unwrap_or(ShipSettings::svs(k)));
        w
    }

    #[test]
    fn bot_attaches_to_teammate_terrier_after_respawn() {
        let mut w = trench();
        let terrier = w.add_player(ShipKind::Terrier, 0);
        let bot = w.add_player(ShipKind::Spider, 0);
        let enemy = w.add_player(ShipKind::Spider, 1);
        let mut brain = Brain::with_tree(leaf(attach_to_terrier), Skill::default(), 3);
        let mut cache = MapCache::new();
        let run = |w: &mut World, brain: &mut Brain, cache: &mut MapCache, ticks: u32| {
            for _ in 0..ticks {
                let i = brain.think(w, bot, cache);
                let mut inputs = vec![Input::NONE; w.players.len()];
                inputs[bot as usize] = i;
                w.step(&inputs);
                if w.players[bot as usize].attached_to.is_some() {
                    return true;
                }
            }
            false
        };
        assert!(
            run(&mut w, &mut brain, &mut cache, 300),
            "attached at first"
        );
        assert_eq!(w.players[bot as usize].attached_to, Some(terrier));
        w.kill(bot as usize, enemy);
        assert_eq!(w.players[bot as usize].attached_to, None);
        assert!(
            run(&mut w, &mut brain, &mut cache, 1500),
            "attached again after respawning"
        );
        assert_eq!(w.players[bot as usize].attached_to, Some(terrier));
    }

    #[test]
    fn bot_never_attaches_to_enemy_or_non_terrier() {
        let mut w = trench();
        w.add_player(ShipKind::Terrier, 1);
        w.add_player(ShipKind::Shark, 0);
        let bot = w.add_player(ShipKind::Spider, 0);
        let mut brain = Brain::with_tree(leaf(attach_to_terrier), Skill::default(), 3);
        let mut cache = MapCache::new();
        for _ in 0..300 {
            let i = brain.think(&w, bot, &mut cache);
            let mut inputs = vec![Input::NONE; w.players.len()];
            inputs[bot as usize] = i;
            assert_eq!(i.attach, None, "no F7 without a teammate Terrier");
            w.step(&inputs);
        }
    }

    /// Three ways to limit the search for a way, each for its own bots: the
    /// King of the Hill's look less far and wait, Team versus' look greedily,
    /// and the SVS bots search as zero does, on every tick if they must.
    #[test]
    fn each_kind_of_bot_has_its_own_limit() {
        use crate::brain::MapCache;
        use crate::perceive::tests::world_with;
        use crate::skill::Skill;
        use crate::tree::{Blackboard, Ctx, Status::*};
        use sim::rng::VieRng;
        // Behind a wall as high as the map with one gap far away.
        let mut w = world_with(&[(0, (480 * 16, 300 * 16)), (1, (520 * 16, 300 * 16))]);
        for y in (0..1024).filter(|y| !(100..110).contains(y)) {
            w.map.set(500, y, 1);
        }
        w.tick = 100;
        let goal = pos(&w.players[1]);
        let run = |thrifty: bool, versus: bool| {
            let mut cache = MapCache::default();
            if versus {
                cache.versus = Some(Default::default());
            }
            let mut bb = Blackboard {
                thrifty,
                ..Default::default()
            };
            let went = path_to(
                &mut Ctx {
                    world: &w,
                    me: 0,
                    bb: &mut bb,
                    rng: &mut VieRng::new(3),
                    skill: Skill::Hard,
                    cache: &mut cache,
                },
                goal,
            );
            (went, cache.most_work, bb.next_search > w.tick)
        };
        let (went, svs, waits) = run(false, false);
        assert!(went == Success && svs > 25_000 && !waits, "{svs}");
        // King: a quarter of the work, no way found, and a pause.
        assert_eq!(run(true, false), (Failure, 25_000, true));
        assert_eq!(run(true, true), (Failure, 25_000, true));
        let (_, versus, waits) = run(false, true);
        assert!(versus <= 30_000 && versus != svs && !waits, "{versus}");
    }

    #[test]
    fn path_from_spawn_to_flag_room_exists_with_doors_open_or_closed_as_scheduled() {
        let mut w = trench();
        let id = w.add_player(ShipKind::Spider, 0);
        w.step(&[Input::NONE]);
        let mut cache = MapCache::new();
        let room = cache.flag_room(&w.map).expect("flag room").clone();
        let radius = w.ships[ShipKind::Spider.index()].radius_pixels();
        let p = &w.players[id as usize].ship;
        let from = ((p.x / UNITS_PER_TILE) as u16, (p.y / UNITS_PER_TILE) as u16);
        for doors in [0u8, 0xFF, 0x55] {
            w.map.doors_closed = doors;
            let (reach, finder) = cache.for_radius(&w.map, radius);
            let from = fitting_tile(
                reach,
                (
                    from.0 as i64 * UNITS_PER_TILE,
                    from.1 as i64 * UNITS_PER_TILE,
                ),
            )
            .expect("spawn fits");
            let to = fitting_tile(reach, to_px_units(room.flag)).expect("flag fits");
            let path = finder.find(&w.map, reach, from, to);
            assert!(path.is_some_and(|p| !p.is_empty()), "doors {doors:#x}");
        }
    }

    fn to_px_units(t: (i64, i64)) -> (i64, i64) {
        (t.0 * UNITS_PER_TILE, t.1 * UNITS_PER_TILE)
    }
}
