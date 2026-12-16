//! Base Duel bot teams (owner, 2026-12-15): a bot set of its own, apart
//! from the zero bots. Its brain is a step-for-step copy of the
//! Devastation Base Duel brain of jonpad01's My-Marvin (owner,
//! 2026-12-16: "rebuild the entire marvin stack as a faithful copy"):
//! its flying, path finding, base routes, ray casts, aiming, influence map
//! and behaviour tree, in Marvin's order with Marvin's numbers. My-Marvin
//! has no licence, so it was read for its facts only and every line here
//! is written for this project (see `docs/DESIGN.md`, "Base Duel bots").

pub mod attach;
pub mod brain;
pub mod combat;
pub mod graph;
pub mod influence;
pub mod movement;
pub mod rays;
pub mod regions;
pub mod search;
pub mod shooter;
pub mod steer;
pub mod target;
pub mod team;
#[cfg(test)]
pub mod testkit;

use crate::zero::behavior::*;
use crate::zero::map::{fu16, ZMap, SAFE};
use crate::zero::math::{v2, Vector2f};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The bot's role on the blackboard (`i32`): 0 rusher, 1 anchor.
pub const ROLE_KEY: &str = "bd_role";
pub const ROLE_RUSHER: i32 = 0;
pub const ROLE_ANCHOR: i32 = 1;
/// Marvin's `CombatDifficulty::Nerf` (our Easy skill), on the blackboard.
pub const NERF_KEY: &str = "bd_nerf";

/// What Marvin's nodes share through its blackboard and its `Bot`: the
/// path being followed, this tick's steering, the influence map, the
/// target and the team picture.
#[derive(Default)]
pub struct State {
    /// `Pathfinder::GetPath`.
    pub path: Vec<Vector2f>,
    pub steer: steer::MSteer,
    /// `BBKey::SteeringOverride`.
    pub ov: steer::Override,
    pub influence: influence::Influence,
    /// `BBKey::TargetPlayer`.
    pub target: Option<u16>,
    /// `BBKey::TargetInSight`.
    pub in_sight: bool,
    /// `BBKey::AimingSolution`.
    pub solution: Vector2f,
    /// `BBKey::BombTimer` (seconds).
    pub bomb_timer: f32,
    pub team_in_base: bool,
    pub enemy_in_base: bool,
    pub last_in_base: bool,
    /// Teammates (us included) and enemies on freq 0/1 in a ship.
    pub team: Vec<u16>,
    pub enemies: Vec<u16>,
    /// `TeamGuardPoint` / `EnemyGuardPoint`: the warp-in tiles.
    pub own_tile: Option<Vector2f>,
    pub enemy_tile: Option<Vector2f>,
    /// `BBKey::PatrolIndex`.
    pub patrol_index: usize,
    /// Ticks of the last toggle presses (Marvin's 800 ms delays).
    pub last_toggle: [Option<u32>; 3],
    /// Tick of the last attach press (Marvin's 100 ms cooldown).
    pub last_attach: Option<u32>,
}

pub type Shared = Rc<RefCell<State>>;

pub fn is_anchor(ctx: &ExecuteContext) -> bool {
    ctx.bb.value::<i32>(ROLE_KEY) == Some(ROLE_ANCHOR)
}

pub fn nerfed(ctx: &ExecuteContext) -> bool {
    ctx.bb.value_or(NERF_KEY, false)
}

/// Our ship's radius in pixels (14 when the setting is 0).
pub fn radius_px(ctx: &ExecuteContext) -> i64 {
    ctx.world
        .players
        .get(ctx.me as usize)
        .map_or(14, |p| ctx.world.ships[p.kind.index()].radius_pixels())
}

/// `GetShipSettings(ship).GetRadius()` (tiles).
pub fn radius_of(ctx: &ExecuteContext, ship: u8) -> f32 {
    ctx.ship_settings(ship).radius_pixels() as f32 / 16.0
}

/// Our ship's path graph.
pub fn graph(ctx: &mut ExecuteContext) -> Arc<graph::MGraph> {
    let r = radius_px(ctx);
    ctx.cache.md_graph(&ctx.world.map, r)
}

/// `GetBasePath()`: the route of the base being played, for our ship.
pub fn route(ctx: &mut ExecuteContext) -> Option<Arc<search::Route>> {
    let d = ctx.duel?;
    let (base, tiles) = (d.base?, d.tiles?);
    let r = radius_px(ctx);
    ctx.cache.md_route(&ctx.world.map, base, tiles, r)
}

/// The middle: team 0's `[Spawn]` centre, else the map's centre
/// (Marvin's `CenterSpawnPoint`, 512,512 on Devastation's map).
pub fn middle_point(ctx: &ExecuteContext) -> Vector2f {
    let (x, y) = sim::spawn::spawn_area(&ctx.world.arena, 0).map_or((512, 512), |(x, y, _)| (x, y));
    v2(x as f32 + 0.5, y as f32 + 0.5)
}

/// `in_center`: `p` is in the same area as the middle.
pub fn in_center(ctx: &mut ExecuteContext, p: Vector2f) -> bool {
    let m = middle_point(ctx);
    graph(ctx).regions.is_connected((p.x, p.y), (m.x, m.y))
}

/// `GetTileId(p) == kSafeTileId`.
pub fn on_safe(ctx: &ExecuteContext, p: Vector2f) -> bool {
    rays::valid(p.x, p.y) && ctx.zmap().tile_id(fu16(p.x), fu16(p.y)) == SAFE
}

