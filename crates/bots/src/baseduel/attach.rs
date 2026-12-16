//! Dead bots coming back (Marvin `DevaAttach`): while both teams are in
//! the base, a living bot in the middle attaches to the teammate best
//! placed, and lets go once it has arrived.

use super::route::BaseRoute;
use super::team::{
    alive, enemies, in_middle, teammates, ENEMY_IN_BASE, ENEMY_TILE, OWN_TILE, TEAM_IN_BASE,
};
use super::{current_route, is_anchor};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext};
use crate::zero::math::Vector2f;
#[cfg(test)]
use sim::world::World;

/// Ticks between two attach tries (zero's Devastation waits 50).
pub const ATTACH_RETRY: u32 = 50;

/// Marvin `DevaAttach`. `Failure` (the tree stops) while attaching or
/// letting go; else `Success`.
#[derive(Default)]
pub struct AttachNode {
    next_try: u32,
    /// Who we last logged attaching to.
    logged: Option<u16>,
}

impl BehaviorNode for AttachNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Success;
        };
        if let Some(parent) = me.attach_parent {
            if !in_middle(ctx, me.position) {
                // Arrived: let go (F7 again).
                ctx.bot.input.attach = Some(parent);
                self.logged = None;
                return Failure;
            }
            return Failure;
        }
        let both_in = ctx.bb.value_or(TEAM_IN_BASE, false) && ctx.bb.value_or(ENEMY_IN_BASE, false);
        if me.frequency > 1 || !both_in || !alive(&me) || !in_middle(ctx, me.position) {
            return Success;
        }
        // The settings' AttachBounty: below it, F7 is refused; go on and
        // collect greens in the middle instead of waiting forever.
        let p = &ctx.world.players[ctx.me as usize];
        if p.ship.bounty < ctx.world.ships[p.kind.index()].weapons.attach_bounty {
            return Success;
        }
        let route = current_route(ctx);
        let Some(target) = attach_choice(ctx, route.as_ref()) else {
            return Success;
        };
        let p = &ctx.world.players[ctx.me as usize];
        if p.ship.energy < p.ship.max_energy || ctx.tick() < self.next_try {
            // F7 needs full energy, and a refused try waits a moment: the
            // rest of the brain runs meanwhile (prizing up, dodging).
            return Success;
        }
        {
            self.next_try = ctx.tick() + ATTACH_RETRY;
            ctx.bot.input.attach = Some(target);
            if self.logged != Some(target) {
                self.logged = Some(target);
                ctx.cache
                    .events
                    .push(format!("player {} attaches to player {target}", me.id));
            }
        }
        // F7 pressed this tick: nothing else.
        Failure
    }
}

