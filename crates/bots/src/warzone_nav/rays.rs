//! Ray casts as My-Marvin's `RayCaster` does them (read for facts; no
//! licence, so written here): a walk along the tile grid that stops at the
//! first wall (or base edge), with the "bounce" multiplier for the side it
//! met and Marvin's corner fixes.

use crate::zero::map::ZMap;
use crate::zero::math::{normalize, perpendicular, v2, Vector2f};

/// `CastResult`. `reflect` multiplies a direction to bounce it off what
/// was hit ((-1, 1) off a side wall, (1, -1) off a floor or ceiling,
/// (-1, -1) out of a corner).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cast {
    pub hit: bool,
    pub distance: f32,
    pub position: Vector2f,
    pub reflect: Vector2f,
}

/// Marvin's `IsValidPosition` for a tile.
#[inline]
pub fn valid(x: f32, y: f32) -> bool {
    (0.0..1024.0).contains(&x) && (0.0..1024.0).contains(&y)
}

/// Marvin's `Map::IsSolid(u16, u16)`: outside the map is solid.
#[inline]
pub fn solid(map: ZMap, x: i32, y: i32) -> bool {
    if !(0..1024).contains(&x) || !(0..1024).contains(&y) {
        return true;
    }
    map.is_solid(x as u16, y as u16, 0xFFFF)
}

/// `RayCast` with `barrier(x, y)` telling which tiles stop the ray.
pub fn ray_cast(
    map: ZMap,
    barrier: &dyn Fn(u16, u16) -> bool,
    from: Vector2f,
    dir: Vector2f,
    max_length: f32,
) -> Cast {
    let mut result = Cast::default();
    let unit = v2((1.0 / dir.x).abs(), (1.0 / dir.y).abs());
    let mut check = v2(from.x.floor(), from.y.floor());
    let mut cornered = false;
    if from.x == from.x as i32 as f32
        && from.y == from.y as i32 as f32
        && unit.x == unit.y
        && dir.x < 0.0
        && dir.y < 0.0
        && solid(map, check.x as i32 - 1, check.y as i32)
        && solid(map, check.x as i32, check.y as i32 - 1)
    {
        cornered = true;
    }
    let (step_x, mut len_x) = if dir.x < 0.0 {
        (-1.0, (from.x - check.x) * unit.x)
    } else {
        (1.0, (check.x + 1.0 - from.x) * unit.x)
    };
    let (step_y, mut len_y) = if dir.y < 0.0 {
        (-1.0, (from.y - check.y) * unit.y)
    } else {
        (1.0, (check.y + 1.0 - from.y) * unit.y)
    };
    let mut distance = 0.0f32;
    let mut found = false;
    let mut reflect = Vector2f::default();
    while !found && distance < max_length {
        if len_x < len_y {
            check.x += step_x;
            distance = len_x;
            len_x += unit.x;
            reflect = v2(-1.0, 1.0);
        } else {
            check.y += step_y;
            distance = len_y;
            len_y += unit.y;
            reflect = v2(1.0, -1.0);
        }
        if !distance.is_finite() {
            break;
        }
        if valid(check.x, check.y)
            && barrier(check.x as u16, check.y as u16)
            && !(cornered && distance == 0.0)
        {
            found = true;
        }
    }
    if found {
        result.hit = true;
        result.distance = distance;
        result.position = from + dir * distance;
        let p = result.position;
        if p.x == p.x as i32 as f32 && p.y == p.y as i32 as f32 {
            let (x, y) = (p.x as i32, p.y as i32);
            let corner = if (dir.x > 0.0 && dir.y > 0.0) || (dir.x < 0.0 && dir.y < 0.0) {
                solid(map, x - 1, y) && solid(map, x, y - 1)
            } else if dir.x != 0.0 && dir.y != 0.0 {
                solid(map, x - 1, y - 1) && solid(map, x, y)
            } else {
                false
            };
            if corner {
                reflect = v2(-1.0, -1.0);
            }
        }
        result.reflect = reflect;
    }
    result
}

/// `RayCast(RayBarrier::Solid, ...)`.
pub fn solid_ray(map: ZMap, from: Vector2f, dir: Vector2f, max_length: f32) -> Cast {
    ray_cast(
        map,
        &|x, y| map.is_solid(x, y, 0xFFFF),
        from,
        dir,
        max_length,
    )
}

/// `SolidRayCast(from, to)`.
pub fn solid_cast(map: ZMap, from: Vector2f, to: Vector2f) -> Cast {
    let d = to - from;
    solid_ray(map, from, normalize(d), d.length())
}

fn three(
    map: ZMap,
    barrier: &dyn Fn(u16, u16) -> bool,
    from: Vector2f,
    to: Vector2f,
    radius: f32,
) -> (bool, bool, bool) {
    let d = to - from;
    let dir = normalize(d);
    let side = perpendicular(dir);
    let len = d.length();
    // Ignore walls beyond the requested segment.
    let hits = |start| {
        let cast = ray_cast(map, barrier, start, dir, len);
        cast.hit && cast.distance <= len
    };
    (
        hits(from),
        hits(from + side * radius),
        hits(from - side * radius),
    )
}

