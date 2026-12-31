//! Cargo: pods lie in their fields, workers carry them one at a time, throw
//! them, and fill their team's bays. A throw is caught by teammates and
//! knocked away by enemies (owner, 2026-12-30, as in Killer Queen Black).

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
/// How soon it slows down: the original's `SoccerBallFriction`. (12 in most
/// zones, which is 56 tiles; this is 26.)
const FRICTION: i64 = 70;
/// Slower than this it lies still (pixels per 10 s), and no knock makes it
/// faster than that.
const REST: i64 = 200;
const FASTEST: i64 = 4500;
/// Half a pod, in pixels: this far from a hull it touches it.
const HALF: i64 = 8;
/// Ticks between two throws.
pub const THROW_DELAY: u32 = 100;
/// A pod is picked up from this far beyond the hull, in pixels.
const REACH: i64 = HALF;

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
        /// The thrower's team.
        team: u16,
        ticks: u32,
        /// An enemy knocked it away: nobody can have it until it lies still.
        loose: bool,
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
    /// `team`: whose bay it is; also the other team's.
    Delivered {
        player: u16,
        team: u16,
        bay: usize,
    },
    /// `team`: whose bay it is; also the other team's.
    ThrownIn {
        player: u16,
        team: u16,
        bay: usize,
    },
    /// Player `by`'s throw: caught by a teammate, knocked away by an enemy.
    Caught {
        player: u16,
        by: u16,
    },
    Deflected {
        player: u16,
        by: u16,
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

/// A pod's next step, in small ones so that no wall is jumped: where it is, and
/// its speed after what it bounced off.
fn roll(world: &World, (mut x, mut y): (i64, i64), v: (i64, i64)) -> (i64, i64, i64, i64) {
    let (mut vx, mut vy) = v;
    let wall = |x: i64, y: i64| {
        !(0..1024 * TILE).contains(&x)
            || !(0..1024 * TILE).contains(&y)
            || world
                .map
                .is_wall_pixel(x.div_euclid(PIXEL), y.div_euclid(PIXEL), 9999)
    };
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
    (x, y, vx, vy)
}

/// It rolls out as the original's ball does.
fn slower((vx, vy): (i64, i64), ticks: u32) -> (i64, i64) {
    let left = (1_000_000 - FRICTION * i64::from(ticks)).max(0) / 1000;
    (vx * left / 1000, vy * left / 1000)
}

/// A pod at `at` with speed `v` bounces off ship `id` as a ball off a round
/// wall that moves: its new speed. None if they are moving apart.
fn knocked(world: &World, id: u16, at: (i64, i64), v: (i64, i64)) -> Option<(i64, i64)> {
    let s = &world.players[id as usize].ship;
    let (rx, ry) = (v.0 - s.vx, v.1 - s.vy);
    let (mut nx, mut ny) = (at.0 - s.x, at.1 - s.y);
    if (nx, ny) == (0, 0) {
        (nx, ny) = (-rx, -ry);
    }
    let far = nx * nx + ny * ny;
    let into = rx * nx + ry * ny;
    if into >= 0 || far == 0 {
        return None;
    }
    let (vx, vy) = (v.0 - 2 * into * nx / far, v.1 - 2 * into * ny / far);
    let fast = (vx * vx + vy * vy).isqrt();
    if fast > FASTEST {
        return Some((vx * FASTEST / fast, vy * FASTEST / fast));
    }
    Some((vx, vy))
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

    /// The nearest ship that meets a pod thrown by `by`: any enemy, or a
    /// teammate who could catch it. (Ships held at a dock or in a station, and
    /// teammates with full hands, let it pass; so does the thrower.)
    fn touched(
        &self,
        world: &World,
        at: (i64, i64),
        by: u16,
        team: u16,
        loose: bool,
    ) -> Option<u16> {
        world
            .players
            .iter()
            .filter(|p| p.id != by && p.frequency <= 1 && alive(world, p.id))
            .filter(|p| world.duty(p.id).is_some_and(|d| d.hold.is_none()))
            .filter(|p| {
                p.frequency != team
                    || !loose && free_worker(world, p.id, team) && self.carried_by(p.id).is_none()
            })
            .filter_map(|p| {
                let reach = (world.ships[p.kind.index()].radius_pixels() + HALF) * PIXEL;
                let (x, y) = place(world, p.id);
                let d = (x - at.0).pow(2) + (y - at.1).pow(2);
                (d <= reach * reach).then_some((d, p.id))
            })
            .min()
            .map(|(_, id)| id)
    }

    /// A computer that only watches: what flies flies on until the host says more.
    pub fn watch(&mut self, world: &World) {
        for pod in &mut self.pods {
            if let Place::Flying {
                x,
                y,
                vx,
                vy,
                ticks,
                ..
            } = &mut pod.place
            {
                (*x, *y, *vx, *vy) = roll(world, (*x, *y), (*vx, *vy));
                (*vx, *vy) = slower((*vx, *vy), *ticks);
                *ticks += 1;
            }
        }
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
                team: world.players[id as usize].frequency,
                ticks: 0,
                loose: false,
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
                team: from,
                ticks,
                mut loose,
            } = self.pods[i].place
            else {
                continue;
            };
            (x, y, vx, vy) = roll(world, (x, y), (vx, vy));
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
                continue;
            }
            (vx, vy) = slower((vx, vy), ticks);
            match self.touched(world, (x, y), by, from, loose) {
                Some(id) if world.players[id as usize].frequency == from => {
                    self.pods[i].place = Place::Carried(id);
                    self.pods[i].last = place(world, id);
                    out.push(CargoNews::Caught { player: id, by });
                    continue;
                }
                Some(id) => {
                    if let Some(v) = knocked(world, id, (x, y), (vx, vy)) {
                        (vx, vy) = v;
                        loose = true;
                        out.push(CargoNews::Deflected { player: id, by });
                    }
                }
                None => {}
            }
            if vx * vx + vy * vy < REST * REST {
                self.pods[i].place = Cargo::lay(&world.map, (x, y));
            } else {
                self.pods[i].place = Place::Flying {
                    x,
                    y,
                    vx,
                    vy,
                    by,
                    team: from,
                    ticks: ticks + 1,
                    loose,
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
                // The pod in front first, then he himself; also in the other
                // team's bays, for them (owner, 2026-12-30).
                let hit = [front, at].into_iter().find_map(|p| {
                    [f, 1 - f]
                        .into_iter()
                        .find_map(|t| Some((t, self.empty_bay(l, t, p)?)))
                });
                if let Some((team, bay)) = hit {
                    self.filled[team as usize][bay] = true;
                    self.pods[i].place = Place::Used(returns);
                    out.push(CargoNews::Delivered {
                        player: id,
                        team,
                        bay,
                    });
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
        // A full one of his own: he keeps it.
        c.filled[0][4] = true;
        put(&mut w, 0, l.bays[0][4][0]);
        assert!(run(&mut w, &l, &mut c, &[], 3).is_empty());
        put(&mut w, 0, l.bays[0][5][0]);
        assert_eq!(
            run(&mut w, &l, &mut c, &[], 1),
            vec![CargoNews::Delivered {
                player: 0,
                team: 0,
                bay: 5
            }]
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
        // It slows down on the way.
        let speed = |c: &Cargo| match c.pods[0].place {
            Place::Flying { vx, .. } => vx,
            _ => 0,
        };
        run(&mut w, &l, &mut c, &[], 100);
        let half = speed(&c);
        run(&mut w, &l, &mut c, &[], 100);
        assert!(half < 2500 && speed(&c) < half * 2 / 3, "{half}");
        run(&mut w, &l, &mut c, &[], 100);
        match c.pods[0].place {
            Place::Lying { x, .. } => assert!((75..=77).contains(&(x / TILE)), "{}", x / TILE),
            p => panic!("{p:?}"),
        }
    }

    /// Player 0 (orange) at (50, 120) throws to the right, at player 1 ten
    /// tiles away.
    fn throw_at(f: u16, kind: ShipKind) -> (World, Layout, Cargo, Vec<CargoNews>) {
        let (mut w, l, mut c) = begin(&[(0, WORKER, 50, 120), (f, kind, 60, 120)]);
        c.pods[0].place = Place::Carried(0);
        w.players[0].ship.rotation = 10_000;
        let mut news = run(&mut w, &l, &mut c, &[0], 1);
        news.extend(run(&mut w, &l, &mut c, &[], 70));
        (w, l, c, news)
    }

    #[test]
    fn a_teammate_catches_a_throw() {
        let (_, _, c, news) = throw_at(0, WORKER);
        assert_eq!(news, [CargoNews::Caught { player: 1, by: 0 }]);
        assert_eq!(c.pods[0].place, Place::Carried(1));
        // A warrior of the team can't, and it flies past him.
        let (_, _, c, news) = throw_at(0, ShipKind::Lancaster);
        assert!(news.is_empty(), "{news:?}");
        assert!(matches!(c.pods[0].place, Place::Flying { x, .. } if x > 61 * TILE));
    }

    #[test]
    fn an_enemy_knocks_a_throw_away_and_nobody_has_it_until_it_lies() {
        for kind in [WORKER, super::super::QUEEN, ShipKind::Lancaster] {
            let (mut w, l, mut c, news) = throw_at(1, kind);
            assert_eq!(
                news,
                [CargoNews::Deflected { player: 1, by: 0 }],
                "{kind:?}"
            );
            // Back it goes, through its thrower.
            assert!(matches!(
                c.pods[0].place,
                Place::Flying { vx, loose: true, .. } if vx < 0
            ));
            let mut ticks = 0;
            while let Place::Flying { x, y, .. } = c.pods[0].place {
                // He sits on it all the way.
                let s = &mut w.players[0].ship;
                (s.x, s.y) = (x, y);
                let news = run(&mut w, &l, &mut c, &[], 1);
                assert!(
                    news.is_empty() || news == [CargoNews::Picked(0)],
                    "{news:?}"
                );
                ticks += 1;
            }
            assert!((100..300).contains(&ticks), "{ticks}");
            run(&mut w, &l, &mut c, &[], 1);
            assert_eq!(c.pods[0].place, Place::Carried(0));
        }
    }

    #[test]
    fn whoever_knocked_it_away_may_fetch_it() {
        let (mut w, l, mut c, _) = throw_at(1, WORKER);
        put(&mut w, 0, (20, 120));
        run(&mut w, &l, &mut c, &[], 300);
        let Place::Lying { x, y } = c.pods[0].place else {
            panic!("{:?}", c.pods[0]);
        };
        put(&mut w, 1, tile_of((x, y)));
        assert_eq!(run(&mut w, &l, &mut c, &[], 1), [CargoNews::Picked(1)]);
    }

    #[test]
    fn a_knock_goes_the_way_it_was_hit_and_never_too_fast() {
        let (mut w, ..) = begin(&[(1, WORKER, 60, 120)]);
        let (x, y) = place(&w, 0);
        // From the left against a ship at rest: straight back.
        let far = 20 * PIXEL;
        assert_eq!(knocked(&w, 0, (x - far, y), (3000, 0)), Some((-3000, 0)));
        // Hit on its shoulder: off to the side.
        assert_eq!(
            knocked(&w, 0, (x - far, y - far), (3000, 0)),
            Some((0, -3000))
        );
        // Already leaving.
        assert_eq!(knocked(&w, 0, (x - far, y), (-3000, 0)), None);
        // Rammed.
        w.players[0].ship.vx = -6000;
        assert_eq!(knocked(&w, 0, (x - far, y), (3000, 0)), Some((-FASTEST, 0)));
        // In the very same place.
        w.players[0].ship.vx = 0;
        assert_eq!(knocked(&w, 0, (x, y), (3000, 0)), Some((-3000, 0)));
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
    fn a_pod_brought_into_the_enemys_hive_counts_for_them() {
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
        // Carried in, too.
        c.pods[1].place = Place::Carried(0);
        put(&mut w, 0, l.bays[1][7][0]);
        assert_eq!(
            run(&mut w, &l, &mut c, &[], 5),
            [CargoNews::Delivered {
                player: 0,
                team: 1,
                bay: 7
            }]
        );
        assert!(c.filled[1][7] && c.carried_by(0).is_none());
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
            vec![CargoNews::Delivered {
                player: 0,
                team: 0,
                bay: 4
            }]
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