/// The teammate to attach to (Marvin `SetAttachTarget`), measuring along
/// the base route: if an enemy has got nearer our tile than any teammate,
/// or a teammate nearer theirs than any enemy, or we're the anchor, the
/// teammate nearest our tile; else the teammate nearest the enemy who is
/// nearest our tile. With no route, the first teammate in the base.
pub fn attach_choice(ctx: &mut ExecuteContext, route: Option<&BaseRoute>) -> Option<u16> {
    let in_base = |ctx: &mut ExecuteContext, p: &crate::zero::behavior::ZPlayer| {
        alive(p) && !in_middle(ctx, p.position)
    };
    // Only ships that take turrets, with room for one more.
    let takes_turrets = |ctx: &ExecuteContext, p: &crate::zero::behavior::ZPlayer| {
        let limit = ctx.world.ships[(p.ship as usize).min(8)]
            .weapons
            .turret_limit as usize;
        limit > 0 && ctx.world.turrets_of(p.id).len() < limit
    };
    // A teammate riding someone as a turret can't carry one (F7 refused).
    let mates: Vec<_> = teammates(ctx)
        .into_iter()
        .filter(|p| in_base(ctx, p) && takes_turrets(ctx, p) && p.attach_parent.is_none())
        .collect();
    if mates.is_empty() {
        return None;
    }
    let foes: Vec<_> = enemies(ctx)
        .into_iter()
        .filter(|p| in_base(ctx, p))
        .collect();
    let (Some(route), Some(own), Some(theirs)) = (
        route,
        ctx.bb.value::<Vector2f>(OWN_TILE),
        ctx.bb.value::<Vector2f>(ENEMY_TILE),
    ) else {
        return Some(mates[0].id);
    };
    let d = |a: Vector2f, b: Vector2f| route.distance_between(a, b);
    let nearest = |list: &[crate::zero::behavior::ZPlayer], to: Vector2f| {
        list.iter()
            .map(|p| (d(p.position, to), *p))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mate_own = nearest(&mates, own).expect("mates");
    let mate_theirs = nearest(&mates, theirs).expect("mates");
    let foe_own = nearest(&foes, own);
    let foe_theirs = nearest(&foes, theirs);
    let enemy_leak = foe_own.is_some_and(|f| mate_own.0 > f.0);
    let team_leak = foe_theirs.is_some_and(|f| f.0 > mate_theirs.0);
    if enemy_leak || team_leak || is_anchor(ctx) {
        return Some(mate_own.1.id);
    }
    let Some((_, lead)) = foe_own else {
        return Some(mate_own.1.id);
    };
    nearest(&mates, lead.position).map(|(_, p)| p.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::team::{SetBaseNode, SortTeamsNode};
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use crate::zero::behavior::{BehaviorNode, ExecuteResult};
    use sim::settings::ShipKind::*;

    const MID: (i64, i64) = (512, 512);

    /// Everyone has the bounty F7 needs, and every ship takes a turret.
    fn ready(mut w: World) -> World {
        for i in 0..w.ships.len() {
            w.ships[i].weapons.turret_limit = w.ships[i].weapons.turret_limit.max(1);
        }
        for p in w.players.iter_mut() {
            p.ship.bounty = w.ships[p.kind.index()].weapons.attach_bounty;
        }
        w
    }

    /// Sort teams, then run the attach node once for player `me`.
    fn run(w: &World, b: &mut Bot, me: u16) -> ExecuteResult {
        b.bot.input = sim::ship::Input::NONE;
        b.with(w, me, playing(), |ctx| {
            SortTeamsNode.execute(ctx);
            SetBaseNode.execute(ctx);
            AttachNode::default().execute(ctx)
        })
    }

    #[test]
    fn attaches_when_both_teams_in_base() {
        let w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, 0), ExecuteResult::Failure, "stops the tree");
        assert_eq!(b.bot.input.attach, Some(1));
        assert!(b
            .cache
            .events
            .iter()
            .any(|e| e == "player 0 attaches to player 1"));
    }

    #[test]
    fn no_attach_when_enemy_not_in_base() {
        let w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, MID),
        ]));
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, 0), ExecuteResult::Success);
        assert_eq!(b.bot.input.attach, None);
    }

    #[test]
    fn anchor_takes_teammate_nearest_own_tile() {
        let w = ready(world(&[
            (Lancaster, 0, MID),
            (Spider, 0, (108, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        let mut b = Bot::new(ROLE_ANCHOR);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(1));
    }

    #[test]
    fn leak_takes_teammate_nearest_own_tile() {
        // The enemy got past both teammates, nearer our tile than they are.
        let w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (110, 111)),
        ]));
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(1));
    }

    #[test]
    fn team_leak_takes_teammate_nearest_own_tile() {
        // Teammate 2 got past the enemy, nearer their tile than any enemy:
        // without the leak rule the pick would be 2 (nearest the enemy).
        let w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (112, 111)),
            (Spider, 0, (148, 146)),
            (Warbird, 1, (148, 120)),
        ]));
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(1));
    }

    #[test]
    fn otherwise_takes_teammate_nearest_leading_enemy() {
        let w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (115, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(2));
    }

    #[test]
    fn detaches_after_arrival() {
        let mut w = ready(world(&[
            (Warbird, 0, (120, 111)),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        w.players[0].attached_to = Some(1);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, 0), ExecuteResult::Failure);
        assert_eq!(b.bot.input.attach, Some(1), "F7 again lets go");
    }

    #[test]
    fn low_bounty_doesnt_freeze_the_bot() {
        let mut w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        w.ships[Warbird.index()].weapons.attach_bounty = 20;
        w.players[0].ship.bounty = 5;
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(
            run(&w, &mut b, 0),
            ExecuteResult::Success,
            "goes on (prizes up)"
        );
        assert_eq!(b.bot.input.attach, None);
        w.players[0].ship.bounty = 20;
        assert_eq!(run(&w, &mut b, 0), ExecuteResult::Failure);
        assert_eq!(b.bot.input.attach, Some(1));
    }

    #[test]
    fn skips_teammates_who_take_no_turrets() {
        let mut w = ready(world(&[
            (Warbird, 0, MID),
            (Warbird, 0, (108, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        w.ships[Warbird.index()].weapons.turret_limit = 0;
        w.ships[Spider.index()].weapons.turret_limit = 2;
        let mut b = Bot::new(ROLE_ANCHOR);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(2), "the Warbird takes no turrets");
    }

    #[test]
    fn waits_for_full_energy() {
        let mut w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        w.players[0].ship.energy = w.players[0].ship.max_energy / 2;
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(
            run(&w, &mut b, 0),
            ExecuteResult::Success,
            "the rest of the brain runs meanwhile"
        );
        assert_eq!(b.bot.input.attach, None);
    }

    #[test]
    fn skips_teammate_who_is_a_turret() {
        let mut w = ready(world(&[
            (Lancaster, 0, MID),
            (Spider, 0, (108, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        w.players[1].attached_to = Some(2);
        let mut b = Bot::new(ROLE_ANCHOR);
        run(&w, &mut b, 0);
        assert_eq!(
            b.bot.input.attach,
            Some(2),
            "1 rides 2: F7 on 1 would be refused"
        );
    }

    #[test]
    fn between_tries_the_tree_runs() {
        let mut w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        let mut b = Bot::new(ROLE_RUSHER);
        let mut node = AttachNode::default();
        let tick = |w: &World, b: &mut Bot, node: &mut AttachNode| {
            b.bot.input = sim::ship::Input::NONE;
            b.with(w, 0, playing(), |ctx| {
                SortTeamsNode.execute(ctx);
                SetBaseNode.execute(ctx);
                node.execute(ctx)
            })
        };
        assert_eq!(
            tick(&w, &mut b, &mut node),
            ExecuteResult::Failure,
            "F7 pressed"
        );
        w.tick += 1;
        assert_eq!(
            tick(&w, &mut b, &mut node),
            ExecuteResult::Success,
            "refused: carry on"
        );
        assert_eq!(b.bot.input.attach, None);
        w.tick += ATTACH_RETRY;
        assert_eq!(
            tick(&w, &mut b, &mut node),
            ExecuteResult::Failure,
            "tries again"
        );
    }

    #[test]
    fn target_leaves_mid_attach() {
        let mut w = ready(world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]));
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        w.players[0].attached_to = Some(1);
        w.remove_player(1);
        assert_eq!(w.players[0].attached_to, None, "the world lets go");
        w.tick += 100;
        assert_eq!(
            run(&w, &mut b, 0),
            ExecuteResult::Success,
            "nobody left to ride"
        );
        assert_eq!(b.bot.input.attach, None);
    }
}
