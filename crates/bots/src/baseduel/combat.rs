//! Fighting (Marvin `ShootEnemy`, `DevaMoveToEnemy`, `DevaBurstEnemy`,
//! `DevaRepelEnemy`, `MineSweeper`, `BouncingShot`, `InLineOfSight`).

use super::is_anchor;
use super::target::TARGET_KEY;
use super::team::in_middle;
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext, PlayerRef, ZPlayer};
use crate::zero::map::fu16;
use crate::zero::math::{normalize, perpendicular, ray_box_intersect, v2, Vector2f};
use crate::zero::nodes::{calculate_shot, weapon_speed, weapons, WeaponType};
use sim::map::TILE_SAFE;
use sim::ship::flags;
use sim::UNITS_PER_PIXEL;

/// Blackboard: the target can be flown to in a straight line.
pub const IN_SIGHT_KEY: &str = "bd_in_sight";
/// Where the guns aim (the lead on the target).
pub const AIM_KEY: &str = "bd_aim";
/// Easy skill: Marvin's "nerf" (wider aim box, more hover distance).
pub const NERF_KEY: &str = "bd_nerf";
/// The skill's aiming mistake this moment (radians, `f32`).
pub const AIM_ERROR_KEY: &str = "bd_aim_error";
/// No shots before this tick (`u32`): the skill's reaction to a new
/// target.
pub const REACT_UNTIL_KEY: &str = "bd_react_until";

/// `solution` as the bot sees it from `from`, turned by the aim error.
pub fn aimed(from: Vector2f, solution: Vector2f, error: f32) -> Vector2f {
    from + crate::zero::math::rotate(solution - from, error)
}

fn reacting(ctx: &ExecuteContext) -> bool {
    ctx.tick() < ctx.bb.value_or(REACT_UNTIL_KEY, 0u32)
}

/// Burst when the target is this close (tiles) or energy below 10%.
pub const BURST_NEAR: f32 = 7.0;
/// Repel an enemy mine this close (tiles).
pub const MINE_NEAR: f32 = 8.0;
/// Hover distances in a base (tiles).
pub const HOVER_RUSHER: f32 = 7.0;
pub const HOVER_ANCHOR: f32 = 20.0;
/// Easy adds this much hover distance (tiles) and aim box (radii).
pub const NERF_HOVER: f32 = 5.0;

/// Our energy, 0..1.
pub fn energy_fraction(ctx: &ExecuteContext) -> f32 {
    let s = &ctx.world.players[ctx.me as usize].ship;
    s.energy as f32 / s.max_energy.max(1) as f32
}

/// The target on the blackboard, if it's still there.
pub fn target(ctx: &ExecuteContext) -> Option<ZPlayer> {
    let r: PlayerRef = ctx.bb.value(TARGET_KEY)?;
    ctx.player(r.0)
}

fn radius_of(ctx: &ExecuteContext, ship: u8) -> f32 {
    ctx.ship_settings(ship).radius_pixels() as f32 / 16.0
}

fn on_safe(ctx: &ExecuteContext, p: Vector2f) -> bool {
    ctx.zmap().tile_id(fu16(p.x), fu16(p.y)) == TILE_SAFE
}

fn nerfed(ctx: &ExecuteContext) -> bool {
    ctx.bb.value_or(NERF_KEY, false)
}

/// Marvin `InLineOfSight`: a ship-wide straight line to the near edge of
/// the target is clear of walls. Sets [`IN_SIGHT_KEY`].
pub struct InSightNode;
impl BehaviorNode for InSightNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let seen = match (ctx.self_player(), target(ctx)) {
            (Some(me), Some(t)) => {
                let front =
                    t.position + normalize(me.position - t.position) * radius_of(ctx, t.ship);
                let r = radius_of(ctx, me.ship);
                !ctx.zmap().cast_ship(me.position, 0xFFFF, r, front).hit
            }
            _ => false,
        };
        ctx.bb.set(IN_SIGHT_KEY, seen);
        if seen {
            Success
        } else {
            Failure
        }
    }
}

/// Marvin `ShootEnemy::PreferGuns` (its own weighing of fire delay and
/// damage).
fn prefer_guns(ctx: &ExecuteContext, ship: u8) -> bool {
    let w = &ctx.ship_settings(ship).weapons;
    let a = &ctx.world.arena.weapons;
    let bomb = w.bomb_fire_delay as f32 * a.bomb_damage_level as f32;
    let gun_damage =
        a.bullet_damage_level as f32 + w.max_guns as f32 * a.bullet_damage_upgrade as f32;
    let gun = w.bullet_fire_delay as f32 * gun_damage;
    w.double_barrel || bomb < gun
}

