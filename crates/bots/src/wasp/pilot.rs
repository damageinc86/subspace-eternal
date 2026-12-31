//! One bot of Killer Wasp: where he goes, how he fights, and how he gets out
//! of the way. He only presses keys.

use super::field::{Danger, Flood};
use super::team::{Captain, Job, Plan};
use super::view::{Role, Upgrade, View};
use super::{at, flying, speed_of};
use crate::brain::MapCache;
use crate::reach::{line_clear, ship_line_clear};
use crate::skill::Skill;
use crate::zero::math::{normalize, orientation_to_heading, rotate, v2, Vector2f};
use crate::zero::steering::{actuate, Me, Steering};
use sim::duty::StrikeKind;
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;

/// The dash: tiles a second, and how far.
const DASH_SPEED: f32 = 32.0;
const DASH_LONG: f32 = 9.0;
/// Ticks between two floods over the map.
const LOOK: u32 = 30;

/// An enemy who can hurt us now.
#[derive(Clone, Copy, Debug)]
struct Threat {
    at: Vector2f,
    speed: Vector2f,
    heading: Vector2f,
    /// He strikes along a line (dash, laser) or all round.
    line: bool,
    /// How near is too near.
    reach: f32,
}

/// What he is about to do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Goal {
    #[default]
    None,
    Pod(Vector2f),
    Bay(usize),
    Station(usize, u8),
    Dock,
    Claim(usize),
    Enemy(u16),
    /// Stay near this place.
    Guard(Vector2f),
}

pub struct Pilot {
    flood: Flood,
    /// When it was run, and from where.
    looked: Option<(u32, Vector2f)>,
    way: Vec<Vector2f>,
    pub goal: Goal,
    rng: VieRng,
    /// Since when each threat is seen, and whether he gets out of its way.
    wary: Option<(u32, bool)>,
    calm: u32,
    /// Where he was, and when, to notice that he is stuck.
    still: (Vector2f, u32),
    /// Fly there until then, whatever else.
    unstick: Option<(Vector2f, u32)>,
    /// His mistake in aiming, in radians, for the time being.
    sloppy: (f32, u32),
    /// When he may strike at whom he sees.
    trigger: Option<(u16, u32)>,
    pressed: bool,
    /// His team's.
    plan: Plan,
}

/// Whether a ship of `radius` pixels can fly straight from `a` to `b` (tiles).
fn free_line(world: &World, a: Vector2f, b: Vector2f, radius: i64) -> bool {
    let px = |p: Vector2f| ((p.x * 16.0) as i64, (p.y * 16.0) as i64);
    ship_line_clear(&world.map, px(a), px(b), radius)
}
fn sees(world: &World, a: Vector2f, b: Vector2f) -> bool {
    let px = |p: Vector2f| ((p.x * 16.0) as i64, (p.y * 16.0) as i64);
    line_clear(&world.map, px(a), px(b))
}
/// How far `p` is from the line that starts at `a` along `way` (of length 1).
fn off_line(p: Vector2f, a: Vector2f, way: Vector2f) -> f32 {
    let d = p - a;
    (d.x * way.y - d.y * way.x).abs()
}

impl Pilot {
    pub fn new(seed: i32) -> Pilot {
        Pilot {
            flood: Flood::default(),
            looked: None,
            way: Vec::new(),
            goal: Goal::None,
            rng: VieRng::new(seed),
            wary: None,
            calm: 0,
            still: (Vector2f::default(), 0),
            unstick: None,
            sloppy: (0.0, 0),
            trigger: None,
            pressed: false,
            plan: Plan::Cargo,
        }
    }

    fn dice(&mut self, n: u32) -> u32 {
        self.rng.next() % n.max(1)
    }

