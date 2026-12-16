//! Choosing whom to fight (Marvin `FindEnemyInCenterNode` and
//! `FindEnemyInBaseNode`).

use super::{in_center, is_anchor, on_safe, route, Shared};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext, ZPlayer, SPECTATOR};
use crate::zero::math::{normalize, v2, Vector2f};
use sim::ship::flags;

/// `Radar:MapZoomFactor` (as the client's radar).
pub const MAP_ZOOM: f32 = 10.0;
/// Marvin's 1920x1080 screen, in tiles either side.
pub const SCREEN_HALF: Vector2f = v2(1920.0 / 2.0 / 16.0, 1080.0 / 2.0 / 16.0);
/// `kStickiness`.
pub const STICKINESS: f32 = 2.5;

fn in_rect(p: Vector2f, lo: Vector2f, hi: Vector2f) -> bool {
    p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y
}

fn on_screen(me: Vector2f, p: Vector2f) -> bool {
    in_rect(p, me - SCREEN_HALF, me + SCREEN_HALF)
}

/// Checks shared by both nodes' `IsValidTarget`.
fn basic(ctx: &mut ExecuteContext, me: &ZPlayer, t: &ZPlayer) -> bool {
    t.id != me.id
        && t.ship < SPECTATOR
        && t.frequency != me.frequency
        && !on_safe(ctx, t.position)
        && super::graph(ctx)
            .regions
            .is_connected((me.position.x, me.position.y), (t.position.x, t.position.y))
}

/// `FindEnemyInCenterNode::IsValidTarget`.
pub fn valid_in_center(ctx: &mut ExecuteContext, me: &ZPlayer, t: &ZPlayer) -> bool {
    if t.is_respawning() || !basic(ctx, me, t) {
        return false;
    }
    let zoom = MAP_ZOOM * (1024.0 / 48.0) / 2.0;
    let on_radar = in_rect(
        t.position,
        me.position - v2(zoom, zoom),
        me.position + v2(zoom, zoom),
    );
    let screen = on_screen(me.position, t.position);
    if !screen && !on_radar {
        return false;
    }
    if me.togglables & flags::XRADAR == 0 {
        if t.togglables & flags::STEALTH != 0 && !screen {
            return false;
        }
        if t.togglables & flags::CLOAK != 0 && !on_radar {
            return false;
        }
    }
    true
}

/// `FindEnemyInBaseNode::IsValidTarget`: no screen limit; an anchor keeps
/// a target that has just died (still placed).
pub fn valid_in_base(ctx: &mut ExecuteContext, me: &ZPlayer, t: &ZPlayer, anchor: bool) -> bool {
    let placed = super::rays::valid(t.position.x, t.position.y);
    if !anchor && (t.is_respawning() || !placed) {
        return false;
    }
    if !placed || !basic(ctx, me, t) {
        return false;
    }
    if me.togglables & flags::XRADAR == 0 {
        let stealth = t.togglables & flags::STEALTH != 0;
        let cloak = t.togglables & flags::CLOAK != 0;
        if stealth && cloak {
            return false;
        }
        if stealth && !on_screen(me.position, t.position) {
            return false;
        }
    }
    true
}

/// `CalculateCost`: seconds to fly there plus turning to face it.
pub fn cost(ctx: &ExecuteContext, me: &ZPlayer, t: &ZPlayer) -> f32 {
    let m = super::steer::MMe::read(ctx.world, me.id).unwrap_or_default();
    let dist = me.position.distance(t.position);
    let rotate_speed = m.rotation * 0.5;
    let move_cost = dist / m.max_speed;
    let dir = normalize(t.position - me.position);
    let dot = (me.heading().dot(dir) - 1.0).abs() / 2.0;
    move_cost + dot.abs() * rotate_speed
}

pub struct FindEnemyInCenterNode(pub Shared);
impl BehaviorNode for FindEnemyInCenterNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if !in_center(ctx, me.position) {
            return Failure;
        }
        let mut result = Failure;
        let mut closest = f32::MAX;
        let mut target = None;
        let players: Vec<_> = ctx.players().collect();
        for p in &players {
            if !valid_in_center(ctx, &me, p) {
                continue;
            }
            let c = cost(ctx, &me, p);
            if c < closest {
                closest = c;
                target = Some(p.id);
                result = Success;
            }
        }
        let current = self.0.borrow().target.and_then(|id| ctx.player(id));
        if let Some(cur) = current {
            if valid_in_center(ctx, &me, &cur) && cost(ctx, &me, &cur) * STICKINESS < closest {
                target = Some(cur.id);
            }
        }
        self.0.borrow_mut().target = target;
        result
    }
}

