//! Fighting (Marvin `InLineOfSightNode`, `ShootEnemyNode`,
//! `BouncingShotNode`, `MineSweeperNode`, `CastWeaponInfluenceNode` and
//! Devastation's `DevaRepelEnemy`, `DevaBurstEnemy`, `DevaMoveToEnemy`),
//! plus what league players do that Marvin doesn't (bdl finals replay,
//! owner 2026-12-16): anchor bombs and mines, rusher bombs and repels.

use super::shooter::{bouncing_shot_hit, calculate_shot, can_shoot, Shooter};
use super::steer::{move_to, MMe};
use super::{energy_fraction, in_center, is_anchor, nerfed, on_safe, radius_of, Shared};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext, ZPlayer};
use crate::zero::math::normalize;
use crate::zero::nodes::{weapons, WeaponType};
use sim::ship::flags;

fn target(ctx: &ExecuteContext, s: &Shared) -> Option<ZPlayer> {
    s.borrow().target.and_then(|id| ctx.player(id))
}

/// `GetEnergyPercent` (whole percent).
fn energy_percent(ctx: &ExecuteContext) -> f32 {
    let sh = &ctx.world.players[ctx.me as usize].ship;
    (100 * sh.energy as u64 / sh.max_energy.max(1) as u64) as f32
}

fn bullet_speed(ctx: &ExecuteContext, ship: u8) -> f32 {
    ctx.ship_settings(ship).weapons.bullet_speed as f32 / 10.0 / 16.0
}

fn bomb_speed(ctx: &ExecuteContext, ship: u8) -> f32 {
    ctx.ship_settings(ship).weapons.bomb_speed as f32 / 10.0 / 16.0
}

fn bullet_alive(ctx: &ExecuteContext) -> f32 {
    ctx.world.arena.weapons.bullet_alive_time as f32 / 100.0
}

fn bomb_alive(ctx: &ExecuteContext) -> f32 {
    ctx.world.arena.weapons.bomb_alive_time as f32 / 100.0
}

/// How far (tiles) a ship's bullets travel: bullet speed × alive time.
pub fn gun_reach(ctx: &ExecuteContext, ship: u8) -> f32 {
    bullet_speed(ctx, ship) * bullet_alive(ctx)
}

/// Anchors bomb from up to this far (tiles): bdl finals anchors bombed
/// from a median 27 tiles (owner, 2026-12-16).
pub const ANCHOR_BOMB_RANGE: f32 = 27.0;
/// And no more often than this (seconds; the replay's median gap was 3.0).
pub const ANCHOR_BOMB_EVERY: f32 = 3.0;
/// A rusher's every sixth shot is a bomb (replay: ~1 bomb in 6 shots).
pub const RUSHER_BOMB_EVERY: u32 = 6;
/// Rushers repel under this much energy (percent) with the target this
/// close (tiles); replay rushers repelled at a median 13 tiles.
pub const RUSHER_REPEL_ENERGY: f32 = 30.0;
pub const RUSHER_REPEL_RANGE: f32 = 13.0;
/// Anchor mines (bdl finals replay, owner 2026-12-16): laid in an open
/// room or junction (at least [`MINE_EXITS`] of the four ways open for
/// [`MINE_EXIT_LENGTH`] tiles), the enemy out of sight between
/// [`MINE_ENEMY_MIN`] and [`MINE_ENEMY_MAX`] tiles off; a pair, the second
/// [`MINE_PAIR_SPACING`] tiles on within [`MINE_PAIR_WINDOW`] seconds;
/// then not for [`MINE_BURST_GAP`] seconds (replay: a burst every ~47 s,
/// 1-2 mines ~3.6 tiles apart, enemy median 27 tiles, 99% unseen).
pub const MINE_EXITS: usize = 3;
pub const MINE_EXIT_LENGTH: f32 = 4.0;
pub const MINE_ENEMY_MIN: f32 = 14.0;
pub const MINE_ENEMY_MAX: f32 = 40.0;
pub const MINE_PAIR_SPACING: f32 = 3.0;
pub const MINE_PAIR_WINDOW: f32 = 3.0;
pub const MINE_BURST_GAP: f32 = 45.0;