    pub fn think(
        &mut self,
        world: &World,
        v: &View,
        captain: &Captain,
        id: u16,
        skill: Skill,
        cache: &mut MapCache,
    ) -> Input {
        let mut keys = Input::NONE;
        let p = &world.players[id as usize];
        let (Some(_), Some(me), true) = (v.playing, Me::read(world, id), flying(p)) else {
            (self.looked, self.goal, self.wary) = (None, Goal::None, None);
            return keys;
        };
        self.plan = captain.plan;
        let now = world.tick;
        let role = v.role(id);
        if world.duty(id).is_some_and(|d| d.hold.is_some()) {
            self.looked = None;
            self.held(world, v, captain, id, &mut keys);
            return keys;
        }
        let threats = self.threats(world, v, &me, role);
        self.look(world, v, captain, &me, role, cache);

        if self.goal == Goal::Dock
            && v.docks[1 - me.frequency as usize].who.is_some()
            && !captain.block
        {
            // The others were quicker: to dock now is to burn.
            let away = me.position - v.docks[me.frequency as usize].at;
            self.goal = Goal::Guard(me.position + normalize(away) * 7.0);
        }
        let radius = world.ships[p.kind.index()].radius_pixels();
        let mut st = Steering::default();
        let mut burn = false;
        let striking = role != Role::Worker
            && self.fight(world, v, &me, role, skill, &mut st, &mut burn, &mut keys);
        // (A queen has more to lose.)
        let extra = if role == Role::Queen { 30 } else { 0 };
        let flee = self.alarmed(now, !threats.is_empty(), skill, extra) && !keys.bullet;
        if flee {
            let to = self.way_out(world, &me, &threats, radius);
            st = Steering::default();
            st.seek(&me, me.position + to * 6.0);
            burn = true;
        } else if !striking {
            burn = self.travel(world, v, &me, role, radius, &mut st);
        }
        // Stuck: a moment in another direction.
        if self.still.0.distance(me.position) > 2.0 {
            self.still = (me.position, now);
        } else if now.wrapping_sub(self.still.1) > 200 && !matches!(self.goal, Goal::Guard(_)) {
            let turn = self.dice(628) as f32 / 100.0;
            self.unstick = Some((me.position + rotate(v2(8.0, 0.0), turn), now + 60));
            self.still = (me.position, now);
            self.looked = None;
        }
        if let Some((to, until)) = self.unstick {
            if now < until {
                st = Steering::default();
                st.seek(&me, to);
            } else {
                self.unstick = None;
            }
        }
        actuate(&me, &st, &mut keys);
        // A worker's afterburner costs nothing and makes tighter turns.
        let energy = p.ship.energy * 3 > p.ship.max_energy;
        keys.afterburner =
            (role == Role::Worker || burn && energy) && (keys.forward || keys.backward);
        keys
    }

    /// Docked, or shut in a station.
    fn held(&mut self, world: &World, v: &View, c: &Captain, id: u16, keys: &mut Input) {
        // (A key counts when it goes down.)
        self.pressed = !self.pressed;
        if let Some(i) =
            (0..v.stations.len()).find(|&i| v.stations[i].1.is_some_and(|s| s.player == id))
        {
            let inside = v.stations[i].1.unwrap();
            let want = match (c.job(id), self.goal) {
                (_, Goal::Station(at, side)) if at == i => side,
                (Some(Job::Arm(u)), _) => {
                    let sides = v.ground.stations[i].1;
                    sides.iter().position(|&s| s == u).unwrap_or(0) as u8
                }
                _ => inside.pick,
            };
            if inside.locked || !self.pressed {
            } else if inside.pick != want {
                (keys.left, keys.right) = (want == 0, want == 1);
            } else {
                keys.bullet = true;
            }
            return;
        }
        // Pushing: he lets go when somebody comes for him and nobody helps,
        // unless the way is nearly done.
        let me = &world.players[id as usize];
        let f = me.frequency;
        let here = at(me);
        let near = |own: bool, far: f32| {
            world.players.iter().any(|p| {
                (p.frequency == f) == own
                    && p.id != id
                    && flying(p)
                    && v.role(p.id) != Role::Worker
                    && at(p).distance(here) < far
            })
        };
        let danger = near(false, 6.0) && !near(true, 12.0);
        if self.pressed && danger && v.way(f) < 0.85 && c.plan != Plan::Freighter {
            keys.bullet = true;
        }
    }

