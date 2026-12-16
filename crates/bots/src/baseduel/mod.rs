//! Base Duel bot teams (owner, 2026-12-15): a bot set of its own, apart
//! from the zero bots. Its brain is the Devastation Base Duel brain of
//! jonpad01's My-Marvin, read for its facts only (My-Marvin has no
//! licence; see `docs/DESIGN.md`, "Base Duel bots"), written here on this
//! crate's zero parts (plushmonkey's zero, MIT), which it uses as they are.

pub mod attach;
pub mod brain;
pub mod combat;
pub mod danger;
pub mod graph;
pub mod influence;
pub mod movement;
pub mod rays;
pub mod regions;
pub mod route;
pub mod search;
pub mod shooter;
pub mod steer;
pub mod target;
pub mod team;
#[cfg(test)]
pub mod testkit;

use crate::zero::behavior::*;

/// The bot's role on the blackboard (`i32`): 0 rusher, 1 anchor.
pub const ROLE_KEY: &str = "bd_role";
pub const ROLE_RUSHER: i32 = 0;
pub const ROLE_ANCHOR: i32 = 1;

/// Our role is the anchor's.
pub fn is_anchor(ctx: &ExecuteContext) -> bool {
    ctx.bb.value::<i32>(ROLE_KEY) == Some(ROLE_ANCHOR)
}

/// The current base's route for our ship (`None` between rounds, while
/// it's being worked out, or if the base has none).
pub fn current_route(ctx: &mut ExecuteContext) -> Option<route::BaseRoute> {
    let d = ctx.duel?;
    let (base, tiles) = (d.base?, d.tiles?);
    let p = ctx.world.players.get(ctx.me as usize)?;
    let radius_px = ctx.world.ships[p.kind.index()].radius_pixels();
    let tick = ctx.world.tick;
    ctx.cache
        .base_route(&ctx.world.map, tick, base, tiles, radius_px)
        .cloned()
}

/// An aim error in rotation units (1000 = one of 40 directions, 9
/// degrees) in radians.
pub fn aim_error_radians(units: i64) -> f32 {
    (units as f32 / 1000.0 * 9.0).to_radians()
}

pub use combat::aimed;

/// Marvin's `ParallelAnyNode`: runs every child; `Success` if any
/// succeeded.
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

/// Run a node, then fail (Marvin's "ignore" result inside a selector).
fn then_fail(node: Node) -> Node {
    seq(vec![succ(node), exec(|_| ExecuteResult::Failure)])
}

fn ok(b: bool) -> ExecuteResult {
    if b {
        ExecuteResult::Success
    } else {
        ExecuteResult::Failure
    }
}

/// Holding back on the anchor's terms (see [`movement::holding`]).
fn holding_back() -> Node {
    exec(|ctx| ok(movement::holding(ctx)))
}

/// The anchor, out of the middle.
fn anchor_here() -> Node {
    exec(|ctx| {
        let p = ctx.self_player().map(|p| p.position);
        ok(is_anchor(ctx) && p.is_some_and(|p| !team::in_middle(ctx, p)))
    })
}

/// With a target: Marvin's `path_or_shoot_selector`.
fn path_or_shoot(danger: &danger::SharedDanger) -> Node {
    use combat::*;
    use movement::*;
    sel(vec![
        n(RepelNode),
        seq(vec![
            n(InSightNode),
            sel(vec![
                seq(vec![
                    holding_back(),
                    par_any(vec![
                        n(BurstNode),
                        n(MineSweepNode),
                        n(ShootNode),
                        n(AnchorRouteNode::new(danger.clone())),
                    ]),
                ]),
                par_any(vec![
                    sel(vec![n(BurstNode), n(RepelNode), n(ShootNode)]),
                    n(HoverNode),
                ]),
            ]),
        ]),
        par_any(vec![
            n(BounceShotNode),
            sel(vec![
                then_fail(n(MineSweepNode)),
                n(RusherRouteNode),
                n(AnchorRouteNode::new(danger.clone())),
                n(PathToTargetNode),
            ]),
        ]),
    ])
}

/// The Base Duel tree (Marvin's Devastation tree, in its order).
pub fn tree() -> Node {
    tree_with(Default::default())
}