/// Marvin `ShootEnemy`: each barrel, then the bomb; fire when the heading
/// meets a box round the lead on the target (1.4 radii for bullets, 1 for
/// bombs, 3 on a cloaked target we can't see on X-radar, +1 on Easy), and
/// the shot can reach. No bomb so close it would hurt us; guns only when
/// they're the better weapon. Sets [`AIM_KEY`].
pub struct ShootNode;
impl BehaviorNode for ShootNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx)) else {
            return Failure;
        };
        let error = ctx.bb.value_or(AIM_ERROR_KEY, 0.0f32);
        ctx.bb.set(AIM_KEY, aimed(me.position, t.position, error));
        if reacting(ctx) {
            return Failure;
        }
        let ship = &ctx.world.players[ctx.me as usize].ship;
        let (guns, bombs) = (ship.guns, ship.bombs);
        let sset = ctx.ship_settings(me.ship);
        let a = &ctx.world.arena.weapons;
        let heading = me.heading();
        let r = radius_of(ctx, me.ship);
        let tr = radius_of(ctx, t.ship);
        let mut origins = Vec::new();
        if sset.weapons.double_barrel {
            let side = perpendicular(heading) * r * 0.8;
            origins.push(me.position + side);
            origins.push(me.position - side);
        } else {
            origins.push(me.position);
        }
        let distance = me.position.distance(t.position);
        let bomb_safe = (a.bomb_explode_pixels as f32 * sset.weapons.max_bombs as f32) / 16.0 + tr;
        let guns_first = prefer_guns(ctx, me.ship);
        let cloaked = me.togglables & flags::XRADAR == 0 && t.togglables & flags::CLOAK != 0;
        let nerf = if nerfed(ctx) { 1.0 } else { 0.0 };
        let mut tries: Vec<(Vector2f, bool)> = if guns > 0 {
            origins.iter().map(|o| (*o, false)).collect()
        } else {
            Vec::new()
        };
        if bombs > 0 && distance >= bomb_safe {
            tries.push((me.position, true));
        }
        let mut can_gun = false;
        for (origin, bomb) in tries {
            if bomb && can_gun && guns_first {
                break;
            }
            let (kind, life) = if bomb {
                (WeaponType::Bomb, a.bomb_alive_time)
            } else {
                (WeaponType::Bullet, a.bullet_alive_time)
            };
            let speed = weapon_speed(ctx, me.ship, kind);
            let weapon_velocity = me.velocity + heading * speed;
            let reach = weapon_velocity.length() * life as f32 / 100.0;
            let solution = calculate_shot(origin, t.position, me.velocity, t.velocity, speed)
                .unwrap_or(t.position);
            let solution = aimed(origin, solution, error);
            if distance > reach {
                continue;
            }
            if !bomb {
                can_gun = true;
                ctx.bb.set(AIM_KEY, solution);
            }
            let mut mult = if bomb { 1.0 } else { 1.4 };
            if cloaked {
                mult = 3.0;
            }
            let half = tr * (mult + nerf);
            let (hit, _, _) = ray_box_intersect(
                origin,
                heading,
                solution - v2(half, half),
                v2(half * 2.0, half * 2.0),
            );
            if hit {
                if bomb {
                    ctx.bot.input.bomb = true;
                } else {
                    ctx.bot.input.bullet = true;
                }
                return Success;
            }
        }
        Failure
    }
}

/// How far to keep from the target (Marvin `DevaMoveToEnemy`): on a safe
/// tile 0; in a base 7 (rusher) or 20 (anchor); in the middle
/// `10 + id % 10 + (bounty - 750) / 100` (5..30), less 10 x (our energy
/// share - the target's), at least 1. Easy adds 5.
pub fn hover_distance(ctx: &mut ExecuteContext) -> f32 {
    let Some(me) = ctx.self_player() else {
        return 0.0;
    };
    let nerf = if nerfed(ctx) { NERF_HOVER } else { 0.0 };
    if on_safe(ctx, me.position) {
        return 0.0;
    }
    if !in_middle(ctx, me.position) {
        let d = if is_anchor(ctx) {
            HOVER_ANCHOR
        } else {
            HOVER_RUSHER
        };
        return d + nerf;
    }
    let base = (10.0 + (me.id % 10) as f32 + (me.bounty as f32 - 750.0) / 100.0).clamp(5.0, 30.0);
    let theirs = target(ctx).map_or(1.0, |t| {
        let max = ctx.ship_settings(t.ship).initial_energy.max(1) as f32;
        let e = ctx.bot.energy.energy(t.id, 0.0);
        if e > 0.0 {
            (e / max).min(1.0)
        } else {
            1.0
        }
    });
    let diff = 10.0 * (energy_fraction(ctx) - theirs);
    (base - diff).max(1.0) + nerf
}