    /// Every now and then: the way to everything, and what to do.
    fn look(
        &mut self,
        world: &World,
        v: &View,
        c: &Captain,
        me: &Me,
        role: Role,
        cache: &mut MapCache,
    ) {
        let now = world.tick;
        let often = LOOK + (Flood::size(&v.ground) / 4000) as u32 + u32::from(me.id) % 5;
        let done = match self.goal {
            Goal::None => true,
            Goal::Pod(p) => v.carrying(me.id) || !v.pods.contains(&p),
            Goal::Bay(i) => !v.carrying(me.id) || v.filled[me.frequency as usize][i],
            Goal::Station(i, _) => !v.carrying(me.id) || v.stations[i].0 != Some(me.frequency),
            Goal::Dock => c.job(me.id) != Some(Job::Dock),
            Goal::Claim(i) => v.stations[i].0 == Some(me.frequency),
            Goal::Enemy(e) => !flying(&world.players[e as usize]),
            Goal::Guard(_) => false,
        };
        let old = self
            .looked
            .is_none_or(|(t, _)| now.wrapping_sub(t) >= often);
        if !old && !(done && self.looked.is_some_and(|(t, _)| now.wrapping_sub(t) >= 4)) {
            return;
        }
        let e = 1 - me.frequency;
        let mut dangers = Vec::new();
        for p in &world.players {
            if p.frequency != e || !flying(p) || world.duty(p.id).is_some_and(|d| d.protected) {
                continue;
            }
            let (radius, cost) = match (role, v.role(p.id)) {
                (_, Role::Worker) => continue,
                (Role::Worker, Role::Queen) => (12.0, 4),
                (Role::Worker, Role::Warrior(_)) => (9.0, 4),
                (Role::Queen, _) if v.lives[me.frequency as usize] == 1 => (11.0, 4),
                (Role::Queen, Role::Warrior(_)) => (8.0, 2),
                _ => continue,
            };
            dangers.push(Danger {
                at: at(p),
                radius,
                cost,
            });
        }
        if role == Role::Worker && c.job(me.id) != Some(Job::Dock) {
            // Who comes too near the dock is caught by it.
            dangers.push(Danger {
                at: v.docks[me.frequency as usize].at,
                radius: 3.0,
                cost: 10,
            });
        }
        if v.carrying(me.id) {
            // A pod in the enemy's bay counts for them.
            for (b, full) in v.ground.bays[e as usize].iter().zip(&v.filled[e as usize]) {
                if !full {
                    dangers.push(Danger {
                        at: *b,
                        radius: 3.5,
                        cost: 10,
                    });
                }
            }
        }
        let radius = world.ships[world.players[me.id as usize].kind.index()].radius_pixels();
        let (reach, _) = cache.for_radius(&world.map, radius);
        self.flood
            .run(&v.ground, reach, &world.map, me.position, &dangers);
        self.looked = Some((now, me.position));
        self.goal = self.choose(world, v, c, me, role);
        let to = self.target(world, v, me);
        let mut way = std::mem::take(&mut self.way);
        self.flood.way(to, &mut way);
        self.way = way;
    }

    /// The place his goal is at now.
    fn target(&self, world: &World, v: &View, me: &Me) -> Vector2f {
        match self.goal {
            Goal::None => me.position,
            Goal::Pod(p) | Goal::Guard(p) => p,
            Goal::Bay(i) => v.ground.bays[me.frequency as usize][i],
            Goal::Station(i, _) | Goal::Claim(i) => v.ground.stations[i].0,
            Goal::Dock => v.docks[me.frequency as usize].at,
            Goal::Enemy(e) => at(&world.players[e as usize]),
        }
    }

