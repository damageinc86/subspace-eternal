//! Warzone-owned adaptation of Marvin's sparse weapon influence map.
//! Rebuilt on a bounded cadence; no synchronous path searches.
use super::rays::valid;
use crate::zero::map::ZMap;
use crate::zero::math::{normalize, perpendicular, v2, Vector2f};
use sim::weapon::WeaponKind;
use sim::world::World;
use std::collections::HashMap;

/// `RayWidth`: how many tiles wide a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    One,
    Five,
    Seven,
}

#[derive(Clone, Copy, Debug, Default)]
struct Hit {
    hit: bool,
    distance: f32,
    position: Vector2f,
    reflect: Vector2f,
}

/// The map (sparse: only marked tiles are kept).
#[derive(Clone, Debug, Default)]
pub struct Influence {
    tiles: HashMap<(u16, u16), f32>,
}

/// `maximum_value_`.
const MAXIMUM: f32 = 1.0;

impl Influence {
    pub fn value(&self, p: Vector2f) -> f32 {
        if !valid(p.x, p.y) {
            return 0.0;
        }
        self.tiles
            .get(&(p.x as u16, p.y as u16))
            .copied()
            .unwrap_or(0.0)
    }

    fn set(&mut self, x: f32, y: f32, value: f32) {
        if !valid(x, y) {
            return;
        }
        let v = if value > MAXIMUM { MAXIMUM } else { value };
        let old = self.tiles.entry((x as u16, y as u16)).or_default();
        *old = old.max(v);
    }

    /// `CastInfluence`.
    #[allow(clippy::too_many_arguments)]
    fn cast(
        &mut self,
        map: ZMap,
        from: Vector2f,
        dir: Vector2f,
        max_length: f32,
        width: Width,
        value: f32,
        collide: bool,
    ) -> Hit {
        let mut result = Hit::default();
        let unit = v2((1.0 / dir.x).abs(), (1.0 / dir.y).abs());
        let mut check = v2(from.x.floor(), from.y.floor());
        let s = |x: f32, y: f32| super::rays::solid(map, x as i32, y as i32);
        let cornered = from.x == from.x as i32 as f32
            && from.y == from.y as i32 as f32
            && unit.x == unit.y
            && dir.x < 0.0
            && dir.y < 0.0
            && s(check.x - 1.0, check.y)
            && s(check.x, check.y - 1.0);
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
        let side_count: i32 = match width {
            Width::One => 0,
            Width::Five => 3,
            Width::Seven => 4,
        };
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
            if !valid(check.x, check.y) {
                return result;
            }
            if collide && s(check.x, check.y) {
                if !(cornered && distance == 0.0) {
                    found = true;
                }
            } else {
                let side = perpendicular(dir);
                let v = value * (max_length - distance) / max_length;
                self.set(check.x, check.y, v);
                for i in 1..side_count {
                    let a = check + side * i as f32;
                    let b = check - side * i as f32;
                    if !s(a.x, a.y) {
                        self.set(a.x, a.y, v);
                    }
                    if !s(b.x, b.y) {
                        self.set(b.x, b.y, v);
                    }
                }
            }
        }
        if found {
            result.hit = true;
            result.distance = distance;
            result.position = from + dir * distance;
            let p = result.position;
            if p.x == p.x as i32 as f32 && p.y == p.y as i32 as f32 {
                let corner = if (dir.x > 0.0 && dir.y > 0.0) || (dir.x < 0.0 && dir.y < 0.0) {
                    s(p.x - 1.0, p.y) && s(p.x, p.y - 1.0)
                } else if dir.x != 0.0 && dir.y != 0.0 {
                    s(p.x - 1.0, p.y - 1.0) && s(p.x, p.y)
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

    pub fn refresh(&mut self, world: &World, id: u16, position: Vector2f) {
        self.tiles.clear();
        let frequency = world.players[id as usize].frequency;
        let map = ZMap::new(&world.map);
        let mut count = 0;
        for w in &world.weapons.list {
            if w.frequency == frequency || w.harmless || w.remaining_ticks == 0 {
                continue;
            }
            let at = crate::zero::steering::to_tiles(w.x, w.y);
            if at.distance_sq(position) > 80.0 * 80.0 {
                continue;
            }
            let (width, bounces, collide, mut value) = match w.kind {
                WeaponKind::Repel | WeaponKind::Decoy { .. } => continue,
                WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) if b.mine => {
                    for dx in -2..=2 {
                        for dy in -2..=2 {
                            self.set(at.x + dx as f32, at.y + dy as f32, 1.0);
                        }
                    }
                    continue;
                }
                WeaponKind::Bomb(b) => (Width::Five, b.remaining_bounces.min(2), true, 1.0),
                WeaponKind::ProximityBomb(b) => {
                    (Width::Seven, b.remaining_bounces.min(2), true, 1.0)
                }
                WeaponKind::Thor(_) => (Width::Seven, 0, false, 1.0),
                WeaponKind::BouncingBullet(_) | WeaponKind::Burst { .. } => {
                    (Width::One, 2, true, 0.5)
                }
                _ => (Width::One, 0, true, 0.35),
            };
            let velocity = crate::zero::steering::to_tiles(w.vx, w.vy);
            let mut length = (velocity.length() * w.remaining_ticks as f32).min(96.0);
            if length < 0.1 {
                continue;
            }
            if count >= 64 {
                break;
            }
            count += 1;
            let mut from = at;
            let mut dir = normalize(velocity);
            for _ in 0..=bounces {
                let hit = self.cast(map, from, dir, length, width, value, collide);
                if !hit.hit || hit.distance >= length {
                    break;
                }
                value *= (length - hit.distance) / length;
                length -= hit.distance;
                dir = v2(dir.x * hit.reflect.x, dir.y * hit.reflect.y);
                from = hit.position + dir * 0.01;
                if length <= 0.1 {
                    break;
                }
            }
        }
    }
}
/// `AnchorBasePathNode::AvoidInfluence`: a mark on the bot's line of
/// travel within its braking distance (stopping at a wall).
pub fn avoid(
    map: ZMap,
    inf: &Influence,
    position: Vector2f,
    velocity: Vector2f,
    thrust: f32,
) -> bool {
    let speed = velocity.length();
    let dir = normalize(velocity);
    let time = speed.abs() / thrust.max(0.1);
    let braking = (speed / 2.0) * time;
    let mut i = 0.0f32;
    while i <= braking.clamp(2.0, 32.0) {
        let check = position + dir * i;
        if super::rays::solid(map, check.x as i32, check.y as i32) {
            break;
        }
        if inf.value(check) >= 0.15 {
            return true;
        }
        i += 1.0;
    }
    false
}


#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    #[test]
    fn overlapping_shots_keep_strongest_influence() {
        let mut inf = Influence::default();
        inf.set(10.0, 10.0, 0.8);
        inf.set(10.0, 10.0, 0.2);
        assert_eq!(inf.value(v2(10.5, 10.5)), 0.8);
    }

    #[test]
    fn weapon_influence_detected_on_braking_path() {
        let map = TileMap::empty();
        let mut inf = Influence::default();
        inf.set(15.0, 10.0, 0.5);
        let z = ZMap::new(&map);
        assert!(avoid(z, &inf, v2(10.5, 10.5), v2(10.0, 0.0), 10.0));
        assert!(!avoid(z, &inf, v2(10.5, 10.5), v2(-10.0, 0.0), 10.0));
    }
}
