//! Turning a bot's wishes ("face there", "go there", "fire") into the
//! keys a player would press.

use crate::zero::math::{v2, Vector2f};
use crate::zero::steering::{actuate, to_tiles, Me, Steering};
use sim::ship::{Input, Ship};

/// One-shot keys and toggles a bot wants pressed this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Press {
    pub repel: bool,
    pub burst: bool,
    pub warp: bool,
    pub portal: bool,
    pub multifire: bool,
    pub antiwarp: bool,
    pub rocket: bool,
    pub decoy: bool,
}

/// What a bot's tree wants this tick. The default does nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// Facing to turn to (rotation units).
    pub face: Option<i64>,
    /// Point to fly toward (position units).
    pub move_to: Option<(i64, i64)>,
    /// Fly away from `move_to` instead (backward thrust).
    pub away: bool,
    pub afterburner: bool,
    pub fire_bullet: bool,
    pub fire_bomb: bool,
    pub press: Press,
    /// Press F7 with this player selected (attach; while attached it
    /// detaches instead).
    pub attach: Option<u16>,
    /// Lay a mine (the mine key).
    pub lay_mine: bool,
    /// Come to rest on this point (position units), as zero's
    /// `ArriveNode`. Overrides `move_to` and `face`.
    pub arrive: Option<(i64, i64)>,
    /// The steering zero's path following worked out, and the `move_to`
    /// it was made for (`crate::nodes::path_to`); used while `move_to`
    /// still holds that point.
    pub path_steer: Option<(Steering, (i64, i64))>,
}

/// How far a basing node's `arrive` slows down (zero's
/// `ArriveNode(.., 1.25f)` in its Trench Wars trees).
pub const ARRIVE_DECELERATION: f32 = 1.25;

/// The keys that carry out `wish` for this ship this tick. Movement goes
/// through zero's steering and actuator (`crate::zero::steering`): the
/// wished point or path gives a force, a wished facing a rotation, and the
/// actuator picks forward/backward/left/right from them. `me` is our ship
/// in zero's units (`None`: no movement keys).
pub fn steer(ship: &Ship, me: Option<&Me>, wish: &Wish) -> Input {
    let mut input = Input::NONE;
    if let Some(me) = me {
        let mut st = Steering::default();
        if let Some(at) = wish.arrive {
            st.arrive(me, to_tiles(at.0, at.1), ARRIVE_DECELERATION, 0.0);
        } else if let Some(t) = wish.move_to {
            match wish.path_steer {
                // A path being followed, not overridden since.
                Some((path, mark)) if mark == t && !wish.away => st = path,
                _ => {
                    let target = to_tiles(t.0, t.1);
                    if wish.away {
                        // Away from the point: seek its mirror image.
                        let mirror = me.position + (me.position - target);
                        st.seek(me, mirror);
                    } else {
                        st.seek(me, target);
                    }
                }
            }
        }
        if wish.arrive.is_none() {
            if let Some(face) = wish.face {
                st.face(me, me.position + facing_vector(face));
            }
        }
        actuate(me, &st, &mut input);
    }
    // Afterburner only with energy to spare (a quarter or more), so a bot
    // never drains itself to nothing by burning.
    input.afterburner =
        wish.afterburner && (input.forward || input.backward) && ship.energy > ship.max_energy / 4;
    input.bullet = wish.fire_bullet;
    input.bomb = wish.fire_bomb;
    let p = wish.press;
    input.repel = p.repel;
    input.burst = p.burst;
    input.warp = p.warp;
    input.portal = p.portal;
    input.multifire = p.multifire;
    input.antiwarp = p.antiwarp;
    input.rocket = p.rocket;
    input.decoy = p.decoy;
    input.attach = wish.attach;
    input.mine = wish.lay_mine;
    input
}