    fn choose(&mut self, world: &World, v: &View, c: &Captain, me: &Me, role: Role) -> Goal {
        let f = me.frequency;
        if role != Role::Worker {
            return self.prey(world, v, c, me, role);
        }
        let far = |p: Vector2f| self.flood.distance(p);
        // Who else of ours goes for the same thing? Who is nearer has it.
        let nearer = |p: Vector2f, carrying: bool| {
            let mine = me.position.distance(p);
            world.players.iter().any(|q| {
                q.frequency == f
                    && q.id != me.id
                    && flying(q)
                    && v.role(q.id) == Role::Worker
                    && v.carrying(q.id) == carrying
                    && at(q).distance(p) < mine
            })
        };
        let bay = || {
            v.ground.bays[f as usize]
                .iter()
                .enumerate()
                .filter(|(i, _)| !v.filled[f as usize][*i])
                .filter_map(|(i, &b)| {
                    let extra = if nearer(b, true) { 6.0 } else { 0.0 };
                    Some((far(b)? + extra, i))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, i)| Goal::Bay(i))
        };
        let pod = |home: bool| {
            let hive = v.ground.bays[f as usize]
                .iter()
                .zip(&v.filled[f as usize])
                .find(|(_, full)| !**full)
                .map(|(b, _)| *b);
            v.pods
                .iter()
                .filter_map(|&p| {
                    let back = hive.filter(|_| home).map_or(0.0, |h| h.distance(p) * 0.7);
                    let extra = if nearer(p, false) { 20.0 } else { 0.0 };
                    Some((far(p)? + back + extra, p))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, p)| Goal::Pod(p))
        };
        match c.job(me.id) {
            Some(Job::Dock) if c.block || v.docks[1 - f as usize].who.is_none() => Goal::Dock,
            Some(Job::Arm(u)) => {
                let Some((i, side)) = v.station_with(f, u, me.position) else {
                    return bay().or_else(|| pod(true)).unwrap_or(Goal::None);
                };
                if !v.carrying(me.id) {
                    return pod(false).unwrap_or(Goal::None);
                }
                // Somebody is in there: wait beside it.
                if v.stations[i].1.is_some() {
                    let s = v.ground.stations[i].0;
                    return Goal::Guard(s + normalize(me.position - s) * 5.0);
                }
                Goal::Station(i, side)
            }
            _ if v.carrying(me.id) => bay().unwrap_or(Goal::None),
            _ => pod(true).unwrap_or(Goal::Guard(v.docks[f as usize].at)),
        }
    }

