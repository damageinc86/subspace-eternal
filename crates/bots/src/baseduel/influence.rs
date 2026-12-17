//! My-Marvin's influence map (`InfluenceMap`; read for facts, written
//! here): every enemy shot on screen marks the tiles it will cross, the
//! mark fading along its path and with each bounce; marks round the bot
//! fade every tick, faster with more energy. The anchor reads it to back
//! off before flying into fire.

use super::rays::valid;
use crate::zero::behavior::ExecuteContext;
use crate::zero::map::ZMap;
use crate::zero::math::{normalize, perpendicular, v2, Vector2f};
use crate::zero::nodes::{weapons, WeaponType};
use std::collections::HashMap;

/// `RayWidth`: how many tiles wide a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    One,
    Three,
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

    #[cfg(test)]
    pub fn set_for_test(&mut self, p: Vector2f, value: f32) {
        self.set(p.x, p.y, value);
    }

    fn set(&mut self, x: f32, y: f32, value: f32) {
        if !valid(x, y) {
            return;
        }
        let v = if value > MAXIMUM { MAXIMUM } else { value };
        self.tiles.insert((x as u16, y as u16), v);
    }

    /// `Decay` round `position`.
    pub fn decay(&mut self, position: Vector2f, max_speed: f32, dt: f32, multiplier: f32) {
        let distance = (MAXIMUM * max_speed) / multiplier + 5.0;
        // Marvin steps whole tiles from the (fractional) corner.
        let (x0, y0) = (position.x - distance, position.y - distance);
        let n = (2.0 * distance) as i32;
        let fade = dt * multiplier;
        self.tiles.retain(|&(x, y), v| {
            let (fx, fy) = (x as f32, y as f32);
            let in_x = fx >= x0.floor() && fx <= (x0 + n as f32).floor();
            let in_y = fy >= y0.floor() && fy <= (y0 + n as f32).floor();
            if in_x && in_y {
                *v -= fade;
                if *v < 0.0 {
                    *v = 0.0;
                }
            }
            // Keep zeros out of the map (they read as 0 anyway).
            *v > 0.0 || v.is_nan()
        });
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
            Width::Three => 2,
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

    /// `CastWeapons`: every enemy weapon on screen.
    pub fn cast_weapons(&mut self, ctx: &ExecuteContext) {
        let Some(me) = ctx.self_player() else {
            return;
        };
        let map = ctx.zmap();
        let half = v2(1920.0 / 2.0 / 16.0, 1080.0 / 2.0 / 16.0);
        let (lo, hi) = (me.position - half, me.position + half);
        let tick = ctx.tick();
        let a = &ctx.world.arena.weapons;
        let bullet_level = a.bullet_damage_level as u32;
        let bullet_up = a.bullet_damage_upgrade as u32;
        let bomb_damage = (a.bomb_damage_level as u32 / 1000) as f32;
        let burst_damage = (a.burst_damage_level as u32 / 1000) as f32;
        let prox = a.proximity_distance as i32;
        for w in weapons(ctx) {
            let p = w.position;
            if !(p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y) {
                continue;
            }
            if map.is_solid_v(p, 0xFFFF) {
                continue;
            }
            let owner_freq = ctx
                .world
                .players
                .get(w.player_id as usize)
                .filter(|o| !o.left)
                .map(|o| o.frequency);
            match owner_freq {
                Some(f) if f != me.frequency => {}
                _ => continue,
            }
            if matches!(w.kind, WeaponType::Decoy | WeaponType::Repel) {
                continue;
            }
            let prox_width = |level: u8| match prox + level as i32 {
                2..=5 => Width::Five,
                6 | 7 => Width::Seven,
                _ => Width::One,
            };
            let bullet_damage = ((bullet_level + bullet_up * w.level as u32) / 1000) as f32;
            let mut bounces: i64 = 100_000;
            let mut width = Width::One;
            let mut collide = true;
            let damage = match w.kind {
                WeaponType::Bomb => {
                    bounces = w.bounces_remaining as i64;
                    bomb_damage
                }
                WeaponType::ProximityBomb => {
                    bounces = w.bounces_remaining as i64;
                    width = prox_width(w.level);
                    bomb_damage
                }
                WeaponType::Thor => {
                    collide = false;
                    width = prox_width(w.level);
                    bomb_damage
                }
                WeaponType::Burst => burst_damage,
                WeaponType::BouncingBullet => bullet_damage,
                WeaponType::Bullet => {
                    bounces = 0;
                    bullet_damage
                }
                _ => 0.0,
            };
            let remaining = w.end_tick.wrapping_sub(tick) as f32 / 100.0;
            let mut length = (w.velocity * remaining).length();
            let mut value = damage / bomb_damage;
            let mut position = p;
            let mut dir = normalize(w.velocity);
            loop {
                let r = self.cast(map, position, dir, length, width, value, collide);
                bounces -= 1;
                position = r.position;
                dir = v2(dir.x * r.reflect.x, dir.y * r.reflect.y);
                value *= (length - r.distance) / length;
                length -= r.distance;
                if !(r.hit && bounces >= 0) {
                    break;
                }
            }
        }
    }
}