/// Would a weapon fired now (bomb or gun) hit `t`? Marvin's
/// `ShootEnemyNode` aim test for one weapon.
fn aimed(ctx: &ExecuteContext, me: &ZPlayer, t: &ZPlayer, bomb: bool) -> bool {
    let tr = radius_of(ctx, t.ship);
    let (speed, alive, mut mult) = if bomb {
        let a = &ctx.world.arena.weapons;
        let clear = a.bomb_explode_pixels as f32 / 16.0
            * ctx.ship_settings(me.ship).weapons.max_bombs as f32
            + tr;
        if me.position.distance(t.position) < clear {
            return false;
        }
        (bomb_speed(ctx, me.ship), bomb_alive(ctx), 1.0)
    } else {
        (bullet_speed(ctx, me.ship), bullet_alive(ctx), 1.4)
    };
    let heading = me.heading();
    let Some(solution) = calculate_shot(me.position, t.position, me.velocity, t.velocity, speed)
    else {
        return false;
    };
    if !can_shoot(
        ctx.zmap(),
        me.position,
        t.position,
        me.velocity + heading * speed,
        alive,
    ) {
        return false;
    }
    if nerfed(ctx) {
        mult += 1.0;
    }
    super::rays::floating_ray_box(me.position, heading, solution, tr * mult)
}

/// The anchor fights from range (bdl finals replay, owner 2026-12-16):
/// Marvin's anchor never fires at a target it can see; league anchors
/// bomb it from up to 27 tiles every 3 seconds, and shoot their guns
/// while the bombs reload.
pub struct AnchorBombNode(pub Shared);
impl BehaviorNode for AnchorBombNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx, &self.0)) else {
            return Failure;
        };
        if in_center(ctx, me.position) || on_safe(ctx, me.position) {
            return Failure;
        }
        let distance = me.position.distance(t.position);
        self.0.borrow_mut().face_enemy = Some(t.position);
        let delay = ctx.ship_settings(me.ship).weapons.bomb_fire_delay as f32 / 100.0;
        let ready = {
            let mut s = self.0.borrow_mut();
            s.bomb_timer -= ctx.dt;
            s.bomb_timer <= 0.0
        };
        if ready && distance <= ANCHOR_BOMB_RANGE && aimed(ctx, &me, &t, true) {
            ctx.bot.input.bomb = true;
            self.0.borrow_mut().bomb_timer = ANCHOR_BOMB_EVERY.max(delay);
            return Success;
        }
        if distance <= gun_reach(ctx, me.ship) && aimed(ctx, &me, &t, false) {
            ctx.bot.input.bullet = true;
            return Success;
        }
        Failure
    }
}

/// The anchor mines open ground the enemy has to cross (see
/// [`MINE_EXITS`]). Always succeeds: it only presses the mine key while
/// the anchor goes on moving as before.
pub struct AnchorMineNode(pub Shared);
impl BehaviorNode for AnchorMineNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Success;
        };
        let target = target(ctx, &self.0);
        {
            let mut s = self.0.borrow_mut();
            s.mine_timer -= ctx.dt;
            if let Some((at, left)) = s.mine_pair {
                s.mine_pair = (left - ctx.dt > 0.0).then_some((at, left - ctx.dt));
            }
        }
        let Some(t) = target else {
            return Success;
        };
        let distance = me.position.distance(t.position);
        let (enemy_in_base, seen) = {
            let s = self.0.borrow();
            (s.enemy_in_base, s.in_sight)
        };
        if !enemy_in_base
            || seen
            || !(MINE_ENEMY_MIN..=MINE_ENEMY_MAX).contains(&distance)
            || in_center(ctx, me.position)
            || on_safe(ctx, me.position)
            || !open_ground(ctx, me.position)
        {
            return Success;
        }
        let mut s = self.0.borrow_mut();
        let lay = match s.mine_pair {
            Some((first, _)) => me.position.distance(first) >= MINE_PAIR_SPACING,
            None => s.mine_timer <= 0.0,
        };
        if lay {
            ctx.bot.input.mine = true;
            if s.mine_pair.take().is_none() {
                s.mine_pair = Some((me.position, MINE_PAIR_WINDOW));
                s.mine_timer = MINE_BURST_GAP;
            }
        }
        Success
    }
}

