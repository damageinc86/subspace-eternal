//! Who's where (Marvin `SortBaseTeams`), the base being played (Marvin
//! `DevaSetRegion`, but told by the match), and the ship's toggles
//! (Marvin `DevaToggleStatus`).

use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext, ZPlayer, SPECTATOR};
use crate::zero::math::{v2, Vector2f};
use sim::ship::flags;

/// Blackboard: a living teammate (us included) is in the base.
pub const TEAM_IN_BASE: &str = "bd_team_in_base";
/// A living enemy is in the base.
pub const ENEMY_IN_BASE: &str = "bd_enemy_in_base";
/// No other living teammate is outside the middle (never for a team of
/// one).
pub const LAST_IN_BASE: &str = "bd_last_in_base";
/// Our team's warp-in tile and the enemy's (tile centres; none between
/// rounds).
pub const OWN_TILE: &str = "bd_own_tile";
pub const ENEMY_TILE: &str = "bd_enemy_tile";
/// Ticks between two toggle presses (Marvin waits 800 ms).
pub const STATUS_DELAY: u32 = 80;

/// The middle: team 0's `[Spawn]` centre, else the map's centre.
pub fn middle_point(ctx: &ExecuteContext) -> Vector2f {
    let (x, y) = sim::spawn::spawn_area(&ctx.world.arena, 0).map_or((512, 512), |(x, y, _)| (x, y));
    v2(x as f32 + 0.5, y as f32 + 0.5)
}

/// `p` can reach the middle without warping (Marvin: region-connected to
/// the centre spawn).
pub fn in_middle(ctx: &mut ExecuteContext, p: Vector2f) -> bool {
    let m = middle_point(ctx);
    ctx.regions_connected(p, m)
}

/// Players in the duel (freq 0 or 1, in a ship).
fn duelists(ctx: &ExecuteContext) -> Vec<ZPlayer> {
    ctx.players()
        .filter(|p| p.frequency <= 1 && p.ship < SPECTATOR)
        .collect()
}

/// Our teammates (not us).
pub fn teammates(ctx: &ExecuteContext) -> Vec<ZPlayer> {
    let Some(me) = ctx.self_player() else {
        return Vec::new();
    };
    duelists(ctx)
        .into_iter()
        .filter(|p| p.frequency == me.frequency && p.id != me.id)
        .collect()
}

/// The other team's players.
pub fn enemies(ctx: &ExecuteContext) -> Vec<ZPlayer> {
    let Some(me) = ctx.self_player() else {
        return Vec::new();
    };
    duelists(ctx)
        .into_iter()
        .filter(|p| p.frequency != me.frequency)
        .collect()
}

/// Alive (not exploding or waiting to come back).
pub fn alive(p: &ZPlayer) -> bool {
    p.enter_delay <= 0.0
}

/// Marvin `SortBaseTeams`.
pub struct SortTeamsNode;
impl BehaviorNode for SortTeamsNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Success;
        };
        let team = teammates(ctx);
        let foes = enemies(ctx);
        let outside =
            |ctx: &mut ExecuteContext, p: &ZPlayer| alive(p) && !in_middle(ctx, p.position);
        let me_in = outside(ctx, &me);
        let mates_in = team.iter().filter(|p| outside(ctx, p)).count();
        let enemy_in = foes.iter().any(|p| outside(ctx, p));
        ctx.bb.set(TEAM_IN_BASE, me_in || mates_in > 0);
        ctx.bb.set(ENEMY_IN_BASE, enemy_in);
        ctx.bb.set(LAST_IN_BASE, !team.is_empty() && mates_in == 0);
        Success
    }
}

/// The match tells us the base: our tile and the enemy's.
pub struct SetBaseNode;
impl BehaviorNode for SetBaseNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let tiles = ctx.duel.and_then(|d| d.tiles);
        match (tiles, ctx.self_player()) {
            (Some(t), Some(me)) if me.frequency <= 1 => {
                let c = |(x, y): (i64, i64)| v2(x as f32 + 0.5, y as f32 + 0.5);
                let f = me.frequency as usize;
                ctx.bb.set(OWN_TILE, c(t[f]));
                ctx.bb.set(ENEMY_TILE, c(t[1 - f]));
            }
            _ => {
                ctx.bb.erase(OWN_TILE);
                ctx.bb.erase(ENEMY_TILE);
            }
        }
        Success
    }
}

