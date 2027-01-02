//! Fire control (owner, 2026-12-23: "calculating efficient bombing angles
//! for approaching players", "ability to land shots and take appropriate
//! shots"). A shot is flown ahead from the gun, bounces and all, against
//! where each enemy is expected to be when it gets there; what it should do
//! to him is weighed against the energy it costs us.

use crate::maths::round;
use crate::warzone_nav::rays;
use crate::warzone_sense::{Picture, Track};
use crate::warzone_tree::{alive, position};
use crate::zero::map::ZMap;
use crate::zero::math::{v2, Vector2f};
use sim::ship::{flags, Ship};
use sim::weapon::{
    fly, BombWeapon, BulletWeapon, Flight, Weapon, WeaponKind, Weapons, WEAPON_RADIUS,
};
use sim::world::World;
use sim::{UNITS_PER_PIXEL, UNITS_PER_TILE};

/// Enemies further than this (tiles) are not aimed at.
const RANGE: f32 = 75.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gun {
    Bullet,
    Bomb,
    Thor,
}

/// An enemy as a target.
struct Mark<'a> {
    track: &'a Track,
    /// Half his box (units).
    radius: i64,
    energy: f32,
    /// How fast he can get out of the way (units a tick, each tick).
    thrust: f32,
    carrier: bool,
}

/// A shot worth firing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub gun: Gun,
    /// The facing to fire at (0-39).
    pub direction: u32,
    /// What it is worth; above 0 it should be fired.
    pub score: f32,
}

/// The weapon the ship would fire now, and its cost (energy units).
pub fn loaded(world: &World, id: u16, gun: Gun) -> Option<(WeaponKind, i64)> {
    let p = &world.players[id as usize];
    let sh = &p.ship;
    let w = &world.ships[p.kind.index()].weapons;
    let f = &world.arena.flags;
    let flagger = sh.flags > 0;
    let up = |on: bool| u8::from(flagger && on);
    let cost = |c: i64| {
        if flagger {
            c * f.flagger_fire_cost_percent as i64 / 1000
        } else {
            c
        }
    };
    match gun {
        Gun::Bullet => {
            if sh.guns == 0 {
                return None;
            }
            let multi = sh.multifire && sh.capability & flags::MULTIFIRE != 0;
            let b = BulletWeapon {
                level: (sh.guns - 1 + up(f.flagger_gun_upgrade)).min(3),
                multi,
                link: None,
            };
            let each = if multi {
                w.multi_fire_energy
            } else {
                w.bullet_fire_energy
            } as i64;
            let kind = if sh.capability & flags::BOUNCING_BULLETS != 0 {
                WeaponKind::BouncingBullet(b)
            } else {
                WeaponKind::Bullet(b)
            };
            Some((kind, cost(each * sh.guns as i64) * 1000))
        }
        Gun::Bomb => {
            if sh.bombs == 0 {
                return None;
            }
            let level = (sh.bombs - 1 + up(f.flagger_bomb_upgrade)).min(3);
            let b = BombWeapon::new(level, false, w.emp_bomb, w.bomb_bounce_count as u32);
            let kind = if sh.capability & flags::PROXIMITY != 0 {
                WeaponKind::ProximityBomb(b)
            } else {
                WeaponKind::Bomb(b)
            };
            let c = w.bomb_fire_energy as i64 + w.bomb_fire_energy_upgrade as i64 * level as i64;
            Some((kind, cost(c) * 1000))
        }
        Gun::Thor => {
            (sh.thors > 0).then_some((WeaponKind::Thor(BombWeapon::new(0, false, false, 0)), 0))
        }
    }
}

fn ready(sh: &Ship, gun: Gun) -> bool {
    match gun {
        Gun::Bullet => sh.bullet_cooldown == 0,
        Gun::Bomb | Gun::Thor => sh.bomb_cooldown == 0,
    }
}

/// How much energy matters to us now: little when full (it would only be
/// wasted), a lot when low.
fn thrift(energy: f32) -> f32 {
    match energy {
        e if e >= 0.95 => 0.10,
        e if e >= 0.75 => 0.30,
        e if e >= 0.50 => 0.60,
        e if e >= 0.30 => 1.20,
        _ => 3.0,
    }
}

