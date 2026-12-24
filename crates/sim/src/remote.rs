//! Ships flown on another computer (LAN play, owner 2026-12-23).
//!
//! As in Continuum, each player's own computer decides what happens to his
//! ship. Here such a ship only moves on by itself between the positions that
//! arrive: it isn't controlled, hurt, killed, repelled, warped or prized, and
//! picks up nothing. Shots still hit and explode on it.
//!
//! A new position is already old when it arrives. It is moved ahead tick by
//! tick, walls and all, by its age; then the ship slides there within 200 ms,
//! or jumps when it is 4 tiles off or just appeared (nullspace,
//! `PlayerManager::OnPositionPacket`).

use crate::settings::ShipKind;
use crate::ship::ENERGY_UNITS;
use crate::world::World;
use crate::{UNITS_PER_PIXEL, UNITS_PER_TILE};

/// How long a ship slides to its corrected place, in ticks.
pub const SLIDE_TICKS: u8 = 20;
/// From this far off (on either axis) it jumps instead.
const JUMP: i64 = 4 * UNITS_PER_TILE;

/// What is left of a remote ship's slide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slide {
    ticks: u8,
    x: i64,
    y: i64,
}

impl Slide {
    /// This tick's share of the way.
    pub(crate) fn step(&mut self) -> (i64, i64) {
        if self.ticks == 0 {
            return (0, 0);
        }
        let n = i64::from(self.ticks);
        let part = (self.x / n, self.y / n);
        self.ticks -= 1;
        self.x -= part.0;
        self.y -= part.1;
        part
    }
}

/// A ship as its own computer reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteState {
    /// Whole pixels.
    pub x: i64,
    pub y: i64,
    /// Pixels per 10 seconds.
    pub vx: i64,
    pub vy: i64,
    /// One of 40 directions.
    pub direction: u8,
    /// Toggles that are on (`ship::flags`).
    pub status: u8,
    /// It just appeared or warped.
    pub flash: bool,
    /// Whole energy points.
    pub energy: u32,
    pub bounty: u16,
}

impl World {
    /// A player flown on another computer enters; his ship shows from his
    /// first position on.
    pub fn add_remote(&mut self, kind: ShipKind, frequency: u16) -> u16 {
        let id = self.add_player(kind, frequency);
        self.players[id as usize].remote = Some(Slide::default());
        id
    }

    /// He changed ship or team, or started or stopped watching.
    pub fn set_remote(&mut self, id: u16, kind: ShipKind, frequency: u16, spectating: bool) {
        let p = self.players[id as usize];
        if p.kind != kind {
            self.change_ship(id, kind);
        }
        if p.spectating != spectating {
            self.spectate(id, spectating);
        }
        let p = &mut self.players[id as usize];
        p.frequency = frequency;
        p.ship.frequency = frequency;
    }

