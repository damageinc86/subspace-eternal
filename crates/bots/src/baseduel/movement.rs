//! Moving with purpose: the rusher's and the anchor's routes through the
//! base (Marvin `RusherBasePath`, `AnchorBasePath`), a path straight to
//! the target, and patrols (Marvin `PatrolNode`, `DevaPatrolBase`).

use super::combat::{energy_fraction, target};
use super::danger::SharedDanger;
use super::team::{
    alive, enemies, in_middle, teammates, ENEMY_IN_BASE, ENEMY_TILE, LAST_IN_BASE, OWN_TILE,
};
use super::{current_route, is_anchor};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext};
use crate::zero::map::fu16;
use crate::zero::math::{normalize, v2, Vector2f};
use crate::zero::nodes::GoToNode;
use sim::map::TILE_SAFE;
use sim::world::World;

/// The anchor's distance from the enemy along the route starts here
/// (tiles), plus braking distance and up to [`ANCHOR_ENERGY_EXTRA`].
pub const ANCHOR_KEEP: f32 = 45.0;
pub const ANCHOR_ENERGY_EXTRA: f32 = 10.0;
/// On the enemy tile when this close to it (tiles).
pub const ON_TILE: f32 = 5.0;
/// Patrol: a point is reached this close (tiles).
pub const PATROL_REACHED: f32 = 5.0;
/// Patrol square half-side round the map centre with no spawn area
/// (Marvin's square).
pub const PATROL_HALF_DEFAULT: f32 = 57.0;
/// Blackboard: the patrol point being flown to.
pub const PATROL_INDEX: &str = "bd_patrol_index";

/// Fly a planned path to `to` (zero's `GoToNode`).
fn go_to(ctx: &mut ExecuteContext, to: Vector2f) -> ExecuteResult {
    GoToNode::run(ctx, to)
}

/// Our thrust in tiles per second each second.
fn thrust_tiles(ctx: &ExecuteContext) -> f32 {
    ctx.me_steer()
        .map_or(1.0, |m| (m.thrust as f32 * 10.0 / 16.0).max(0.01))
}

fn on_safe(ctx: &ExecuteContext, p: Vector2f) -> bool {
    ctx.zmap().tile_id(fu16(p.x), fu16(p.y)) == TILE_SAFE
}

/// Marvin `RusherBasePath`: out of the middle, a rusher (not last in the
/// base) paths to its target, driving forward along the path.
pub struct RusherRouteNode;
impl BehaviorNode for RusherRouteNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx)) else {
            return Failure;
        };
        if is_anchor(ctx) || ctx.bb.value_or(LAST_IN_BASE, false) || in_middle(ctx, me.position) {
            return Failure;
        }
        if current_route(ctx).is_none() {
            return Failure;
        }
        // Marvin's "forward" override: keep driving along the path, nose
        // first (it never faces an enemy it can't see).
        go_to(ctx, t.position)
    }
}

/// Marvin `AnchorBasePath`, for the anchor (and a rusher last in the
/// base): keep [`ANCHOR_KEEP`] + braking distance + up to
/// [`ANCHOR_ENERGY_EXTRA`] (as energy falls) from the enemy along the
/// route; nearer than that, or with danger marked ahead within braking
/// distance, back off to the furthest point behind still in sight, facing
/// the enemy (reverse); else move up to the furthest point ahead in
/// sight. Backing off on a safe tile: stay and fire.
pub struct AnchorRouteNode {
    danger: SharedDanger,
}

impl AnchorRouteNode {
    pub fn new(danger: SharedDanger) -> Self {
        Self { danger }
    }

    /// Danger marked along our velocity within our braking distance.
    fn danger_ahead(&self, ctx: &ExecuteContext, me_pos: Vector2f, vel: Vector2f) -> bool {
        let speed = vel.length();
        if speed <= 0.0 {
            return false;
        }
        let braking = speed / 2.0 * (speed / thrust_tiles(ctx));
        let dir = normalize(vel);
        let map = ctx.zmap();
        let d = self.danger.borrow();
        let mut i = 0.0;
        while i <= braking {
            let p = me_pos + dir * i;
            if map.is_solid_v(p, 0xFFFF) {
                break;
            }
            if d.value(p) > 0.0 {
                return true;
            }
            i += 1.0;
        }
        false
    }
}