/// Everything about our own ship that aiming needs.
pub struct Aimer<'a> {
    world: &'a World,
    id: u16,
    marks: Vec<Mark<'a>>,
}

impl<'a> Aimer<'a> {
    pub fn new(world: &'a World, picture: &'a Picture, id: u16) -> Self {
        let me = &world.players[id as usize];
        let here = position(me);
        let marks = world
            .players
            .iter()
            .filter(|q| {
                alive(q)
                    && q.frequency != me.frequency
                    && picture.sight.sees(me.frequency, q.id)
                    && !q.ship.safe
                    && position(q).distance(here) <= RANGE
            })
            .filter_map(|q| {
                let s = &world.ships[q.kind.index()];
                Some(Mark {
                    track: picture.tracks.get(&q.id)?,
                    radius: s.radius_pixels() * UNITS_PER_PIXEL,
                    energy: q.ship.energy.max(1) as f32,
                    thrust: if q.attached_to.is_some() {
                        0.0
                    } else {
                        q.ship.thrust as f32
                    },
                    carrier: q.ship.flags > 0,
                })
            })
            .collect();
        Self { world, id, marks }
    }

    pub fn anyone(&self) -> bool {
        !self.marks.is_empty()
    }

    /// The worth of firing `gun` at `direction` after `wait` ticks.
    pub fn score(&self, gun: Gun, direction: u32, wait: u32) -> f32 {
        self.weigh(gun, direction, wait, true)
    }

    /// As `score`; not `exact`: from wall to wall in one go, a fraction of
    /// the work and nearly always the same answer.
    fn weigh(&self, gun: Gun, direction: u32, wait: u32, exact: bool) -> f32 {
        let world = self.world;
        let me = &world.players[self.id as usize];
        let Some((kind, cost)) = loaded(world, self.id, gun) else {
            return f32::MIN;
        };
        let energy = me.ship.energy as i64;
        if energy <= cost {
            return f32::MIN;
        }
        let settings = &world.ships[me.kind.index()];
        let (mut vx, mut vy) = (me.ship.vx, me.ship.vy);
        // Coasting while we turn (walls aside: turns are short).
        let mut from = (me.ship.x + vx * wait as i64, me.ship.y + vy * wait as i64);
        if wait > 0
            && world
                .map
                .is_solid(from.0 / UNITS_PER_TILE, from.1 / UNITS_PER_TILE)
        {
            from = (me.ship.x, me.ship.y);
        }
        if gun == Gun::Bomb {
            // The bomb's kick comes first.
            let (kx, ky) = sim::trig::scaled(direction, settings.weapons.bomb_thrust as i64);
            vx -= kx;
            vy -= ky;
        }
        let mut shots = Weapons::default();
        shots.spawn(
            self.id,
            me.frequency,
            settings,
            &world.arena,
            from.0 / UNITS_PER_PIXEL * UNITS_PER_PIXEL,
            from.1 / UNITS_PER_PIXEL * UNITS_PER_PIXEL,
            vx,
            vy,
            direction,
            kind,
        );
        let gravity = if world.arena.weapons.gravity_bombs {
            settings.weapons.gravity
        } else {
            0
        };
        let mut worth = 0.0f32;
        for shot in &mut shots.list {
            worth += if exact {
                self.flight(shot, wait, gravity, from)
            } else {
                self.rough(shot, wait, from)
            };
        }
        let share = energy as f32 / me.ship.max_energy.max(1) as f32;
        let left = (energy - cost) as f32 / me.ship.max_energy.max(1) as f32;
        let mut price = cost as f32 / me.ship.max_energy.max(1) as f32 * thrift(share);
        if left < 0.12 {
            // Next to nothing left: only for a kill.
            price += 0.5;
        }
        worth - price
    }

    fn reach(&self, kind: &WeaponKind) -> i64 {
        let w = self.world;
        w.weapons.sensor_reach(kind, &w.arena)
    }

