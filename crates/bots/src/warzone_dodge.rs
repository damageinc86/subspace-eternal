//! Not being there when the shot arrives (owner, 2026-12-23: "automatic
//! danger checks" instead of "waiting for bombs to be lobbed at them").
//! Whatever a pilot means to do is flown ahead first; if it would get him
//! hit, other moves are flown too and the least harmful one is made.

use crate::warzone_sense::{danger, fly_ship, near_threats, Danger, Picture, Threat, STEP};
use sim::ship::Input;
use sim::world::World;
use sim::UNITS_PER_TILE;

/// How far ahead moves are compared (ticks).
const LOOK: u32 = 84;
/// Less damage than this (share of our energy) is not worth a dodge.
const SHRUG: f32 = 0.04;
/// A dodge is kept up this long before thinking again (ticks).
const COMMIT: u32 = 8;
/// Held up by the same mines this long (ticks): go, with full energy.
const PATIENCE: u32 = 600;

#[derive(Clone, Copy, Debug, Default)]
pub struct Dodger {
    /// The dodge being flown, and until when.
    doing: Option<(Input, u32)>,
    /// Kept from going on by mines: since, and last.
    held: Option<(u32, u32)>,
    /// Going through all the same until.
    dare: u32,
}

/// The outcome: the keys to press and what they will still cost.
#[derive(Clone, Copy, Debug, Default)]
pub struct Way {
    pub keys: Input,
    pub danger: Danger,
    /// The wanted keys were not taken.
    pub dodging: bool,
}

/// What a move is worth besides not being hit.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wishes {
    /// Stay within so many tiles of this spot (tiles).
    pub leash: Option<((f32, f32), f32)>,
    /// Keep the nose towards this point (tiles).
    pub face: Option<(f32, f32)>,
    /// How long a shot is in the air before he notices (ticks).
    pub react: u32,
}

struct Flown {
    danger: Danger,
    end: (i64, i64),
    heading: (f32, f32),
}

fn flown(
    world: &World,
    picture: &Picture,
    id: u16,
    near: &[&Threat],
    keys: Input,
    hold: u32,
) -> Flown {
    let mut path = [(0i64, 0i64); (LOOK / STEP) as usize];
    let mut n = 0;
    let mut heading = (0.0, 0.0);
    fly_ship(world, id, keys, hold, LOOK, |_, ship| {
        path[n] = (ship.x, ship.y);
        n += 1;
        let a = ship.direction() as f32 / 40.0 * std::f32::consts::TAU;
        heading = (a.sin(), -a.cos());
        true
    });
    Flown {
        danger: danger(world, picture, id, near, &path[..n]),
        end: path[n - 1],
        heading,
    }
}

fn movement(keys: Input) -> Input {
    Input {
        forward: keys.forward,
        backward: keys.backward,
        left: keys.left,
        right: keys.right,
        afterburner: keys.afterburner,
        ..Input::NONE
    }
}

impl Dodger {
    /// `want`: the keys the pilot means to press.
    pub fn choose(
        &mut self,
        world: &World,
        picture: &Picture,
        id: u16,
        want: Input,
        wishes: Wishes,
    ) -> Way {
        let tick = world.tick;
        let p = &world.players[id as usize];
        let mut out = Way {
            keys: want,
            ..Way::default()
        };
        if p.attached_to.is_some() || p.ship.safe {
            self.doing = None;
            return out;
        }
        let daring = (self.dare.wrapping_sub(tick) as i32) > 0;
        let near = near_threats(world, picture, id, !daring, wishes.react);
        if near.is_empty() {
            self.doing = None;
            return out;
        }
        if let Some((keys, until)) = self.doing {
            if (until.wrapping_sub(tick) as i32) > 0 {
                out.keys = with_movement(want, keys);
                out.dodging = true;
                out.danger = flown(world, picture, id, &near, keys, COMMIT).danger;
                return out;
            }
            self.doing = None;
        }
        let base = flown(world, picture, id, &near, movement(want), 12);
        out.danger = base.danger;
        if base.danger.hurt <= SHRUG {
            return out;
        }
        // Would it be only mines, again and again? Then go when healthy.
        let mines_only = near.iter().filter(|t| !t.mine).count() == 0;
        if mines_only {
            // Backing off in between doesn't count as getting past.
            let since = match self.held {
                Some((since, last)) if tick.wrapping_sub(last) < 400 => since,
                _ => tick,
            };
            self.held = Some((since, tick));
            if tick.wrapping_sub(since) > PATIENCE
                && p.ship.energy as u64 * 20 >= p.ship.max_energy as u64 * 19
            {
                self.held = None;
                self.dare = tick.wrapping_add(300);
                return out;
            }
        }
        let burn = p.ship.energy * 5 >= p.ship.max_energy * 2;
        let tiles = |v: i64| v as f32 / UNITS_PER_TILE as f32;
        let cost = |f: &Flown| -> f32 {
            let mut c = f.danger.hurt.min(1.0) * 2.0;
            if f.danger.hurt >= 1.0 {
                c += 3.0;
            }
            // Later is better: there may be another way out by then.
            c -= (f.danger.first.min(LOOK) as f32 / LOOK as f32) * 0.05;
            let (ex, ey) = (tiles(f.end.0), tiles(f.end.1));
            c += (ex - tiles(base.end.0)).hypot(ey - tiles(base.end.1)) * 0.008;
            // A closing door throws a ship out.
            let t = world
                .map
                .get(f.end.0 / UNITS_PER_TILE, f.end.1 / UNITS_PER_TILE);
            if (162..=169).contains(&t) {
                c += 0.15;
            }
            if let Some(((x, y), leash)) = wishes.leash {
                c += ((ex - x).hypot(ey - y) - leash).max(0.0) * 0.05;
            }
            if let Some((x, y)) = wishes.face {
                let (dx, dy) = (x - ex, y - ey);
                let d = dx.hypot(dy).max(0.01);
                c += 0.04 * (1.0 - (f.heading.0 * dx + f.heading.1 * dy) / d);
            }
            c
        };
        let mut best = (cost(&base), None, base.danger);
        for (forward, backward) in [(true, false), (false, true), (false, false)] {
            for (left, right) in [(false, false), (true, false), (false, true)] {
                for afterburner in [false, true] {
                    if afterburner && (!burn || !(forward || backward)) {
                        continue;
                    }
                    let keys = Input {
                        forward,
                        backward,
                        left,
                        right,
                        afterburner,
                        ..Input::NONE
                    };
                    // Turning for long makes circles: a short turn.
                    for hold in [14, 36] {
                        let f = flown(world, picture, id, &near, keys, hold);
                        let c = cost(&f);
                        if c < best.0 - 0.01 {
                            best = (c, Some(keys), f.danger);
                        }
                        if !(forward || backward || left || right) {
                            break;
                        }
                    }
                }
            }
        }
        if let (_, Some(keys), danger) = best {
            self.doing = Some((keys, tick.wrapping_add(COMMIT)));
            out.keys = with_movement(want, keys);
            out.danger = danger;
            out.dodging = true;
        }
        out
    }
}