/// Marvin `DevaMoveToEnemy`: keep the hover distance from the target and
/// face the aim.
pub struct HoverNode;
impl BehaviorNode for HoverNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(t), Some(m)) = (target(ctx), ctx.me_steer()) else {
            return Failure;
        };
        let d = hover_distance(ctx);
        let aim = ctx.bb.value_or(AIM_KEY, t.position);
        ctx.bot.steering.seek_distance(&m, t.position, d);
        ctx.bot.steering.face(&m, aim);
        Success
    }
}

/// Marvin `DevaBurstEnemy`: outside the middle, burst when the target is
/// within [`BURST_NEAR`] tiles or our energy is below 10%.
pub struct BurstNode;
impl BehaviorNode for BurstNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx)) else {
            return Failure;
        };
        if in_middle(ctx, me.position) || ctx.world.players[ctx.me as usize].ship.bursts == 0 {
            return Failure;
        }
        if me.position.distance(t.position) < BURST_NEAR || energy_fraction(ctx) < 0.10 {
            ctx.bot.input.burst = true;
            return Success;
        }
        Failure
    }
}

/// Marvin `DevaRepelEnemy` (Devastation: rushers don't repel): outside the
/// middle the anchor repels below 20% energy.
pub struct RepelNode;
impl BehaviorNode for RepelNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if !is_anchor(ctx) || in_middle(ctx, me.position) {
            return Failure;
        }
        if energy_fraction(ctx) < 0.20 && ctx.world.players[ctx.me as usize].ship.repels > 0 {
            ctx.bot.input.repel = true;
            return Success;
        }
        Failure
    }
}

/// Marvin `MineSweeper`: repel an enemy mine within [`MINE_NEAR`] tiles.
/// Always `Success` (it never stops the others beside it).
pub struct MineSweepNode;
impl BehaviorNode for MineSweepNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Success;
        };
        if ctx.world.players[ctx.me as usize].ship.repels == 0 {
            return Success;
        }
        let near = weapons(ctx).iter().any(|w| {
            w.frequency != me.frequency
                && w.alternate
                && matches!(w.kind, WeaponType::Bomb | WeaponType::ProximityBomb)
                && w.position.distance(me.position) < MINE_NEAR
        });
        if near {
            ctx.bot.input.repel = true;
        }
        Success
    }
}