/// `DiameterRayCastHit`: any of the centre and two side rays hits a wall.
pub fn diameter_hit(map: ZMap, from: Vector2f, to: Vector2f, radius: f32) -> bool {
    let (c, a, b) = three(map, &|x, y| map.is_solid(x, y, 0xFFFF), from, to, radius);
    c || a || b
}

/// `RadiusRayCastHit`: the centre ray hits, or both side rays do.
pub fn radius_hit(map: ZMap, from: Vector2f, to: Vector2f, radius: f32) -> bool {
    let (c, a, b) = three(map, &|x, y| map.is_solid(x, y, 0xFFFF), from, to, radius);
    c || (a && b)
}

/// `RadiusEdgeRayCastHit` with `is_edge` as the barrier.
pub fn radius_edge_hit(
    map: ZMap,
    is_edge: &dyn Fn(u16, u16) -> bool,
    from: Vector2f,
    to: Vector2f,
    radius: f32,
) -> bool {
    let (c, a, b) = three(map, is_edge, from, to, radius);
    c || (a && b)
}

/// `RayBoxIntersect` between corners `lb` and `rt`: the distance along
/// the ray, or `None` when it misses.
pub fn ray_box(origin: Vector2f, dir: Vector2f, lb: Vector2f, rt: Vector2f) -> Option<f32> {
    let r = v2(1.0 / dir.x, 1.0 / dir.y);
    let t1 = (lb.x - origin.x) * r.x;
    let t2 = (rt.x - origin.x) * r.x;
    let t3 = (lb.y - origin.y) * r.y;
    let t4 = (rt.y - origin.y) * r.y;
    let tmin = t1.min(t2).max(t3.min(t4));
    let tmax = t1.max(t2).min(t3.max(t4));
    if tmax < 0.0 || tmin > tmax {
        None
    } else {
        Some(tmin)
    }
}

/// `FloatingRayBoxIntersect`: does the ray pass through the square of
/// half-size `size` round `centre`?
pub fn floating_ray_box(origin: Vector2f, dir: Vector2f, centre: Vector2f, size: f32) -> bool {
    ray_box(
        origin,
        dir,
        centre + v2(-size, size),
        centre + v2(size, -size),
    )
    .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    fn walls(tiles: &[(i64, i64)]) -> TileMap {
        let mut m = TileMap::empty();
        for &(x, y) in tiles {
            m.set(x, y, 1);
        }
        m
    }

    fn column(x: i64) -> Vec<(i64, i64)> {
        (0..30).map(|y| (x, y)).collect()
    }

    #[test]
    fn hits_wall_ahead() {
        let m = walls(&column(15));
        let c = solid_ray(ZMap::new(&m), v2(10.5, 10.5), v2(1.0, 0.0), 20.0);
        assert!(c.hit);
        assert_eq!(c.distance, 4.5);
        assert_eq!(c.position, v2(15.0, 10.5));
        assert_eq!(c.reflect, v2(-1.0, 1.0));
    }

    #[test]
    fn vertical_hit_reflects_y() {
        let m = walls(&(0..30).map(|x| (x, 20)).collect::<Vec<_>>());
        let c = solid_ray(ZMap::new(&m), v2(10.5, 10.5), v2(0.0, 1.0), 20.0);
        assert!(c.hit);
        assert_eq!(c.distance, 9.5);
        assert_eq!(c.reflect, v2(1.0, -1.0));
    }

    #[test]
    fn misses_beyond_range() {
        let m = walls(&column(25));
        let c = solid_ray(ZMap::new(&m), v2(10.5, 10.5), v2(1.0, 0.0), 5.0);
        assert!(!c.hit);
    }

    #[test]
    fn axis_parallel_ray_ends() {
        let m = walls(&[]);
        let c = solid_ray(ZMap::new(&m), v2(10.5, 10.5), v2(0.0, -1.0), 2000.0);
        assert!(!c.hit);
    }

    #[test]
    fn radius_needs_both_sides() {
        // A wall touching only the upper side ray.
        let m = walls(&[(15, 9)]);
        let z = ZMap::new(&m);
        let (from, to) = (v2(10.5, 10.0), v2(20.5, 10.0));
        assert!(diameter_hit(z, from, to, 0.875));
        assert!(!radius_hit(z, from, to, 0.875));
        let m = walls(&column(15));
        assert!(radius_hit(ZMap::new(&m), from, to, 0.875));
    }

    #[test]
    fn floating_box_hit_and_miss() {
        let o = v2(0.0, 0.0);
        assert!(floating_ray_box(o, v2(1.0, 0.0), v2(10.0, 0.5), 1.0));
        assert!(!floating_ray_box(o, v2(1.0, 0.0), v2(10.0, 3.0), 1.0));
        assert!(!floating_ray_box(o, v2(-1.0, 0.0), v2(10.0, 0.0), 1.0));
    }
}