    /// Damage, blast (pixels) and fuse reach (units) of a shot.
    fn charge(&self, kind: &WeaponKind) -> Option<(i64, i64, i64)> {
        let a = &self.world.arena.weapons;
        let bomb = a.bomb_damage_level as i64;
        let pixels = a.bomb_explode_pixels as i64;
        let thor = 4 + i64::from(self.world.as_original());
        Some(match kind {
            WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) => (
                a.bullet_damage_level as i64 + a.bullet_damage_upgrade as i64 * b.level as i64,
                0,
                0,
            ),
            WeaponKind::Bomb(b) => (bomb, pixels * (1 + b.level as i64), 0),
            WeaponKind::ProximityBomb(b) => {
                (bomb, pixels * (1 + b.level as i64), self.reach(kind).max(0))
            }
            WeaponKind::Thor(_) => (bomb, pixels * thor, self.reach(kind).max(0)),
            _ => return None,
        })
    }

    /// Is anybody struck by a shot at `at` (units), `t` ticks from now?
    fn strikes(&self, at: (i64, i64), t: u32, fuse: i64) -> bool {
        self.marks.iter().any(|m| {
            let (dx, dy) = offset(at, m.track.after(t));
            let half = m.radius + WEAPON_RADIUS + fuse;
            dx < half && dy < half
        })
    }

    /// What a shot going off at `at` does, `flown` ticks after firing.
    fn effect(
        &self,
        at: (i64, i64),
        (damage, blast, fuse): (i64, i64, i64),
        flown: u32,
        wait: u32,
        from: (i64, i64),
    ) -> f32 {
        // Too near ourselves?
        if blast > 0 {
            let me = &self.world.players[self.id as usize].ship;
            let x = from.0 + me.vx * flown as i64;
            let y = from.1 + me.vy * flown as i64;
            if round(x - at.0, y - at.1) / UNITS_PER_PIXEL < blast {
                return -0.6;
            }
        }
        let mut worth = 0.0;
        for m in &self.marks {
            let (dx, dy) = offset(at, m.track.after(flown + wait));
            let d = dx.max(dy);
            let (hurt, wide) = if blast > 0 {
                // (Blasts are round, fuses square.)
                let d = round(dx, dy);
                // With a fuse it goes on until it is nearest.
                let near = if fuse > 0 { (d - fuse).max(0) } else { d } / UNITS_PER_PIXEL;
                if near >= blast {
                    continue;
                }
                (
                    (blast - near) * (damage / blast),
                    (blast * UNITS_PER_PIXEL + fuse) as f32 * 0.6,
                )
            } else if d < m.radius + WEAPON_RADIUS {
                (damage, (m.radius + WEAPON_RADIUS) as f32)
            } else {
                continue;
            };
            worth += self.value(m, hurt as f32, wide, flown + wait);
        }
        worth
    }

    /// What one shot in the air does to anybody.
    fn flight(&self, shot: &mut Weapon, wait: u32, gravity: i16, from: (i64, i64)) -> f32 {
        let Some(charge) = self.charge(&shot.kind) else {
            return 0.0;
        };
        for t in 1..shot.remaining_ticks {
            let how = fly(&self.world.map, shot, gravity);
            let at = (shot.x, shot.y);
            match how {
                Flight::Gone => return 0.0,
                Flight::Wall if charge.1 == 0 => return 0.0,
                Flight::Wall => return self.effect(at, charge, t, wait, from),
                // Every other tick is enough: a ship's box is wide.
                Flight::Flying if t % 2 == 0 && self.strikes(at, t + wait, charge.2) => {
                    return self.effect(at, charge, t, wait, from);
                }
                Flight::Flying => {}
            }
        }
        0.0
    }

    /// The same, straight from wall to wall.
    fn rough(&self, shot: &Weapon, wait: u32, from: (i64, i64)) -> f32 {
        const EVERY: u32 = 4;
        let Some(charge) = self.charge(&shot.kind) else {
            return 0.0;
        };
        let tile = UNITS_PER_TILE as f32;
        let mut at = v2(shot.x as f32 / tile, shot.y as f32 / tile);
        let v = v2(shot.vx as f32 / tile, shot.vy as f32 / tile);
        let speed = v.length();
        if speed <= 0.0 {
            return 0.0;
        }
        let mut dir = v * (1.0 / speed);
        let map = ZMap::new(&self.world.map);
        let mut bounces = match &shot.kind {
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) => b.remaining_bounces,
            WeaponKind::BouncingBullet(_) => 12,
            _ => 0,
        };
        let through = matches!(shot.kind, WeaponKind::Thor(_));
        let units = |p: Vector2f| ((p.x * tile) as i64, (p.y * tile) as i64);
        let mut t = 0u32;
        while t < shot.remaining_ticks {
            let left = (shot.remaining_ticks - t) as f32 * speed;
            let wall = (!through)
                .then(|| rays::solid_ray(map, at, dir, left))
                .filter(|c| c.hit);
            let length = wall.map_or(left, |c| c.distance);
            let ticks = (length / speed) as u32;
            let mut k = EVERY;
            while k < ticks {
                let p = units(at + dir * (k as f32 * speed));
                if self.strikes(p, t + k + wait, charge.2) {
                    return self.effect(p, charge, t + k, wait, from);
                }
                k += EVERY;
            }
            let Some(c) = wall else { return 0.0 };
            t += ticks.max(1);
            if bounces == 0 {
                if charge.1 == 0 {
                    // The last step before the wall counts too.
                    let p = units(c.position);
                    if self.strikes(p, t + wait, 0) {
                        return self.effect(p, charge, t, wait, from);
                    }
                    return 0.0;
                }
                return self.effect(units(c.position), charge, t, wait, from);
            }
            bounces -= 1;
            dir = v2(dir.x * c.reflect.x, dir.y * c.reflect.y);
            at = c.position + dir * 0.02;
        }
        0.0
    }

    /// `hurt` to `m` after `t` ticks, given that he may dodge: `wide` is
    /// how far off (units) he may be and still be hit.
    fn value(&self, m: &Mark, hurt: f32, wide: f32, t: u32) -> f32 {
        let t = t as f32;
        // Nobody dodges in the first tenths of a second, and hardly anyone
        // with all he has.
        let free = (t - 15.0).max(0.0);
        let mut away = 0.5 * m.thrust * free * free * 0.35;
        if m.track.corridor {
            away = away.min(3.0 * UNITS_PER_TILE as f32);
        }
        let chance = wide / (wide + away);
        let part = (hurt / m.energy).min(1.0);
        let mut v = part * part.sqrt().max(0.35);
        if hurt >= m.energy {
            v += 0.6;
        }
        if m.carrier {
            v *= 1.4;
        }
        v * chance
    }

    /// Fire now, as we face?
    pub fn now(&self) -> Option<Shot> {
        let me = &self.world.players[self.id as usize].ship;
        let direction = me.direction();
        [Gun::Bomb, Gun::Bullet, Gun::Thor]
            .into_iter()
            .filter(|&g| ready(me, g))
            // Clearly nothing: don't fly it out.
            .filter(|&g| self.weigh(g, direction, 0, false) > 0.0)
            .map(|gun| {
                let mut score = self.score(gun, direction, 0);
                if gun == Gun::Thor {
                    // There are few: for a kill or a good hit.
                    score -= 0.5;
                }
                Shot {
                    gun,
                    direction,
                    score,
                }
            })
            .filter(|s| s.score > 0.0)
            .max_by(|a, b| a.score.total_cmp(&b.score))
    }

    /// The best facing for `gun`, turning included.
    pub fn best(&self, gun: Gun) -> Option<Shot> {
        let me = &self.world.players[self.id as usize].ship;
        let facing = me.direction();
        let original = self.world.as_original();
        let mut likely: Vec<(f32, u32, u32)> = (0..40u32)
            .filter_map(|direction| {
                let turn = (direction as i64 - facing as i64).rem_euclid(40);
                let turn = me.ticks_to_turn(turn.min(40 - turn) * 1000, original) as u32;
                // A quicker turn is better, between shots worth firing.
                let rough = self.weigh(gun, direction, turn, false);
                (rough > 0.0).then_some((rough - turn as f32 * 0.001, direction, turn))
            })
            .collect();
        likely.sort_by(|a, b| b.0.total_cmp(&a.0));
        // The few best are flown out properly.
        likely.into_iter().take(4).find_map(|(_, direction, turn)| {
            let score = self.score(gun, direction, turn);
            (score > 0.0).then_some(Shot {
                gun,
                direction,
                score,
            })
        })
    }
}