    /// Whom a queen or a warrior goes for; for the queen also the stations.
    fn prey(&mut self, world: &World, v: &View, c: &Captain, me: &Me, role: Role) -> Goal {
        let (f, e) = (me.frequency, 1 - me.frequency);
        let queen = role == Role::Queen;
        let last = queen && v.lives[f as usize] == 1;
        let mut best = (0.0f32, Goal::None);
        let mut offer = |value: f32, far: Option<f32>, goal: Goal| {
            let score = value / (far.unwrap_or(200.0) + 8.0);
            if score > best.0 {
                best = (score, goal);
            }
        };
        let armed = |i: usize| v.ground.stations[i].1.iter().any(|u| u.is_weapon());
        if queen {
            let weapons = v.owned(f).any(armed);
            for i in 0..v.stations.len() {
                if v.stations[i].0 == Some(f) {
                    continue;
                }
                let value = match (armed(i), weapons) {
                    _ if last => 0.4,
                    (true, false) => 6.0,
                    _ if c.plan == Plan::Freighter => 0.8,
                    _ => 2.2,
                };
                offer(
                    value,
                    self.flood.distance(v.ground.stations[i].0),
                    Goal::Claim(i),
                );
            }
        }
        for p in &world.players {
            if p.frequency != e || !flying(p) || world.duty(p.id).is_some_and(|d| d.protected) {
                continue;
            }
            let held = world.duty(p.id).is_some_and(|d| d.hold.is_some());
            let mut value = match v.role(p.id) {
                Role::Worker if v.carrying(p.id) => 1.6,
                Role::Worker => 1.0,
                Role::Warrior(_) => 1.4,
                Role::Queen if c.plan == Plan::Fight => 1.6,
                Role::Queen => 0.5,
            };
            if v.carrying(p.id) && v.stock(e) >= 0.6 {
                value *= 1.6;
            }
            // Who pushes is easy to hit, but there is time until it matters.
            if held {
                value *= if v.way(e) > 0.6 { 1.6 } else { 0.8 };
            }
            if c.urgent == Some(p.id) {
                value *= 3.0;
            }
            if let Some(q) = v.docks[f as usize].who {
                if at(&world.players[q as usize]).distance(at(p)) < 16.0 && !held {
                    value *= if queen { 1.6 } else { 2.5 };
                }
            }
            // Unless the plan is to fight she keeps near her own.
            if queen && c.plan != Plan::Fight {
                let lone = !world.players.iter().any(|q| {
                    q.frequency == f && q.id != me.id && flying(q) && at(q).distance(at(p)) < 18.0
                });
                if lone {
                    value *= 0.4;
                }
            }
            // A queen has her lives to lose, a warrior only his weapon.
            if queen && v.role(p.id) != Role::Worker {
                value *= if last { 0.15 } else { 0.4 };
            }
            // With one life left she lets them come to her.
            if last {
                let hive = &v.ground.bays[f as usize];
                let home = hive.iter().map(|b| b.distance(at(p))).fold(999.0, f32::min);
                if home > 35.0 && c.urgent != Some(p.id) {
                    value *= 0.1;
                }
            }
            // Who guards the freighter doesn't chase anybody across the map.
            let dock = v.docks[f as usize];
            if c.plan == Plan::Freighter && at(p).distance(dock.at) > 20.0 {
                value *= 0.3;
            }
            // Whom he is after already.
            if self.goal == Goal::Enemy(p.id) {
                value *= 1.35;
            }
            offer(value, self.flood.distance(at(p)), Goal::Enemy(p.id));
        }
        match best.1 {
            Goal::Enemy(_) | Goal::None if last && best.0 < 0.006 => {
                // Home, by the bay in the middle.
                let hive = &v.ground.bays[f as usize];
                Goal::Guard(hive[hive.len() / 2])
            }
            Goal::None => Goal::Guard(v.docks[f as usize].at),
            g => g,
        }
    }

    /// Along the way to his goal. True: he is in a hurry.
    fn travel(
        &mut self,
        world: &World,
        v: &View,
        me: &Me,
        role: Role,
        radius: i64,
        st: &mut Steering,
    ) -> bool {
        let to = self.target(world, v, me);
        let far = me.position.distance(to);
        if self.goal == Goal::None || matches!(self.goal, Goal::Guard(_)) && far < 4.0 {
            st.seek_zero(me);
            return false;
        }
        let next = if far < 12.0 && free_line(world, me.position, to, radius) {
            to
        } else {
            // The farthest point of the way that he can fly straight to, with
            // room to spare if there is any.
            let straight = |room: i64| {
                self.way.iter().rev().copied().find(|&p| {
                    me.position.distance(p) < 14.0
                        && free_line(world, me.position, p, radius + room)
                })
            };
            straight(10)
                .or_else(|| straight(2))
                .or_else(|| straight(0))
                .or_else(|| {
                    let near = |a: &&Vector2f, b: &&Vector2f| {
                        let d = |p: &Vector2f| p.distance_sq(me.position);
                        d(a).total_cmp(&d(b))
                    };
                    let i = self.way.iter().min_by(near)?;
                    let i = self.way.iter().position(|p| p == i)?;
                    self.way.get((i + 1).min(self.way.len() - 1)).copied()
                })
                .unwrap_or(to)
        };
        let exact = matches!(
            self.goal,
            Goal::Pod(_) | Goal::Bay(_) | Goal::Station(..) | Goal::Dock
        );
        if exact && next == to {
            st.arrive(me, to, 5.0, 0.35);
        } else {
            st.seek(me, next);
        }
        role != Role::Worker && far > 8.0
    }

