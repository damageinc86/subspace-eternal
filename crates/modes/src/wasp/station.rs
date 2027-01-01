//! Upgrade stations: a queen claims one by touching it; a worker with a pod
//! who flies into its opening is shut in, taps left or right for one of its
//! two upgrades, and comes out with it (owner, 2026-12-30, after Killer Queen
//! Black's gates).

use super::cargo::Cargo;
use super::scan::{Layout, Station, Upgrade};
use super::{alive, free_worker, has, middle, place, tile_of, warrior, PIXEL, QUEEN, TILE, WORKER};
use sim::duty::Hold;
use sim::world::Event;
use sim::world::World;

/// Ticks since he flew in: the lid is shut; what he picked last counts; he
/// has the upgrade and the lid opens; he is let go.
pub const SHUT: u32 = 25;
pub const CHOOSE: u32 = 110;
pub const REFIT: u32 = 250;
pub const OUT: u32 = 280;
/// The opening: this far around the station's middle, in pixels.
const OPENING: i64 = 22;
/// How fast he comes out (pixels per 10 seconds).
pub(super) const PUSH: i64 = 1600;
/// What a new shield stops.
pub const SHIELD: u8 = 4;

/// What a pilot has beside his shield (that is the world's: `Duty::shield`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gear {
    pub weapon: Option<Upgrade>,
    pub speed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub player: u16,
    /// The side he picked: 0 is left.
    pub pick: u8,
    /// Picked for good.
    pub locked: bool,
    /// Ticks since he flew in.
    pub age: u32,
    /// The way out, across the line between the two sides.
    pub way: (i64, i64),
}

