//! Doors on a route. Bases such as Redstar's have doors that change every
//! few seconds and are seldom all open at once, so routes are planned with
//! the doors open and each door is waited for when a ship gets to it.
//! (My-Marvin's bases have no doors; this part is ours.)

use super::rays::valid;
use crate::zero::map::{ZMap, FIRST_DOOR};
use crate::zero::math::{normalize, Vector2f};
use sim::map::TileMap;
use sim::settings::ArenaSettings;
use sim::world::World;

/// The gap (tiles) a ship leaves between its nose and a door it waits for.
const STAND_OFF: f32 = 2.0;
/// How far ahead (tiles, on top of the braking distance) doors matter.
const LOOK: f32 = 8.0;
/// Extra path cost (tiles of flying) per tile of a door that is open half
/// the time.
const TILES_PER_SECOND: f32 = 12.0;

/// The map to plan on: doors that can open count as open, doors a fixed
/// `DoorMode` keeps shut stay walls, and bricks (which vanish) are left out.
pub fn planning_map(map: &TileMap, arena: &ArenaSettings) -> TileMap {
    let mut m = map.clone();
    m.doors_closed = if arena.door_mode >= 0 {
        arena.door_mode as u8
    } else {
        0
    };
    m.bricks.clear();
    m
}

/// The extra path cost of a door tile: the time it is expected to keep a
/// ship waiting, as tiles of flying, so a way round is taken when shorter.
pub fn door_cost(map: ZMap, arena: (i16, i16), x: u16, y: u16) -> f32 {
    if !map.is_door(x, y) {
        return 0.0;
    }
    let (mode, delay) = arena;
    // How often each door type is shut in `DoorMode` -1 (`doors::weighted`).
    let shut_for_each_open = match (mode, map.tile_id(x, y) - FIRST_DOOR) {
        (-1, 1 | 5) => 3.0,
        (-1, 2 | 6) => 7.0,
        (-1, 3 | 7) => 15.0,
        (m, _) if m >= 0 => 0.0,
        _ => 1.0,
    };
    f32::from(delay.max(1)) / 100.0 * shut_for_each_open * TILES_PER_SECOND
}

/// What to do about the next door (or brick) on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// Wait here...
    pub at: Vector2f,
    /// ...facing this way.
    pub gate: Vector2f,
}

/// Does a ship at `p` overlap a tile for which `f` holds?
fn touches(p: Vector2f, radius: f32, f: &dyn Fn(u16, u16) -> bool) -> bool {
    let (x0, x1) = ((p.x - radius) as i32, (p.x + radius) as i32);
    let (y0, y1) = ((p.y - radius) as i32, (p.y + radius) as i32);
    (y0..=y1).any(|y| (x0..=x1).any(|x| valid(x as f32, y as f32) && f(x as u16, y as u16)))
}

/// Seconds to cover `distance` from `speed`, speeding up at `thrust` to
/// `max_speed`.
fn travel_time(distance: f32, speed: f32, thrust: f32, max_speed: f32) -> f32 {
    let speed = speed.max(0.0).min(max_speed);
    let thrust = thrust.max(0.1);
    let run_up = (max_speed * max_speed - speed * speed) / (2.0 * thrust);
    if distance <= run_up {
        ((speed * speed + 2.0 * thrust * distance).sqrt() - speed) / thrust
    } else {
        (max_speed - speed) / thrust + (distance - run_up) / max_speed.max(0.1)
    }
}