    /// Near his prey: turn, close in and strike. False: too far away yet.
    #[allow(clippy::too_many_arguments)]
    fn fight(
        &mut self,
        world: &World,
        v: &View,
        me: &Me,
        role: Role,
        skill: Skill,
        st: &mut Steering,
        burn: &mut bool,
        keys: &mut Input,
    ) -> bool {
        let now = world.tick;
        let e = 1 - me.frequency;
        let ready = world.duty(me.id).map_or(999, |d| d.ready_in);
        let weapon = match role {
            Role::Warrior(u) => Some(u),
            _ => None,
        };
        let range = match weapon {
            None => 13.0,
            Some(Upgrade::Laser) => 22.0,
            Some(_) => 9.0,
        };
        // The nearest he can see, or the one he is after.
        let guarded = |spot: Vector2f| {
            role == Role::Queen
                && world.players.iter().any(|p| {
                    p.frequency == e
                        && flying(p)
                        && matches!(v.role(p.id), Role::Warrior(Upgrade::Mace | Upgrade::Sword))
                        && at(p).distance(spot) < 6.5
                        && world.duty(p.id).is_some_and(|d| d.ready_in < 25)
                })
        };
        let prey = world
            .players
            .iter()
            .filter(|p| p.frequency == e && flying(p))
            .filter(|p| !world.duty(p.id).is_some_and(|d| d.protected))
            .filter(|p| {
                // A queen doesn't fly into a weapon that waits for her.
                if role != Role::Queen || v.role(p.id) == Role::Worker {
                    return !guarded(at(p));
                }
                // (A mace or a sword is shorter than her dash.)
                if matches!(v.role(p.id), Role::Warrior(Upgrade::Mace | Upgrade::Sword)) {
                    return ready < 10 && at(p).distance(me.position) > 5.0;
                }
                let d = world.duty(p.id);
                let away = d.is_some_and(|d| d.ready_in > 20 || d.hold.is_some());
                let nose = orientation_to_heading(p.ship.direction() as u8);
                away || nose.dot(normalize(me.position - at(p))) < 0.4
            })
            .filter_map(|p| {
                let d = at(p).distance(me.position);
                let chosen = self.goal == Goal::Enemy(p.id);
                // Only a team that plans to kill the queen looks for her.
                let queen = v.role(p.id) == Role::Queen && self.plan != Plan::Fight;
                let order = d * if chosen { 0.45 } else { 1.0 } * if queen { 2.0 } else { 1.0 };
                (d < range * if queen && !chosen { 0.6 } else { 1.0 }
                    && sees(world, me.position, at(p)))
                .then_some((order, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p);
        let Some(prey) = prey else {
            self.trigger = None;
            return false;
        };
        // He needs a moment to see him, and doesn't aim perfectly.
        if self.trigger.is_none_or(|(who, _)| who != prey.id) {
            self.trigger = Some((prey.id, now + skill.reaction_ticks() / 2));
        }
        if now >= self.sloppy.1 {
            let e = skill.aim_error(&mut self.rng) as f32;
            self.sloppy = (e / 40_000.0 * std::f32::consts::TAU, now + 40);
        }
        let may = self.trigger.is_some_and(|(_, t)| now >= t) && ready == 0;
        let (there, moves) = (at(prey), speed_of(prey));
        let d = there.distance(me.position);
        let hull = world.ships[prey.kind.index()].radius_pixels() as f32 / 16.0;
        let nose = orientation_to_heading(world.players[me.id as usize].ship.direction() as u8);
        // Who faces us with a shield can't be hit from here.
        let shielded = world.duty(prey.id).is_some_and(|s| {
            s.shield > 0
                && s.open == 0
                && orientation_to_heading(prey.ship.direction() as u8)
                    .dot(normalize(me.position - there))
                    > 0.5
        });
        match weapon {
            None => {
                // Where he will be when she gets there.
                let aim = there + moves * (d / DASH_SPEED);
                let dir = rotate(normalize(aim - me.position), self.sloppy.0 * 0.5);
                let miss = off_line(me.position + dir * d, me.position, nose);
                let far = aim.distance(me.position);
                let hits = nose.dot(dir) > 0.0
                    && miss < (me.radius + hull) * 0.85
                    && far < DASH_LONG + me.radius + hull - 0.7;
                let open = free_line(world, me.position, aim, 13);
                if may && hits && open && (!shielded || self.dice(100) < 2) {
                    keys.bullet = true;
                }
                st.seek(me, aim);
                if shielded && d < 7.0 {
                    // Round him.
                    let side = rotate(normalize(there - me.position), 1.2);
                    st.reset();
                    st.seek(me, me.position + side * 6.0);
                }
                st.face(me, me.position + dir * 10.0);
                st.set_rotation_threshold(0.9);
                *burn = d > 5.0;
            }
            Some(Upgrade::Laser) => {
                let aim = there + moves * 0.04;
                let dir = rotate(normalize(aim - me.position), self.sloppy.0 * 0.7);
                let hits = nose.dot(dir) > 0.0
                    && off_line(me.position + dir * d, me.position, nose) < hull;
                if may && hits && !shielded {
                    keys.bullet = true;
                }
                if ready > 60 {
                    // Loading: keep away, and near nobody's sword.
                    if d < 12.0 {
                        st.seek(me, me.position + normalize(me.position - there) * 8.0);
                        *burn = d < 8.0;
                        return true;
                    }
                    return false;
                }
                if d > 14.0 {
                    st.seek(me, aim);
                } else if d < 8.0 {
                    st.seek(me, me.position + normalize(me.position - there) * 8.0);
                } else {
                    // Across his line, or the steps of the nose never meet him.
                    let side = rotate(normalize(there - me.position), 1.57);
                    st.seek(me, me.position + side * 6.0);
                }
                st.face(me, me.position + dir * 10.0);
                st.set_rotation_threshold(0.95);
            }
            Some(Upgrade::Mace) => {
                let soon = there + (moves - me.velocity) * 0.05;
                let reach = me.radius + hull + 2.5;
                if may && soon.distance(me.position) < reach - 0.25 && !shielded {
                    keys.bullet = true;
                }
                st.pursue(me, there, moves, nose, 0.0);
                *burn = d > 4.0;
            }
            Some(_) => {
                let soon = there + (moves - me.velocity) * 0.2;
                let far = soon.distance(me.position);
                let ahead = nose.dot(normalize(soon - me.position)) > 0.55;
                if may && ahead && far < 4.1 + hull && !shielded {
                    keys.bullet = true;
                }
                st.pursue(me, there, moves, nose, 0.0);
                let dir = rotate(normalize(soon - me.position), self.sloppy.0);
                st.face(me, me.position + dir * 10.0);
                *burn = d > 4.0;
            }
        }
        let _ = v;
        true
    }

    /// Who could hurt him within the next moment.
    fn threats(&self, world: &World, v: &View, me: &Me, role: Role) -> Vec<Threat> {
        let e = 1 - me.frequency;
        if world.duty(me.id).is_some_and(|d| d.protected) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for p in &world.players {
            if p.frequency != e || !flying(p) {
                continue;
            }
            let Some(d) = world.duty(p.id) else { continue };
            let (there, speed) = (at(p), speed_of(p));
            let heading = orientation_to_heading(p.ship.direction() as u8);
            let far = there.distance(me.position);
            let ahead = heading.dot(normalize(me.position - there));
            let aside = off_line(me.position, there, heading);
            let dashing = d.strike.as_ref().map(|s| s.kind);
            let (on, line, reach) = match v.role(p.id) {
                Role::Worker => continue,
                Role::Queen => (
                    dashing == Some(StrikeKind::Dash) && far < 10.0 && ahead > 0.0 && aside < 3.0
                        || d.ready_in < 15 && far < 12.0 && ahead > 0.85
                        || far < 5.0,
                    true,
                    3.5,
                ),
                Role::Warrior(Upgrade::Laser) => (
                    d.ready_in < 20 && far < 40.0 && ahead > 0.9 && aside < 3.0,
                    true,
                    2.5,
                ),
                Role::Warrior(u) => {
                    let swings = d.strike.is_some() || d.ready_in < 25;
                    // How near he is in a moment.
                    let soon = (there + speed * 0.4).distance(me.position + me.velocity * 0.4);
                    let near = far.min(soon) < 7.5 && (u == Upgrade::Mace || ahead > 0.0);
                    // Her dash comes first, while it reaches farther.
                    let ready = world.duty(me.id).is_some_and(|d| d.ready_in < 5);
                    let first = role == Role::Queen && ready && far > 5.5;
                    (swings && near && !first, false, 8.5)
                }
            };
            if !on || !sees(world, me.position, there) {
                continue;
            }
            // Two who fight see to their weapons, not to each other's.
            let bold = matches!(role, Role::Warrior(Upgrade::Mace | Upgrade::Sword));
            if bold && !line {
                continue;
            }
            out.push(Threat {
                at: there,
                speed,
                heading,
                line,
                reach,
            });
        }
        out
    }

    /// Whether he gets out of the way now: he needs a moment to notice, and
    /// not everybody manages every time.
    fn alarmed(&mut self, now: u32, any: bool, skill: Skill, extra: u32) -> bool {
        if !any {
            self.calm += 1;
            if self.calm > 40 {
                self.wary = None;
            }
            return false;
        }
        self.calm = 0;
        let (since, tries) = match self.wary {
            Some(w) => w,
            None => {
                let tries = self.dice(100) < skill.dodge_percent() + extra;
                *self.wary.insert((now, tries))
            }
        };
        tries && now.wrapping_sub(since) >= skill.reaction_ticks() / 2
    }

    /// The best of sixteen ways out.
    fn way_out(&self, world: &World, me: &Me, threats: &[Threat], radius: i64) -> Vector2f {
        const AHEAD: f32 = 0.6;
        let on = self
            .way
            .iter()
            .find(|p| p.distance(me.position) > 4.0)
            .map(|&p| normalize(p - me.position));
        let mut best = (f32::MIN, me.heading);
        for k in 0..16 {
            let dir = rotate(v2(1.0, 0.0), k as f32 * std::f32::consts::TAU / 16.0);
            let then = me.position + (me.velocity * 0.45 + dir * me.max_speed * 0.55) * AHEAD;
            let mut score = on.map_or(0.0, |w| w.dot(dir) * 1.2);
            // Turning round takes time.
            score += normalize(me.velocity).dot(dir) * 0.6;
            for t in threats {
                let there = t.at + t.speed * (AHEAD * 0.5);
                score += if t.line {
                    2.0 * off_line(then, there, t.heading).min(t.reach + 1.0)
                        + 0.2 * then.distance(there).min(15.0)
                } else {
                    1.2 * then.distance(there).min(t.reach + 4.0)
                };
            }
            if !free_line(world, me.position, me.position + dir * 4.0, radius) {
                score -= 6.0;
            }
            if score > best.0 {
                best = (score, dir);
            }
        }
        best.1
    }
}