/// Whether we hold back on the anchor's terms: the anchor (or a rusher
/// last in the base), out of the middle, unless we're alone in the base
/// against at most one enemy (both sides holding back would leave the
/// round stuck; one against one, we push).
pub fn holding(ctx: &mut ExecuteContext) -> bool {
    let Some(me) = ctx.self_player() else {
        return false;
    };
    if !(is_anchor(ctx) || ctx.bb.value_or(LAST_IN_BASE, false)) || in_middle(ctx, me.position) {
        return false;
    }
    let in_base = |ctx: &mut ExecuteContext, p: &crate::zero::behavior::ZPlayer| {
        alive(p) && !in_middle(ctx, p.position)
    };
    let mates = teammates(ctx);
    let foes = enemies(ctx);
    let mates_in = mates.iter().filter(|p| in_base(ctx, p)).count();
    let foes_in = foes.iter().filter(|p| in_base(ctx, p)).count();
    !(mates_in == 0 && foes_in <= 1)
}

impl BehaviorNode for AnchorRouteNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx)) else {
            return Failure;
        };
        if !holding(ctx) {
            return Failure;
        }
        let Some(route) = current_route(ctx) else {
            return Failure;
        };
        let map = ctx.zmap();
        let r = ctx.ship_settings(me.ship).radius_pixels() as f32 / 16.0;
        let bot_node = route.nearest(me.position);
        let enemy_node = route.nearest(t.position);
        let toward_high = enemy_node > bot_node;
        let fore = route.forward_visible(map, me.position, bot_node, r, toward_high);
        let aft = route.rear_visible(map, me.position, bot_node, r, toward_high);
        let to_fore = normalize(fore - me.position);
        let bot_speed = normalize(me.velocity).dot(to_fore) * me.velocity.length();
        let initial = t.velocity.length() + bot_speed;
        let braking = initial / 2.0 * (initial.abs() / thrust_tiles(ctx));
        let keep = ANCHOR_KEEP + braking + ANCHOR_ENERGY_EXTRA * (1.0 - energy_fraction(ctx));
        let along = route.distance(bot_node, enemy_node);
        if along < keep || self.danger_ahead(ctx, me.position, me.velocity) {
            if on_safe(ctx, me.position) {
                ctx.bot.input.bullet = true;
                ctx.bot.mover.path.clear();
                return Success;
            }
            go_to(ctx, aft);
            if let Some(m) = ctx.me_steer() {
                ctx.bot.steering.face(&m, t.position);
            }
        } else {
            go_to(ctx, fore);
        }
        Success
    }
}

/// A path straight to the target (Marvin `PathToEnemy`).
pub struct PathToTargetNode;
impl BehaviorNode for PathToTargetNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(t) = target(ctx) else {
            return Failure;
        };
        go_to(ctx, t.position)
    }
}

/// The middle's patrol points: corners and edge midpoints of a square of
/// half-side team 0's `[Spawn]` radius round its centre; with no spawn
/// area, [`PATROL_HALF_DEFAULT`] round the map centre.
pub fn patrol_points(world: &World) -> Vec<Vector2f> {
    let (cx, cy, h) = match sim::spawn::spawn_area(&world.arena, 0) {
        Some((x, y, r)) => (x as f32 + 0.5, y as f32 + 0.5, r as f32),
        None => (512.5, 512.5, PATROL_HALF_DEFAULT),
    };
    [
        (1.0, 1.0),
        (-1.0, 1.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (-1.0, 0.0),
        (0.0, -1.0),
    ]
    .iter()
    .map(|(a, b)| v2(cx + a * h, cy + b * h))
    .collect()
}

/// Marvin `PatrolNode`: in the middle, loop round the patrol points.
pub struct PatrolMiddleNode;
impl BehaviorNode for PatrolMiddleNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if !in_middle(ctx, me.position) {
            return Failure;
        }
        let points = patrol_points(ctx.world);
        let mut i = ctx.bb.value_or(PATROL_INDEX, 0usize) % points.len();
        if me.position.distance_sq(points[i]) < PATROL_REACHED * PATROL_REACHED {
            i = (i + 1) % points.len();
        }
        ctx.bb.set(PATROL_INDEX, i);
        go_to(ctx, points[i]);
        Success
    }
}

/// Greens further than this (tiles) aren't chased.
pub const PRIZE_RANGE: f32 = 60.0;

