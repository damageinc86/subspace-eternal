//! How My-Marvin flies (`SteeringBehavior`, `Bot::Move`; read for facts,
//! written here): each behaviour adds a wanted change of velocity; `steer`
//! turns toward it (or away and flies backward when it is behind, or when
//! told to), and only thrusts once it can face it within this tick.

use super::rays::solid_ray;
use crate::zero::map::ZMap;
use crate::zero::math::{normalize, orientation_to_heading, rotate, v2, wrap_to_pi, Vector2f};
use crate::zero::steering::{to_tiles, to_tiles_per_second, Me};
use sim::ship::Input;
use sim::world::World;

/// `SteeringOverride`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Override {
    #[default]
    None,
    Forward,
    Reverse,
}

/// Through a right-angle corner, the speed kept (fraction of top speed).
pub const CORNER_SPEED: f32 = 0.45;
/// Thrust while still turning once within about 35 degrees (cosine).
pub const THRUST_CONE: f32 = 0.82;

/// The bot's ship as Marvin's steering reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MMe {
    pub position: Vector2f,
    pub velocity: Vector2f,
    pub heading: Vector2f,
    /// `GetMaxSpeed` (tiles/s).
    pub max_speed: f32,
    /// `GetThrust`: `thrust * 10 / 16` (tiles/s²).
    pub thrust: f32,
    /// `GetRotation`: raw rotation (400 = a full turn a second).
    pub rotation: f32,
    pub radius: f32,
}

impl MMe {
    pub fn read(world: &World, me: u16) -> Option<MMe> {
        let z = Me::read(world, me)?;
        let sh = &world.players.get(me as usize)?.ship;
        Some(MMe {
            position: to_tiles(sh.x, sh.y),
            velocity: to_tiles_per_second(sh.vx, sh.vy),
            heading: orientation_to_heading(sh.direction() as u8),
            max_speed: z.max_speed,
            thrust: sh.thrust as f32 * 10.0 / 16.0,
            rotation: sh.rotation_rate as f32,
            radius: z.radius,
        })
    }
}

/// `SteeringBehavior`: this tick's wanted change of velocity and turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MSteer {
    pub delta: Vector2f,
    pub rotation: Option<f32>,
}

/// `SignedAngle`.
fn signed_angle(from: Vector2f, to: Vector2f) -> f32 {
    let dot = from.dot(to);
    let cross = from.x * to.y - from.y * to.x;
    cross.atan2(dot)
}

impl MSteer {
    pub fn reset(&mut self) {
        *self = MSteer::default();
    }

    pub fn seek(&mut self, me: &MMe, target: Vector2f, multiplier: f32) {
        let desired = normalize(target - me.position) * me.max_speed * multiplier;
        self.delta += desired - me.velocity;
    }

    pub fn arrive(&mut self, me: &MMe, target: Vector2f, target_velocity: Vector2f) {
        let max_speed = me.max_speed + 1.0;
        let to_target = target - me.position;
        let distance = to_target.length();
        let closing = (0.0f32)
            .max(2.0 * me.thrust * distance)
            .sqrt()
            .min(max_speed);
        let desired = normalize(to_target) * closing + target_velocity;
        self.delta += desired - me.velocity;
    }

    /// `Arrive` at a path point that isn't the path's end (owner,
    /// 2026-12-16: bots crawled through the base; Marvin brakes to a stop
    /// at every point): brake only enough to take the turn to `next`,
    /// arriving with a speed that is the full speed when the path runs
    /// straight on and [`CORNER_SPEED`] of it at a right angle or worse.
    pub fn arrive_through(&mut self, me: &MMe, target: Vector2f, next: Vector2f) {
        let max_speed = me.max_speed + 1.0;
        let to_target = target - me.position;
        let distance = to_target.length();
        let turn = normalize(to_target).dot(normalize(next - target));
        let carry = me.max_speed * ((1.0 + turn) / 2.0).clamp(CORNER_SPEED, 1.0);
        let closing = (carry * carry + 2.0 * me.thrust * distance)
            .sqrt()
            .min(max_speed);
        self.delta += normalize(to_target) * closing - me.velocity;
    }