/// Marvin `BouncingShot`: the target out of sight and us off a safe tile;
/// a bomb (when it may fire) if one flown from here bounces into the
/// target, else a bullet if ours bounce in.
pub struct BounceShotNode;
impl BehaviorNode for BounceShotNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx)) else {
            return Failure;
        };
        if ctx.bb.value_or(IN_SIGHT_KEY, false) || on_safe(ctx, me.position) || reacting(ctx) {
            return Failure;
        }
        let p = &ctx.world.players[ctx.me as usize];
        let sh = &p.ship;
        let s = &ctx.world.ships[p.kind.index()];
        let tp = &ctx.world.players[t.id as usize].ship;
        let half = ctx.ship_settings(t.ship).radius_pixels() * UNITS_PER_PIXEL;
        let near = |x: i64, y: i64| (x - tp.x).abs() <= half && (y - tp.y).abs() <= half;
        if sh.bombs > 0 && sh.bomb_cooldown == 0 {
            let mut struck = false;
            sim::weapon::project_bomb(
                &ctx.world.map,
                s,
                &ctx.world.arena,
                me.frequency,
                (sh.x, sh.y),
                (sh.vx, sh.vy),
                sh.direction(),
                |x, y| {
                    struck = struck || near(x, y);
                    struck
                },
            );
            if struck {
                ctx.bot.input.bomb = true;
                return Success;
            }
        }
        if sh.guns > 0 {
            let bouncing = sh.capability & flags::BOUNCING_BULLETS != 0;
            let hit = sim::weapon::project_bullet(
                &ctx.world.map,
                s,
                &ctx.world.arena,
                me.frequency,
                (sh.x, sh.y),
                (sh.vx, sh.vy),
                sh.direction(),
                bouncing,
                near,
            );
            if hit.is_some() && bouncing {
                ctx.bot.input.bullet = true;
                return Success;
            }
        }
        Failure
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::target::TARGET_KEY;
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use crate::zero::behavior::{BehaviorNode, ExecuteResult, PlayerRef};
    use sim::settings::ShipKind::{self, *};
    use sim::world::World;
    use sim::UNITS_PER_TILE;

    /// Bot 0 on `at` facing `direction` (of 40), enemy 1 on `enemy`.
    fn duel(ship: ShipKind, at: (i64, i64), direction: i64, enemy: (i64, i64)) -> World {
        let mut w = world(&[(ship, 0, at), (Warbird, 1, enemy)]);
        let s = &mut w.players[0].ship;
        s.rotation = direction * 1000;
        s.energy = s.max_energy;
        s.bullet_cooldown = 0;
        s.bomb_cooldown = 0;
        s.bombs = s.bombs.max(1);
        s.guns = s.guns.max(1);
        w
    }

    fn bot(role: i32) -> Bot {
        let mut b = Bot::new(role);
        b.bb.set(TARGET_KEY, PlayerRef(1));
        b
    }

    fn run(w: &World, b: &mut Bot, node: &mut dyn BehaviorNode) -> ExecuteResult {
        b.bot.input = sim::ship::Input::NONE;
        b.with(w, 0, playing(), |ctx| node.execute(ctx))
    }

    #[test]
    fn in_sight_blocked_by_walls() {
        let w = duel(Warbird, (130, 111), 10, (140, 111));
        let mut b = bot(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, &mut InSightNode), ExecuteResult::Success);
        let w = duel(Warbird, (130, 111), 10, (148, 135));
        assert_eq!(run(&w, &mut b, &mut InSightNode), ExecuteResult::Failure);
        assert_eq!(b.bb.value::<bool>(IN_SIGHT_KEY), Some(false));
    }

    #[test]
    fn shoots_when_aimed_at_target() {
        let w = duel(Warbird, (120, 111), 10, (135, 111));
        let mut b = bot(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, &mut ShootNode), ExecuteResult::Success);
        assert!(b.bot.input.bullet || b.bot.input.bomb);
        // Facing away: no shot.
        let w = duel(Warbird, (120, 111), 30, (135, 111));
        assert_eq!(run(&w, &mut b, &mut ShootNode), ExecuteResult::Failure);
        assert!(!b.bot.input.bullet && !b.bot.input.bomb);
    }

    #[test]
    fn no_bomb_point_blank() {
        let mut w = duel(Javelin, (120, 111), 10, (123, 111));
        w.ships[Javelin.index()].weapons.double_barrel = false;
        let mut b = bot(ROLE_RUSHER);
        run(&w, &mut b, &mut ShootNode);
        assert!(!b.bot.input.bomb, "would blow itself up");
    }

    #[test]
    fn prefers_guns_with_double_barrel() {
        let mut w = duel(Warbird, (110, 111), 10, (135, 111));
        w.ships[Warbird.index()].weapons.double_barrel = true;
        let mut b = bot(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, &mut ShootNode), ExecuteResult::Success);
        assert!(b.bot.input.bullet && !b.bot.input.bomb);
    }

    #[test]
    fn burst_when_close_or_low() {
        let mut w = duel(Warbird, (130, 111), 10, (134, 111));
        w.players[0].ship.bursts = 1;
        let mut b = bot(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, &mut BurstNode), ExecuteResult::Success);
        assert!(b.bot.input.burst, "enemy within 7 tiles");
        let mut w = duel(Warbird, (120, 111), 10, (145, 111));
        w.players[0].ship.bursts = 1;
        assert_eq!(run(&w, &mut b, &mut BurstNode), ExecuteResult::Failure);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 20;
        assert_eq!(
            run(&w, &mut b, &mut BurstNode),
            ExecuteResult::Success,
            "below 10%"
        );
        // Never in the middle.
        let mut w = duel(Warbird, (510, 510), 10, (512, 510));
        w.players[0].ship.bursts = 1;
        assert_eq!(run(&w, &mut b, &mut BurstNode), ExecuteResult::Failure);
    }

    #[test]
    fn anchor_repels_below_20_percent_rusher_never() {
        let mut w = duel(Lancaster, (130, 111), 10, (140, 111));
        w.players[0].ship.repels = 1;
        w.players[0].ship.energy = w.players[0].ship.max_energy * 15 / 100;
        let mut a = bot(ROLE_ANCHOR);
        assert_eq!(run(&w, &mut a, &mut RepelNode), ExecuteResult::Success);
        assert!(a.bot.input.repel);
        let mut r = bot(ROLE_RUSHER);
        assert_eq!(run(&w, &mut r, &mut RepelNode), ExecuteResult::Failure);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 2;
        assert_eq!(
            run(&w, &mut a, &mut RepelNode),
            ExecuteResult::Failure,
            "not low"
        );
    }

    #[test]
    fn mine_sweep_repels_near_enemy_mine() {
        let mut w = duel(Warbird, (130, 111), 10, (148, 140));
        w.players[0].ship.repels = 1;
        let s = w.ships[Warbird.index()];
        let mine = sim::weapon::WeaponKind::Bomb(sim::weapon::BombWeapon::new(0, true, false, 0));
        let (x, y) = (
            135 * UNITS_PER_TILE,
            111 * UNITS_PER_TILE + UNITS_PER_TILE / 2,
        );
        let arena = w.arena;
        w.weapons.spawn(1, 1, &s, &arena, x, y, 0, 0, 0, mine);
        let mut b = bot(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, &mut MineSweepNode), ExecuteResult::Success);
        assert!(b.bot.input.repel, "a mine within 8 tiles");
        w.players[0].ship.repels = 0;
        run(&w, &mut b, &mut MineSweepNode);
        assert!(!b.bot.input.repel, "no repel to use");
    }

    #[test]
    fn bounce_shot_around_corner() {
        // The enemy is round the corner, out of sight. Find a facing whose
        // bouncing bullet reaches it; the node fires there.
        let mut w = duel(Warbird, (138, 111), 10, (148, 128));
        w.players[0].ship.capability |= sim::ship::flags::BOUNCING_BULLETS;
        let s = w.ships[Warbird.index()];
        let tr = 14 * 1000;
        let e = (w.players[1].ship.x, w.players[1].ship.y);
        let sh = w.players[0].ship;
        let hits = |w: &World, d: u32| {
            sim::weapon::project_bullet(
                &w.map,
                &s,
                &w.arena,
                0,
                (sh.x, sh.y),
                (0, 0),
                d,
                true,
                |x, y| (x - e.0).abs() <= tr && (y - e.1).abs() <= tr,
            )
            .is_some()
        };
        let d = (0..40)
            .find(|&d| hits(&w, d))
            .expect("some facing bounces round");
        w.players[0].ship.rotation = d as i64 * 1000;
        let mut b = bot(ROLE_RUSHER);
        b.bb.set(IN_SIGHT_KEY, false);
        assert_eq!(run(&w, &mut b, &mut BounceShotNode), ExecuteResult::Success);
        assert!(b.bot.input.bullet);
        // Plain bullets stop at the first wall.
        w.players[0].ship.capability &= !sim::ship::flags::BOUNCING_BULLETS;
        w.players[0].ship.bombs = 0;
        assert_eq!(run(&w, &mut b, &mut BounceShotNode), ExecuteResult::Failure);
        // In sight: not this node's job.
        b.bb.set(IN_SIGHT_KEY, true);
        assert_eq!(run(&w, &mut b, &mut BounceShotNode), ExecuteResult::Failure);
    }

    #[test]
    fn hover_distances_by_role_and_place() {
        let w = duel(Warbird, (130, 111), 10, (140, 111));
        let mut r = bot(ROLE_RUSHER);
        assert_eq!(r.with(&w, 0, playing(), hover_distance), 7.0);
        let mut a = bot(ROLE_ANCHOR);
        assert_eq!(a.with(&w, 0, playing(), hover_distance), 20.0);
        let mut w = duel(Warbird, (510, 510), 10, (515, 510));
        w.players[0].ship.bounty = 750;
        assert_eq!(r.with(&w, 0, playing(), hover_distance), 10.0);
        w.players[0].ship.bounty = 1250;
        assert_eq!(r.with(&w, 0, playing(), hover_distance), 15.0);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 2;
        assert_eq!(
            r.with(&w, 0, playing(), hover_distance),
            20.0,
            "weaker: further"
        );
        w.map.set(510, 510, sim::map::TILE_SAFE);
        assert_eq!(r.with(&w, 0, playing(), hover_distance), 0.0);
    }
}