/// Prizing up (the owner's Base Duel middle has a field of greens, so
/// players reach the settings' AttachBounty before attaching; not in
/// Marvin, whose Devastation needs no bounty): in the middle with nobody
/// to fight, fly to the nearest green we can reach.
pub struct PrizeUpNode;
impl BehaviorNode for PrizeUpNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if !in_middle(ctx, me.position) {
            return Failure;
        }
        // While a round is on, only greens at home (the team's [Spawn]
        // area, as the match measures it; else safe tiles): a team with
        // nobody in the base must count as home, or it can't be wiped.
        let round_on = ctx.duel.is_some_and(|d| d.playing);
        let area = sim::spawn::spawn_area(&ctx.world.arena, me.frequency);
        let map = &ctx.world.map;
        let at_home = |x: i64, y: i64| match area {
            Some((cx, cy, r)) => (x - cx).abs() <= r && (y - cy).abs() <= r,
            None => map.get(x, y) == sim::map::TILE_SAFE,
        };
        let mut greens: Vec<(f32, Vector2f)> = ctx
            .world
            .greens
            .list
            .iter()
            .filter(|g| !round_on || at_home(g.x, g.y))
            .map(|g| {
                let p = v2(g.x as f32 + 0.5, g.y as f32 + 0.5);
                (p.distance(me.position), p)
            })
            .filter(|(d, _)| *d <= PRIZE_RANGE)
            .collect();
        greens.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p) in greens {
            if ctx.regions_connected(me.position, p) {
                go_to(ctx, p);
                return Success;
            }
        }
        Failure
    }
}