    pub fn face(&mut self, me: &MMe, target: Vector2f) {
        let to_target = target - me.position;
        let have = self.rotation.unwrap_or(0.0);
        let heading = rotate(me.heading, have);
        let r = heading.y.atan2(heading.x) - to_target.y.atan2(to_target.x);
        self.rotation = Some(have + wrap_to_pi(r));
    }

    /// `AvoidWalls`.
    pub fn avoid_walls(&mut self, me: &MMe, map: ZMap, max_look_ahead: f32) {
        const COUNT: usize = 29;
        const DEG: f32 = crate::zero::math::ZERO_PI / 180.0;
        let mut feelers = [Vector2f::default(); COUNT];
        feelers[0] = normalize(me.velocity);
        let mut i = 1;
        while i < COUNT {
            let a = DEG * (90.0 / COUNT as f32) * i as f32;
            feelers[i] = rotate(feelers[0], a);
            feelers[i + 1] = rotate(feelers[0], -a);
            i += 2;
        }
        let speed = me.velocity.length();
        let look_ahead = max_look_ahead * (speed / me.max_speed);
        let mut force = v2(0.0, 0.0);
        let mut count = 0;
        let mut brake = v2(0.0, 0.0);
        let vdir = normalize(me.velocity);
        for (i, f) in feelers.into_iter().enumerate() {
            let intensity = f.dot(vdir);
            let check = look_ahead * intensity;
            let r = solid_ray(map, me.position, normalize(f), check);
            // The grid walk can report a wall just past the feeler's end;
            // Marvin's formula then turns negative and pulls the ship into
            // that wall (seen wedging an anchor on bdeg). Only walls within
            // the feeler push.
            if r.hit && r.distance <= check {
                let mult = ((check - r.distance) / check) * 1.5;
                let nf = normalize(f);
                let push = nf * (-nf.dot(feelers[0])) * mult * me.max_speed;
                if i == 0 {
                    // A wall straight ahead brakes, at full strength.
                    brake = push;
                } else {
                    // Walls off to the side push us sideways, not back
                    // (owner, 2026-12-16: corridor side walls braked ships
                    // to a crawl).
                    force += push - vdir * push.dot(vdir);
                    count += 1;
                }
            }
        }
        if count > 0 {
            self.delta += force * (1.0 / count as f32);
        }
        self.delta += brake;
    }

    /// `Steer(dt, override)`: the keys for this tick.
    pub fn steer(&self, me: &MMe, dt: f32, ov: Override) -> Input {
        const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;
        const HALF_PI: f32 = std::f32::consts::PI / 2.0;
        let mut input = Input::NONE;
        let mut deadzone = DEG_TO_RAD * (360.0 / 40.0) * 0.5;
        let max_turn = me.rotation * 0.9 * DEG_TO_RAD * dt;
        let heading = me.heading;
        let has_force = self.delta.length_sq() > 0.0;
        let desired = if has_force {
            normalize(self.delta)
        } else {
            heading
        };
        let mut angle = -signed_angle(heading, desired);
        let mut abs = angle.abs();
        let invert = (abs > HALF_PI && ov == Override::None) || ov == Override::Reverse;
        if invert && self.delta.length() > 1.5 {
            angle = -angle;
            abs = std::f32::consts::PI - abs;
        }
        if let Some(r) = self.rotation {
            deadzone *= 0.5;
            angle = r;
            abs = angle.abs();
        } else if !has_force {
            return input;
        }
        if abs > deadzone {
            if angle > 0.0 {
                input.left = true;
            } else {
                input.right = true;
            }
        }
        if !has_force {
            return input;
        }
        let can_face = abs < max_turn * 2.0 || abs <= deadzone;
        // Thrust while finishing a turn (owner, 2026-12-16: "more nimble");
        // Marvin waits until lined up.
        if !can_face && abs.cos() < THRUST_CONE {
            return input;
        }
        if heading.dot(desired) < 0.0 {
            input.backward = true;
        } else {
            input.forward = true;
        }
        input
    }
}

