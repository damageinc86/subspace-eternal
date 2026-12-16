//! Getting about (Marvin `FollowPathNode`, `PathToEnemyNode`,
//! `PatrolNode`, `RusherBasePathNode`, `AnchorBasePathNode` and
//! Devastation's `DevaPatrolBaseNode`).

use super::influence::avoid;
use super::steer::{move_to, MMe, Override};
use super::{
    create_path, energy_fraction, in_center, is_anchor, on_safe, radius_of, route, Shared,
};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext, ZPlayer};
use crate::zero::math::{normalize, v2, Vector2f};
use sim::world::World;

/// Marvin widens the ship a little when culling path points it can see
/// past.
pub const SIGHT_WIDEN: f32 = 1.055;

fn target(ctx: &ExecuteContext, s: &Shared) -> Option<ZPlayer> {
    s.borrow().target.and_then(|id| ctx.player(id))
}

fn my_radius(ctx: &ExecuteContext) -> f32 {
    ctx.self_player().map_or(0.875, |p| radius_of(ctx, p.ship))
}

/// `FollowPathNode`.
pub struct FollowPathNode(pub Shared);
impl BehaviorNode for FollowPathNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(m) = MMe::read(ctx.world, ctx.me) else {
            return Success;
        };
        let radius = my_radius(ctx);
        let map = ctx.zmap();
        let mut s = self.0.borrow_mut();
        if s.path.is_empty() {
            return Success;
        }
        let mut path = s.path.clone();
        let mut current = path[0];
        let from = m.position;
        if from.x as u16 == path[0].x as u16 && from.y as u16 == path[0].y as u16 {
            path.remove(0);
            if let Some(&p) = path.first() {
                current = p;
            }
        }
        while path.len() > 1 {
            if !super::rays::diameter_hit(map, m.position, path[1], radius * SIGHT_WIDEN) {
                path.remove(0);
                current = path[0];
            } else {
                break;
            }
        }
        if path.len() == 1 && path[0].distance_sq(m.position) < 2.0 * 2.0 {
            path.clear();
        }
        s.path = path;
        move_to(&mut s.steer, &m, current, 0.0, v2(0.0, 0.0));
        Success
    }
}

/// `PathToEnemyNode`.
pub struct PathToEnemyNode(pub Shared);
impl BehaviorNode for PathToEnemyNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let (Some(me), Some(t)) = (ctx.self_player(), target(ctx, &self.0)) else {
            return Failure;
        };
        let r = my_radius(ctx);
        create_path(ctx, &mut self.0.borrow_mut(), me.position, t.position, r);
        Success
    }
}

/// Marvin's twelve-stop patrol of Devastation's middle (corners of a
/// square 57 tiles either side of 511,511), round our middle: the square
/// is team 0's `[Spawn]` radius either side (57 with no spawn area).
pub fn patrol_points(world: &World) -> Vec<Vector2f> {
    let (cx, cy, h) = match sim::spawn::spawn_area(&world.arena, 0) {
        Some((x, y, r)) => (x as f32 + 0.5, y as f32 + 0.5, r as f32),
        None => (511.0, 511.0, 57.0),
    };
    const ORDER: [(f32, f32); 12] = [
        (1.0, 1.0),
        (-1.0, 1.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (-1.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
    ];
    ORDER
        .iter()
        .map(|(a, b)| v2(cx + a * h, cy + b * h))
        .collect()
}

/// `PatrolNode`: in the middle, round the patrol points.
pub struct PatrolNode(pub Shared);
impl BehaviorNode for PatrolNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if !in_center(ctx, me.position) {
            return Failure;
        }
        let nodes = patrol_points(ctx.world);
        let mut s = self.0.borrow_mut();
        let mut index = s.patrol_index % nodes.len();
        if me.position.distance_sq(nodes[index]) < 5.0 * 5.0 {
            index = (index + 1) % nodes.len();
            s.patrol_index = index;
        }
        let r = my_radius(ctx);
        create_path(ctx, &mut s, me.position, nodes[index], r);
        Success
    }
}