/// An open room or junction: at least [`MINE_EXITS`] of the four ways
/// clear for [`MINE_EXIT_LENGTH`] tiles.
fn open_ground(ctx: &ExecuteContext, at: crate::zero::math::Vector2f) -> bool {
    use crate::zero::math::v2;
    let map = ctx.zmap();
    [v2(1.0, 0.0), v2(-1.0, 0.0), v2(0.0, 1.0), v2(0.0, -1.0)]
        .iter()
        .filter(|&&d| !super::rays::solid_ray(map, at, d, MINE_EXIT_LENGTH).hit)
        .count()
        >= MINE_EXITS
}

/// `InLineOfSightNode`.
pub struct InSightNode(pub Shared);
impl BehaviorNode for InSightNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let seen = match (ctx.self_player(), target(ctx, &self.0)) {
            (Some(me), Some(t)) => {
                let front =
                    t.position + normalize(me.position - t.position) * radius_of(ctx, t.ship);
                let r = radius_of(ctx, me.ship);
                !super::rays::radius_hit(ctx.zmap(), me.position, front, r)
            }
            _ => false,
        };
        self.0.borrow_mut().in_sight = seen;
        super::ok(seen)
    }
}

/// `ShootEnemyNode::PreferGuns`.
pub fn prefer_guns(ctx: &ExecuteContext, ship: u8) -> bool {
    let w = &ctx.ship_settings(ship).weapons;
    let a = &ctx.world.arena.weapons;
    let bomb = w.bomb_fire_delay as f32 / 100.0 * a.bomb_damage_level as f32;
    let gun_damage =
        a.bullet_damage_level as f32 + w.max_guns as f32 * a.bullet_damage_upgrade as f32;
    let gun = w.bullet_fire_delay as f32 / 100.0 * gun_damage;
    w.double_barrel || bomb < gun
}

/// `ShootEnemyNode`.
pub struct ShootEnemyNode(pub Shared);
impl BehaviorNode for ShootEnemyNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx, &self.0)) else {
            return Failure;
        };
        self.0.borrow_mut().solution = t.position;
        // League rushers mix a bomb into every sixth shot (bdl finals
        // replay, owner 2026-12-16); Marvin's PreferGuns never would.
        let (bullet_ready, bomb_ready) = {
            let sh = &ctx.world.players[ctx.me as usize].ship;
            (sh.bullet_cooldown == 0, sh.bomb_cooldown == 0)
        };
        if !is_anchor(ctx)
            && bomb_ready
            && self.0.borrow().shots_since_bomb + 1 >= RUSHER_BOMB_EVERY
            && aimed(ctx, &me, &t, true)
        {
            ctx.bot.input.bomb = true;
            self.0.borrow_mut().shots_since_bomb = 0;
            return Success;
        }
        let target_radius = radius_of(ctx, t.ship);
        let sset = ctx.ship_settings(me.ship);
        let heading = me.heading();
        let multifire = ctx.world.players[ctx.me as usize].ship.multifire;
        let mut positions = if sset.weapons.double_barrel { 2 } else { 1 };
        if multifire {
            positions += 2;
        }
        positions += 1;
        let size = positions;
        let mut proj_speed = bullet_speed(ctx, me.ship);
        let mut alive = bullet_alive(ctx);
        let mut radius_multiplier = 1.4f32;
        let mut bomb_key = false;
        let a = &ctx.world.arena.weapons;
        let bomb_clear =
            a.bomb_explode_pixels as f32 / 16.0 * sset.weapons.max_bombs as f32 + target_radius;
        let mut i = 0;
        while i < positions {
            let on_bomb = i == size - 1;
            if on_bomb {
                if me.position.distance(t.position) < bomb_clear {
                    i += 1;
                    continue;
                }
                bomb_key = true;
                proj_speed = bomb_speed(ctx, me.ship);
                alive = bomb_alive(ctx);
                radius_multiplier = 1.0;
            }
            let weapon_velocity = me.velocity + heading * proj_speed;
            if let Some(solution) =
                calculate_shot(me.position, t.position, me.velocity, t.velocity, proj_speed)
            {
                if !on_bomb {
                    self.0.borrow_mut().solution = solution;
                }
                if can_shoot(ctx.zmap(), me.position, t.position, weapon_velocity, alive) {
                    if !on_bomb && prefer_guns(ctx, me.ship) && size == positions {
                        positions -= 1;
                    }
                    if me.togglables & flags::XRADAR == 0 && t.togglables & flags::CLOAK != 0 {
                        radius_multiplier = 3.0;
                    }
                    if nerfed(ctx) {
                        radius_multiplier += 1.0;
                    }
                    let nearby = target_radius * radius_multiplier;
                    if super::rays::floating_ray_box(me.position, heading, solution, nearby) {
                        let mut st = self.0.borrow_mut();
                        if bomb_key {
                            ctx.bot.input.bomb = true;
                            if bomb_ready {
                                st.shots_since_bomb = 0;
                            }
                        } else {
                            ctx.bot.input.bullet = true;
                            if bullet_ready {
                                st.shots_since_bomb += 1;
                            }
                        }
                        return Success;
                    }
                }
            }
            i += 1;
        }
        Failure
    }
}

