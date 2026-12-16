//! Picking an enemy (Marvin `FindEnemyInCenter`, `FindEnemyInBase`).

use super::team::{alive, enemies, in_middle, LAST_IN_BASE};
use super::{current_route, is_anchor};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext, PlayerRef, ZPlayer};
use crate::zero::map::fu16;
use crate::zero::nodes::is_visible;
use sim::map::TILE_SAFE;

/// Blackboard: the enemy we're after.
pub const TARGET_KEY: &str = "bd_target";
/// The current target is kept unless another is this much cheaper.
pub const STICKINESS: f32 = 2.5;

/// Marvin's target checks: alive, the other team, in a ship, off safe
/// tiles, reachable without warping, and seen (cloak, stealth and X-radar
/// as zero's `IsVisible`).
pub fn valid_target(ctx: &mut ExecuteContext, t: &ZPlayer) -> bool {
    let Some(me) = ctx.self_player() else {
        return false;
    };
    if t.id == me.id || t.frequency == me.frequency || t.frequency > 1 || !alive(t) {
        return false;
    }
    if t.ship >= crate::zero::behavior::SPECTATOR {
        return false;
    }
    if ctx.zmap().tile_id(fu16(t.position.x), fu16(t.position.y)) == TILE_SAFE {
        return false;
    }
    if !ctx.regions_connected(me.position, t.position) {
        return false;
    }
    is_visible(ctx, &me, t)
}

/// Seconds to fly to `t` and to turn toward it (Marvin's cost in the
/// middle).
fn cost(ctx: &ExecuteContext, me: &ZPlayer, t: &ZPlayer) -> f32 {
    let Some(m) = ctx.me_steer() else {
        return f32::MAX;
    };
    let rate = ctx.world.players[ctx.me as usize].ship.rotation_rate.max(1) as f32;
    // 400 rotation = one turn a second.
    let half_turn = 0.5 * 400.0 / rate;
    let dist = me.position.distance(t.position);
    let dir = crate::zero::math::normalize(t.position - me.position);
    let turning = (me.heading().dot(dir) - 1.0).abs() / 2.0 * half_turn;
    dist / m.max_speed.max(0.01) + turning
}

/// Ticks the skill takes to react to a new target (`u32`, set by the
/// brain).
pub const REACTION_KEY: &str = "bd_reaction";

fn set_target(ctx: &mut ExecuteContext, t: Option<u16>) -> ExecuteResult {
    match t {
        Some(id) => {
            if ctx.bb.value::<PlayerRef>(TARGET_KEY).map(|r| r.0) != Some(id) {
                let until = ctx.tick() + ctx.bb.value_or(REACTION_KEY, 0u32);
                ctx.bb.set(super::combat::REACT_UNTIL_KEY, until);
            }
            ctx.bb.set(TARGET_KEY, PlayerRef(id));
            Success
        }
        None => {
            ctx.bb.erase(TARGET_KEY);
            Failure
        }
    }
}

/// Marvin `FindEnemyInCenter`: in the middle, the enemy cheapest to fly to
/// and turn toward; the current target stays unless another is
/// [`STICKINESS`] times cheaper.
pub struct FindInMiddleNode;
impl BehaviorNode for FindInMiddleNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if !in_middle(ctx, me.position) {
            return Failure;
        }
        let mut best: Option<(f32, u16)> = None;
        let mut current: Option<f32> = None;
        let held = ctx.bb.value::<PlayerRef>(TARGET_KEY).map(|r| r.0);
        for t in enemies(ctx) {
            if !valid_target(ctx, &t) {
                continue;
            }
            let c = cost(ctx, &me, &t);
            if Some(t.id) == held {
                current = Some(c);
            }
            if best.is_none_or(|b| c < b.0) {
                best = Some((c, t.id));
            }
        }
        let pick = match (best, current, held) {
            (Some((b, _)), Some(c), Some(h)) if c < b * STICKINESS => Some(h),
            (b, _, _) => b.map(|b| b.1),
        };
        set_target(ctx, pick)
    }
}

