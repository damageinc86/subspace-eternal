//! How My-Marvin aims (`Shooter`; read for facts, written here): where to
//! shoot to meet a moving target, whether a shot bounced off walls would
//! meet it, and whether a shot can reach at all.

use super::rays::{floating_ray_box, solid_cast, solid_ray};
use crate::zero::map::{ZMap, SAFE};
use crate::zero::math::{normalize, v2, Vector2f};

/// `CalculateShot`: where a projectile of `speed` (tiles/s) meets the
/// target, `None` when it can't.
pub fn calculate_shot(
    p_shooter: Vector2f,
    p_target: Vector2f,
    v_shooter: Vector2f,
    v_target: Vector2f,
    speed: f32,
) -> Option<Vector2f> {
    let to_target = p_target - p_shooter;
    let v = v_target - v_shooter;
    let a = v.dot(v) as f64 - (speed * speed) as f64;
    let b = 2.0 * v.dot(to_target) as f64;
    let c = to_target.dot(to_target) as f64;
    let disc = b * b - 4.0 * a * c;
    if disc <= 0.0 || a == 0.0 {
        return None;
    }
    let t1 = (-b - disc.sqrt()) / (2.0 * a);
    let t2 = (-b + disc.sqrt()) / (2.0 * a);
    let t = if t1 >= 0.0 && t2 >= 0.0 {
        t1.min(t2)
    } else if t1 >= 0.0 {
        t1
    } else if t2 >= 0.0 {
        t2
    } else {
        return None;
    };
    Some(p_target + v * t as f32)
}

/// The shooter for [`bouncing_shot_hit`].
#[derive(Clone, Copy, Debug)]
pub struct Shooter {
    pub position: Vector2f,
    pub velocity: Vector2f,
    pub heading: Vector2f,
}

/// `BouncingShotHit`: would a shot fired now, bouncing off up to
/// `bounces` walls, pass the target's intercept point?
#[allow(clippy::too_many_arguments)]
pub fn bouncing_shot_hit(
    map: ZMap,
    me: Shooter,
    p_target: Vector2f,
    v_target: Vector2f,
    r_target: f32,
    speed: f32,
    alive_time: f32,
    bounces: u32,
) -> bool {
    const MAX_PADDING: f32 = 4.0;
    let mut traveled = 0.0f32;
    let mut padding = 0.0f32;
    let mut shooter = me.position;
    let proj_velocity = me.heading * speed + me.velocity;
    let proj_travel = proj_velocity.length() * alive_time;
    let mut remaining = proj_travel;
    let mut dir = normalize(proj_velocity);
    for _ in 0..=bounces {
        let total_time = (traveled + p_target.distance(shooter)) / speed;
        let reduced = p_target.distance(shooter) / total_time;
        let Some(solution) = calculate_shot(shooter, p_target, me.velocity, v_target, reduced)
        else {
            return false;
        };
        if !solid_cast(map, shooter, solution).hit && !solid_cast(map, p_target, solution).hit {
            if shooter.distance(solution) >= remaining {
                return false;
            }
            if floating_ray_box(shooter, dir, solution, r_target + padding) {
                return true;
            }
        }
        let wall = solid_ray(map, shooter, dir, remaining);
        if !wall.hit {
            return false;
        }
        dir = v2(dir.x * wall.reflect.x, dir.y * wall.reflect.y);
        shooter = wall.position;
        remaining -= wall.distance;
        traveled += wall.distance;
        padding = (traveled / proj_travel) * MAX_PADDING;
    }
    false
}

/// `CanShoot`: the target point is within the weapon's travel and the
/// shooter isn't on a safe tile.
pub fn can_shoot(
    map: ZMap,
    position: Vector2f,
    target: Vector2f,
    weapon_velocity: Vector2f,
    alive_time: f32,
) -> bool {
    let travel_sq = (weapon_velocity * alive_time).length_sq();
    if position.distance_sq(target) > travel_sq {
        return false;
    }
    let (x, y) = (position.x as i64, position.y as i64);
    if (0..1024).contains(&x) && (0..1024).contains(&y) && map.tile_id(x as u16, y as u16) == SAFE {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    #[test]
    fn still_target_solution_is_target() {
        let s = calculate_shot(
            v2(0.0, 0.0),
            v2(10.0, 0.0),
            v2(0.0, 0.0),
            v2(0.0, 0.0),
            30.0,
        );
        assert_eq!(s, Some(v2(10.0, 0.0)));
    }

    #[test]
    fn leads_moving_target() {
        // Target 10 east moving north at 10/s; bullet 30/s.
        let s = calculate_shot(
            v2(0.0, 0.0),
            v2(10.0, 0.0),
            v2(0.0, 0.0),
            v2(0.0, -10.0),
            30.0,
        )
        .unwrap();
        assert!(s.y < -3.0 && s.y > -4.0, "{s:?}");
    }

    #[test]
    fn no_solution_when_faster() {
        let s = calculate_shot(
            v2(0.0, 0.0),
            v2(10.0, 0.0),
            v2(0.0, 0.0),
            v2(40.0, 0.0),
            30.0,
        );
        assert_eq!(s, None);
    }

    #[test]
    fn can_shoot_range_and_safe() {
        let mut m = TileMap::empty();
        m.set(5, 5, SAFE);
        let z = ZMap::new(&m);
        let v = v2(20.0, 0.0);
        assert!(can_shoot(z, v2(50.0, 50.0), v2(60.0, 50.0), v, 1.0));
        assert!(!can_shoot(z, v2(50.0, 50.0), v2(80.0, 50.0), v, 1.0));
        assert!(!can_shoot(z, v2(5.5, 5.5), v2(6.0, 5.5), v, 1.0));
    }

    #[test]
    fn bounce_finds_wall_shot() {
        // Wall along y = 40; shooter at (50, 50) aimed up-right at 45
        // degrees; target at (70, 50) is met after one bounce.
        let mut m = TileMap::empty();
        for x in 0..200 {
            m.set(x, 40, 1);
        }
        // A block between them so no straight shot.
        for y in 45..=55 {
            m.set(60, y, 1);
        }
        let z = ZMap::new(&m);
        let h = normalize(v2(1.0, -1.0));
        let me = Shooter {
            position: v2(50.5, 50.5),
            velocity: v2(0.0, 0.0),
            heading: h,
        };
        assert!(bouncing_shot_hit(
            z,
            me,
            v2(71.5, 50.5),
            v2(0.0, 0.0),
            0.875,
            40.0,
            3.0,
            10
        ));
        // Aimed away (down-left): never meets it.
        let away = Shooter {
            heading: normalize(v2(-1.0, 1.0)),
            ..me
        };
        assert!(!bouncing_shot_hit(
            z,
            away,
            v2(71.5, 50.5),
            v2(0.0, 0.0),
            0.875,
            40.0,
            3.0,
            10
        ));
    }
}