/// `BouncingShotNode`.
pub struct BouncingShotNode(pub Shared);
impl BehaviorNode for BouncingShotNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx, &self.0)) else {
            return Failure;
        };
        if self.0.borrow().in_sight || on_safe(ctx, me.position) {
            return Failure;
        }
        let shooter = Shooter {
            position: me.position,
            velocity: me.velocity,
            heading: me.heading(),
        };
        let tr = radius_of(ctx, t.ship);
        let map = ctx.zmap();
        let (bounces, mut bomb_delay) = {
            let w = &ctx.ship_settings(me.ship).weapons;
            (w.bomb_bounce_count as u32, w.bomb_fire_delay as f32 / 100.0)
        };
        if is_anchor(ctx) {
            bomb_delay = bomb_delay.max(ANCHOR_BOMB_EVERY);
        }
        let bomb_hit = bouncing_shot_hit(
            map,
            shooter,
            t.position,
            t.velocity,
            tr,
            bomb_speed(ctx, me.ship),
            bomb_alive(ctx),
            bounces,
        );
        let gun_hit = bouncing_shot_hit(
            map,
            shooter,
            t.position,
            t.velocity,
            tr,
            bullet_speed(ctx, me.ship),
            bullet_alive(ctx),
            10,
        );
        let mut s = self.0.borrow_mut();
        s.bomb_timer -= ctx.dt;
        if bomb_hit && s.bomb_timer <= 0.0 {
            ctx.bot.input.bomb = true;
            s.bomb_timer = bomb_delay;
            return Success;
        } else if gun_hit {
            ctx.bot.input.bullet = true;
            return Success;
        }
        Failure
    }
}

/// `MineSweeperNode`: repel an enemy mine within 8 tiles. Marvin answers
/// "Ignore" (the tree goes on as if it failed).
pub struct MineSweeperNode;
impl BehaviorNode for MineSweeperNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        let repels = ctx.world.players[ctx.me as usize].ship.repels;
        for w in weapons(ctx) {
            let Some(owner) = ctx.world.players.get(w.player_id as usize) else {
                continue;
            };
            if owner.frequency == me.frequency {
                continue;
            }
            if !(w.alternate && matches!(w.kind, WeaponType::Bomb | WeaponType::ProximityBomb)) {
                continue;
            }
            if w.position.distance(me.position) < 8.0 && repels > 0 {
                ctx.bot.input.repel = true;
                return Failure;
            }
        }
        Failure
    }
}