/// `Bot::Move`: arrive at `target`, or hold `distance` short of it.
pub fn move_to(
    st: &mut MSteer,
    me: &MMe,
    target: Vector2f,
    distance: f32,
    target_velocity: Vector2f,
) {
    let d = me.position.distance(target);
    if d > distance {
        st.arrive(me, target, target_velocity);
    } else {
        let to_target = target - me.position;
        st.arrive(
            me,
            target - normalize(to_target) * distance,
            target_velocity,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    fn me(heading: Vector2f) -> MMe {
        MMe {
            position: v2(50.0, 50.0),
            velocity: v2(0.0, 0.0),
            heading,
            max_speed: 20.0,
            thrust: 10.0,
            rotation: 200.0,
            radius: 0.875,
        }
    }

    #[test]
    fn arrive_closing_speed() {
        let m = me(v2(1.0, 0.0));
        let mut s = MSteer::default();
        s.arrive(&m, v2(55.0, 50.0), v2(0.0, 0.0));
        assert!((s.delta.x - 10.0).abs() < 1e-4, "{:?}", s.delta);
        let mut s = MSteer::default();
        s.arrive(&m, v2(150.0, 50.0), v2(0.0, 0.0));
        assert!((s.delta.x - 21.0).abs() < 1e-4, "capped at max + 1");
    }

    #[test]
    fn carries_speed_through_path_points() {
        // Owner, 2026-12-16: bots crawl through the base (league rushers
        // travel ~15 tiles/s, ours ~7): Marvin brakes to a stop at every
        // path point. 2 tiles short of a point the path runs straight on
        // from: full speed.
        let m = me(v2(1.0, 0.0));
        let mut s = MSteer::default();
        s.arrive_through(&m, v2(52.0, 50.0), v2(80.0, 50.0));
        assert!(s.delta.x > 20.0, "straight on: {:?}", s.delta);
        // A right-angle corner: slower, but not a stop (Marvin's arrive
        // would ask sqrt(2 * 10 * 2) ~ 6.3).
        let mut s = MSteer::default();
        s.arrive_through(&m, v2(52.0, 50.0), v2(52.0, 80.0));
        assert!(s.delta.x > 8.0 && s.delta.x < 20.0, "corner: {:?}", s.delta);
    }

    #[test]
    fn thrusts_while_finishing_a_turn() {
        // About 25 degrees off: Marvin waits until lined up; ours thrusts
        // while it turns.
        let m = me(v2(1.0, 0.0));
        let s = MSteer {
            delta: v2(10.0, 4.7),
            rotation: None,
        };
        let i = s.steer(&m, 0.01, Override::None);
        assert!(i.forward && (i.left || i.right), "{i:?}");
    }

    #[test]
    fn steer_reverses_when_target_behind() {
        let m = me(v2(1.0, 0.0));
        let s = MSteer {
            delta: v2(-10.0, 0.0),
            rotation: None,
        };
        let i = s.steer(&m, 0.01, Override::None);
        assert!(i.backward && !i.forward && !i.left && !i.right, "{i:?}");
    }

    #[test]
    fn forward_override_turns_around() {
        let m = me(v2(1.0, 0.0));
        let s = MSteer {
            delta: v2(-10.0, 0.0),
            rotation: None,
        };
        let i = s.steer(&m, 0.01, Override::Forward);
        assert!(i.left || i.right);
        assert!(!i.forward && !i.backward, "facing away: no thrust yet");
    }

    #[test]
    fn turns_toward_target_left_for_north() {
        let m = me(v2(1.0, 0.0));
        let s = MSteer {
            delta: v2(0.0, -10.0),
            rotation: None,
        };
        let i = s.steer(&m, 0.01, Override::Forward);
        assert!(i.left && !i.right);
    }

    #[test]
    fn deadzone_no_turn_and_thrusts() {
        let m = me(v2(1.0, 0.0));
        let s = MSteer {
            delta: v2(10.0, 0.3),
            rotation: None,
        };
        let i = s.steer(&m, 0.01, Override::None);
        assert!(!i.left && !i.right && i.forward);
    }

    #[test]
    fn face_rotation_wins() {
        let m = me(v2(1.0, 0.0));
        let mut s = MSteer {
            delta: v2(10.0, 0.0),
            rotation: None,
        };
        s.face(&m, v2(50.0, 40.0));
        let i = s.steer(&m, 0.01, Override::None);
        assert!(i.left, "{i:?}");
    }

    #[test]
    fn avoid_walls_pushes_off_wall() {
        let mut t = TileMap::empty();
        for y in 0..100 {
            t.set(56, y, 1);
        }
        let mut m = me(v2(1.0, 0.0));
        m.velocity = v2(15.0, 0.0);
        let mut s = MSteer::default();
        s.avoid_walls(&m, ZMap::new(&t), 35.0);
        assert!(s.delta.x < 0.0, "{:?}", s.delta);
    }

    #[test]
    fn corridor_side_walls_do_not_brake() {
        // Flying fast down a 4-tile corridor (as on bdeg): the side walls
        // used to brake the ship (owner, 2026-12-16: bots crawl through the
        // base); only a wall ahead should push.
        let mut t = TileMap::empty();
        for x in 0..200 {
            t.set(x, 48, 1);
            t.set(x, 53, 1);
        }
        let mut m = me(v2(1.0, 0.0));
        m.position = v2(50.5, 50.5);
        m.velocity = v2(18.0, 0.0);
        let mut s = MSteer::default();
        s.avoid_walls(&m, ZMap::new(&t), 35.0);
        assert!(s.delta.x > -0.5, "braked by side walls: {:?}", s.delta);
        // A wall straight ahead still pushes back.
        for y in 0..100 {
            t.set(60, y, 1);
        }
        let mut s = MSteer::default();
        s.avoid_walls(&m, ZMap::new(&t), 35.0);
        assert!(s.delta.x < -1.0, "wall ahead: {:?}", s.delta);
    }

    #[test]
    fn avoid_walls_never_pulls_into_a_wall() {
        // Almost stopped against a floor (as an anchor seen wedged on bdeg,
        // 2026-12-16): the ray walk can report the wall past a tiny
        // feeler's end, which flipped Marvin's push toward the wall.
        let mut t = TileMap::empty();
        for x in 0..100 {
            t.set(x, 52, 1);
        }
        let mut m = me(v2(0.0, -1.0));
        m.position = v2(50.8, 51.125);
        m.velocity = v2(-0.12, 0.05);
        let mut s = MSteer::default();
        s.avoid_walls(&m, ZMap::new(&t), 35.0);
        assert!(s.delta.y <= 0.0, "pushed into the floor: {:?}", s.delta);
    }

    #[test]
    fn move_holds_distance() {
        let m = me(v2(1.0, 0.0));
        let mut s = MSteer::default();
        // Target 5 tiles east, hold 10: arrive 5 tiles west.
        move_to(&mut s, &m, v2(55.0, 50.0), 10.0, v2(0.0, 0.0));
        assert!(s.delta.x < 0.0);
    }

    #[test]
    fn steers_to_point_and_stops() {
        use crate::warzone_nav::testkit;
        use sim::settings::ShipKind;
        let mut w = testkit::world(&[(ShipKind::Warbird, 0, (506, 506))]);
        let target = v2(518.5, 514.5);
        for _ in 0..1500 {
            let m = MMe::read(&w, 0).unwrap();
            let mut s = MSteer::default();
            move_to(&mut s, &m, target, 0.0, v2(0.0, 0.0));
            let i = s.steer(&m, 0.01, Override::None);
            w.step(&[i]);
        }
        let m = MMe::read(&w, 0).unwrap();
        assert!(m.position.distance(target) < 2.0, "{:?}", m.position);
        assert!(m.velocity.length() < 3.0, "{:?}", m.velocity);
    }
}
