//! Greens: picked up on the way, and gone for with a fresh ship and time to
//! spare. Repels, bursts, rockets and bricks come from nowhere else.

use crate::warzone_team::Role;
use crate::warzone_tree::position;
use crate::zero::math::{normalize, v2, Vector2f};
use sim::world::World;
use sim::UNITS_PER_TILE;

/// A detour this far (tiles) while under way...
const NEAR: f32 = 14.0;
/// ...and with a fresh ship and nobody waiting.
const FAR: f32 = 26.0;
/// A ship with this many more prizes than it starts with is fit to go.
const FIT: u16 = 10;
/// Ships that start with fewer greens than this are bare: worth greening up
/// before going back in, to so many. (With the 40 that redstar gives it
/// cost more flags than it won, in four matches of team against team.)
pub const BARE: u16 = 20;
pub const GREENED: u16 = 25;
/// The same green is tried for this long (ticks), then left for a while.
const TRY: u32 = 250;

#[derive(Clone, Copy, Debug, Default)]
pub struct Greener {
    /// The green he is after, since when.
    after: Option<((i64, i64), u32)>,
    /// No more until then.
    rest: Option<u32>,
}

impl Greener {
    /// The green to pick up now, as a position (1/1000 px). `goal`: where he
    /// is going.
    pub fn on_the_way(
        &mut self,
        world: &World,
        me: u16,
        role: Option<Role>,
        green_up: bool,
        goal: Option<(i64, i64)>,
    ) -> Option<(i64, i64)> {
        let p = &world.players[me as usize];
        // Carriers have better things to do, and so has whoever is needed.
        let time = match role {
            Some(Role::Stage(_)) => true,
            _ if green_up => true,
            Some(Role::AssaultMouth(..)) => false,
            Some(Role::Collect(..) | Role::Line(_) | Role::Defend(_) | Role::Reinforce(..)) => {
                false
            }
            _ => return None,
        };
        if p.ship.flags > 0 || p.attached_to.is_some() {
            return None;
        }
        if self
            .rest
            .is_some_and(|t| (t.wrapping_sub(world.tick) as i32) > 0)
        {
            return None;
        }
        let here = position(p);
        let tile = UNITS_PER_TILE as f32;
        let to = goal.map(|(x, y)| normalize(v2(x as f32 / tile, y as f32 / tile) - here));
        let starts = world.ships[p.kind.index()].weapons.initial_bounty;
        let fresh = green_up || time && p.ship.bounty < starts + FIT;
        let reach = if fresh { FAR } else { NEAR };
        let px = |v: Vector2f| ((v.x * 16.0) as i64, (v.y * 16.0) as i64);
        let radius = world.ships[p.kind.index()].radius_pixels();
        let best = world
            .greens
            .list
            .iter()
            .filter(|g| g.remaining_ticks > 200)
            .map(|g| {
                (
                    (g.x, g.y),
                    v2(g.px as f32 / tile + 0.5, g.py as f32 / tile + 0.5),
                )
            })
            .map(|(t, at)| (t, at, at.distance(here)))
            .filter(|&(_, at, d)| {
                d <= reach
                    && (fresh || d < 2.0 || to.is_none_or(|to| to.dot(normalize(at - here)) > 0.45))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .filter(|&(_, at, _)| {
                crate::reach::ship_line_clear(&world.map, px(here), px(at), radius)
            });
        let Some((id, at, _)) = best else {
            self.after = None;
            return None;
        };
        match self.after {
            Some((t, since)) if t == id => {
                if world.tick.wrapping_sub(since) > TRY {
                    self.rest = Some(world.tick.wrapping_add(500));
                    self.after = None;
                    return None;
                }
            }
            _ => self.after = Some((id, world.tick)),
        }
        Some(((at.x * tile) as i64, (at.y * tile) as i64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warzone_nav::testkit::world;
    use sim::settings::ShipKind::*;

    fn green(w: &mut World, x: i64, y: i64) {
        w.greens.list.push(sim::greens::Green {
            x,
            y,
            px: x * UNITS_PER_TILE,
            py: y * UNITS_PER_TILE,
            prize_id: 1,
            remaining_ticks: 5000,
            age_ticks: 0,
        });
    }

    #[test]
    fn greens_on_the_way_are_picked_up() {
        let mut w = world(&[(Warbird, 0, (120, 111))]);
        let at = |x: i64, y: i64| Some((x * UNITS_PER_TILE, y * UNITS_PER_TILE));
        let role = Some(Role::AssaultMouth((144, 111), (148, 146)));
        green(&mut w, 113, 111);
        let mut g = Greener::default();
        assert_eq!(
            g.on_the_way(&w, 0, role, false, at(144, 111)),
            None,
            "behind him"
        );
        green(&mut w, 130, 111);
        assert!(g.on_the_way(&w, 0, role, false, at(144, 111)).is_some());
        // Not with flags, and not for ever.
        w.tick += TRY + 1;
        assert_eq!(g.on_the_way(&w, 0, role, false, at(144, 111)), None);
        w.players[0].ship.flags = 1;
        let mut g = Greener::default();
        assert_eq!(g.on_the_way(&w, 0, role, false, at(144, 111)), None);
    }
}