/// Our energy over our maximum.
pub fn energy_fraction(ctx: &ExecuteContext) -> f32 {
    let s = &ctx.world.players[ctx.me as usize].ship;
    s.energy as f32 / s.max_energy.max(1) as f32
}

/// Tiles holding an enemy mine (`Map::IsMined`).
pub fn mined_tiles(ctx: &ExecuteContext) -> std::collections::HashSet<(u16, u16)> {
    let Some(me) = ctx.self_player() else {
        return Default::default();
    };
    crate::zero::nodes::weapons(ctx)
        .iter()
        .filter(|w| {
            w.alternate
                && matches!(
                    w.kind,
                    crate::zero::nodes::WeaponType::Bomb
                        | crate::zero::nodes::WeaponType::ProximityBomb
                )
                && ctx
                    .world
                    .players
                    .get(w.player_id as usize)
                    .is_some_and(|o| o.frequency != me.frequency)
        })
        .map(|w| (fu16(w.position.x), fu16(w.position.y)))
        .collect()
}

/// `Pathfinder::CreatePath(bot, from, to, radius)` into the shared path.
pub fn create_path(
    ctx: &mut ExecuteContext,
    st: &mut State,
    from: Vector2f,
    to: Vector2f,
    radius: f32,
) {
    let g = graph(ctx);
    let mined = mined_tiles(ctx);
    let is_mined = |x: u16, y: u16| mined.contains(&(x, y));
    let pos = ctx.self_player().map_or(from, |p| p.position);
    let map = ZMap::new(&ctx.world.map);
    let s = ctx.cache.md_search();
    graph::create_path(&mut st.path, &g, s, map, pos, from, to, radius, &is_mined);
}

/// Marvin's `ParallelAnyNode`: runs every child; `Success` if any did.
struct ParAny(Vec<Node>);
impl BehaviorNode for ParAny {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let mut any = false;
        for c in &mut self.0 {
            any |= c.execute(ctx) == ExecuteResult::Success;
        }
        ok(any)
    }
}
fn par_any(children: Vec<Node>) -> Node {
    Box::new(ParAny(children))
}

pub fn ok(b: bool) -> ExecuteResult {
    if b {
        ExecuteResult::Success
    } else {
        ExecuteResult::Failure
    }
}

/// Marvin's `FailureNode`.
fn failure() -> Node {
    exec(|_| ExecuteResult::Failure)
}

/// The Devastation tree in Marvin's order, every node sharing `s`.
pub fn tree(s: &Shared) -> Node {
    use attach::AttachNode;
    use combat::*;
    use movement::*;
    use target::*;
    use team::*;
    let follow = || n(FollowPathNode(s.clone()));
    let path_seq = |node: Node| seq(vec![node, follow()]);
    let anchor_path = || path_seq(n(AnchorBasePathNode(s.clone())));
    let path_or_shoot = || {
        sel(vec![
            n(RepelEnemyNode(s.clone())),
            seq(vec![
                n(InSightNode(s.clone())),
                sel(vec![
                    seq(vec![
                        n(IsAnchorNode),
                        n(NotInCenterNode),
                        par_any(vec![
                            n(BurstEnemyNode(s.clone())),
                            n(MineSweeperNode),
                            anchor_path(),
                        ]),
                    ]),
                    par_any(vec![
                        sel(vec![
                            n(BurstEnemyNode(s.clone())),
                            n(RepelEnemyNode(s.clone())),
                            n(ShootEnemyNode(s.clone())),
                        ]),
                        sel(vec![n(MoveToEnemyNode(s.clone()))]),
                    ]),
                ]),
            ]),
            par_any(vec![
                n(BouncingShotNode(s.clone())),
                sel(vec![
                    n(MineSweeperNode),
                    path_seq(n(RusherBasePathNode(s.clone()))),
                    anchor_path(),
                    path_seq(n(PathToEnemyNode(s.clone()))),
                ]),
            ]),
        ])
    };
    let role_selector = sel(vec![
        seq(vec![
            n(IsAnchorNode),
            n(NotInCenterNode),
            n(CastWeaponInfluenceNode(s.clone())),
            failure(),
        ]),
        sel(vec![
            sel(vec![
                seq(vec![n(FindEnemyInCenterNode(s.clone())), path_or_shoot()]),
                seq(vec![n(FindEnemyInBaseNode(s.clone())), path_or_shoot()]),
            ]),
            sel(vec![
                path_seq(n(PatrolNode(s.clone()))),
                path_seq(n(PatrolBaseNode(s.clone()))),
            ]),
        ]),
    ]);
    seq(vec![
        n(SortBaseTeamsNode(s.clone())),
        n(SetRegionNode(s.clone())),
        n(AttachNode(s.clone())),
        n(RespawnQueryNode),
        n(ToggleStatusNode(s.clone())),
        role_selector,
    ])
}

/// `IsAnchorNode`.
pub struct IsAnchorNode;
impl BehaviorNode for IsAnchorNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        ok(is_anchor(ctx))
    }
}

/// `NotInCenterNode`.
pub struct NotInCenterNode;
impl BehaviorNode for NotInCenterNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return ExecuteResult::Failure;
        };
        ok(!in_center(ctx, me.position))
    }
}

/// `RespawnQueryNode`: nothing more while dead.
pub struct RespawnQueryNode;
impl BehaviorNode for RespawnQueryNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        ok(ctx.self_player().is_some_and(|p| !p.is_respawning()))
    }
}
