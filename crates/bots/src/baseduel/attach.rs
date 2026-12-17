//! Dead bots coming back (Marvin `DevaAttach`): while both teams are in
//! the base, a living bot in the middle attaches to the teammate Marvin's
//! `SetAttachTarget` picks, and presses F7 again as soon as it has
//! arrived, so it is free in the base.

use super::{in_center, route, Shared, State};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext};
use crate::zero::math::{v2, Vector2f};

/// Marvin's `Attach()` waits 100 ms between presses (ticks).
pub const ATTACH_COOLDOWN: u32 = 10;

pub struct AttachNode(pub Shared);
impl BehaviorNode for AttachNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Success;
        };
        let (both_in, cooldown) = {
            let mut s = self.0.borrow_mut();
            s.attach_wanted = false;
            (s.team_in_base && s.enemy_in_base, s.last_attach)
        };
        if me.frequency <= 1 && both_in && in_center(ctx, me.position) && !me.is_respawning() {
            self.0.borrow_mut().attach_wanted = true;
            let Some(target) = attach_target(ctx, &self.0.borrow()) else {
                // Nobody we can attach to: wait in the middle.
                return Failure;
            };
            let tick = ctx.tick();
            // Marvin's `Attach()` fills the energy as it presses F7; the
            // runner does that before the next tick's press (the game
            // refuses F7 below full energy), so wait for it.
            let sh = &ctx.world.players[ctx.me as usize].ship;
            let full = sh.energy >= sh.max_energy;
            if full && cooldown.is_none_or(|t| tick.wrapping_sub(t) >= ATTACH_COOLDOWN) {
                let changed = {
                    let mut s = self.0.borrow_mut();
                    s.last_attach = Some(tick);
                    let changed = s.selected != target || !s.attach_logged;
                    s.selected = target;
                    s.attach_logged = true;
                    changed
                };
                ctx.bot.input.attach = Some(target);
                // One line per choice, not per press.
                if changed {
                    ctx.cache
                        .events
                        .push(format!("player {} attaches to player {target}", me.id));
                }
            }
            return Failure;
        }
        self.0.borrow_mut().attach_logged = false;
        if let Some(parent) = me.attach_parent {
            // Arrived: F7 again lets go.
            ctx.bot.input.attach = Some(parent);
            return Failure;
        }
        Success
    }
}

