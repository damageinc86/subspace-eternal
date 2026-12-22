//! Warzone-owned adaptations of Base Duel movement tactics.
use super::steer::MMe;
use crate::zero::math::Vector2f;
use sim::ship::Input;
use sim::world::World;

pub fn afterburner_wanted(
    thrusting: bool,
    energy: f32,
    nearest_enemy: f32,
    anchor_backing: bool,
) -> bool {
    thrusting
        && energy >= AFTERBURNER_ENERGY
        && (nearest_enemy > AFTERBURNER_CLEAR || anchor_backing)
}

pub const AFTERBURNER_ENERGY: f32 = 0.5;
pub const AFTERBURNER_CLEAR: f32 = 40.0;

/// Straight-line distance (tiles) from player `me` to the nearest living
/// enemy duelist (`f32::MAX` with none).
pub fn nearest_enemy(world: &World, me: u16) -> f32 {
    let Some(p) = world.players.get(me as usize) else {
        return f32::MAX;
    };
    world
        .players
        .iter()
        .filter(|q| {
            !q.left && q.in_game && !q.spectating && !q.is_dead() && q.frequency != p.frequency
        })
        .map(|q| {
            ((q.ship.x - p.ship.x) as f32).hypot((q.ship.y - p.ship.y) as f32)
                / sim::UNITS_PER_TILE as f32
        })
        .fold(f32::MAX, f32::min)
}

/// League anchors back off facing the enemy rather than turning round
/// (bdl finals replay, owner 2026-12-16: backwards over half the time
/// they move). When the way to go runs along the line to the enemy
/// (within about 45 degrees, either direction), keys that turn the nose to
/// the enemy and thrust forward or back along the way; `None` when the way
/// runs across that line (a corner), where the path's own steering is
/// kept.
pub fn face_enemy_keys(heading: Vector2f, to_enemy: Vector2f, way: Vector2f) -> Option<Input> {
    if to_enemy.dot(way).abs() < FACE_ENEMY_DOT {
        return None;
    }
    let mut keys = Input::NONE;
    let cross = heading.x * to_enemy.y - heading.y * to_enemy.x;
    if heading.dot(to_enemy) < UNSTICK_ALIGNED {
        if cross < 0.0 {
            keys.left = true;
        } else {
            keys.right = true;
        }
    }
    let along = heading.dot(way);
    if along > TURN_THRUST_DOT {
        keys.forward = true;
    } else if along < -TURN_THRUST_DOT {
        keys.backward = true;
    }
    Some(keys)
}

/// The way must run within about 45 degrees of the enemy's line.
pub const TURN_THRUST_DOT: f32 = 0.35;

pub const FACE_ENEMY_DOT: f32 = 0.7;

/// Lined up closely enough to stop turning (cosine of about 9 degrees).
pub const UNSTICK_ALIGNED: f32 = 0.988;

/// Rushers stay at least this far (tiles) from each other: a bomb's blast
/// (the arena's `BombExplodePixels`), and never under 5 tiles, the gap
/// league rushers keep (bdl finals replay, owner 2026-12-16).
pub const MIN_SPACING: f32 = 5.0;
pub fn spacing(world: &World) -> f32 {
    (world.arena.weapons.bomb_explode_pixels as f32 / 16.0).max(MIN_SPACING)
}

/// Keep rushers apart (owner, 2026-12-16; not in Marvin): bots that detach
/// together otherwise make identical moves and die to one bomb. Each
/// teammate nearer than [`spacing`] pushes us away, harder the nearer it
/// is; two on the same spot part sideways by id.
pub fn keep_apart(world: &World, me: u16, m: &MMe, steer: &mut super::steer::MSteer) {
    let Some(p) = world.players.get(me as usize) else {
        return;
    };
    let gap = spacing(world);
    let mut push = Vector2f::default();
    for q in &world.players {
        if q.id == me || q.left || !q.in_game || q.spectating || q.is_dead() {
            continue;
        }
        if q.frequency != p.frequency || q.attached_to.is_some() {
            continue;
        }
        let at = crate::zero::steering::to_tiles(q.ship.x, q.ship.y);
        let d = m.position.distance(at);
        if d >= gap {
            continue;
        }
        let away = if d > 0.01 {
            crate::zero::math::normalize(m.position - at)
        } else {
            let side = crate::zero::math::perpendicular(m.heading);
            if me < q.id {
                side
            } else {
                side * -1.0
            }
        };
        push += away * ((gap - d) / gap) * m.max_speed;
    }
    steer.delta += push;
}

/// Base Duel anchor spacing formula, using the visible enemy's weapon
/// reach, closing speed and our remaining energy. Warzone has no fixed
/// warp-in endpoints; the navigator supplies safe retreat breadcrumbs.
pub fn anchor_distance(weapon_reach: f32, closing: f32, thrust: f32, energy: f32) -> f32 {
    45.0_f32.max(weapon_reach)
        + closing.max(0.0).powi(2) / (2.0 * thrust.max(0.1))
        + 10.0 * (1.0 - energy.clamp(0.0, 1.0))
}

/// Local combat power combines energy and gun reach of free, living pilots.
pub fn local_strength(world: &World, me: u16, position: Vector2f) -> (f32, f32) {
    let frequency = world.players[me as usize].frequency;
    let mut friendly = 0.0;
    let mut hostile = 0.0;
    for p in &world.players {
        if p.left || !p.in_game || p.spectating || p.is_dead() || p.attached_to.is_some() {
            continue;
        }
        let at = crate::zero::steering::to_tiles(p.ship.x, p.ship.y);
        if at.distance(position) > 80.0 {
            continue;
        }
        let energy = p.ship.energy as f32 / p.ship.max_energy.max(1) as f32;
        let reach = world.ships[p.kind.index()].weapons.bullet_speed as f32 / 160.0
            * world.arena.weapons.bullet_alive_time as f32
            / 100.0;
        let power = energy.clamp(0.0, 1.0) * reach.max(10.0);
        if p.frequency == frequency {
            friendly += power;
        } else {
            hostile += power;
        }
    }
    (friendly, hostile)
}

/// A stronger enemy force warrants more separation; never let local
/// strength completely override weapon reach and braking distance.
pub fn pressure_margin(friendly: f32, hostile: f32) -> f32 {
    1.0 + 0.25 * (hostile - friendly) / (hostile + friendly).max(1.0)
}

pub fn retreat_point(
    map: crate::zero::map::ZMap<'_>,
    me: &MMe,
    enemy: Vector2f,
) -> Option<Vector2f> {
    use crate::zero::math::{normalize, perpendicular};
    let away = normalize(me.position - enemy);
    let side = perpendicular(away);
    [away, normalize(away + side), normalize(away - side)]
        .into_iter()
        .flat_map(|dir| [8.0, 4.0, 2.0].map(|d| me.position + dir * d))
        .find(|&at| {
            at.distance(enemy) > me.position.distance(enemy) + 1.0
                && !super::rays::diameter_hit(map, me.position, at, me.radius)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stronger_enemy_increases_retreat_margin() {
        assert!(pressure_margin(10.0, 100.0) > 1.0);
        assert!(pressure_margin(100.0, 10.0) < 1.0);
        assert_eq!(pressure_margin(0.0, 0.0), 1.0);
    }

    #[test]
    fn anchor_gives_more_space_to_long_guns_and_low_energy() {
        assert!(anchor_distance(80.0, 5.0, 10.0, 0.5) > anchor_distance(20.0, 0.0, 10.0, 1.0));
    }
}