/// `want` with its movement keys replaced.
fn with_movement(want: Input, m: Input) -> Input {
    Input {
        forward: m.forward,
        backward: m.backward,
        left: m.left,
        right: m.right,
        afterburner: m.afterburner,
        ..want
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warzone_nav::testkit::world;
    use sim::settings::ShipKind::*;

    /// Player 1 bombs player 0 in the open middle box again and again;
    /// the energy he has left after 12 s, of 1.
    fn shelled(dodge: bool) -> f32 {
        let mut w = world(&[(Warbird, 0, (518, 512)), (Warbird, 1, (506, 512))]);
        for p in &mut w.players {
            p.ship.bombs = 1;
        }
        w.players[1].ship.rotation = 10_000;
        w.arena.weapons.bomb_damage_level /= 4;
        let mut dodger = Dodger::default();
        let mut pic = Picture::default();
        let mut lost = 0i64;
        for t in 0..1200u32 {
            pic.refresh(&w);
            let mut keys = vec![Input::NONE; 2];
            // Aim at him as he moves.
            let (a, b) = (w.players[1].ship, w.players[0].ship);
            let aim = ((b.x - a.x) as f64).atan2(-(b.y - a.y) as f64);
            w.players[1].ship.rotation =
                (aim.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * 40_000.0) as i64;
            w.players[1].ship.energy = w.players[1].ship.max_energy;
            keys[1].bomb = t % 100 == 0;
            if dodge {
                keys[0] = dodger
                    .choose(&w, &pic, 0, Input::NONE, Wishes::default())
                    .keys;
            }
            let before = w.players[0].ship.energy as i64;
            w.step(&keys);
            lost += (before - w.players[0].ship.energy as i64).max(0);
        }
        lost as f32 / w.players[0].ship.max_energy as f32
    }

    #[test]
    fn a_pilot_gets_out_of_the_way_of_bombs() {
        let (sitting, dodging) = (shelled(false), shelled(true));
        assert!(sitting > 0.6, "{sitting}");
        assert!(dodging < sitting * 0.35, "{dodging} of {sitting}");
    }

    #[test]
    fn mines_do_not_hold_him_for_ever() {
        // A mine in a corridor four tiles wide, right in his way.
        let mut w = world(&[(Warbird, 0, (120, 111)), (Warbird, 1, (134, 111))]);
        w.players[1].ship.bombs = 1;
        w.ships[Warbird.index()].weapons.max_mines = 3;
        let mut keys = vec![Input::NONE; 2];
        keys[1].mine = true;
        w.step(&keys);
        assert_eq!(w.weapons.list.len(), 1);
        crate::warzone_nav::testkit::place(&mut w, 1, (512, 512));
        w.players[0].ship.rotation = 10_000;
        let mut dodger = Dodger::default();
        let mut pic = Picture::default();
        let on = Input {
            forward: true,
            ..Input::NONE
        };
        let mut held = 0;
        for t in 0..2500 {
            pic.refresh(&w);
            let slow = w.players[0].ship.vx < 1200;
            let want = if slow { on } else { Input::NONE };
            let k = dodger.choose(&w, &pic, 0, want, Wishes::default()).keys;
            w.step(&[k, Input::NONE]);
            if w.players[0].ship.x < 133 * UNITS_PER_TILE {
                held = t;
            }
        }
        assert!(held > 200, "he minds it at first ({held})");
        assert!(held < 2400, "and goes in the end ({held})");
    }

    #[test]
    fn nothing_in_the_air_nothing_changes() {
        let w = world(&[(Warbird, 0, (518, 512)), (Warbird, 1, (506, 512))]);
        let mut pic = Picture::default();
        pic.refresh(&w);
        let want = Input {
            forward: true,
            bullet: true,
            ..Input::NONE
        };
        let way = Dodger::default().choose(&w, &pic, 0, want, Wishes::default());
        assert_eq!(way.keys, want);
        assert!(!way.dodging);
    }
}
