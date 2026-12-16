//! Who's where (Marvin `SortBaseTeams`), the base being played (Marvin
//! `DevaSetRegion`, but told by the match), and the ship's toggles
//! (Marvin `DevaToggleStatus`).

use super::{in_center, Shared};
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext, SPECTATOR};
use crate::zero::math::v2;
use sim::ship::flags;

/// Marvin's 800 ms between toggle presses (ticks).
pub const TOGGLE_DELAY: u32 = 80;

/// `SortBaseTeams`.
pub struct SortBaseTeamsNode(pub Shared);
impl BehaviorNode for SortBaseTeamsNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Success;
        };
        let (mut team, mut enemies) = (Vec::new(), Vec::new());
        let (mut team_in, mut enemy_in, mut last) = (false, false, true);
        let players: Vec<_> = ctx.players().filter(|p| p.ship < SPECTATOR).collect();
        for p in players {
            if p.frequency > 1 {
                continue;
            }
            let center = in_center(ctx, p.position);
            let valid = super::rays::valid(p.position.x, p.position.y);
            if p.frequency == me.frequency {
                team.push(p.id);
                if !center && valid {
                    team_in = true;
                }
                if !center && !p.is_respawning() && p.id != me.id {
                    last = false;
                }
            } else {
                enemies.push(p.id);
                if !center && valid {
                    enemy_in = true;
                }
            }
        }
        if team.len() <= 1 {
            last = false;
        }
        let mut s = self.0.borrow_mut();
        s.team = team;
        s.enemies = enemies;
        s.team_in_base = team_in;
        s.enemy_in_base = enemy_in;
        s.last_in_base = last;
        Success
    }
}

/// `DevaSetRegion`: the match tells us the base; our warp-in tile is the
/// team guard point, theirs the enemy guard point.
pub struct SetRegionNode(pub Shared);
impl BehaviorNode for SetRegionNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let tiles = ctx.duel.and_then(|d| d.tiles);
        let mut s = self.0.borrow_mut();
        match (tiles, ctx.self_player()) {
            (Some(t), Some(me)) if me.frequency <= 1 => {
                let c = |(x, y): (i64, i64)| v2(x as f32 + 0.5, y as f32 + 0.5);
                let f = me.frequency as usize;
                s.own_tile = Some(c(t[f]));
                s.enemy_tile = Some(c(t[1 - f]));
            }
            _ => {
                s.own_tile = None;
                s.enemy_tile = None;
            }
        }
        Success
    }
}

/// `DevaToggleStatus` with Devastation's choices: multifire off, X-radar
/// on, stealth and cloak off.
pub struct ToggleStatusNode(pub Shared);
impl BehaviorNode for ToggleStatusNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(p) = ctx.world.players.get(ctx.me as usize) else {
            return Success;
        };
        let sh = &p.ship;
        let has = |f: u8| sh.capability & f != 0;
        let on = |f: u8| sh.status & f != 0;
        if sh.multifire {
            ctx.bot.input.multifire = true;
            return Failure;
        }
        let tick = ctx.tick();
        let wants = [
            (has(flags::XRADAR) && !on(flags::XRADAR), "xradar"),
            (has(flags::STEALTH) && on(flags::STEALTH), "stealth"),
            (has(flags::CLOAK) && on(flags::CLOAK), "cloak"),
        ];
        for (want, key) in wants {
            if !want {
                continue;
            }
            if self.0.borrow_mut().timed(key, tick, TOGGLE_DELAY) {
                let input = &mut ctx.bot.input;
                match key {
                    "xradar" => input.xradar = true,
                    "stealth" => input.stealth = true,
                    _ => input.cloak = true,
                }
                return Failure;
            }
            return Success;
        }
        Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::testkit::*;
    use sim::settings::ShipKind::*;

    #[test]
    fn sorts_teams_and_flags() {
        let w = world(&[
            (Warbird, 0, (512, 512)),
            (Spider, 0, (120, 111)),
            (Warbird, 1, (512, 510)),
        ]);
        let mut b = Bot::new(0);
        b.run(&w, 0, |ctx, s| SortBaseTeamsNode(s).execute(ctx));
        let s = b.state.borrow();
        assert_eq!(s.team, vec![0, 1]);
        assert_eq!(s.enemies, vec![2]);
        assert!(s.team_in_base && !s.enemy_in_base && !s.last_in_base);
    }

    #[test]
    fn last_in_base_when_no_other_mate_out() {
        let w = world(&[(Warbird, 0, (120, 111)), (Spider, 0, (512, 512))]);
        let mut b = Bot::new(0);
        b.run(&w, 0, |ctx, s| SortBaseTeamsNode(s).execute(ctx));
        assert!(b.state.borrow().last_in_base);
        // A team of one is never "last".
        let w = world(&[(Warbird, 0, (120, 111))]);
        let mut b = Bot::new(0);
        b.run(&w, 0, |ctx, s| SortBaseTeamsNode(s).execute(ctx));
        assert!(!b.state.borrow().last_in_base);
    }

    #[test]
    fn xradar_pressed_only_after_marvins_delay() {
        let mut w = world(&[(Warbird, 0, (512, 512))]);
        w.players[0].ship.capability |= flags::XRADAR;
        w.players[0].ship.status &= !flags::XRADAR;
        let mut b = Bot::new(0);
        let mut pressed_at = None;
        for t in 0..100u32 {
            w.tick = t;
            b.bot.input = sim::ship::Input::NONE;
            b.run(&w, 0, |ctx, s| ToggleStatusNode(s).execute(ctx));
            if b.bot.input.xradar && pressed_at.is_none() {
                pressed_at = Some(t);
            }
        }
        assert_eq!(pressed_at, Some(TOGGLE_DELAY + 1));
    }

    #[test]
    fn set_region_from_match() {
        let w = world(&[(Warbird, 1, (512, 512))]);
        let mut b = Bot::new(0);
        b.run(&w, 0, |ctx, s| SetRegionNode(s).execute(ctx));
        let s = b.state.borrow();
        assert_eq!(s.own_tile, Some(v2(148.5, 148.5)));
        assert_eq!(s.enemy_tile, Some(v2(106.5, 111.5)));
    }
}