pub struct FindEnemyInBaseNode(pub Shared);
impl BehaviorNode for FindEnemyInBaseNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        let Some(r) = route(ctx) else {
            return Failure;
        };
        let anchor = is_anchor(ctx);
        if in_center(ctx, me.position) || (self.0.borrow().last_in_base && !anchor) {
            return Failure;
        }
        let g = super::graph(ctx);
        let bot_node = r.nearest_bfs(&g.regions, me.position);
        let mut result = Failure;
        let mut target = None;
        let mut shortest = f32::MAX;
        let players: Vec<_> = ctx.players().collect();
        for p in &players {
            if !valid_in_base(ctx, &me, p, anchor) {
                continue;
            }
            let enemy_node = r.nearest_bfs(&g.regions, p.position);
            let d = match (bot_node, enemy_node) {
                (Some(a), Some(b)) => r.distance(a, b),
                _ => 0.0,
            };
            if d < shortest {
                shortest = d;
                target = Some(p.id);
                result = Success;
            }
        }
        self.0.borrow_mut().target = target;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::team::{SetRegionNode, SortBaseTeamsNode};
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use sim::settings::ShipKind::*;

    fn find(w: &sim::world::World, b: &mut Bot, me: u16, base: bool) -> Option<u16> {
        b.run(w, me, |ctx, s| {
            SortBaseTeamsNode(s.clone()).execute(ctx);
            SetRegionNode(s.clone()).execute(ctx);
            if base {
                FindEnemyInBaseNode(s).execute(ctx)
            } else {
                FindEnemyInCenterNode(s).execute(ctx)
            }
        });
        b.state.borrow().target
    }

    #[test]
    fn center_picks_cheapest() {
        let mut w = world(&[
            (Warbird, 0, (512, 512)),
            (Warbird, 1, (520, 512)),
            (Warbird, 1, (505, 505)),
        ]);
        // Facing right: the one ahead is cheaper than the one behind.
        w.players[0].ship.rotation = 10_000;
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(find(&w, &mut b, 0, false), Some(1));
        // Facing up-left: turning makes the nearer one dearer.
        w.players[0].ship.rotation = 35_000;
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(find(&w, &mut b, 0, false), Some(2));
    }

    #[test]
    fn center_stickiness_is_literal() {
        // Marvin keeps the current target only when its cost is under a
        // 2.5th of the best: here the new one is far cheaper, so it wins.
        let w = world(&[
            (Warbird, 0, (512, 512)),
            (Warbird, 1, (520, 512)),
            (Warbird, 1, (506, 512)),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        b.state.borrow_mut().target = Some(1);
        let t = find(&w, &mut b, 0, false);
        let c1 = b.with(&w, 0, playing(), |ctx| {
            let me = ctx.self_player().unwrap();
            (
                cost(ctx, &me, &ctx.player(1).unwrap()),
                cost(ctx, &me, &ctx.player(2).unwrap()),
            )
        });
        let best = if c1.0 <= c1.1 { 1 } else { 2 };
        assert_eq!(t, Some(best));
    }

    #[test]
    fn base_takes_any_enemy_in_area_nearest_along_route() {
        // Far off screen along the route: still a target in the base.
        let w = world(&[
            (Warbird, 0, (108, 111)),
            (Warbird, 1, (148, 148)),
            (Warbird, 1, (140, 111)),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(find(&w, &mut b, 0, true), Some(2));
    }

    #[test]
    fn last_rusher_leaves_base_targets_to_anchor_logic() {
        let w = world(&[
            (Warbird, 0, (108, 111)),
            (Spider, 0, (512, 512)),
            (Warbird, 1, (140, 111)),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(find(&w, &mut b, 0, true), None);
        let mut b = Bot::new(ROLE_ANCHOR);
        assert_eq!(find(&w, &mut b, 0, true), Some(2));
    }

    #[test]
    fn skips_target_on_safe_tile() {
        let mut w = world(&[(Warbird, 0, (108, 111)), (Warbird, 1, (140, 111))]);
        w.map.set(140, 111, sim::map::TILE_SAFE);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(find(&w, &mut b, 0, true), None);
    }
}