impl Influence {
    /// Marvin's switched-off `CastPlayer`, completed (owner, 2026-12-16):
    /// each enemy ship on screen marks the tiles ahead of it, 10 tiles
    /// plus three quarters of its speed (more when flying the way it
    /// faces), three wide, stopping at walls, as strong as its energy is
    /// full.
    pub fn cast_players(&mut self, ctx: &ExecuteContext) {
        let Some(me) = ctx.self_player() else {
            return;
        };
        let map = ctx.zmap();
        let half = v2(1920.0 / 2.0 / 16.0, 1080.0 / 2.0 / 16.0);
        let (lo, hi) = (me.position - half, me.position + half);
        let players: Vec<_> = ctx.players().collect();
        for p in players {
            if p.frequency == me.frequency || p.ship > 7 || p.is_respawning() {
                continue;
            }
            let at = p.position;
            if !(at.x >= lo.x && at.x <= hi.x && at.y >= lo.y && at.y <= hi.y) {
                continue;
            }
            if !valid(at.x, at.y) || map.is_solid_v(at, 0xFFFF) {
                continue;
            }
            let speed = p.velocity.length();
            let heading = p.heading();
            let dir = if speed > 0.0 {
                normalize(p.velocity)
            } else {
                heading
            };
            let rotation_offset = (normalize(p.velocity) + heading).length();
            let length = speed * rotation_offset * 0.75 + 10.0;
            let sh = &ctx.world.players[p.id as usize].ship;
            let value = sh.energy as f32 / sh.max_energy.max(1) as f32;
            self.cast(map, at, dir, length, Width::Three, value, true);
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
    let time = speed.abs() / thrust;
    let braking = (speed / 2.0) * time;
    let mut i = 0.0f32;
    while i <= braking {
        let check = position + dir * i;
        if super::rays::solid(map, check.x as i32, check.y as i32) {
            break;
        }
        if inf.value(check) > 0.0 {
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
    fn line_marks_fade_along_path() {
        let m = TileMap::empty();
        let mut inf = Influence::default();
        let r = inf.cast(
            ZMap::new(&m),
            v2(10.5, 10.5),
            v2(1.0, 0.0),
            10.0,
            Width::One,
            1.0,
            true,
        );
        assert!(!r.hit);
        let near = inf.value(v2(11.5, 10.5));
        let far = inf.value(v2(19.5, 10.5));
        assert!(near > far && far > 0.0, "{near} {far}");
        assert_eq!(inf.value(v2(11.5, 11.5)), 0.0);
    }

    #[test]
    fn wide_marks_and_wall_stop() {
        let mut m = TileMap::empty();
        for y in 0..30 {
            m.set(15, y, 1);
        }
        let mut inf = Influence::default();
        let r = inf.cast(
            ZMap::new(&m),
            v2(10.5, 10.5),
            v2(1.0, 0.0),
            10.0,
            Width::Five,
            1.0,
            true,
        );
        assert!(r.hit);
        assert_eq!(r.distance, 4.5);
        assert_eq!(r.reflect, v2(-1.0, 1.0));
        assert!(inf.value(v2(12.5, 12.5)) > 0.0);
        assert_eq!(inf.value(v2(12.5, 13.5)), 0.0);
        assert_eq!(inf.value(v2(16.5, 10.5)), 0.0);
    }

    #[test]
    fn decay_clears_near_only() {
        let mut inf = Influence::default();
        inf.set(10.0, 10.0, 0.5);
        inf.set(200.0, 200.0, 0.5);
        inf.decay(v2(10.5, 10.5), 10.0, 0.1, 5.0);
        assert_eq!(inf.value(v2(10.5, 10.5)), 0.0);
        assert_eq!(inf.value(v2(200.5, 200.5)), 0.5);
    }

    #[test]
    fn avoid_sees_marks_ahead_only() {
        let m = TileMap::empty();
        let mut inf = Influence::default();
        inf.set(15.0, 10.0, 0.5);
        let z = ZMap::new(&m);
        // 10 tiles/s, thrust 10: brakes in 5 tiles.
        assert!(avoid(z, &inf, v2(10.5, 10.5), v2(10.0, 0.0), 10.0));
        assert!(!avoid(z, &inf, v2(10.5, 10.5), v2(-10.0, 0.0), 10.0));
        assert!(!avoid(z, &inf, v2(10.5, 10.5), v2(4.0, 0.0), 10.0));
    }
}