/// Look along `path` from the ship: `Some` when it should wait for a door
/// that is shut, or that may shut before the ship is through (a ship caught
/// by a closing door is warped out of the base).
pub fn hold(
    world: &World,
    planned: ZMap,
    me: &super::steer::MMe,
    path: impl Iterator<Item = Vector2f>,
) -> Option<Hold> {
    let real = ZMap::new(&world.map);
    let gate = |x: u16, y: u16| {
        !planned.is_solid(x, y, 0xFFFF) && (planned.is_door(x, y) || real.is_solid(x, y, 0xFFFF))
    };
    let shut = |x: u16, y: u16| gate(x, y) && real.is_solid(x, y, 0xFFFF);
    // Already in the doorway: keep going.
    if touches(me.position, me.radius, &gate) {
        return None;
    }
    let speed = me.velocity.length();
    let braking = speed * speed / (2.0 * me.thrust.max(0.1));
    let reach = braking + LOOK;
    // Walk the way ahead in half-tile steps.
    let mut at = me.position;
    let mut gone = 0.0f32;
    let mut start: Option<(f32, Vector2f, bool)> = None;
    let mut back = me.position;
    let mut trail: Vec<(f32, Vector2f)> = vec![(0.0, at)];
    'walk: for to in path {
        loop {
            let left = to - at;
            let d = left.length();
            if d < 0.01 {
                break;
            }
            let step = d.min(0.5);
            at += normalize(left) * step;
            gone += step;
            match &mut start {
                None if touches(at, me.radius, &gate) => {
                    let want = gone - STAND_OFF;
                    if let Some(&(_, p)) = trail.iter().rev().find(|(s, _)| *s <= want) {
                        back = p;
                    } else {
                        back = me.position - normalize(at - me.position) * (-want).max(0.0);
                    }
                    start = Some((gone, at, touches(at, me.radius, &shut)));
                }
                None => trail.push((gone, at)),
                Some((_, _, is_shut)) => {
                    if !touches(at, me.radius, &gate) {
                        break 'walk;
                    }
                    *is_shut |= touches(at, me.radius, &shut);
                }
            }
            if gone > reach && start.is_none() {
                return None;
            }
            if gone > reach + 20.0 {
                break 'walk;
            }
        }
    }
    let (_, gate_at, is_shut) = start?;
    let wait = Some(Hold {
        at: back,
        gate: gate_at,
    });
    if is_shut {
        return wait;
    }
    // Open now. Doors on a timer: is there time to get through?
    if world.arena.door_mode >= 0 {
        return None;
    }
    let delay = f32::from(world.arena.door_delay.max(1)) / 100.0;
    let toward = me.velocity.dot(normalize(gate_at - me.position));
    let need = travel_time(gone + 0.5, toward, me.thrust, me.max_speed);
    let from_rest = travel_time(gone + 0.5 + STAND_OFF, 0.0, me.thrust, me.max_speed);
    let left = delay - world.tick.wrapping_sub(world.doors.last_seed_tick) as f32 / 100.0;
    // Doors too quick to be sure of are simply flown through when open.
    if need > left && from_rest < delay {
        wait
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_doors_stay_walls() {
        let mut arena = ArenaSettings::svs();
        let map = TileMap::empty();
        arena.door_mode = -2;
        assert_eq!(planning_map(&map, &arena).doors_closed, 0);
        arena.door_mode = 5;
        assert_eq!(planning_map(&map, &arena).doors_closed, 5);
    }

    #[test]
    fn rarely_open_doors_cost_more() {
        let mut map = TileMap::empty();
        map.set(10, 10, 162);
        map.set(11, 10, 165);
        map.doors_closed = 0;
        let z = ZMap::new(&map);
        assert_eq!(door_cost(z, (-1, 400), 9, 10), 0.0);
        assert!(door_cost(z, (-1, 400), 11, 10) > door_cost(z, (-1, 400), 10, 10));
        assert_eq!(door_cost(z, (0, 400), 10, 10), 0.0);
    }

    #[test]
    fn travel_time_by_hand() {
        assert!((travel_time(5.0, 0.0, 10.0, 20.0) - 1.0).abs() < 1e-4);
        // 2 s to reach 20 (20 tiles), then 20 tiles at 20.
        assert!((travel_time(40.0, 0.0, 10.0, 20.0) - 3.0).abs() < 1e-4);
    }
}
