//! Upgrade stations: a queen claims one by touching it; a worker with a pod
//! who flies into a side comes out with that side's upgrade.

use super::cargo::Cargo;
use super::scan::{Layout, Station, Upgrade};
use super::{alive, free_worker, has, middle, place, tile_of, warrior, PIXEL, QUEEN, TILE, WORKER};
use sim::duty::Hold;
use sim::world::World;

/// Ticks inside.
pub const REFIT: u32 = 250;
/// What a new shield stops.
pub const SHIELD: u8 = 4;

/// What a pilot has beside his shield (that is the world's: `Duty::shield`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gear {
    pub weapon: Option<Upgrade>,
    pub speed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inside {
    pub player: u16,
    /// The side he flew in.
    pub side: u8,
    pub left: u32,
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
                if !alive(world, id) || p.kind != WORKER || p.spectating {
                    // Killed in there: the pod is lost.
                    if p.is_dead() {
                        cargo.take(id);
                    }
                    self.inside[i] = None;
                } else if self.owner[i] != Some(p.frequency) {
                    self.leave(world, id, i, s, inside.side);
                    out.push(StationNews::PutOut(id));
                } else {
                    inside.left -= 1;
                    self.inside[i] = Some(inside);
                    if inside.left == 0 {
                        cargo.take(id);
                        let u = s.sides[inside.side as usize].0;
                        self.leave(world, id, i, s, 1 - inside.side);
                        upgrade(world, id, u, &mut gear[id as usize]);
                        out.push(StationNews::Upgraded {
                            player: id,
                            upgrade: u,
                        });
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
                let t = tile_of(place(world, id));
                let Some(side) = s.sides.iter().position(|(_, tiles)| has(tiles, t)) else {
                    continue;
                };
                let has_it = match s.sides[side].0 {
                    Upgrade::Speed => gear[id as usize].speed,
                    Upgrade::Shield => world.duty(id).is_some_and(|d| d.shield > 0),
                    _ => false,
                };
                if has_it {
                    continue;
                }
                let (a, b) = (centre(&s.sides[side].1), centre(&s.sides[1 - side].1));
                let (x, y) = station_centre(s);
                if let Some(d) = world.duty_mut(id) {
                    d.hold = Some(Hold {
                        x,
                        y,
                        direction: super::track::direction_of(b.0 - a.0, b.1 - a.1),
                    });
                }
                self.inside[i] = Some(Inside {
                    player: id,
                    side: side as u8,
                    left: REFIT,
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

    /// Player `id` comes out beside side `side`, as near as there is room.
    fn leave(&mut self, world: &mut World, id: u16, i: usize, s: &Station, side: u8) {
        self.inside[i] = None;
        self.out.push((id, i));
        let (cx, cy) = station_centre(s);
        let (x, y) = centre(&s.sides[side as usize].1);
        let (dx, dy) = ((x - cx).signum(), (y - cy).signum());
        let room = |x: i64, y: i64| {
            let (tx, ty) = tile_of((x, y));
            !(-1..=1).any(|a| (-1..=1).any(|b| world.map.is_solid(tx + a, ty + b)))
        };
        let mut at = (cx, cy);
        for k in 0..12 {
            let (px, py) = (cx + dx * k * TILE, cy + dy * k * TILE);
            if !room(px, py) {
                break;
            }
            at = (px, py);
            // Two tiles past the station's edge.
            let t = tile_of(at);
            let near = (-2..=2).any(|a| {
                (-2..=2).any(|b| {
                    s.sides
                        .iter()
                        .any(|(_, tiles)| has(tiles, (t.0 + a, t.1 + b)))
                })
            });
            if !near {
                break;
            }
        }
        if let Some(d) = world.duty_mut(id) {
            d.hold = None;
        }
        let ship = &mut world.players[id as usize].ship;
        (ship.x, ship.y) = at;
        // A gentle push out.
        (ship.vx, ship.vy) = (dx * 800, dy * 800);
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
        /// Fly player `id` into side `side` of station `i`.
        fn enter(&mut self, id: u16, i: usize, side: usize) {
            let t = self.l.stations[i].sides[side].1[4];
            put(&mut self.w, id, t);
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
    fn the_side_entered_decides() {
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
            assert!(t.run(249).is_empty());
            assert_eq!(t.kind(0), WORKER);
            assert_eq!(t.run(1).len(), 1);
            assert_eq!(t.kind(0), kind);
            assert_eq!(t.c.pods[0].place, Place::Used(0));
            assert!(alive(&t.w, 0));
            // Out on the far side, and not taken again.
            let x = place(&t.w, 0).0 / TILE;
            assert!(if side == 0 { x > 64 } else { x < 57 }, "{x}");
            assert!(t.w.duty(0).unwrap().hold.is_none());
            assert!(t.run(300).is_empty());
        }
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
        let news = t.run(250);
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
        t.run(251);
        assert_eq!((t.kind(0), t.g[0].speed), (WORKER, true));
        assert!(t.w.players[0].ship.speed > slow);
        // A second one of the same is refused, and he keeps the pod.
        t.c.pods[1].place = Place::Carried(0);
        put(&mut t.w, 0, (50, 100));
        t.run(1);
        t.enter(0, 1, 0);
        assert!(t.run(5).is_empty());
        t.enter(0, 1, 1);
        t.run(251);
        assert_eq!(t.w.duty(0).unwrap().shield, 4);
        t.c.pods[2].place = Place::Carried(0);
        t.enter(0, 2, 0);
        t.run(251);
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