/// `RusherBasePathNode`: path to the target; drive forward (no backing
/// up) when it would take longer to turn round than to come in range.
pub struct RusherBasePathNode(pub Shared);
impl BehaviorNode for RusherBasePathNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        let enemy = target(ctx, &self.0);
        let last = self.0.borrow().last_in_base;
        let base = route(ctx);
        if in_center(ctx, me.position)
            || is_anchor(ctx)
            || last
            || enemy.is_none()
            || base.is_none()
        {
            return Failure;
        }
        let (Some(enemy), Some(m)) = (enemy, MMe::read(ctx.world, ctx.me)) else {
            return Failure;
        };
        let r = my_radius(ctx);
        let mut s = self.0.borrow_mut();
        create_path(ctx, &mut s, me.position, enemy.position, r);
        let path = super::search::Route::new(s.path.clone());
        let bullet_speed = ctx.ship_settings(me.ship).weapons.bullet_speed as f32 / 10.0 / 16.0
            + m.velocity.length();
        let alive = ctx.world.arena.weapons.bullet_alive_time as f32 / 100.0;
        let mut distance = path.distance(0, path.points.len().wrapping_sub(1));
        distance -= bullet_speed * alive;
        let time_to_enemy = distance / m.velocity.length();
        let time_to_rotate = 400.0 / m.rotation;
        if time_to_enemy < time_to_rotate {
            s.ov = Override::Forward;
        }
        Success
    }
}

/// `AnchorBasePathNode`: hold [`ANCHOR_DISTANCE`] (Marvin: 45) tiles (plus braking distance and an
/// energy margin) back along the route from the enemy; closer, or with
/// enemy fire ahead, back off flying in reverse; on a safe tile with
/// nowhere to back off to, sit and shoot.
pub struct AnchorBasePathNode(pub Shared);
impl BehaviorNode for AnchorBasePathNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        let enemy = target(ctx, &self.0);
        let last = self.0.borrow().last_in_base;
        let Some(enemy) = enemy else {
            return Failure;
        };
        if in_center(ctx, me.position) || (!is_anchor(ctx) && !last) {
            return Failure;
        }
        let Some(m) = MMe::read(ctx.world, ctx.me) else {
            return Failure;
        };
        let base = route(ctx).unwrap_or_default();
        let g = super::graph(ctx);
        let map = ctx.zmap();
        let radius = my_radius(ctx);
        let enemy_radius = radius_of(ctx, enemy.ship);
        let none = usize::MAX;
        let bot_node = base.nearest_bfs(&g.regions, m.position).unwrap_or(none);
        let enemy_node = base.nearest_bfs(&g.regions, enemy.position).unwrap_or(none);
        let high_side = bot_node > enemy_node;
        let fore = base.forward_los(map, &g.regions, m.position, bot_node, radius, high_side);
        let aft = base.rear_los(map, &g.regions, m.position, bot_node, radius, high_side);
        // Marvin's switched-off "enemy reach" (owner, 2026-12-16): how fast
        // the enemy closes along the route toward us.
        let enemy_fore = base.forward_los(
            map,
            &g.regions,
            enemy.position,
            enemy_node,
            enemy_radius,
            high_side,
        );
        let enemy_to_anchor = normalize(enemy_fore - enemy.position);
        let enemy_closing =
            (normalize(enemy.velocity).dot(enemy_to_anchor) * enemy.velocity.length()).max(0.0);
        let to_fore = normalize(fore - m.position);
        let bot_speed = normalize(m.velocity).dot(to_fore) * m.velocity.length();
        let initial = enemy.velocity.length() + bot_speed;
        let time_to_zero = initial.abs() / m.thrust;
        let braking = (initial / 2.0) * time_to_zero;
        let energy_modifier = 10.0 * (1.0 - energy_fraction(ctx));
        // Marvin keeps 45 tiles; held further when the enemy's weapons
        // reach further than that (its commented-out
        // `enemy.weapon_travel` line).
        let held = ANCHOR_DISTANCE.max(weapon_reach(ctx, &enemy, enemy_closing));
        let mut desired_distance = held + braking + energy_modifier;
        // Marvin's switched-off team-threat balance: up to a quarter
        // further back when the enemy team is stronger, closer when ours is.
        let (ours, theirs) = team_threats(ctx, &me, &g.regions);
        if ours + theirs > 0.0 {
            desired_distance += desired_distance * 0.5 * (0.5 - ours / (ours + theirs));
        }
        let path_length = base.distance(bot_node, enemy_node);
        // League anchors also keep a straight-line distance from every
        // enemy in the base (bdl finals replay, owner 2026-12-16): round
        // a corner a rusher can be close in a line yet far along the route.
        let nearest = nearest_enemy_in_base(ctx, &me, &g.regions);
        let mut s = self.0.borrow_mut();
        let mut desired = fore;
        let mut ov = Override::Forward;
        if path_length < desired_distance
            || nearest < ANCHOR_KEEP
            || avoid(map, &s.influence, m.position, m.velocity, m.thrust)
        {
            desired = aft;
            ov = Override::Reverse;
        }
        // Never sit still (owner, 2026-12-16: "anchors absolutely cannot
        // sit still on a corner tile, or any tile"). Marvin parks on a safe
        // tile, and stops when it can't see any route point behind it (a
        // corner); instead keep moving along the route, a few points back
        // then a few ahead, and on a safe tile keep firing as Marvin does.
        if m.velocity.length() < STILL_SPEED {
            s.still_ticks = s.still_ticks.saturating_add(1);
        } else {
            s.still_ticks = 0;
        }
        let safe = on_safe(ctx, m.position);
        let backing_nowhere = ov == Override::Reverse && desired.distance(m.position) < 2.0;
        // An enemy inside 15 tiles: only back off (the keep-moving step
        // can go toward the enemy), unless there is nowhere to back off to.
        let danger = nearest < ANCHOR_DANGER && !backing_nowhere;
        if (safe || backing_nowhere || s.still_ticks >= STILL_TICKS)
            && !danger
            && bot_node < base.points.len()
        {
            let hold = base.nearest_by_distance(desired);
            desired = keep_moving(&mut s, &base, hold, high_side, m.position);
        }
        if safe && ov == Override::Reverse {
            ctx.bot.input.bullet = true;
        }
        create_path(ctx, &mut s, m.position, desired, radius);
        s.ov = ov;
        Success
    }
}