/// [`tree`] with the danger map it keeps.
pub fn tree_with(danger: danger::SharedDanger) -> Node {
    use movement::*;
    use target::*;
    seq(vec![
        n(team::SortTeamsNode),
        n(team::SetBaseNode),
        n(attach::AttachNode::default()),
        n(team::StatusNode::default()),
        sel(vec![
            // Always fails: the anchor marks danger, then the rest runs.
            seq(vec![
                anchor_here(),
                n(danger::CastDangerNode(danger.clone())),
            ]),
            sel(vec![
                sel(vec![
                    seq(vec![n(FindInMiddleNode), path_or_shoot(&danger)]),
                    seq(vec![n(FindInBaseNode), path_or_shoot(&danger)]),
                ]),
                sel(vec![n(PrizeUpNode), n(PatrolMiddleNode), n(PatrolBaseNode)]),
            ]),
        ]),
    ])
}

#[cfg(test)]
mod tests {
    use super::combat::{AIM_ERROR_KEY, IN_SIGHT_KEY};
    use super::danger::SharedDanger;
    use super::testkit::*;
    use super::*;
    use crate::skill::Skill;
    use crate::zero::math::{ray_box_intersect, v2};
    use sim::rng::VieRng;
    use sim::settings::ShipKind::*;
    use sim::UNITS_PER_TILE;

    #[test]
    fn tree_order_anchor_falls_through_cast() {
        // An anchor in the base, an enemy in sight with a bullet on its
        // way: one tick both marks the danger and fights.
        let mut w = world(&[(Lancaster, 0, (130, 111)), (Warbird, 1, (140, 111))]);
        let s = &mut w.players[0].ship;
        s.rotation = 10_000;
        s.energy = s.max_energy;
        s.bullet_cooldown = 0;
        s.guns = s.guns.max(1);
        let ws = w.ships[Warbird.index()];
        let arena = w.arena;
        let kind = sim::weapon::WeaponKind::Bullet(sim::weapon::BulletWeapon {
            level: 0,
            multi: false,
            link: None,
        });
        w.weapons.spawn(
            1,
            1,
            &ws,
            &arena,
            138 * UNITS_PER_TILE,
            111 * UNITS_PER_TILE + 8000,
            0,
            0,
            30,
            kind,
        );
        let danger: SharedDanger = Default::default();
        let mut t = tree_with(danger.clone());
        let mut b = Bot::new(ROLE_ANCHOR);
        b.with(&w, 0, playing(), |ctx| t.execute(ctx));
        assert!(
            danger.borrow().value(v2(134.5, 111.5)) > 0.0,
            "danger marked"
        );
        assert_eq!(b.bb.value::<bool>(IN_SIGHT_KEY), Some(true));
        assert!(b.bot.input.bullet || b.bot.input.bomb, "and fought");
    }

    #[test]
    fn skill_easy_misses_more() {
        // From (0,0) at a ship 15 tiles right: how often the skill's aim
        // error still points into its box.
        let hits = |skill: Skill| {
            let mut rng = VieRng::new(7);
            (0..500)
                .filter(|_| {
                    let err = aim_error_radians(skill.aim_error(&mut rng));
                    let aim = aimed(v2(0.0, 0.0), v2(15.0, 0.0), err);
                    let dir = crate::zero::math::normalize(aim);
                    ray_box_intersect(v2(0.0, 0.0), dir, v2(14.125, -0.875), v2(1.75, 1.75)).0
                })
                .count()
        };
        let (easy, hard) = (hits(Skill::Easy), hits(Skill::Hard));
        assert!(easy < hard, "easy {easy} hard {hard}");
        let _ = AIM_ERROR_KEY;
    }

    #[test]
    fn brain_sets_nerf_and_error_by_skill() {
        let w = world(&[(Warbird, 0, (512, 512))]);
        let mut cache = crate::brain::MapCache::new();
        let mut rng = VieRng::new(3);
        let mut easy = brain::BaseDuelBrain::new(ROLE_RUSHER, Skill::Easy);
        easy.think(&w, 0, &mut cache, &mut rng);
        assert_eq!(easy.bb.value::<bool>(combat::NERF_KEY), Some(true));
        assert!(easy.bb.value::<f32>(AIM_ERROR_KEY).is_some());
        let mut hard = brain::BaseDuelBrain::new(ROLE_RUSHER, Skill::Hard);
        hard.think(&w, 0, &mut cache, &mut rng);
        assert_eq!(hard.bb.value::<bool>(combat::NERF_KEY), Some(false));
    }
}