/// `SetAttachTarget`: measured along the base route, if an enemy has got
/// nearer our tile than any teammate, or a teammate nearer theirs than
/// any enemy, or we're the anchor, the teammate nearest our tile; else
/// the teammate in the base (alive or not) nearest the enemy who is
/// nearest our tile. With no route, the first of our team. Only a
/// teammate who can be attached to counts: alive (or just killed, with
/// lag attaching on), never ourselves (owner, 2026-12-16: anchors tried a
/// dead rusher while the living ones died; bots "attached to" themselves).
/// `None`: nobody to attach to.
pub fn attach_target(ctx: &mut ExecuteContext, s: &State) -> Option<u16> {
    let me = ctx.self_player()?;
    let lag_on = super::lag_attaching(ctx.bb);
    let attachable = |ctx: &ExecuteContext, id: u16| {
        id != me.id
            && ctx.player(id).is_some_and(|p| {
                p.frequency == me.frequency
                    && (!p.is_respawning()
                        || (lag_on
                            && ctx
                                .world
                                .players
                                .get(id as usize)
                                .is_some_and(sim::attach::lag_attachable)))
            })
    };
    let Some(r) = route(ctx) else {
        return s.team.iter().copied().find(|&id| attachable(ctx, id));
    };
    let g = super::graph(ctx);
    let first = r.points[0];
    let team_guard = s.own_tile.unwrap_or(v2(0.0, 0.0));
    let enemy_guard = s.enemy_tile.unwrap_or(v2(0.0, 0.0));
    let in_base = |p: Vector2f| g.regions.is_connected((p.x, p.y), (first.x, first.y));
    // With no candidate Marvin keeps the player selected before.
    let kept = attachable(ctx, s.selected).then_some(s.selected);
    let mut best_team_to_team = (f32::MAX, kept);
    let mut best_team_to_enemy = (f32::MAX, kept);
    let mut best_enemy_to_team = (f32::MAX, v2(0.0, 0.0));
    let mut best_enemy_to_enemy = f32::MAX;
    let players: Vec<_> = ctx
        .players()
        .filter(|p| p.frequency <= 1 && p.ship <= 7)
        .collect();
    for p in &players {
        if !in_base(p.position) {
            continue;
        }
        let to_team = r.path_distance(&g.regions, p.position, team_guard);
        let to_enemy = r.path_distance(&g.regions, p.position, enemy_guard);
        if p.frequency == me.frequency {
            if !attachable(ctx, p.id) {
                continue;
            }
            if to_team < best_team_to_team.0 {
                best_team_to_team = (to_team, Some(p.id));
            }
            if to_enemy < best_team_to_enemy.0 {
                best_team_to_enemy = (to_enemy, Some(p.id));
            }
        } else {
            if to_team < best_enemy_to_team.0 {
                best_enemy_to_team = (to_team, p.position);
            }
            if to_enemy < best_enemy_to_enemy {
                best_enemy_to_enemy = to_enemy;
            }
        }
    }
    let enemy_leak = best_team_to_team.0 > best_enemy_to_team.0;
    let team_leak = best_enemy_to_enemy > best_team_to_enemy.0;
    if team_leak || enemy_leak || super::is_anchor(ctx) {
        return best_team_to_team.1;
    }
    let mut selected = kept;
    let mut closest = f32::MAX;
    for &id in &s.team {
        let Some(p) = ctx.player(id) else {
            continue;
        };
        // Marvin's "lag attaching" (to a teammate just killed), when on
        // (`!lagattach`); as the game allows it (0.7 s after a death).
        if in_base(p.position) && attachable(ctx, id) {
            let d = r.path_distance(&g.regions, p.position, best_enemy_to_team.1);
            if d < closest {
                closest = d;
                selected = Some(id);
            }
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::team::{SetRegionNode, SortBaseTeamsNode};
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use sim::settings::ShipKind::*;
    use sim::world::World;

    const MID: (i64, i64) = (512, 512);

    fn run(w: &World, b: &mut Bot, me: u16) -> ExecuteResult {
        b.bot.input = sim::ship::Input::NONE;
        b.run(w, me, |ctx, s| {
            SortBaseTeamsNode(s.clone()).execute(ctx);
            SetRegionNode(s.clone()).execute(ctx);
            AttachNode(s).execute(ctx)
        })
    }

    #[test]
    fn attaches_when_both_teams_in_base_and_halts() {
        let w = world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, 0), Failure);
        assert_eq!(b.bot.input.attach, Some(1));
        // Within the cooldown: still halted, no press.
        assert_eq!(run(&w, &mut b, 0), Failure);
        assert_eq!(b.bot.input.attach, None);
    }

    #[test]
    fn waits_for_energy_and_asks_for_it() {
        let mut w = world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (148, 140)),
        ]);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 2;
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, 0), Failure);
        assert_eq!(b.bot.input.attach, None);
        assert!(b.state.borrow().attach_wanted);
    }

    #[test]
    fn no_attach_when_enemy_not_in_base() {
        let w = world(&[
            (Warbird, 0, MID),
            (Spider, 0, (120, 111)),
            (Warbird, 1, MID),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, 0), Success);
        assert_eq!(b.bot.input.attach, None);
    }

    #[test]
    fn anchor_takes_teammate_nearest_own_tile() {
        let w = world(&[
            (Lancaster, 0, MID),
            (Spider, 0, (108, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (148, 140)),
        ]);
        let mut b = Bot::new(ROLE_ANCHOR);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(1));
    }

    #[test]
    fn rusher_takes_teammate_nearest_lead_enemy() {
        let w = world(&[
            (Warbird, 0, MID),
            (Spider, 0, (108, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (148, 125)),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(2));
    }

    #[test]
    fn enemy_leak_sends_rusher_home() {
        // An enemy nearer our tile than any teammate.
        let w = world(&[
            (Warbird, 0, MID),
            (Spider, 0, (125, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (110, 111)),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(1));
    }

    #[test]
    fn lag_attach_to_teammate_just_killed_only_when_on() {
        // Teammate 2 (nearest the lead enemy) died 0.3 s ago; 1 is alive.
        let mut w = world(&[
            (Warbird, 0, MID),
            (Spider, 0, (108, 111)),
            (Spider, 0, (140, 111)),
            (Warbird, 1, (148, 125)),
        ]);
        let arena = w.arena;
        w.players[2].kill(&arena);
        w.players[2].explosion_ticks = sim::player::EXPLOSION_TICKS - 30;
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(2), "lag attach (Marvin's default)");
        let mut b = Bot::new(ROLE_RUSHER);
        b.bb.set(crate::baseduel::LAG_KEY, false);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(1), "off: only living teammates");
        // Past the 0.7 s window: no longer attachable, not chosen.
        w.players[2].explosion_ticks = 0;
        let mut b = Bot::new(ROLE_RUSHER);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(1));
    }

    #[test]
    fn anchor_attaches_to_a_living_rusher_not_a_dead_one() {
        // Owner, 2026-12-16: anchors sat in the middle while their last
        // rushers died. The rusher nearest our tile (1) is dead (long past
        // lag attaching); 2, further in, is alive: attach to 2.
        let mut w = world(&[
            (Terrier, 0, MID),
            (Spider, 0, (108, 111)),
            (Spider, 0, (135, 111)),
            (Warbird, 1, (148, 140)),
        ]);
        let arena = w.arena;
        w.players[1].kill(&arena);
        w.players[1].explosion_ticks = 0;
        let mut b = Bot::new(ROLE_ANCHOR);
        run(&w, &mut b, 0);
        assert_eq!(b.bot.input.attach, Some(2));
    }

    #[test]
    fn never_attaches_to_itself() {
        // No teammate alive in the base: no press at all, never ourselves.
        let mut w = world(&[
            (Terrier, 0, MID),
            (Spider, 0, (108, 111)),
            (Warbird, 1, (148, 140)),
        ]);
        let arena = w.arena;
        w.players[1].kill(&arena);
        w.players[1].explosion_ticks = 0;
        for role in [ROLE_ANCHOR, ROLE_RUSHER] {
            let mut b = Bot::new(role);
            b.state.borrow_mut().selected = 0;
            run(&w, &mut b, 0);
            assert_ne!(b.bot.input.attach, Some(0), "role {role}");
        }
    }

    #[test]
    fn detaches_once_attached() {
        let mut w = world(&[(Warbird, 0, (120, 111)), (Spider, 0, (121, 111))]);
        w.players[0].attached_to = Some(1);
        let mut b = Bot::new(ROLE_RUSHER);
        assert_eq!(run(&w, &mut b, 0), Failure);
        assert_eq!(b.bot.input.attach, Some(1));
    }
}