/// Marvin `FindEnemyInBase`: out of the middle, the enemy nearest along
/// the base route. A rusher that is last in the base looks for nobody
/// (it heads home).
pub struct FindInBaseNode;
impl BehaviorNode for FindInBaseNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if in_middle(ctx, me.position) {
            return Failure;
        }
        if ctx.bb.value_or(LAST_IN_BASE, false) && !is_anchor(ctx) {
            return set_target(ctx, None);
        }
        let Some(route) = current_route(ctx) else {
            return set_target(ctx, None);
        };
        let at = route.nearest(me.position);
        let mut best: Option<(f32, u16)> = None;
        for t in enemies(ctx) {
            if !valid_target(ctx, &t) {
                continue;
            }
            let d = route.distance(at, route.nearest(t.position));
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, t.id));
            }
        }
        set_target(ctx, best.map(|b| b.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::team::{SetBaseNode, LAST_IN_BASE};
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use crate::zero::behavior::{BehaviorNode, ExecuteResult, PlayerRef};
    use sim::settings::ShipKind::*;

    fn target(b: &Bot) -> Option<u16> {
        b.bb.value::<PlayerRef>(TARGET_KEY).map(|r| r.0)
    }

    fn face_up(w: &mut sim::world::World, i: usize) {
        w.players[i].ship.rotation = 0;
    }

    #[test]
    fn middle_picks_cheapest_with_turning() {
        // 1 is 6 tiles ahead, 2 is 5 tiles behind: turning round costs more.
        let mut w = world(&[
            (Warbird, 0, (510, 510)),
            (Warbird, 1, (510, 504)),
            (Warbird, 1, (510, 515)),
        ]);
        face_up(&mut w, 0);
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, playing(), |ctx| FindInMiddleNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Success);
        assert_eq!(target(&b), Some(1));
    }

    #[test]
    fn middle_sticks_to_current_target() {
        let mut w = world(&[
            (Warbird, 0, (510, 520)),
            (Warbird, 1, (510, 510)),
            (Warbird, 1, (512, 508)),
        ]);
        face_up(&mut w, 0);
        let mut b = Bot::new(ROLE_RUSHER);
        b.with(&w, 0, playing(), |ctx| FindInMiddleNode.execute(ctx));
        assert_eq!(target(&b), Some(1), "nearest first");
        b.bb.set(TARGET_KEY, PlayerRef(2));
        b.with(&w, 0, playing(), |ctx| FindInMiddleNode.execute(ctx));
        assert_eq!(target(&b), Some(2), "not 2.5 times dearer: kept");
    }

    #[test]
    fn base_picks_nearest_along_route_not_straight_line() {
        // 2 is nearer in a straight line (19.3 vs 20) but further along
        // the base (25 vs 20).
        let w = world(&[
            (Warbird, 0, (130, 111)),
            (Warbird, 1, (110, 111)),
            (Warbird, 1, (148, 118)),
        ]);
        let mut b = Bot::new(ROLE_ANCHOR);
        let r = b.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            FindInBaseNode.execute(ctx)
        });
        assert_eq!(r, ExecuteResult::Success);
        assert_eq!(target(&b), Some(1));
    }

    #[test]
    fn skips_safe_tile_and_cloaked() {
        let mut w = world(&[
            (Warbird, 0, (510, 510)),
            (Warbird, 1, (510, 506)),
            (Warbird, 1, (515, 510)),
        ]);
        w.map.set(510, 506, sim::map::TILE_SAFE);
        w.players[2].ship.status |= sim::ship::flags::STEALTH | sim::ship::flags::CLOAK;
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, playing(), |ctx| FindInMiddleNode.execute(ctx));
        assert_eq!(r, ExecuteResult::Failure);
        assert_eq!(target(&b), None);
    }

    #[test]
    fn rusher_last_in_base_finds_none() {
        let w = world(&[(Warbird, 0, (130, 111)), (Warbird, 1, (120, 111))]);
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            ctx.bb.set(LAST_IN_BASE, true);
            FindInBaseNode.execute(ctx)
        });
        assert_eq!(r, ExecuteResult::Failure);
        let mut a = Bot::new(ROLE_ANCHOR);
        let r = a.with(&w, 0, playing(), |ctx| {
            SetBaseNode.execute(ctx);
            ctx.bb.set(LAST_IN_BASE, true);
            FindInBaseNode.execute(ctx)
        });
        assert_eq!(r, ExecuteResult::Success, "anchors still fight");
    }
}