/// The anchor's distance along the route (tiles). Marvin keeps 45; league
/// anchors hold about 26-30 tiles from the nearest enemy in a straight
/// line (bdl finals replay, owner 2026-12-16), close enough to bomb
/// (27 tiles), with [`ANCHOR_KEEP`] guarding corners.
pub const ANCHOR_DISTANCE: f32 = 30.0;
/// League anchors keep at least this far (tiles, straight line) from every
/// enemy in the base; most anchor deaths came inside 15.
pub const ANCHOR_KEEP: f32 = 28.0;
pub const ANCHOR_DANGER: f32 = 15.0;
/// Slower than this (tiles/s) counts as sitting still.
pub const STILL_SPEED: f32 = 2.0;
/// Sitting still this long (ticks) makes the anchor move on.
pub const STILL_TICKS: u32 = 25;
/// How far along the route (points, about a tile each) the anchor moves
/// back and forth instead of sitting still.
pub const KEEP_MOVING_POINTS: isize = 6;

/// Instead of sitting still at Marvin's holding spot (route point
/// `hold`), go back and forth between it and a point a few route points
/// behind it (further from the enemy); at the end of the route, where
/// there is nothing behind, a few points in front of it.
fn keep_moving(
    s: &mut super::State,
    base: &super::search::Route,
    hold: usize,
    high_side: bool,
    at: Vector2f,
) -> Vector2f {
    let n = base.points.len() as isize;
    // Behind = away from the enemy along the route.
    let back_step: isize = if high_side { 1 } else { -1 };
    let point = |steps: isize| base.points[(hold as isize + steps).clamp(0, n - 1) as usize];
    let spot = point(0);
    let behind = point(back_step * KEEP_MOVING_POINTS);
    let other = if behind.distance(spot) > 2.0 {
        behind
    } else {
        point(-back_step * KEEP_MOVING_POINTS)
    };
    let mut target = if s.keep_moving_ahead { other } else { spot };
    if target.distance(at) < 2.0 {
        s.keep_moving_ahead = !s.keep_moving_ahead;
        target = if s.keep_moving_ahead { other } else { spot };
    }
    target
}