/// The distances (units) between a shot and a spot, each way.
fn offset(shot: (i64, i64), at: Vector2f) -> (i64, i64) {
    let x = (at.x * UNITS_PER_TILE as f32) as i64;
    let y = (at.y * UNITS_PER_TILE as f32) as i64;
    ((shot.0 - x).abs(), (shot.1 - y).abs())
}

/// The point to turn to, to face `direction` from `here`.
pub fn towards(here: Vector2f, direction: u32) -> Vector2f {
    let a = direction as f32 / 40.0 * std::f32::consts::TAU;
    here + v2(a.sin(), -a.cos()) * 20.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warzone_nav::testkit::world;
    use sim::settings::ShipKind::*;
    use sim::ship::Input;

    fn picture(w: &World) -> Picture {
        let mut p = Picture::default();
        p.refresh(w);
        p
    }

    #[test]
    fn a_plain_shot_down_the_corridor() {
        let mut w = world(&[(Warbird, 0, (112, 111)), (Warbird, 1, (124, 111))]);
        w.players[0].ship.bombs = 1;
        let pic = picture(&w);
        let aim = Aimer::new(&w, &pic, 0);
        assert_eq!(aim.best(Gun::Bomb).unwrap().direction, 10, "to the right");
        assert!(aim.now().is_none(), "facing up");
        w.players[0].ship.rotation = 10_000;
        let pic = picture(&w);
        assert!(Aimer::new(&w, &pic, 0).now().is_some());
    }

    #[test]
    fn a_bomb_is_banked_round_the_corner_and_lands() {
        // Nobody in sight: he is round the bend of the L.
        let mut w = world(&[(Javelin, 0, (130, 111)), (Warbird, 1, (149, 124))]);
        w.ships[Javelin.index()].weapons.bomb_bounce_count = 3;
        w.ships[Javelin.index()].weapons.bomb_speed = 4000;
        w.players[0].ship.bombs = 2;
        let pic = picture(&w);
        let shot = Aimer::new(&w, &pic, 0)
            .best(Gun::Bomb)
            .expect("a bank shot");
        w.players[0].ship.rotation = shot.direction as i64 * 1000;
        let before = w.players[1].ship.energy;
        let mut keys = vec![Input::NONE; 2];
        keys[0].bomb = true;
        w.step(&keys);
        let mut low = before;
        for _ in 0..300 {
            w.step(&[Input::NONE; 2]);
            low = low.min(w.players[1].ship.energy);
        }
        assert!(low < before, "it missed");
    }

    #[test]
    fn the_quick_look_agrees_with_the_real_flight() {
        let mut w = world(&[(Javelin, 0, (126, 112)), (Warbird, 1, (149, 124))]);
        w.ships[Javelin.index()].weapons.bomb_bounce_count = 3;
        w.players[0].ship.bombs = 2;
        let pic = picture(&w);
        let a = Aimer::new(&w, &pic, 0);
        let same = (0..40)
            .filter(|&d| {
                (a.weigh(Gun::Bomb, d, 0, true) > 0.0) == (a.weigh(Gun::Bomb, d, 0, false) > 0.0)
            })
            .count();
        assert!(same >= 36, "{same} of 40");
    }

    #[test]
    fn a_runner_is_led() {
        let mut w = world(&[(Warbird, 0, (504, 518)), (Warbird, 1, (506, 506))]);
        w.players[1].ship.vx = 1600;
        w.ships[Warbird.index()].weapons.bullet_speed = 3000;
        let pic = picture(&w);
        let shot = Aimer::new(&w, &pic, 0).best(Gun::Bullet).unwrap();
        // Straight at him would be 1 (up, a little right).
        assert!((3..9).contains(&shot.direction), "{shot:?}");
    }

    #[test]
    fn no_bomb_in_his_own_face_and_none_when_spent() {
        let mut w = world(&[(Warbird, 0, (112, 111)), (Warbird, 1, (114, 111))]);
        w.players[0].ship.bombs = 3;
        let pic = picture(&w);
        assert!(Aimer::new(&w, &pic, 0).best(Gun::Bomb).is_none());
        let mut w = world(&[(Warbird, 0, (112, 111)), (Warbird, 1, (130, 111))]);
        w.players[0].ship.bombs = 1;
        w.players[0].ship.energy = 1000;
        let pic = picture(&w);
        assert!(Aimer::new(&w, &pic, 0).best(Gun::Bomb).is_none());
    }
}