/// `DevaRepelEnemyNode`: the anchor, out of the middle, repels under 20%
/// energy (rushers only with `UseRepel`, off in Devastation).
pub struct RepelEnemyNode(pub Shared);
impl BehaviorNode for RepelEnemyNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if in_center(ctx, me.position) || ctx.world.players[ctx.me as usize].ship.repels == 0 {
            return Failure;
        }
        let energy = energy_percent(ctx);
        let anchor = is_anchor(ctx) && energy < 20.0;
        // Rushers too, low on energy with the enemy close (bdl finals
        // replay, owner 2026-12-16; Devastation's UseRepel is off).
        let rusher = !is_anchor(ctx)
            && energy < RUSHER_REPEL_ENERGY
            && target(ctx, &self.0)
                .is_some_and(|t| t.position.distance(me.position) <= RUSHER_REPEL_RANGE);
        if anchor || rusher {
            ctx.bot.input.repel = true;
            return Success;
        }
        Failure
    }
}

/// `DevaBurstEnemyNode`: out of the middle, burst when the target is
/// within 7 tiles or energy is under 10%.
pub struct BurstEnemyNode(pub Shared);
impl BehaviorNode for BurstEnemyNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if in_center(ctx, me.position) {
            return Failure;
        }
        let Some(t) = target(ctx, &self.0) else {
            return Failure;
        };
        if (t.position.distance(me.position) < 7.0 || energy_percent(ctx) < 10.0)
            && ctx.world.players[ctx.me as usize].ship.bursts > 0
        {
            ctx.bot.input.burst = true;
            return Success;
        }
        Failure
    }
}

/// `DevaMoveToEnemyNode`'s hover distance.
pub fn hover_distance(ctx: &mut ExecuteContext, t: &ZPlayer) -> f32 {
    let Some(me) = ctx.self_player() else {
        return 0.0;
    };
    let sh = &ctx.world.players[ctx.me as usize].ship;
    // Energy is kept in 1/1000 points.
    let max = ctx.ship_settings(me.ship).maximum_energy.max(1) as f32 * 1000.0;
    let energy_pct = sh.energy as f32 / max;
    let mut base = (me.id % 10) as f32 + 10.0;
    base += (sh.bounty as f32 - 750.0) / 100.0;
    let base = base.clamp(5.0, 30.0);
    let tmax = ctx.ship_settings(t.ship).maximum_energy.max(1) as f32 * 1000.0;
    let t_energy = ctx.world.players[t.id as usize].ship.energy as f32 / tmax;
    let mut hover = if on_safe(ctx, me.position) {
        0.0
    } else if in_center(ctx, me.position) {
        let diff = 10.0 * (energy_pct - t_energy);
        (base - diff).max(1.0)
    } else if is_anchor(ctx) {
        20.0
    } else {
        7.0
    };
    if nerfed(ctx) {
        hover += 5.0;
    }
    hover
}

/// `DevaMoveToEnemyNode`.
pub struct MoveToEnemyNode(pub Shared);
impl BehaviorNode for MoveToEnemyNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(t) = target(ctx, &self.0) else {
            return Failure;
        };
        let Some(m) = MMe::read(ctx.world, ctx.me) else {
            return Failure;
        };
        let hover = hover_distance(ctx, &t);
        let mut s = self.0.borrow_mut();
        let aim = s.solution;
        move_to(&mut s.steer, &m, t.position, hover, t.velocity);
        s.steer.face(&m, aim);
        Success
    }
}