/// Marvin `DevaToggleStatus` with its Devastation choices: X-radar on when
/// the ship has it; multifire, stealth and cloak off. One press at a
/// time, [`STATUS_DELAY`] ticks apart; `Failure` the tick it presses.
#[derive(Default)]
pub struct StatusNode {
    next: u32,
}
impl BehaviorNode for StatusNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(p) = ctx.world.players.get(ctx.me as usize) else {
            return Success;
        };
        let s = &p.ship;
        let has = |f: u8| s.capability & f != 0;
        let on = |f: u8| s.status & f != 0;
        let want_multi = s.multifire;
        let want_x = has(flags::XRADAR) && !on(flags::XRADAR);
        let want_stealth = has(flags::STEALTH) && on(flags::STEALTH);
        let want_cloak = has(flags::CLOAK) && on(flags::CLOAK);
        if !(want_multi || want_x || want_stealth || want_cloak) {
            return Success;
        }
        if ctx.tick() < self.next {
            return Success;
        }
        self.next = ctx.tick() + STATUS_DELAY;
        let i = &mut ctx.bot.input;
        if want_multi {
            i.multifire = true;
        } else if want_x {
            i.xradar = true;
        } else if want_stealth {
            i.stealth = true;
        } else {
            i.cloak = true;
        }
        Failure
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use crate::zero::behavior::ExecuteResult;
    use crate::zero::math::v2;
    use sim::settings::ShipKind::*;

    const MID: (i64, i64) = (512, 512);
    const IN_BASE: (i64, i64) = (120, 111);

    #[test]
    fn sort_team_and_enemy_in_base() {
        // 0: bot (freq 0, middle); 1: teammate in base; 2: enemy in base;
        // 3: someone on freq 5 in the base (not in the duel).
        let w = world(&[
            (Warbird, 0, MID),
            (Warbird, 0, IN_BASE),
            (Warbird, 1, (130, 111)),
            (Warbird, 5, (140, 111)),
        ]);
        let mut b = Bot::new(ROLE_RUSHER);
        b.with(&w, 0, playing(), |ctx| {
            assert_eq!(SortTeamsNode.execute(ctx), ExecuteResult::Success);
            assert_eq!(ctx.bb.value::<bool>(TEAM_IN_BASE), Some(true));
            assert_eq!(ctx.bb.value::<bool>(ENEMY_IN_BASE), Some(true));
            assert_eq!(
                ctx.bb.value::<bool>(LAST_IN_BASE),
                Some(false),
                "bot is in the middle"
            );
            assert_eq!(teammates(ctx).iter().map(|p| p.id).collect::<Vec<_>>(), [1]);
            assert_eq!(enemies(ctx).iter().map(|p| p.id).collect::<Vec<_>>(), [2]);
        });
    }

    #[test]
    fn last_in_base_when_the_only_teammate_alive_outside_the_middle() {
        let mut w = world(&[
            (Warbird, 0, IN_BASE),
            (Warbird, 0, (125, 111)),
            (Warbird, 1, (140, 111)),
        ]);
        w.players[1].enter_delay = 300; // teammate dead
        let mut b = Bot::new(ROLE_RUSHER);
        b.with(&w, 0, playing(), |ctx| {
            SortTeamsNode.execute(ctx);
            assert_eq!(ctx.bb.value::<bool>(LAST_IN_BASE), Some(true));
        });
    }

    #[test]
    fn last_in_base_false_for_team_of_one() {
        let w = world(&[(Warbird, 0, IN_BASE), (Warbird, 1, (140, 111))]);
        let mut b = Bot::new(ROLE_RUSHER);
        b.with(&w, 0, playing(), |ctx| {
            SortTeamsNode.execute(ctx);
            assert_eq!(ctx.bb.value::<bool>(LAST_IN_BASE), Some(false));
        });
    }

    #[test]
    fn set_base_uses_duel_tiles_per_freq() {
        let w = world(&[(Warbird, 0, MID), (Warbird, 1, MID)]);
        let mut b = Bot::new(ROLE_ANCHOR);
        b.with(&w, 1, playing(), |ctx| {
            assert_eq!(SetBaseNode.execute(ctx), ExecuteResult::Success);
            assert_eq!(ctx.bb.value::<Vector2f>(OWN_TILE), Some(v2(148.5, 148.5)));
            assert_eq!(ctx.bb.value::<Vector2f>(ENEMY_TILE), Some(v2(106.5, 111.5)));
        });
    }

    #[test]
    fn no_base_erases_tiles() {
        let w = world(&[(Warbird, 0, MID)]);
        let mut b = Bot::new(ROLE_ANCHOR);
        b.with(&w, 0, playing(), |ctx| SetBaseNode.execute(ctx));
        b.with(&w, 0, None, |ctx| {
            assert_eq!(SetBaseNode.execute(ctx), ExecuteResult::Success);
            assert!(!ctx.bb.has(OWN_TILE) && !ctx.bb.has(ENEMY_TILE));
        });
    }

    #[test]
    fn in_middle_by_region() {
        let w = world(&[(Warbird, 0, MID)]);
        let mut b = Bot::new(ROLE_ANCHOR);
        b.with(&w, 0, playing(), |ctx| {
            assert!(in_middle(ctx, v2(505.5, 510.5)));
            assert!(!in_middle(ctx, v2(120.5, 111.5)));
        });
    }

    #[test]
    fn status_turns_xradar_on_once() {
        let mut w = world(&[(Spider, 0, MID)]);
        w.players[0].ship.capability |= sim::ship::flags::XRADAR;
        w.players[0].ship.status &= !sim::ship::flags::XRADAR;
        let mut b = Bot::new(ROLE_RUSHER);
        let mut node = StatusNode::default();
        let r = b.with(&w, 0, playing(), |ctx| node.execute(ctx));
        assert_eq!(r, ExecuteResult::Failure, "pressed this tick");
        assert!(b.bot.input.xradar);
        for t in 1..STATUS_DELAY {
            w.tick += 1;
            b.bot.input = sim::ship::Input::NONE;
            b.with(&w, 0, playing(), |ctx| node.execute(ctx));
            assert!(!b.bot.input.xradar, "waits {STATUS_DELAY} ticks (t {t})");
        }
        w.players[0].ship.status |= sim::ship::flags::XRADAR;
        w.tick += 1;
        let r = b.with(&w, 0, playing(), |ctx| node.execute(ctx));
        assert_eq!(r, ExecuteResult::Success, "on: nothing to do");
    }
}