/// A facing in rotation units (0 = up, a quarter turn = right) as a unit
/// vector in zero's axes (y down).
pub fn facing_vector(face: i64) -> Vector2f {
    let a = face as f32 / sim::ROTATION_FULL_TURN as f32 * std::f32::consts::TAU;
    v2(a.sin(), -a.cos())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;
    use sim::settings::{ShipKind, ShipSettings};
    use sim::ship::Ship;
    use sim::world::World;
    use sim::UNITS_PER_PIXEL;

    /// A Warbird at (8000, 8000) px facing `rotation`, still.
    fn world(rotation: i64) -> World {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Warbird, 0);
        w.step(&[Input::NONE]);
        let s = &mut w.players[0].ship;
        s.x = 8000 * UNITS_PER_PIXEL;
        s.y = 8000 * UNITS_PER_PIXEL;
        s.vx = 0;
        s.vy = 0;
        s.rotation = rotation;
        w
    }

    fn keys(w: &World, wish: &Wish) -> Input {
        let me = Me::read(w, 0).unwrap();
        steer(&w.players[0].ship, Some(&me), wish)
    }

    #[test]
    fn steer_turns_shortest_way() {
        let i = keys(
            &world(39_000),
            &Wish {
                face: Some(1_000),
                ..Default::default()
            },
        );
        assert!(i.right && !i.left);
        let i = keys(
            &world(1_000),
            &Wish {
                face: Some(39_000),
                ..Default::default()
            },
        );
        assert!(i.left && !i.right);
        // Already facing it: no turn.
        let i = keys(
            &world(10_000),
            &Wish {
                face: Some(10_000),
                ..Default::default()
            },
        );
        assert!(!i.left && !i.right);
    }

    #[test]
    fn steer_thrusts_toward_point_ahead() {
        let w = world(10_000); // facing right
        let s = &w.players[0].ship;
        let ahead = (s.x + 300 * UNITS_PER_PIXEL, s.y);
        let i = keys(
            &w,
            &Wish {
                move_to: Some(ahead),
                ..Default::default()
            },
        );
        assert!(i.forward && !i.backward);
        let behind = (s.x - 300 * UNITS_PER_PIXEL, s.y);
        let i = keys(
            &w,
            &Wish {
                move_to: Some(behind),
                ..Default::default()
            },
        );
        assert!(i.backward && !i.forward);
    }

    #[test]
    fn backs_off_when_away() {
        let w = world(10_000);
        let s = &w.players[0].ship;
        let ahead = (s.x + 300 * UNITS_PER_PIXEL, s.y);
        let i = keys(
            &w,
            &Wish {
                move_to: Some(ahead),
                away: true,
                ..Default::default()
            },
        );
        assert!(i.backward && !i.forward);
    }

    #[test]
    fn steer_no_afterburner_when_low_energy() {
        let mut w = world(10_000);
        let s = &w.players[0].ship;
        let ahead = (s.x + 300 * UNITS_PER_PIXEL, s.y);
        let wish = Wish {
            move_to: Some(ahead),
            afterburner: true,
            ..Default::default()
        };
        assert!(keys(&w, &wish).afterburner);
        let s = &mut w.players[0].ship;
        s.energy = s.max_energy / 5;
        assert!(!keys(&w, &wish).afterburner);
    }

    #[test]
    fn copies_fire_and_press() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let sh = Ship::spawn(&s, 8000, 8000);
        let w = Wish {
            fire_bullet: true,
            fire_bomb: true,
            press: Press {
                repel: true,
                warp: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let i = steer(&sh, None, &w);
        assert!(i.bullet && i.bomb && i.repel && i.warp && !i.burst);
    }

    #[test]
    fn facings_point_the_game_way() {
        let up = facing_vector(0);
        assert!(up.x.abs() < 1e-6 && (up.y + 1.0).abs() < 1e-6);
        let right = facing_vector(10_000);
        assert!((right.x - 1.0).abs() < 1e-6 && right.y.abs() < 1e-6);
    }
}
