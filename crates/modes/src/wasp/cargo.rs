//! Cargo: pods lie in their fields, workers carry them one at a time, throw
//! them, and fill their team's bays.

use super::rules::WaspRules;
use super::scan::{shares, spread, Layout};
use super::{alive, free_worker, has, middle, place, tile_of, PIXEL, TILE, WORKER};
use sim::map::TileMap;
use sim::trig::scaled;
use sim::world::{Event, World};

/// A thrown pod is this much faster than its thrower (pixels per 10 s).
const THROW: i64 = 3000;
/// Where a pod is held: this far in front of the middle of a ship with this
/// radius, in pixels. The original's powerball: the radius less 4.
pub fn nose(radius: i64) -> i64 {
    (radius - 4).max(0)
}
/// Ticks it flies at most, and between two throws.
const FLIGHT: u32 = 150;
pub const THROW_DELAY: u32 = 100;
/// A pod is picked up from this far beyond the hull, in pixels.
const REACH: i64 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Lying {
        x: i64,
        y: i64,
    },
    Carried(u16),
    Flying {
        x: i64,
        y: i64,
        vx: i64,
        vy: i64,
        by: u16,
        ticks: u32,
    },
    /// In a bay, or spent on an upgrade; ticks until it is back (0: never).
    Used(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pod {
    pub place: Place,
    /// The spot in its field.
    pub home: (i64, i64),
    /// Where its carrier was last.
    last: (i64, i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CargoNews {
    Picked(u16),
    Delivered {
        player: u16,
        bay: usize,
    },
    /// `team`: whose bay it is; also the other team's.
    ThrownIn {
        player: u16,
        team: u16,
        bay: usize,
    },
    Dropped(u16),
    Lost(u16),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cargo {
    pub pods: Vec<Pod>,
    /// Which bays of each team are full.
    pub filled: [Vec<bool>; 2],
    returns: u32,
}

/// Where player `id` holds his pod; his middle if a wall is there.
fn open_nose(world: &World, id: u16) -> (i64, i64) {
    let p = &world.players[id as usize];
    let s = &p.ship;
    let (dx, dy) = scaled(s.direction(), PIXEL);
    let nose = nose(world.ships[p.kind.index()].radius_pixels());
    let free = |far: i64| {
        let (x, y) = (s.x + dx * far, s.y + dy * far);
        !world
            .map
            .is_wall_pixel(x.div_euclid(PIXEL), y.div_euclid(PIXEL), 9999)
    };
    if (1..=nose).all(free) {
        (s.x + dx * nose, s.y + dy * nose)
    } else {
        (s.x, s.y)
    }
}

impl Cargo {
    pub fn new(l: &Layout, r: &WaspRules, map: &TileMap) -> Cargo {
        let mut pods = Vec::new();
        for (f, n) in l.fields.iter().zip(shares(&l.fields, r.cargo)) {
            for t in spread(map, &f.tiles, n) {
                let (x, y) = middle(t);
                pods.push(Pod {
                    place: Place::Lying { x, y },
                    home: t,
                    last: (x, y),
                });
            }
        }
        Cargo {
            pods,
            filled: [vec![false; l.bays[0].len()], vec![false; l.bays[1].len()]],
            returns: r.cargo_returns * 100,
        }
    }

    pub fn carried_by(&self, id: u16) -> Option<usize> {
        self.pods.iter().position(|p| p.place == Place::Carried(id))
    }

    /// Player `id`'s pod is spent (on an upgrade).
    pub fn take(&mut self, id: u16) -> bool {
        let used = Place::Used(self.returns);
        match self.carried_by(id) {
            Some(i) => {
                self.pods[i].place = used;
                true
            }
            None => false,
        }
    }

    fn empty_bay(&self, l: &Layout, team: u16, at: (i64, i64)) -> Option<usize> {
        let t = tile_of(at);
        let f = team as usize;
        l.bays[f]
            .iter()
            .zip(&self.filled[f])
            .position(|(tiles, full)| !full && has(tiles, t))
    }

    /// A pod is laid down where something was: on the nearest free tile.
    fn lay(map: &TileMap, (x, y): (i64, i64)) -> Place {
        let edge = |v: i64| v.clamp(TILE, 1023 * TILE - 1);
        let (x, y) = (edge(x), edge(y));
        let (tx, ty) = map.tile_to_lay_on(x, y);
        if (tx, ty) == tile_of((x, y)) && !map.is_solid(tx, ty) {
            return Place::Lying { x, y };
        }
        // Rings around it, until one has room.
        let t = (0..12)
            .flat_map(|r: i64| {
                (-r..=r).flat_map(move |dy| {
                    (-r..=r)
                        .filter(move |dx| dx.abs().max(dy.abs()) == r)
                        .map(move |dx| (tx + dx, ty + dy))
                })
            })
            .find(|&(a, b)| !map.is_solid(a, b))
            .unwrap_or((tx, ty));
        let (x, y) = middle(t);
        Place::Lying { x, y }
    }

    pub fn tick(&mut self, world: &mut World, l: &Layout) -> Vec<CargoNews> {
        let mut out = Vec::new();
        let returns = self.returns;
        // Who can't carry any more, and who fell into a pit.
        for pod in &mut self.pods {
            match &mut pod.place {
                Place::Carried(id) => {
                    let id = *id;
                    let p = &world.players[id as usize];
                    let fell =
                        alive(world, id) && world.events.contains(&Event::Warped { player: id });
                    if fell {
                        let (x, y) = middle(pod.home);
                        pod.place = Place::Lying { x, y };
                        out.push(CargoNews::Lost(id));
                    } else if !alive(world, id) || p.kind != WORKER || p.spectating {
                        pod.place = Cargo::lay(&world.map, pod.last);
                        out.push(CargoNews::Dropped(id));
                    } else {
                        pod.last = place(world, id);
                    }
                }
                Place::Used(left) if *left > 0 => {
                    *left -= 1;
                    if *left == 0 {
                        let (x, y) = middle(pod.home);
                        pod.place = Place::Lying { x, y };
                    }
                }
                _ => {}
            }
        }
        // Throws.
        let pressed: Vec<u16> = world
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Trigger {
                    player,
                    pressed: true,
                } => Some(*player),
                _ => None,
            })
            .collect();
        for id in pressed {
            let Some(i) = self.carried_by(id) else {
                continue;
            };
            let s = world.players[id as usize].ship;
            match world.duty_mut(id) {
                Some(d) if d.hold.is_none() && d.ready_in == 0 => d.ready_in = THROW_DELAY,
                _ => continue,
            }
            let (dx, dy) = scaled(s.direction(), THROW);
            let (x, y) = open_nose(world, id);
            self.pods[i].place = Place::Flying {
                x,
                y,
                vx: s.vx + dx,
                vy: s.vy + dy,
                by: id,
                ticks: 0,
            };
        }
        // In the air.
        for i in 0..self.pods.len() {
            let Place::Flying {
                mut x,
                mut y,
                mut vx,
                mut vy,
                by,
                ticks,
            } = self.pods[i].place
            else {
                continue;
            };
            let wall = |x: i64, y: i64| {
                !(0..1024 * TILE).contains(&x)
                    || !(0..1024 * TILE).contains(&y)
                    || world
                        .map
                        .is_wall_pixel(x.div_euclid(PIXEL), y.div_euclid(PIXEL), 9999)
            };
            // In small steps, so that no wall is jumped.
            let steps = vx.abs().max(vy.abs()) / (4 * PIXEL) + 1;
            for _ in 0..steps {
                if wall(x + vx / steps, y) {
                    vx = -vx;
                } else {
                    x += vx / steps;
                }
                if wall(x, y + vy / steps) {
                    vy = -vy;
                } else {
                    y += vy / steps;
                }
            }
            // It counts for whoever has the bay, as in the original.
            let hit = [0, 1]
                .into_iter()
                .find_map(|t| Some((t, self.empty_bay(l, t, (x, y))?)));
            if let Some((team, bay)) = hit {
                self.filled[team as usize][bay] = true;
                self.pods[i].place = Place::Used(returns);
                out.push(CargoNews::ThrownIn {
                    player: by,
                    team,
                    bay,
                });
            } else if ticks + 1 >= FLIGHT {
                self.pods[i].place = Cargo::lay(&world.map, (x, y));
            } else {
                self.pods[i].place = Place::Flying {
                    x,
                    y,
                    vx,
                    vy,
                    by,
                    ticks: ticks + 1,
                };
            }
        }
        // Deliveries, then pick-ups.
        for id in 0..world.players.len() as u16 {
            let f = world.players[id as usize].frequency;
            if f > 1 || !free_worker(world, id, f) {
                continue;
            }
            let at = place(world, id);
            if let Some(i) = self.carried_by(id) {
                let front = open_nose(world, id);
                if let Some(bay) = self
                    .empty_bay(l, f, front)
                    .or_else(|| self.empty_bay(l, f, at))
                {
                    self.filled[f as usize][bay] = true;
                    self.pods[i].place = Place::Used(returns);
                    out.push(CargoNews::Delivered { player: id, bay });
                }
                continue;
            }
            let reach = (world.ships[WORKER.index()].radius_pixels() + REACH) * PIXEL;
            let near = self
                .pods
                .iter()
                .enumerate()
                .filter_map(|(i, p)| match p.place {
                    Place::Lying { x, y } => {
                        let d = (x - at.0).pow(2) + (y - at.1).pow(2);
                        (d <= reach * reach).then_some((d, i))
                    }
                    _ => None,
                })
                .min();
            if let Some((_, i)) = near {
                self.pods[i].place = Place::Carried(id);
                self.pods[i].last = at;
                out.push(CargoNews::Picked(id));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::scan::tests::{map_of, regions};
    use super::super::testing::*;
    use super::*;
    use sim::settings::ShipKind;

    fn begin(at: &[(u16, ShipKind, i64, i64)]) -> (World, Layout, Cargo) {
        let (w, l) = arena(at);
        let c = Cargo::new(&l, &WaspRules::default(), &w.map);
        (w, l, c)
    }
    fn run(w: &mut World, l: &Layout, c: &mut Cargo, keys: &[u16], n: u32) -> Vec<CargoNews> {
        let mut out = Vec::new();
        for _ in 0..n {
            step(w, keys);
            out.extend(c.tick(w, l));
        }
        out
    }
    /// Put player `id` on the first pod.
    fn to_pod(w: &mut World, c: &Cargo, id: u16, pod: usize) {
        put(w, id, c.pods[pod].home);
    }

    #[test]
    fn a_new_map_is_full_of_pods() {
        let (_, l, c) = begin(&[]);
        assert_eq!(c.pods.len(), 48);
        for f in &l.fields {
            assert_eq!(c.pods.iter().filter(|p| has(&f.tiles, p.home)).count(), 24);
        }
        assert_eq!(c.filled, [vec![false; 12], vec![false; 12]]);
        let m = map_of(regions());
        assert_eq!(c, Cargo::new(&l, &WaspRules::default(), &m));
    }

    #[test]
    fn a_worker_picks_up_one_and_only_one() {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
        to_pod(&mut w, &c, 0, 0);
        assert_eq!(run(&mut w, &l, &mut c, &[], 1), vec![CargoNews::Picked(0)]);
        to_pod(&mut w, &c, 0, 1);
        assert!(run(&mut w, &l, &mut c, &[], 5).is_empty());
        assert_eq!(c.carried_by(0), Some(0));
    }

    #[test]
    fn warriors_and_queens_pick_up_nothing() {
        for k in [super::super::QUEEN, ShipKind::Lancaster] {
            let (mut w, l, mut c) = begin(&[(0, k, 50, 40)]);
            to_pod(&mut w, &c, 0, 0);
            assert!(run(&mut w, &l, &mut c, &[], 5).is_empty());
        }
    }

    #[test]
    fn an_empty_own_bay_takes_the_pod() {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
        to_pod(&mut w, &c, 0, 0);
        run(&mut w, &l, &mut c, &[], 1);
        // The enemy's bay, and a full one of his own: he keeps it.
        put(&mut w, 0, l.bays[1][0][0]);
        assert!(run(&mut w, &l, &mut c, &[], 3).is_empty());
        c.filled[0][4] = true;
        put(&mut w, 0, l.bays[0][4][0]);
        assert!(run(&mut w, &l, &mut c, &[], 3).is_empty());
        put(&mut w, 0, l.bays[0][5][0]);
        assert_eq!(
            run(&mut w, &l, &mut c, &[], 1),
            vec![CargoNews::Delivered { player: 0, bay: 5 }]
        );
        assert!(c.filled[0][5] && c.carried_by(0).is_none());
        // Nobody gets it out again, and it never comes back.
        assert!(run(&mut w, &l, &mut c, &[], 500).is_empty());
        assert_eq!(c.pods[0].place, Place::Used(0));
    }

    #[test]
    fn a_thrown_pod_counts_in_a_bay_also_off_a_wall() {
        for wall in [false, true] {
            let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
            to_pod(&mut w, &c, 0, 0);
            run(&mut w, &l, &mut c, &[], 1);
            let (x, y) = l.bays[0][11][0];
            // From the right, facing left; or facing right against a wall.
            put(&mut w, 0, (x + 8, y));
            w.players[0].ship.rotation = if wall { 10_000 } else { 30_000 };
            if wall {
                for d in -3..=3 {
                    w.map.set(x + 12, y + d, 1);
                }
            }
            let mut news = run(&mut w, &l, &mut c, &[0], 1);
            news.extend(run(&mut w, &l, &mut c, &[], 140));
            assert_eq!(
                news,
                vec![CargoNews::ThrownIn {
                    player: 0,
                    team: 0,
                    bay: 11
                }]
            );
            assert!(c.filled[0][11]);
        }
    }

    #[test]
    fn a_throw_that_misses_lies_where_it_stops() {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
        to_pod(&mut w, &c, 0, 0);
        run(&mut w, &l, &mut c, &[], 1);
        put(&mut w, 0, (50, 120));
        w.players[0].ship.rotation = 10_000;
        run(&mut w, &l, &mut c, &[0], 1);
        assert!(matches!(c.pods[0].place, Place::Flying { .. }));
        run(&mut w, &l, &mut c, &[], 150);
        // 150 ticks at 3 pixels: 28 tiles.
        match c.pods[0].place {
            Place::Lying { x, .. } => assert!((77..=79).contains(&(x / TILE)), "{}", x / TILE),
            p => panic!("{p:?}"),
        }
    }

    #[test]
    fn a_dead_carriers_pod_lies_on_the_last_free_tile() {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
        to_pod(&mut w, &c, 0, 0);
        run(&mut w, &l, &mut c, &[], 1);
        put(&mut w, 0, (50, 120));
        run(&mut w, &l, &mut c, &[], 1);
        w.kill(0, 0);
        assert_eq!(run(&mut w, &l, &mut c, &[], 1), vec![CargoNews::Dropped(0)]);
        let (x, y) = middle((50, 120));
        assert_eq!(c.pods[0].place, Place::Lying { x, y });
        // Inside a wall, and off the map: beside it.
        w.map.set(50, 120, 1);
        let on = |p: Place| match p {
            Place::Lying { x, y } => tile_of((x, y)),
            p => panic!("{p:?}"),
        };
        let t = on(Cargo::lay(&w.map, middle((50, 120))));
        assert!((t.0 - 50).abs() <= 1 && (t.1 - 120).abs() <= 1 && t != (50, 120));
        assert_eq!(on(Cargo::lay(&w.map, (-5, 2000 * TILE))), (1, 1022));
    }

    #[test]
    fn changing_ship_leaving_or_watching_drops_the_pod() {
        for what in 0..3 {
            let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40), (1, WORKER, 60, 40)]);
            to_pod(&mut w, &c, 0, 0);
            run(&mut w, &l, &mut c, &[], 1);
            match what {
                0 => w.change_ship(0, ShipKind::Shark),
                1 => w.remove_player(0),
                _ => w.spectate(0, true),
            }
            assert_eq!(
                run(&mut w, &l, &mut c, &[], 1),
                vec![CargoNews::Dropped(0)],
                "{what}"
            );
            assert!(matches!(c.pods[0].place, Place::Lying { .. }));
        }
    }

    #[test]
    fn a_pod_thrown_into_the_enemys_hive_counts_for_them() {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
        c.pods[0].place = Place::Carried(0);
        // Below freq 1's bay 9, facing up.
        let (x, y) = l.bays[1][8][0];
        put(&mut w, 0, (x, y + 5));
        w.players[0].ship.rotation = 0;
        let mut news = run(&mut w, &l, &mut c, &[0], 1);
        news.extend(run(&mut w, &l, &mut c, &[], 60));
        assert_eq!(
            news,
            vec![CargoNews::ThrownIn {
                player: 0,
                team: 1,
                bay: 8
            }]
        );
        assert!(c.filled[1][8] && !c.filled[0].contains(&true));
        // Carried in, it stays his.
        c.pods[1].place = Place::Carried(0);
        put(&mut w, 0, l.bays[1][7][0]);
        assert!(run(&mut w, &l, &mut c, &[], 5).is_empty());
    }

    #[test]
    fn the_pod_in_front_is_what_goes_into_the_bay() {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
        c.pods[0].place = Place::Carried(0);
        let (x, y) = l.bays[0][4][0];
        // One tile below the bay (two tiles high), nose up.
        put(&mut w, 0, (x, y + 2));
        w.players[0].ship.rotation = 20_000;
        assert!(run(&mut w, &l, &mut c, &[], 2).is_empty());
        w.players[0].ship.rotation = 0;
        assert_eq!(
            run(&mut w, &l, &mut c, &[], 1),
            vec![CargoNews::Delivered { player: 0, bay: 4 }]
        );
    }

    #[test]
    fn a_pod_that_falls_in_a_pit_is_back_in_its_field() {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 40)]);
        w.duty_mut(0).unwrap().homes[0] = Some((20, 27));
        to_pod(&mut w, &c, 0, 0);
        run(&mut w, &l, &mut c, &[], 1);
        w.map.set(70, 120, sim::map::TILE_WORMHOLE);
        put(&mut w, 0, (70, 120));
        assert_eq!(run(&mut w, &l, &mut c, &[], 1), vec![CargoNews::Lost(0)]);
        assert_eq!(tile_of(place(&w, 0)), (20, 27));
        let (x, y) = middle(c.pods[0].home);
        assert_eq!(c.pods[0].place, Place::Lying { x, y });
    }

    #[test]
    fn pods_come_back_only_if_the_file_says_so() {
        let (mut w, l, _) = begin(&[(0, WORKER, 50, 40)]);
        let r = WaspRules {
            cargo_returns: 30,
            ..Default::default()
        };
        let mut c = Cargo::new(&l, &r, &w.map);
        to_pod(&mut w, &c, 0, 0);
        run(&mut w, &l, &mut c, &[], 1);
        put(&mut w, 0, (50, 120));
        assert!(c.take(0) && !c.take(0));
        run(&mut w, &l, &mut c, &[], 2999);
        assert_eq!(c.pods[0].place, Place::Used(1));
        run(&mut w, &l, &mut c, &[], 1);
        assert!(matches!(c.pods[0].place, Place::Lying { .. }));
    }
}