/// Marvin `DevaPatrolBase`: in the base with nobody to fight, fly to the
/// enemy tile (home to ours when last in the base). On the enemy tile:
/// stay and fire (`Failure`).
pub struct PatrolBaseNode;
impl BehaviorNode for PatrolBaseNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(own), Some(theirs)) = (
            ctx.self_player(),
            ctx.bb.value::<Vector2f>(OWN_TILE),
            ctx.bb.value::<Vector2f>(ENEMY_TILE),
        ) else {
            return Failure;
        };
        if on_safe(ctx, me.position) && me.position.distance(theirs) <= ON_TILE {
            ctx.bot.input.bullet = true;
            ctx.bot.mover.path.clear();
            return Failure;
        }
        // Last in the base: home to guard our tile while an enemy is in
        // the base; with none, nothing to guard: go and tag.
        let guard = ctx.bb.value_or(LAST_IN_BASE, false) && ctx.bb.value_or(ENEMY_IN_BASE, false);
        let to = if guard { own } else { theirs };
        go_to(ctx, to);
        Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::danger::DangerMap;
    use crate::baseduel::target::TARGET_KEY;
    use crate::baseduel::team::{SetBaseNode, LAST_IN_BASE};
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use crate::zero::behavior::{BehaviorNode, ExecuteResult, PlayerRef};
    use crate::zero::math::v2;
    use sim::settings::ShipKind::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn with_target(role: i32) -> Bot {
        let mut b = Bot::new(role);
        b.bb.set(TARGET_KEY, PlayerRef(1));
        b
    }

    fn anchor_route(
        w: &sim::world::World,
        b: &mut Bot,
        danger: Rc<RefCell<DangerMap>>,
    ) -> ExecuteResult {
        b.bot.steering.reset();
        b.with(w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            AnchorRouteNode::new(danger).execute(ctx)
        })
    }

    #[test]
    fn anchor_backs_off_when_enemy_close() {
        let w = world(&[
            (Lancaster, 0, (130, 111)),
            (Warbird, 1, (140, 111)),
            (Warbird, 0, (115, 111)),
        ]);
        let mut b = with_target(ROLE_ANCHOR);
        assert_eq!(
            anchor_route(&w, &mut b, Default::default()),
            ExecuteResult::Success
        );
        assert!(
            b.bot.steering.force.x < 0.0,
            "away from the enemy: {:?}",
            b.bot.steering.force
        );
        assert!(b.bot.steering.rotation != 0.0, "still facing it");
    }

    #[test]
    fn anchor_advances_when_far() {
        let w = world(&[
            (Lancaster, 0, (107, 111)),
            (Warbird, 1, (148, 146)),
            (Warbird, 0, (110, 111)),
        ]);
        let mut b = with_target(ROLE_ANCHOR);
        assert_eq!(
            anchor_route(&w, &mut b, Default::default()),
            ExecuteResult::Success
        );
        assert!(
            b.bot.steering.force.x > 0.0,
            "toward the enemy: {:?}",
            b.bot.steering.force
        );
    }

    #[test]
    fn anchor_backs_off_from_danger() {
        let mut w = world(&[
            (Lancaster, 0, (107, 111)),
            (Warbird, 1, (148, 146)),
            (Warbird, 0, (108, 112)),
        ]);
        w.players[0].ship.vx = 3000; // moving right
        let danger: Rc<RefCell<DangerMap>> = Default::default();
        for x in 108..118 {
            danger.borrow_mut().mark(v2(x as f32 + 0.5, 111.5));
        }
        let mut b = with_target(ROLE_ANCHOR);
        anchor_route(&w, &mut b, danger);
        assert!(
            b.bot.steering.force.x < 0.0,
            "danger ahead: {:?}",
            b.bot.steering.force
        );
    }

    #[test]
    fn last_rusher_uses_anchor_route_others_dont() {
        let w = world(&[
            (Warbird, 0, (130, 111)),
            (Warbird, 1, (140, 111)),
            (Warbird, 1, (145, 111)),
        ]);
        let mut b = with_target(ROLE_RUSHER);
        assert_eq!(
            anchor_route(&w, &mut b, Default::default()),
            ExecuteResult::Failure
        );
        b.bb.set(LAST_IN_BASE, true);
        assert_eq!(
            anchor_route(&w, &mut b, Default::default()),
            ExecuteResult::Success
        );
    }

    #[test]
    fn lone_bot_pushes_a_lone_enemy() {
        // Alone in the base against one enemy: holding back would leave
        // the round stuck, so it doesn't hold.
        let w = world(&[(Lancaster, 0, (130, 111)), (Warbird, 1, (140, 111))]);
        let mut b = with_target(ROLE_ANCHOR);
        assert_eq!(
            anchor_route(&w, &mut b, Default::default()),
            ExecuteResult::Failure
        );
        let mut r = with_target(ROLE_RUSHER);
        r.bb.set(LAST_IN_BASE, true);
        assert_eq!(
            anchor_route(&w, &mut r, Default::default()),
            ExecuteResult::Failure
        );
    }

    #[test]
    fn rusher_drives_forward_when_close() {
        let mut w = world(&[(Warbird, 0, (130, 111)), (Warbird, 1, (138, 111))]);
        w.players[0].ship.rotation = 0; // facing up
        w.players[0].ship.vx = 800;
        let mut b = with_target(ROLE_RUSHER);
        let r = b.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            RusherRouteNode.execute(ctx)
        });
        assert_eq!(r, ExecuteResult::Success);
        assert!(b.bot.steering.force.x > 0.0, "toward the enemy");
        assert_eq!(
            b.bot.steering.rotation, 0.0,
            "follows its path; doesn't turn to an enemy it can't see (it would thrust backwards)"
        );
        let mut a = with_target(ROLE_ANCHOR);
        let r = a.with(&w, 0, playing(), |ctx| RusherRouteNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Failure, "anchors don't rush");
    }

    #[test]
    fn patrol_middle_cycles_points() {
        let w = world(&[(Warbird, 0, (512, 512))]);
        let pts = patrol_points(&w);
        assert_eq!(pts.len(), 8);
        assert!(pts
            .iter()
            .all(|p| p.distance(v2(512.5, 512.5)) <= 5.0 * 1.5));
        let mut b = Bot::new(ROLE_RUSHER);
        let first = b.with(&w, 0, playing(), |ctx| {
            assert_eq!(PatrolMiddleNode.execute(ctx), ExecuteResult::Success);
            ctx.bb.value_or(PATROL_INDEX, 99usize)
        });
        let mut w2 = world(&[(Warbird, 0, (512, 512))]);
        let p = pts[first];
        place(&mut w2, 0, (p.x as i64, p.y as i64));
        let next = b.with(&w2, 0, playing(), |ctx| {
            PatrolMiddleNode.execute(ctx);
            ctx.bb.value_or(PATROL_INDEX, 99usize)
        });
        assert_eq!(next, (first + 1) % 8, "reached: next point");
    }

    #[test]
    fn prize_up_goes_to_nearest_green() {
        let mut w = world(&[(Warbird, 0, (512, 512))]);
        let green = |x: i64, y: i64| sim::greens::Green {
            x,
            y,
            px: x * sim::UNITS_PER_TILE,
            py: y * sim::UNITS_PER_TILE,
            prize_id: 1,
            remaining_ticks: 1000,
            age_ticks: 0,
        };
        w.greens.list.push(green(520, 520));
        w.greens.list.push(green(506, 510));
        w.greens.list.push(green(120, 111)); // in a base: not reachable
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, None, |ctx| PrizeUpNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Success);
        let goal = b.bot.mover.path.goal();
        assert!(goal.distance(v2(506.5, 510.5)) < 1.5, "nearest: {goal:?}");
        w.greens.list.clear();
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, None, |ctx| PrizeUpNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Failure, "no greens: patrol instead");
    }

    #[test]
    fn during_a_round_greens_only_in_the_spawn_area() {
        // A team with nobody in the base must be able to count as home
        // (wiped): bots don't roam the middle for greens while a round is on.
        let mut w = world(&[(Warbird, 0, (512, 512))]);
        let green = |x: i64, y: i64| sim::greens::Green {
            x,
            y,
            px: x * sim::UNITS_PER_TILE,
            py: y * sim::UNITS_PER_TILE,
            prize_id: 1,
            remaining_ticks: 1000,
            age_ticks: 0,
        };
        w.greens.list.push(green(520, 520)); // outside the 5-tile spawn area
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, playing(), |ctx| PrizeUpNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Failure, "round on: stays home");
        let r = b.with(&w, 0, None, |ctx| PrizeUpNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Success, "between rounds: goes for it");
        w.greens.list.push(green(514, 510)); // inside
        let r = b.with(&w, 0, playing(), |ctx| PrizeUpNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Success);
    }

    #[test]
    fn patrol_points_without_spawn_area() {
        let mut w = world(&[(Warbird, 0, (512, 512))]);
        w.arena.spawns = Default::default();
        let pts = patrol_points(&w);
        assert!(pts.contains(&v2(512.5 + 57.0, 512.5 + 57.0)), "{pts:?}");
    }

    #[test]
    fn patrol_base_goes_to_enemy_tile_then_home_when_last() {
        let w = world(&[(Warbird, 0, (125, 111)), (Warbird, 0, (510, 510))]);
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            PatrolBaseNode.execute(ctx)
        });
        assert_eq!(r, ExecuteResult::Success);
        let goal = b.bot.mover.path.goal();
        assert!(
            goal.distance(v2(148.5, 148.5)) < 2.0,
            "enemy tile: {goal:?}"
        );
        // Last in the base with an enemy in it: home to guard our tile.
        let mut b = Bot::new(ROLE_RUSHER);
        b.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            ctx.bb.set(LAST_IN_BASE, true);
            ctx.bb.set(crate::baseduel::team::ENEMY_IN_BASE, true);
            PatrolBaseNode.execute(ctx)
        });
        let goal = b.bot.mover.path.goal();
        assert!(goal.distance(v2(106.5, 111.5)) < 2.0, "home: {goal:?}");
        // Last, but no enemy in the base: nothing to guard, go and tag.
        let mut b = Bot::new(ROLE_RUSHER);
        b.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            ctx.bb.set(LAST_IN_BASE, true);
            ctx.bb.set(crate::baseduel::team::ENEMY_IN_BASE, false);
            PatrolBaseNode.execute(ctx)
        });
        let goal = b.bot.mover.path.goal();
        assert!(goal.distance(v2(148.5, 148.5)) < 2.0, "tag: {goal:?}");
    }

    #[test]
    fn on_enemy_tile_stays_and_fires() {
        let mut w = world(&[(Warbird, 0, (147, 147))]);
        w.map.set(147, 147, sim::map::TILE_SAFE);
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            PatrolBaseNode.execute(ctx)
        });
        assert_eq!(r, ExecuteResult::Failure);
        assert!(b.bot.input.bullet);
    }

    #[test]
    fn no_base_means_middle_patrol() {
        let w = world(&[(Warbird, 0, (125, 111))]);
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, None, |ctx| {
            SetBaseNode.execute(ctx);
            PatrolBaseNode.execute(ctx)
        });
        assert_eq!(r, ExecuteResult::Failure);
        assert!(b.cache.events.is_empty(), "no route asked for");
    }
}