    /// Position `s` arrived, `age` ticks old.
    pub fn move_remote(&mut self, id: u16, s: &RemoteState, age: u32) {
        let i = id as usize;
        let settings = self.ships[self.players[i].kind.index()];
        let p = &mut self.players[i];
        if p.left || p.spectating || p.remote.is_none() {
            return;
        }
        let from = (p.ship.x, p.ship.y);
        let mut ship = p.ship;
        ship.x = s.x * UNITS_PER_PIXEL;
        ship.y = s.y * UNITS_PER_PIXEL;
        (ship.vx, ship.vy) = (s.vx, s.vy);
        ship.rotation = i64::from(s.direction) * 1000;
        ship.status = s.status;
        ship.energy = s.energy * ENERGY_UNITS;
        ship.bounty = s.bounty;
        for _ in 0..age {
            ship.integrate(&settings, &self.arena, &self.map);
        }
        let (dx, dy) = (ship.x - from.0, ship.y - from.1);
        p.ship = ship;
        let far = dx.abs() >= JUMP || dy.abs() >= JUMP;
        if s.flash || far || !p.in_game {
            p.remote = Some(Slide::default());
        } else {
            (p.ship.x, p.ship.y) = from;
            p.remote = Some(Slide {
                ticks: SLIDE_TICKS,
                x: dx,
                y: dy,
            });
        }
        p.in_game = true;
        if s.flash {
            p.flash();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::TileMap;
    use crate::ship::Input;
    use crate::weapon::WeaponKind;
    use crate::world::Event;

    fn at(x: i64, y: i64) -> RemoteState {
        RemoteState {
            x,
            y,
            vx: 0,
            vy: 0,
            direction: 10,
            status: 0,
            flash: false,
            energy: 1000,
            bounty: 5,
        }
    }

    /// Our ship (0) and somebody else's (1), who has just appeared.
    fn world(there: RemoteState) -> World {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Warbird, 0);
        let id = w.add_remote(ShipKind::Javelin, 1);
        assert_eq!(id, 1);
        w.step(&[]);
        assert!(!w.players[1].in_game, "not before his first position");
        w.move_remote(1, &there, 0);
        w
    }

    fn pixels(w: &World) -> (i64, i64) {
        let s = &w.players[1].ship;
        (s.x / UNITS_PER_PIXEL, s.y / UNITS_PER_PIXEL)
    }

    #[test]
    fn flies_on_by_itself_and_bounces() {
        let mut s = at(8000, 8000);
        s.vx = 1000; // one pixel a tick
        let mut w = world(s);
        let keys = Input {
            forward: true,
            bullet: true,
            left: true,
            ..Input::NONE
        };
        for _ in 0..50 {
            w.step(&[Input::NONE, keys]);
        }
        assert_eq!(pixels(&w), (8050, 8000));
        assert_eq!(w.players[1].ship.direction(), 10, "our keys do nothing");
        assert!(w.weapons.list.is_empty());
        // A wall ahead.
        for y in 490..510 {
            w.map.set(507, y, 1);
        }
        for _ in 0..200 {
            w.step(&[]);
        }
        assert!(w.players[1].ship.vx < 0, "bounced off");
    }

    #[test]
    fn age_is_made_up_for_then_it_slides_or_jumps() {
        let mut w = world(at(8000, 8000));
        let mut s = at(8010, 8000);
        s.vx = 1000;
        // 15 ticks old: by now he is at 8025.
        w.move_remote(1, &s, 15);
        assert_eq!(pixels(&w), (8000, 8000), "no jerk");
        let mut last = 8000;
        for _ in 0..SLIDE_TICKS {
            w.step(&[]);
            let x = pixels(&w).0;
            assert!((1..=4).contains(&(x - last)), "smooth: {last} to {x}");
            last = x;
        }
        assert_eq!(last, 8025 + i64::from(SLIDE_TICKS));
        // 64 pixels off: there at once. So with a flash.
        w.move_remote(1, &at(last + 64, 8000), 0);
        assert_eq!(pixels(&w).0, last + 64);
        let mut s = at(last + 70, 8000);
        s.flash = true;
        w.move_remote(1, &s, 0);
        assert_eq!(pixels(&w).0, last + 70);
        w.step(&[]);
        assert!(w.players[1].flash_ticks > 0);
    }

    #[test]
    fn nothing_here_happens_to_him() {
        let mut w = world(at(8000, 8000));
        w.arena.weapons.exact_damage = true;
        // Fire at him from close by, bombs and bullets, and a repel.
        w.players[0].ship.x = 7900 * UNITS_PER_PIXEL;
        w.players[0].ship.y = 8000 * UNITS_PER_PIXEL;
        w.players[0].ship.rotation = 10_000;
        w.players[0].ship.repels = 2;
        let (mut hits, mut booms) = (0, 0);
        for t in 0..600 {
            w.step(&[Input {
                bullet: t % 40 < 20,
                bomb: t % 200 == 30,
                repel: t == 500,
                ..Input::NONE
            }]);
            w.players[0].ship.energy = w.players[0].ship.max_energy;
            for e in &w.events {
                match e {
                    Event::Explosion(e) if e.hit_player == Some(1) => {
                        booms += 1;
                        hits += usize::from(matches!(e.kind, WeaponKind::Bullet(_)));
                    }
                    Event::Damaged { player: 1, .. }
                    | Event::Killed { player: 1, .. }
                    | Event::Repelled { player: 1 }
                    | Event::Warped { player: 1 }
                    | Event::PrizeTaken { player: 1, .. } => panic!("{e:?}"),
                    _ => {}
                }
            }
        }
        assert!(hits > 3 && booms > hits - 1, "shots do explode on him");
        let s = &w.players[1].ship;
        assert_eq!(
            (pixels(&w), s.energy, s.bounty),
            ((8000, 8000), 1_000_000, 5)
        );
    }

    #[test]
    fn wormholes_and_greens_are_his_own_business() {
        let mut w = world(at(8008, 8008));
        w.map.set(500, 500, crate::map::TILE_WORMHOLE);
        w.greens.list.push(crate::greens::Green {
            x: 500,
            y: 500,
            px: 0,
            py: 0,
            prize_id: 1,
            remaining_ticks: 100,
            age_ticks: 0,
        });
        w.step(&[]);
        assert_eq!(pixels(&w), (8008, 8008));
        assert_eq!(w.greens.list.len(), 1);
    }

    #[test]
    fn changes_ship_team_and_watches() {
        let mut w = world(at(8000, 8000));
        w.set_remote(1, ShipKind::Shark, 7, false);
        w.step(&[]);
        let p = w.players[1];
        assert_eq!(
            (p.kind, p.frequency, p.in_game),
            (ShipKind::Shark, 7, false)
        );
        w.move_remote(1, &at(100, 100), 0);
        assert!(w.players[1].in_game);
        w.set_remote(1, ShipKind::Shark, 8025, true);
        w.move_remote(1, &at(200, 100), 0);
        assert!(!w.players[1].in_game && w.players[1].spectating);
        w.set_remote(1, ShipKind::Shark, 1, false);
        assert_eq!(w.players[1].frequency, 1);
        // Leaving frees the place, and the next one there is our own kind.
        w.remove_player(1);
        assert_eq!(w.add_player(ShipKind::Lancaster, 0), 1);
        assert!(w.players[1].remote.is_none());
    }
}