impl Inside {
    /// How far the lid is shut, in thousandths.
    pub fn shut(&self) -> u32 {
        if self.age < REFIT {
            (self.age * 1000 / SHUT).min(1000)
        } else {
            OUT.saturating_sub(self.age) * 1000 / (OUT - REFIT)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationNews {
    Claimed { station: usize, team: u16, by: u16 },
    Entered { station: usize, player: u16 },
    Upgraded { player: u16, upgrade: Upgrade },
    PutOut(u16),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stations {
    pub owner: Vec<Option<u16>>,
    pub inside: Vec<Option<Inside>>,
    /// Who must fly away from which station before it takes him again.
    out: Vec<(u16, usize)>,
}

/// The middle of an area.
pub fn centre(tiles: &[(i64, i64)]) -> (i64, i64) {
    let n = tiles.len().max(1) as i64;
    let (x, y) = tiles.iter().fold((0, 0), |(a, b), &t| {
        let (x, y) = middle(t);
        (a + x, b + y)
    });
    (x / n, y / n)
}

/// The middle of a whole station.
pub fn station_centre(s: &Station) -> (i64, i64) {
    let (a, b) = (centre(&s.sides[0].1), centre(&s.sides[1].1));
    ((a.0 + b.0) / 2, (a.1 + b.1) / 2)
}

impl Station {
    /// The direction from its first side to its second: 10 (right) or 20 (down).
    pub fn across(&self) -> u8 {
        let (a, b) = (centre(&self.sides[0].1), centre(&self.sides[1].1));
        if (b.0 - a.0).abs() >= (b.1 - a.1).abs() {
            10
        } else {
            20
        }
    }
}

/// Whether ship `id` touches a tile of an area.
pub(crate) fn touches(world: &World, id: u16, tiles: &[(i64, i64)]) -> bool {
    let p = &world.players[id as usize];
    let r = (world.ships[p.kind.index()].radius_pixels() + 1) * PIXEL;
    let (x0, y0) = tile_of((p.ship.x - r, p.ship.y - r));
    let (x1, y1) = tile_of((p.ship.x + r, p.ship.y + r));
    (y0..=y1).any(|y| (x0..=x1).any(|x| has(tiles, (x, y))))
}

/// Give a ship its speed upgrade: the most its settings allow.
pub(crate) fn speed_up(world: &mut World, id: u16) {
    let p = &mut world.players[id as usize];
    let s = world.ships[p.kind.index()];
    p.ship.speed = s.maximum_speed;
    p.ship.thrust = s.maximum_thrust;
}

impl Stations {
    pub fn new(l: &Layout) -> Stations {
        Stations {
            owner: vec![None; l.stations.len()],
            inside: vec![None; l.stations.len()],
            out: Vec::new(),
        }
    }

    pub fn tick(
        &mut self,
        world: &mut World,
        l: &Layout,
        cargo: &mut Cargo,
        gear: &mut [Gear],
    ) -> Vec<StationNews> {
        let mut out = Vec::new();
        for (i, s) in l.stations.iter().enumerate() {
            // Queens. While both are there it stays whose it is.
            let queens: Vec<(u16, u16)> = world
                .players
                .iter()
                .filter(|p| p.kind == QUEEN && p.frequency < 2 && alive(world, p.id))
                .filter(|p| s.sides.iter().any(|(_, t)| touches(world, p.id, t)))
                .map(|p| (p.id, p.frequency))
                .collect();
            for &(id, f) in &queens {
                if self.owner[i] != Some(f) && queens.iter().all(|q| q.1 == f) {
                    self.owner[i] = Some(f);
                    out.push(StationNews::Claimed {
                        station: i,
                        team: f,
                        by: id,
                    });
                }
            }
            // Who is inside.
            if let Some(mut inside) = self.inside[i] {
                let id = inside.player;
                let p = &world.players[id as usize];
                let done = inside.age >= REFIT;
                if !alive(world, id) || (p.kind != WORKER && !done) || p.spectating {
                    // Killed in there: the pod is lost.
                    if p.is_dead() {
                        cargo.take(id);
                    }
                    self.inside[i] = None;
                } else if self.owner[i] != Some(p.frequency) && !done {
                    self.leave(world, i, inside);
                    out.push(StationNews::PutOut(id));
                } else {
                    inside.age += 1;
                    if !inside.locked {
                        for e in &world.events {
                            match *e {
                                Event::Steer { player, right } if player == id => {
                                    let side = usize::from(right);
                                    if !has_it(world, id, s.sides[side].0, gear) {
                                        inside.pick = side as u8;
                                    }
                                }
                                // The fire key settles it at once.
                                Event::Trigger {
                                    player,
                                    pressed: true,
                                } if player == id => inside.locked = true,
                                _ => {}
                            }
                        }
                        inside.locked |= inside.age >= CHOOSE;
                    }
                    self.inside[i] = Some(inside);
                    if inside.age == REFIT {
                        cargo.take(id);
                        let u = s.sides[inside.pick as usize].0;
                        upgrade(world, id, u, &mut gear[id as usize]);
                        out.push(StationNews::Upgraded {
                            player: id,
                            upgrade: u,
                        });
                    } else if inside.age >= OUT {
                        self.leave(world, i, inside);
                    }
                }
            }
            // Who flies in.
            self.out.retain(|&(id, at)| {
                at != i || (alive(world, id) && s.sides.iter().any(|(_, t)| touches(world, id, t)))
            });
            let Some(f) = self.owner[i].filter(|_| self.inside[i].is_none()) else {
                continue;
            };
            for id in 0..world.players.len() as u16 {
                if !free_worker(world, id, f)
                    || cargo.carried_by(id).is_none()
                    || self.out.contains(&(id, i))
                {
                    continue;
                }
                let (at, (x, y)) = (place(world, id), station_centre(s));
                let off = (at.0 - x, at.1 - y);
                if off.0.pow(2) + off.1.pow(2) > (OPENING * PIXEL).pow(2) {
                    continue;
                }
                // Until he taps: the side he is nearer to; never what he has.
                let (a, b) = (centre(&s.sides[0].1), centre(&s.sides[1].1));
                let across = (b.0 - a.0, b.1 - a.1);
                let near = usize::from(off.0 * across.0.signum() + off.1 * across.1.signum() > 0);
                let Some(pick) = [near, 1 - near]
                    .into_iter()
                    .find(|&k| !has_it(world, id, s.sides[k].0, gear))
                else {
                    continue;
                };
                let way = way_out(world, (x, y), across, off);
                if let Some(d) = world.duty_mut(id) {
                    d.hold = Some(Hold {
                        x,
                        y,
                        direction: super::track::direction_of(way.0, way.1),
                    });
                }
                self.inside[i] = Some(Inside {
                    player: id,
                    pick: pick as u8,
                    locked: false,
                    age: 0,
                    way,
                });
                out.push(StationNews::Entered {
                    station: i,
                    player: id,
                });
                break;
            }
        }
        out
    }

    /// Whoever is inside comes out of the opening.
    fn leave(&mut self, world: &mut World, i: usize, inside: Inside) {
        self.inside[i] = None;
        self.out.push((inside.player, i));
        if let Some(d) = world.duty_mut(inside.player) {
            d.hold = None;
        }
        let ship = &mut world.players[inside.player as usize].ship;
        (ship.vx, ship.vy) = (inside.way.0 * PUSH, inside.way.1 * PUSH);
    }
}

/// Whether player `id` has upgrade `u` already.
fn has_it(world: &World, id: u16, u: Upgrade, gear: &[Gear]) -> bool {
    match u {
        Upgrade::Speed => gear[id as usize].speed,
        Upgrade::Shield => world.duty(id).is_some_and(|d| d.shield > 0),
        _ => false,
    }
}

/// The way out of a station at (`x`, `y`) whose sides lie `across`: straight
/// on, through the other end of the chamber; back if a wall is there.
fn way_out(world: &World, (x, y): (i64, i64), across: (i64, i64), off: (i64, i64)) -> (i64, i64) {
    let way = if across.0.abs() >= across.1.abs() {
        (0, if off.1 > 0 { -1 } else { 1 })
    } else {
        (if off.0 > 0 { -1 } else { 1 }, 0)
    };
    let open = |(dx, dy): (i64, i64)| {
        (1..=3).all(|k| {
            let t = tile_of((x + dx * k * TILE, y + dy * k * TILE));
            !world.map.is_solid(t.0, t.1)
        })
    };
    let back = (-way.0, -way.1);
    if !open(way) && open(back) {
        back
    } else {
        way
    }
}

/// Give player `id` an upgrade.
pub(crate) fn upgrade(world: &mut World, id: u16, u: Upgrade, gear: &mut Gear) {
    match u {
        Upgrade::Speed => {
            gear.speed = true;
            speed_up(world, id);
        }
        Upgrade::Shield => {
            if let Some(d) = world.duty_mut(id) {
                d.shield = SHIELD;
            }
        }
        weapon => {
            gear.weapon = Some(weapon);
            world.refit(id, warrior(weapon));
            if gear.speed {
                speed_up(world, id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::cargo::Place;
    use super::super::rules::WaspRules;
    use super::super::testing::*;
    use super::*;
    use sim::settings::ShipKind;

    struct Test {
        w: World,
        l: Layout,
        c: Cargo,
        s: Stations,
        g: Vec<Gear>,
    }
    /// Player 0 is a worker of team 0 with a pod, player 1 his queen, player 2
    /// the enemy's. Station 1 is team 0's.
    fn begin() -> Test {
        let (w, l) = arena(&[
            (0, WORKER, 50, 40),
            (0, QUEEN, 30, 100),
            (1, QUEEN, 90, 100),
            (0, WORKER, 40, 100),
        ]);
        let c = Cargo::new(&l, &WaspRules::default(), &w.map);
        let mut s = Stations::new(&l);
        s.owner[0] = Some(0);
        let mut t = Test {
            w,
            l,
            c,
            s,
            g: vec![Gear::default(); 4],
        };
        t.c.pods[0].place = Place::Carried(0);
        t
    }
    impl Test {
        fn run(&mut self, n: u32) -> Vec<StationNews> {
            let mut out = Vec::new();
            for _ in 0..n {
                step(&mut self.w, &[]);
                // (Stations first: a pod in one is lost with its carrier.)
                out.extend(self.s.tick(&mut self.w, &self.l, &mut self.c, &mut self.g));
                self.c.tick(&mut self.w, &self.l);
            }
            out
        }
        /// Fly player `id` into station `i`, a little to side `side`.
        fn enter(&mut self, id: u16, i: usize, side: usize) {
            let (x, y) = station_centre(&self.l.stations[i]);
            let s = &mut self.w.players[id as usize].ship;
            s.x = x + if side == 0 { -4 } else { 4 } * PIXEL;
            (s.y, s.vx, s.vy) = (y - 6 * PIXEL, 0, 0);
        }
        /// One tick in which player 0 taps a key.
        fn tap(&mut self, left: bool, right: bool, bullet: bool) -> Vec<StationNews> {
            let mut out = Vec::new();
            for down in [true, false] {
                let i = sim::ship::Input {
                    left: left && down,
                    right: right && down,
                    bullet: bullet && down,
                    ..sim::ship::Input::NONE
                };
                self.w.step(&[i]);
                out.extend(self.s.tick(&mut self.w, &self.l, &mut self.c, &mut self.g));
                self.c.tick(&mut self.w, &self.l);
            }
            out
        }
        fn kind(&self, id: u16) -> ShipKind {
            self.w.players[id as usize].kind
        }
    }

    #[test]
    fn only_a_queen_claims_and_the_other_queen_flips() {
        let mut t = begin();
        t.c.pods[0].place = Place::Used(0);
        t.enter(0, 1, 0);
        t.run(3);
        assert_eq!(t.s.owner[1], None);
        t.enter(1, 1, 1);
        assert_eq!(
            t.run(3),
            vec![StationNews::Claimed {
                station: 1,
                team: 0,
                by: 1
            }]
        );
        put(&mut t.w, 1, (30, 100));
        t.enter(2, 1, 0);
        t.run(1);
        assert_eq!(t.s.owner[1], Some(1));
    }

    #[test]
    fn two_queens_at_one_station_dont_flip_it_to_and_fro() {
        let mut t = begin();
        t.c.pods[0].place = Place::Used(0);
        t.enter(1, 1, 1);
        t.run(1);
        t.enter(2, 1, 0);
        assert!(t.run(50).is_empty());
        assert_eq!(t.s.owner[1], Some(0));
        // The one who stays has it.
        put(&mut t.w, 1, (30, 100));
        assert_eq!(t.run(5).len(), 1);
        assert_eq!(t.s.owner[1], Some(1));
    }

    #[test]
    fn an_unclaimed_or_enemy_station_does_nothing_nor_one_without_a_pod() {
        for owner in [None, Some(1)] {
            let mut t = begin();
            t.s.owner[0] = owner;
            t.enter(0, 0, 0);
            assert!(t.run(5).is_empty());
        }
        let mut t = begin();
        t.enter(3, 0, 0);
        assert!(t.run(5).is_empty());
    }

    #[test]
    fn he_is_shut_in_changed_and_let_out_ahead() {
        for (side, kind) in [(0, ShipKind::Lancaster), (1, ShipKind::Javelin)] {
            let mut t = begin();
            t.enter(0, 0, side);
            assert_eq!(
                t.run(1),
                vec![StationNews::Entered {
                    station: 0,
                    player: 0
                }]
            );
            assert_eq!(t.s.inside[0].unwrap().shut(), 0);
            // Nothing tapped: the side he was nearer to.
            assert!(t.run(249).is_empty());
            assert_eq!(t.s.inside[0].unwrap().shut(), 1000);
            assert_eq!(t.kind(0), WORKER);
            assert_eq!(t.run(1).len(), 1);
            assert_eq!(t.kind(0), kind);
            assert_eq!(t.c.pods[0].place, Place::Used(0));
            // Still held while the lid opens.
            t.run(29);
            assert!(t.w.duty(0).unwrap().hold.is_some());
            t.run(1);
            assert!(t.w.duty(0).unwrap().hold.is_none());
            assert_eq!(t.s.inside[0], None);
            // He came from above: out below, and not taken again.
            assert!(t.run(300).is_empty());
            assert!(place(&t.w, 0).1 / TILE > 24);
            assert!(alive(&t.w, 0));
        }
    }

    #[test]
    fn a_tap_picks_until_the_time_is_up_or_he_settles_it() {
        // Left by default, a tap to the right.
        let mut t = begin();
        t.enter(0, 0, 0);
        t.run(10);
        t.tap(false, true, false);
        assert_eq!(t.s.inside[0].unwrap().pick, 1);
        t.tap(true, false, false);
        assert_eq!(t.s.inside[0].unwrap().pick, 0);
        t.tap(false, true, false);
        // Too late.
        t.run(100);
        t.tap(true, false, false);
        t.run(150);
        assert_eq!(t.kind(0), ShipKind::Javelin);
        // The fire key ends the choice early, and throws nothing.
        let mut t = begin();
        t.enter(0, 0, 0);
        t.run(10);
        t.tap(false, false, true);
        t.tap(false, true, false);
        let inside = t.s.inside[0].unwrap();
        assert_eq!((inside.pick, inside.locked), (0, true));
        assert_eq!(t.c.carried_by(0), Some(0));
    }

    #[test]
    fn beside_the_opening_nothing_happens() {
        let mut t = begin();
        let at = t.l.stations[0].sides[0].1[0];
        put(&mut t.w, 0, at);
        assert!(t.run(5).is_empty());
    }

    #[test]
    fn a_wall_ahead_sends_him_back_out() {
        let mut t = begin();
        let (x, y) = tile_of(station_centre(&t.l.stations[0]));
        t.w.map.set(x, y + 3, 1);
        t.enter(0, 0, 0);
        t.run(400);
        assert!(place(&t.w, 0).1 / TILE < y);
    }

    #[test]
    fn one_at_a_time() {
        let mut t = begin();
        t.c.pods[1].place = Place::Carried(3);
        t.enter(0, 0, 0);
        t.enter(3, 0, 1);
        assert_eq!(t.run(2).len(), 1);
        assert_eq!(t.s.inside[0].unwrap().player, 0);
        // Then the next.
        let news = t.run(290);
        assert!(news.contains(&StationNews::Entered {
            station: 0,
            player: 3
        }));
    }

    #[test]
    fn killed_inside_frees_it_and_the_pod_is_lost() {
        let mut t = begin();
        t.enter(0, 0, 0);
        t.run(10);
        t.w.kill(0, 2);
        t.run(1);
        assert_eq!(t.s.inside[0], None);
        assert_eq!(t.c.pods[0].place, Place::Used(0));
    }

    #[test]
    fn flipped_meanwhile_puts_him_out_with_his_pod() {
        let mut t = begin();
        t.enter(0, 0, 0);
        t.run(10);
        t.enter(2, 0, 1);
        let news = t.run(1);
        assert!(news.contains(&StationNews::PutOut(0)), "{news:?}");
        assert_eq!(t.c.carried_by(0), Some(0));
        assert_eq!(t.kind(0), WORKER);
        assert!(t.w.duty(0).unwrap().hold.is_none());
    }

    #[test]
    fn speed_and_shield_leave_him_a_worker_and_stay_with_the_weapon() {
        let mut t = begin();
        t.s.owner = vec![Some(0); 3];
        let slow = t.w.players[0].ship.speed;
        t.enter(0, 1, 0);
        t.run(281);
        assert_eq!((t.kind(0), t.g[0].speed), (WORKER, true));
        assert!(t.w.players[0].ship.speed > slow);
        // With another pod he gets what he doesn't have, whatever he taps.
        t.c.pods[1].place = Place::Carried(0);
        put(&mut t.w, 0, (50, 100));
        t.run(1);
        t.enter(0, 1, 0);
        t.run(5);
        assert_eq!(t.s.inside[1].unwrap().pick, 1);
        t.tap(true, false, false);
        assert_eq!(t.s.inside[1].unwrap().pick, 1);
        t.run(275);
        assert_eq!(t.w.duty(0).unwrap().shield, 4);
        // With both, the station leaves him alone.
        t.c.pods[2].place = Place::Carried(0);
        put(&mut t.w, 0, (50, 100));
        t.run(1);
        t.enter(0, 1, 0);
        assert!(t.run(5).is_empty());
        t.enter(0, 2, 0);
        t.run(281);
        assert_eq!(t.kind(0), ShipKind::Warbird);
        assert_eq!(t.w.duty(0).unwrap().shield, 4);
        let (p, s) = (&t.w.players[0], &t.w.ships[ShipKind::Warbird.index()]);
        assert_eq!(p.ship.speed, s.maximum_speed);
        assert_eq!(
            t.g[0],
            Gear {
                weapon: Some(Upgrade::Sword),
                speed: true
            }
        );
    }

    #[test]
    fn leaving_the_game_inside_frees_it() {
        for what in 0..3 {
            let mut t = begin();
            t.enter(0, 0, 0);
            t.run(10);
            match what {
                0 => t.w.remove_player(0),
                1 => t.w.spectate(0, true),
                _ => t.w.change_frequency(0, 1),
            }
            t.run(1);
            assert_eq!(t.s.inside[0], None, "{what}");
        }
    }
}