/// `CastWeaponInfluenceNode`.
pub struct CastWeaponInfluenceNode(pub Shared);
impl BehaviorNode for CastWeaponInfluenceNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(m) = MMe::read(ctx.world, ctx.me) else {
            return Success;
        };
        let multiplier = (5.0 * energy_fraction(ctx)).max(1.0);
        let mut s = self.0.borrow_mut();
        s.influence
            .decay(m.position, m.max_speed, ctx.dt, multiplier);
        s.influence.cast_weapons(ctx);
        s.influence.cast_players(ctx);
        Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use sim::settings::ShipKind::*;
    use sim::world::World;

    /// Player 0 facing `direction` (0 up, 10 right, 20 down, 30 left).
    fn face(w: &mut World, i: usize, direction: i64) {
        w.players[i].ship.rotation = direction * 1000;
    }

    fn shoot(w: &World, b: &mut Bot) -> ExecuteResult {
        b.bot.input = sim::ship::Input::NONE;
        b.state.borrow_mut().target = Some(1);
        b.run(w, 0, |ctx, s| ShootEnemyNode(s).execute(ctx))
    }

    #[test]
    fn in_sight_blocked_by_walls() {
        let w = world(&[(Warbird, 0, (108, 111)), (Warbird, 1, (148, 140))]);
        let mut b = Bot::new(ROLE_RUSHER);
        b.state.borrow_mut().target = Some(1);
        assert_eq!(b.run(&w, 0, |ctx, s| InSightNode(s).execute(ctx)), Failure);
        let w = world(&[(Warbird, 0, (108, 111)), (Warbird, 1, (130, 111))]);
        assert_eq!(b.run(&w, 0, |ctx, s| InSightNode(s).execute(ctx)), Success);
        assert!(b.state.borrow().in_sight);
    }

    #[test]
    fn fires_only_with_solution_in_range() {
        let mut w = world(&[(Warbird, 0, (110, 111)), (Warbird, 1, (125, 111))]);
        face(&mut w, 0, 10);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(shoot(&w, &mut b), Success);
        assert!(b.bot.input.bullet || b.bot.input.bomb);
        // Facing away: no shot.
        face(&mut w, 0, 30);
        assert_eq!(shoot(&w, &mut b), Failure);
        assert!(!b.bot.input.bullet && !b.bot.input.bomb);
    }

    #[test]
    fn out_of_range_no_shot() {
        let mut w = world(&[(Warbird, 0, (106, 111)), (Warbird, 1, (148, 111))]);
        w.arena.weapons.bullet_alive_time = 50;
        w.arena.weapons.bomb_alive_time = 50;
        face(&mut w, 0, 10);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(shoot(&w, &mut b), Failure);
    }

    #[test]
    fn burst_close_repel_anchor_low() {
        let mut w = world(&[(Warbird, 0, (110, 111)), (Warbird, 1, (114, 111))]);
        w.players[0].ship.bursts = 1;
        w.players[0].ship.repels = 1;
        let mut b = Bot::new(ROLE_RUSHER);
        b.state.borrow_mut().target = Some(1);
        assert_eq!(
            b.run(&w, 0, |ctx, s| BurstEnemyNode(s).execute(ctx)),
            Success
        );
        assert!(b.bot.input.burst);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 10;
        // A rusher low on energy repels too (league rule; see
        // `rusher_repels_low_and_close`).
        b.bot.input = sim::ship::Input::NONE;
        assert_eq!(
            b.run(&w, 0, |ctx, s| RepelEnemyNode(s).execute(ctx)),
            Success
        );
        let mut a = Bot::new(ROLE_ANCHOR);
        assert_eq!(
            a.run(&w, 0, |ctx, s| RepelEnemyNode(s).execute(ctx)),
            Success
        );
        assert!(a.bot.input.repel);
    }

    #[test]
    fn hover_by_role_and_place() {
        let w = world(&[(Warbird, 0, (110, 111)), (Warbird, 1, (120, 111))]);
        let mut b = Bot::new(ROLE_RUSHER);
        let t = |b: &mut Bot| {
            b.with(&w, 0, playing(), |ctx| {
                let t = ctx.player(1).unwrap();
                hover_distance(ctx, &t)
            })
        };
        assert_eq!(t(&mut b), 7.0);
        let mut a = Bot::new(ROLE_ANCHOR);
        assert_eq!(t(&mut a), 20.0);
        a.bb.set(crate::baseduel::NERF_KEY, true);
        assert_eq!(t(&mut a), 25.0);
    }

    /// The bdl league's Spider guns (BulletSpeed 4100, BulletAliveTime 65).
    fn league_guns(w: &mut World) {
        w.arena.weapons.bullet_alive_time = 65;
        w.arena.weapons.bomb_alive_time = 250;
        w.arena.weapons.bomb_explode_pixels = 18;
        for s in w.ships.iter_mut() {
            s.weapons.bullet_speed = 4100;
            s.weapons.bomb_speed = 4300;
        }
    }

    fn anchor_bomb(w: &World, b: &mut Bot) -> ExecuteResult {
        b.bot.input = sim::ship::Input::NONE;
        b.state.borrow_mut().target = Some(1);
        b.run(w, 0, |ctx, s| AnchorBombNode(s).execute(ctx))
    }

    #[test]
    fn anchor_bombs_from_range_every_three_seconds() {
        let mut w = world(&[(Terrier, 0, (110, 111)), (Spider, 1, (135, 111))]);
        league_guns(&mut w);
        face(&mut w, 0, 10);
        let mut a = Bot::new(ROLE_ANCHOR);
        assert_eq!(anchor_bomb(&w, &mut a), Success);
        assert!(a.bot.input.bomb, "25 tiles: bomb");
        assert!(a.state.borrow().face_enemy.is_some(), "backs off facing it");
        assert!(a.state.borrow().bomb_timer >= ANCHOR_BOMB_EVERY);
        anchor_bomb(&w, &mut a);
        assert!(!a.bot.input.bomb, "not again straight away");
    }

    #[test]
    fn anchor_holds_bombs_beyond_range() {
        let mut w = world(&[(Terrier, 0, (106, 111)), (Spider, 1, (140, 111))]);
        league_guns(&mut w);
        w.arena.weapons.bomb_alive_time = 1000;
        face(&mut w, 0, 10);
        let mut a = Bot::new(ROLE_ANCHOR);
        anchor_bomb(&w, &mut a);
        assert!(!a.bot.input.bomb, "34 tiles is past the anchor's 27");
    }

    #[test]
    fn anchor_guns_while_bombs_reload() {
        let mut w = world(&[(Terrier, 0, (110, 111)), (Spider, 1, (122, 111))]);
        league_guns(&mut w);
        face(&mut w, 0, 10);
        let mut a = Bot::new(ROLE_ANCHOR);
        a.state.borrow_mut().bomb_timer = 2.0;
        assert_eq!(anchor_bomb(&w, &mut a), Success);
        assert!(a.bot.input.bullet && !a.bot.input.bomb);
    }

    #[test]
    fn rusher_bombs_every_sixth_shot() {
        let mut w = world(&[(Spider, 0, (110, 111)), (Spider, 1, (124, 111))]);
        league_guns(&mut w);
        face(&mut w, 0, 10);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(shoot(&w, &mut b), Success);
        assert!(b.bot.input.bullet && !b.bot.input.bomb);
        assert_eq!(b.state.borrow().shots_since_bomb, 1);
        b.state.borrow_mut().shots_since_bomb = RUSHER_BOMB_EVERY - 1;
        assert_eq!(shoot(&w, &mut b), Success);
        assert!(b.bot.input.bomb, "the sixth shot is a bomb");
        assert_eq!(b.state.borrow().shots_since_bomb, 0);
    }

    #[test]
    fn rusher_repels_low_and_close() {
        let mut w = world(&[(Spider, 0, (110, 111)), (Spider, 1, (122, 111))]);
        w.players[0].ship.repels = 1;
        let mut b = Bot::new(ROLE_RUSHER);
        b.state.borrow_mut().target = Some(1);
        let repel = |w: &World, b: &mut Bot| {
            b.bot.input = sim::ship::Input::NONE;
            b.run(w, 0, |ctx, s| RepelEnemyNode(s).execute(ctx))
        };
        assert_eq!(repel(&w, &mut b), Failure, "full energy: no repel");
        w.players[0].ship.energy = w.players[0].ship.max_energy / 4;
        assert_eq!(repel(&w, &mut b), Success);
        assert!(b.bot.input.repel);
        w.players[1].ship.x = 130 * sim::UNITS_PER_TILE;
        assert_eq!(repel(&w, &mut b), Failure, "20 tiles: too far");
    }

    /// The test base with an open room cut into the corridor at 118-130.
    fn room_world(anchor: (i64, i64), enemy: (i64, i64)) -> World {
        let mut w = world(&[(Terrier, 0, anchor), (Spider, 1, enemy)]);
        for x in 118..=130 {
            for y in 101..=113 {
                w.map.set(x, y, 0);
            }
        }
        w
    }

    fn mine_tick(w: &World, a: &mut Bot) -> bool {
        a.bot.input = sim::ship::Input::NONE;
        a.run(w, 0, |ctx, s| AnchorMineNode(s).execute(ctx));
        a.bot.input.mine
    }

    fn mining_anchor() -> Bot {
        let a = Bot::new(ROLE_ANCHOR);
        {
            let mut s = a.state.borrow_mut();
            s.enemy_in_base = true;
            s.target = Some(1);
            s.in_sight = false;
        }
        a
    }

    #[test]
    fn anchor_mines_an_open_room_the_enemy_must_cross() {
        // bdl finals replay: anchors mine open rooms and junctions, the
        // enemy out of sight about 14-40 tiles off, in pairs a few tiles
        // apart, then not again for a while.
        let mut w = room_world((124, 107), (148, 135));
        let mut a = mining_anchor();
        assert!(mine_tick(&w, &mut a), "open room, enemy unseen ~37 off");
        assert!(!mine_tick(&w, &mut a), "not two on one spot");
        place(&mut w, 0, (127, 107));
        assert!(mine_tick(&w, &mut a), "the pair's second, 3 tiles on");
        place(&mut w, 0, (121, 107));
        assert!(!mine_tick(&w, &mut a), "a pair at most, then wait");
    }

    #[test]
    fn anchor_does_not_mine_corridors_or_in_sight() {
        // A plain corridor (no room): no mine.
        let w = world(&[(Terrier, 0, (112, 111)), (Spider, 1, (148, 135))]);
        let mut a = mining_anchor();
        assert!(!mine_tick(&w, &mut a), "corridor");
        // The enemy in sight: fight, don't mine.
        let w = room_world((124, 107), (148, 135));
        let mut a = mining_anchor();
        a.state.borrow_mut().in_sight = true;
        assert!(!mine_tick(&w, &mut a), "enemy in sight");
        // The enemy too close.
        let w = room_world((124, 107), (130, 112));
        let mut a = mining_anchor();
        assert!(!mine_tick(&w, &mut a), "enemy close");
    }

    #[test]
    fn anchor_influence_marks_ahead_of_enemy_ship() {
        let mut w = world(&[(Terrier, 0, (110, 111)), (Warbird, 1, (130, 111))]);
        face(&mut w, 1, 30);
        let mut b = Bot::new(ROLE_ANCHOR);
        b.run(&w, 0, |ctx, s| CastWeaponInfluenceNode(s).execute(ctx));
        let s = b.state.borrow();
        let v = |x: i64| {
            s.influence
                .value(crate::zero::math::v2(x as f32 + 0.5, 111.5))
        };
        assert!(v(125) > 0.0, "ahead of its nose");
        assert_eq!(v(135), 0.0, "not behind it");
    }

    #[test]
    fn anchor_influence_marks_enemy_bullet() {
        let mut w = world(&[(Warbird, 0, (110, 111)), (Warbird, 1, (130, 111))]);
        face(&mut w, 1, 30);
        w.players[1].ship.bullet_cooldown = 0;
        let mut input = vec![sim::ship::Input::NONE; 2];
        input[1].bullet = true;
        w.step(&input);
        let mut b = Bot::new(ROLE_ANCHOR);
        b.run(&w, 0, |ctx, s| CastWeaponInfluenceNode(s).execute(ctx));
        let s = b.state.borrow();
        let marked = (111..130).any(|x| {
            s.influence
                .value(crate::zero::math::v2(x as f32 + 0.5, 111.5))
                > 0.0
        });
        assert!(marked);
    }
}
