//! The danger map (Marvin's influence map, `CastWeaponInfluence`): tiles
//! enemy shots in flight are about to cross. Marks fade over time, faster
//! with more energy.

use super::combat::energy_fraction;
use super::is_anchor;
use super::team::in_middle;
use crate::zero::behavior::ExecuteResult::{self, *};
use crate::zero::behavior::{BehaviorNode, ExecuteContext};
use crate::zero::map::fu16;
use crate::zero::math::{normalize, Vector2f};
use crate::zero::nodes::{weapons, WeaponType};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// How far ahead a shot is followed (seconds).
pub const LOOK_AHEAD_SECONDS: f32 = 3.0;
/// Step along a shot's line (tiles).
const STEP: f32 = 0.5;

/// Marked tiles and how strongly (1 when freshly marked).
#[derive(Clone, Debug, Default)]
pub struct DangerMap {
    cells: HashMap<(u16, u16), f32>,
}

impl DangerMap {
    fn key(p: Vector2f) -> (u16, u16) {
        (fu16(p.x), fu16(p.y))
    }

    /// Mark the tile at `p`.
    pub fn mark(&mut self, p: Vector2f) {
        self.cells.insert(Self::key(p), 1.0);
    }

    /// How strongly the tile at `p` is marked (0: not).
    pub fn value(&self, p: Vector2f) -> f32 {
        self.cells.get(&Self::key(p)).copied().unwrap_or(0.0)
    }

    /// Fade every mark by `dt` seconds times `multiplier`.
    pub fn decay(&mut self, dt: f32, multiplier: f32) {
        let fade = dt * multiplier;
        self.cells.retain(|_, v| {
            *v -= fade;
            *v > 0.0
        });
    }

    /// Mark the tiles each enemy bullet or bomb in flight will cross, up
    /// to [`LOOK_AHEAD_SECONDS`], stopping at walls. Mines lie still: not
    /// marked.
    pub fn cast(&mut self, ctx: &ExecuteContext) {
        let Some(me) = ctx.self_player() else {
            return;
        };
        let map = ctx.zmap();
        let tick = ctx.tick();
        for w in weapons(ctx) {
            if w.frequency == me.frequency || w.alternate {
                continue;
            }
            if !matches!(
                w.kind,
                WeaponType::Bullet
                    | WeaponType::BouncingBullet
                    | WeaponType::Bomb
                    | WeaponType::ProximityBomb
                    | WeaponType::Thor
            ) {
                continue;
            }
            let speed = w.velocity.length();
            if speed <= 0.0 {
                continue;
            }
            let life = (w.end_tick.wrapping_sub(tick) as f32 / 100.0).min(LOOK_AHEAD_SECONDS);
            let dir = normalize(w.velocity);
            let mut p = w.position;
            let mut travelled = 0.0;
            let reach = speed * life;
            while travelled < reach {
                if map.is_solid_v(p, 0xFFFF) {
                    break;
                }
                self.mark(p);
                p = p + dir * STEP;
                travelled += STEP;
            }
        }
    }
}

/// Shared between the node that keeps the map and the anchor's route.
pub type SharedDanger = Rc<RefCell<DangerMap>>;

/// Marvin `CastWeaponInfluence`: anchors out of the middle fade the marks
/// (1-5 times faster with more energy) and mark new shots. Always
/// `Failure`, as Marvin's anchor branch ends, so the tree goes on.
pub struct CastDangerNode(pub SharedDanger);
impl BehaviorNode for CastDangerNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let Some(me) = ctx.self_player() else {
            return Failure;
        };
        if !is_anchor(ctx) || in_middle(ctx, me.position) {
            return Failure;
        }
        let multiplier = (5.0 * energy_fraction(ctx)).max(1.0);
        let mut d = self.0.borrow_mut();
        d.decay(ctx.dt, multiplier);
        d.cast(ctx);
        Failure
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::testkit::*;
    use crate::baseduel::ROLE_ANCHOR;
    use crate::zero::math::v2;
    use sim::settings::ShipKind::*;
    use sim::UNITS_PER_TILE;

    fn bullet(w: &mut sim::world::World, at: (i64, i64), direction: u32) {
        let s = w.ships[Warbird.index()];
        let arena = w.arena.clone();
        let kind = sim::weapon::WeaponKind::Bullet(sim::weapon::BulletWeapon {
            level: 0,
            multi: false,
            link: None,
        });
        let (x, y) = (
            at.0 * UNITS_PER_TILE + UNITS_PER_TILE / 2,
            at.1 * UNITS_PER_TILE + UNITS_PER_TILE / 2,
        );
        w.weapons
            .spawn(1, 1, &s, &arena, x, y, 0, 0, direction, kind);
    }

    #[test]
    fn danger_marks_bullet_line_and_fades() {
        let mut w = world(&[(Lancaster, 0, (140, 111)), (Warbird, 1, (110, 111))]);
        bullet(&mut w, (112, 111), 10); // flying right, toward us
        let mut d = DangerMap::default();
        let mut b = Bot::new(ROLE_ANCHOR);
        b.with(&w, 0, playing(), |ctx| d.cast(ctx));
        assert!(d.value(v2(125.5, 111.5)) > 0.0, "on its line");
        assert_eq!(d.value(v2(125.5, 105.5)), 0.0, "off its line");
        d.decay(1.0, 1.0);
        assert!(d.value(v2(125.5, 111.5)) == 0.0, "faded after a second");
    }

    #[test]
    fn danger_stops_at_walls() {
        let mut w = world(&[(Lancaster, 0, (140, 111)), (Warbird, 1, (110, 111))]);
        bullet(&mut w, (120, 111), 0); // flying up into the wall
        let mut d = DangerMap::default();
        let mut b = Bot::new(ROLE_ANCHOR);
        b.with(&w, 0, playing(), |ctx| d.cast(ctx));
        assert!(d.value(v2(120.5, 110.5)) > 0.0);
        assert_eq!(d.value(v2(120.5, 105.5)), 0.0, "not through the wall");
    }

    #[test]
    fn own_team_shots_are_not_danger() {
        let mut w = world(&[(Lancaster, 0, (140, 111)), (Warbird, 0, (110, 111))]);
        let s = w.ships[Warbird.index()];
        let arena = w.arena.clone();
        let kind = sim::weapon::WeaponKind::Bullet(sim::weapon::BulletWeapon {
            level: 0,
            multi: false,
            link: None,
        });
        w.weapons.spawn(
            1,
            0,
            &s,
            &arena,
            112 * UNITS_PER_TILE,
            111 * UNITS_PER_TILE + 8000,
            0,
            0,
            10,
            kind,
        );
        let mut d = DangerMap::default();
        let mut b = Bot::new(ROLE_ANCHOR);
        b.with(&w, 0, playing(), |ctx| d.cast(ctx));
        assert_eq!(d.value(v2(125.5, 111.5)), 0.0);
    }
}