/// How far `p`'s guns reach toward us, closing at `closing` tiles/s:
/// (closing + bullet speed) × bullet alive time (Marvin's
/// `enemy_weapon_travel_`; bullets only, as Marvin: bombs live far longer
/// and would push the anchor all the way home).
pub fn weapon_reach(ctx: &ExecuteContext, p: &ZPlayer, closing: f32) -> f32 {
    let w = &ctx.ship_settings(p.ship).weapons;
    let a = &ctx.world.arena.weapons;
    (closing + w.bullet_speed as f32 / 160.0) * a.bullet_alive_time as f32 / 100.0
}

/// Straight-line distance (tiles) to the nearest living enemy in our area
/// (`f32::MAX` with none).
pub fn nearest_enemy_in_base(
    ctx: &ExecuteContext,
    me: &ZPlayer,
    regions: &super::regions::Regions,
) -> f32 {
    ctx.players()
        .filter(|p| {
            p.frequency != me.frequency
                && p.frequency <= 1
                && p.ship <= 7
                && !p.is_respawning()
                && regions
                    .is_connected((p.position.x, p.position.y), (me.position.x, me.position.y))
        })
        .map(|p| p.position.distance(me.position))
        .fold(f32::MAX, f32::min)
}

/// Living duelists in our area: (our team, us included; theirs).
pub fn base_counts(
    ctx: &ExecuteContext,
    me: &ZPlayer,
    regions: &super::regions::Regions,
) -> (u32, u32) {
    let (mut ours, mut theirs) = (0, 0);
    for p in ctx.players() {
        if p.frequency > 1 || p.ship > 7 || p.is_respawning() {
            continue;
        }
        if !regions.is_connected((p.position.x, p.position.y), (me.position.x, me.position.y)) {
            continue;
        }
        if p.frequency == me.frequency {
            ours += 1;
        } else {
            theirs += 1;
        }
    }
    (ours, theirs)
}

/// Marvin's switched-off `CalculateTeamThreat`, completed: each living
/// duelist in our area counts its energy (0-1) times its weapon reach;
/// ours (us included) and theirs.
pub fn team_threats(
    ctx: &ExecuteContext,
    me: &ZPlayer,
    regions: &super::regions::Regions,
) -> (f32, f32) {
    let (mut ours, mut theirs) = (0.0, 0.0);
    for p in ctx.players() {
        if p.frequency > 1 || p.ship > 7 || p.is_respawning() {
            continue;
        }
        if !regions.is_connected((p.position.x, p.position.y), (me.position.x, me.position.y)) {
            continue;
        }
        let sh = &ctx.world.players[p.id as usize].ship;
        let energy = sh.energy as f32 / sh.max_energy.max(1) as f32;
        let t = energy * weapon_reach(ctx, &p, 0.0);
        if p.frequency == me.frequency {
            ours += t;
        } else {
            theirs += t;
        }
    }
    (ours, theirs)
}

/// `DevaPatrolBaseNode`: no target in the base: go to the enemy's tile
/// (home when last in the base); sitting on the enemy's safe tile, fire.
pub struct PatrolBaseNode(pub Shared);
impl BehaviorNode for PatrolBaseNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        let (last, team_safe, enemy_safe) = {
            let s = self.0.borrow();
            let zero = v2(0.0, 0.0);
            (
                s.last_in_base,
                s.own_tile.unwrap_or(zero),
                s.enemy_tile.unwrap_or(zero),
            )
        };
        // Marvin's guard points are tile corners (`MapCoord`).
        let corner = |p: Vector2f| v2(p.x.floor(), p.y.floor());
        let (team_safe, enemy_safe) = (corner(team_safe), corner(enemy_safe));
        if on_safe(ctx, me.position) && me.position.distance(enemy_safe) <= 5.0 {
            ctx.bot.input.bullet = true;
            self.0.borrow_mut().path.clear();
            return Failure;
        }
        let r = my_radius(ctx);
        let to = if last { team_safe } else { enemy_safe };
        create_path(ctx, &mut self.0.borrow_mut(), me.position, to, r);
        Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::team::{SetRegionNode, SortBaseTeamsNode};
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use sim::settings::ShipKind::*;

    fn prep(ctx: &mut ExecuteContext, s: &Shared) {
        SortBaseTeamsNode(s.clone()).execute(ctx);
        SetRegionNode(s.clone()).execute(ctx);
    }

    fn anchor_run(w: &World) -> Bot {
        let mut b = Bot::new(ROLE_ANCHOR);
        b.state.borrow_mut().target = Some(1);
        b.run(w, 0, |ctx, s| {
            prep(ctx, &s);
            AnchorBasePathNode(s).execute(ctx)
        });
        b
    }

    #[test]
    fn anchor_goes_aft_when_close() {
        let w = world(&[(Lancaster, 0, (130, 111)), (Warbird, 1, (148, 135))]);
        let b = anchor_run(&w);
        let s = b.state.borrow();
        assert_eq!(s.ov, Override::Reverse);
        // Backing off toward our own tile (low x along the corridor).
        assert!(s.path.last().unwrap().x < 130.0, "{:?}", s.path.last());
    }

    #[test]
    fn anchor_keeps_league_straight_line_distance() {
        // Round the L's corner: ~37 tiles along the route but ~26 in a
        // straight line, inside the 28 league anchors keep (bdl finals
        // replay, owner 2026-12-16): back off.
        let mut w = world(&[(Terrier, 0, (130, 111)), (Spider, 1, (148, 130))]);
        w.arena.weapons.bullet_alive_time = 50;
        let b = anchor_run(&w);
        assert_eq!(b.state.borrow().ov, Override::Reverse);
        // Further down the leg (~41 straight, ~55 along): come forward.
        let mut w = world(&[(Terrier, 0, (130, 111)), (Spider, 1, (148, 148))]);
        w.arena.weapons.bullet_alive_time = 50;
        let b = anchor_run(&w);
        assert_eq!(b.state.borrow().ov, Override::Forward);
    }

    #[test]
    fn anchor_holds_further_from_long_guns() {
        // Enemy guns reach ~100 tiles: even ~80 tiles away the anchor backs off.
        let mut w = world(&[(Lancaster, 0, (125, 111)), (Warbird, 1, (148, 148))]);
        w.arena.weapons.bullet_alive_time = 1000;
        let b = anchor_run(&w);
        assert_eq!(b.state.borrow().ov, Override::Reverse);
    }

    #[test]
    fn stronger_enemy_team_means_further_back() {
        let w = world(&[
            (Lancaster, 0, (125, 111)),
            (Warbird, 1, (148, 148)),
            (Warbird, 1, (148, 140)),
        ]);
        let mut b = Bot::new(ROLE_ANCHOR);
        let (ours, theirs) = b.with(&w, 0, playing(), |ctx| {
            let me = ctx.self_player().unwrap();
            let g = crate::baseduel::graph(ctx);
            team_threats(ctx, &me, &g.regions)
        });
        assert!(theirs > ours && ours > 0.0, "{ours} {theirs}");
    }

    #[test]
    fn anchor_goes_fore_when_far() {
        let mut w = world(&[(Lancaster, 0, (106, 111)), (Warbird, 1, (148, 148))]);
        // Short guns: Marvin's own 45 tiles decide.
        w.arena.weapons.bullet_alive_time = 100;
        // Route length here is ~80 tiles; enemy at the far end.
        let b = anchor_run(&w);
        let s = b.state.borrow();
        assert_eq!(s.ov, Override::Forward);
        assert!(s.path.last().unwrap().x > 110.0, "{:?}", s.path.last());
    }

    #[test]
    fn anchor_goes_aft_from_influence() {
        let mut w = world(&[(Lancaster, 0, (110, 111)), (Warbird, 1, (148, 148))]);
        w.players[0].ship.vx = 10 * sim::UNITS_PER_TILE / 100;
        let mut b = Bot::new(ROLE_ANCHOR);
        b.state.borrow_mut().target = Some(1);
        b.state
            .borrow_mut()
            .influence
            .set_for_test(v2(112.5, 111.5), 0.5);
        b.run(&w, 0, |ctx, s| {
            prep(ctx, &s);
            AnchorBasePathNode(s).execute(ctx)
        });
        assert_eq!(b.state.borrow().ov, Override::Reverse);
    }

    #[test]
    fn rusher_forward_override_when_close() {
        let mut w = world(&[(Warbird, 0, (120, 111)), (Warbird, 1, (135, 111))]);
        w.players[0].ship.vx = 5 * sim::UNITS_PER_TILE / 100;
        let mut b = Bot::new(ROLE_RUSHER);
        b.state.borrow_mut().target = Some(1);
        let r = b.run(&w, 0, |ctx, s| {
            prep(ctx, &s);
            RusherBasePathNode(s).execute(ctx)
        });
        assert_eq!(r, Success);
        assert_eq!(b.state.borrow().ov, Override::Forward);
        assert!(!b.state.borrow().path.is_empty());
    }

    #[test]
    fn follow_path_culls_seen_points() {
        let w = world(&[(Warbird, 0, (110, 111))]);
        let mut b = Bot::new(ROLE_RUSHER);
        b.state.borrow_mut().path = vec![
            v2(112.5, 111.5),
            v2(120.5, 111.5),
            v2(140.5, 111.5),
            v2(148.5, 130.5),
        ];
        b.run(&w, 0, |ctx, s| FollowPathNode(s).execute(ctx));
        let s = b.state.borrow();
        // Sees down the corridor to 140, not round the corner.
        assert_eq!(s.path[0], v2(140.5, 111.5));
        assert!(s.steer.delta.x > 0.0);
    }

    #[test]
    fn follows_route_through_base_without_stalling() {
        let mut w = world(&[(Warbird, 0, (106, 111))]);
        let mut b = Bot::new(ROLE_RUSHER);
        let goal = v2(148.5, 145.5);
        for _ in 0..1500 {
            let input = b.run(&w, 0, |ctx, s| {
                {
                    let me = ctx.self_player().unwrap();
                    let mut st = s.borrow_mut();
                    st.steer.reset();
                    create_path(ctx, &mut st, me.position, goal, 0.875);
                }
                FollowPathNode(s.clone()).execute(ctx);
                let m = MMe::read(ctx.world, 0).unwrap();
                let st = s.borrow();
                st.steer.steer(&m, 0.01, st.ov)
            });
            w.step(&[input]);
        }
        let m = MMe::read(&w, 0).unwrap();
        assert!(m.position.distance(goal) < 4.0, "{:?}", m.position);
    }

    #[test]
    fn patrol_base_goes_to_enemy_tile_then_home_when_last() {
        let w = world(&[(Warbird, 0, (130, 111)), (Spider, 0, (512, 512))]);
        let mut b = Bot::new(ROLE_RUSHER);
        b.run(&w, 0, |ctx, s| {
            prep(ctx, &s);
            PatrolBaseNode(s).execute(ctx)
        });
        // Last in base: home (106,111).
        assert!(b.state.borrow().path.last().unwrap().x < 112.0);
        let w = world(&[(Warbird, 0, (130, 111)), (Spider, 0, (120, 111))]);
        let mut b = Bot::new(ROLE_RUSHER);
        b.run(&w, 0, |ctx, s| {
            prep(ctx, &s);
            PatrolBaseNode(s).execute(ctx)
        });
        assert!(b.state.borrow().path.last().unwrap().y > 140.0);
    }

    #[test]
    fn no_route_patrols_centre() {
        let w = world(&[(Warbird, 0, (512, 512))]);
        let mut b = Bot::new(ROLE_RUSHER);
        let r = b.with(&w, 0, None, |ctx| {
            let s = std::rc::Rc::new(std::cell::RefCell::new(crate::baseduel::State::default()));
            PatrolNode(s.clone()).execute(ctx)
        });
        assert_eq!(r, Success);
    }
}
