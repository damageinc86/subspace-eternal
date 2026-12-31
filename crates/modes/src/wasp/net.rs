//! Killer Wasp between computers (owner, 2026-12-30: "playing with friends").
//! The host runs the match and tells its state; everybody else's copy runs on
//! by itself between two tellings, and does for its player's own ship what
//! can't wait: his attacks, what holds him, his way back.

use super::cargo::Place;
use super::freighter::State;
use super::game::{Phase, Role, Wasp, SAFE};
use super::scan::Upgrade;
use super::station::{speed_up, station_centre, Inside, OUT, PUSH, SHIELD};
use super::track::direction_of;
use super::{alive, has, middle, place, tile_of, QUEEN};
use sim::duty::{Hold, StrikeKind};
use sim::settings::ShipKind;
use sim::trig::scaled;
use sim::world::{Event, World};

const VERSION: u8 = 1;
const NOBODY: u16 = u16::MAX;

/// What a player's own computer keeps about his ship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    /// The ship he has, and for how long.
    ship: (Option<ShipKind>, u32),
    held: Held,
    shields: u8,
    was_dead: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Held {
    #[default]
    No,
    /// At his team's dock, facing this way.
    Dock(u8),
    /// In a station, whose way out is this.
    Station(i64, i64),
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend(v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn i32(&mut self, v: i64) {
        self.0.extend((v as i32).to_le_bytes());
    }
    fn id(&mut self, v: Option<u16>) {
        self.u16(v.unwrap_or(NOBODY));
    }
    fn bits(&mut self, v: &[bool]) {
        for part in v.chunks(8) {
            self.u8(part.iter().rev().fold(0, |a, &b| a << 1 | u8::from(b)));
        }
    }
}

struct Reader<'a> {
    left: &'a [u8],
    /// The host's ids as they are here.
    ids: &'a dyn Fn(u16) -> Option<u16>,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, b) = self.left.split_first_chunk::<N>()?;
        self.left = b;
        Some(*a)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take::<1>()?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn i32(&mut self) -> Option<i64> {
        self.take().map(|b| i32::from_le_bytes(b).into())
    }
    /// Somebody, or nobody (also one who is gone here already).
    fn id(&mut self) -> Option<Option<u16>> {
        let v = self.u16()?;
        Some((v != NOBODY).then(|| (self.ids)(v)).flatten())
    }
    fn team(&mut self) -> Option<u16> {
        self.u8().filter(|&t| t < 2).map(u16::from)
    }
    fn bits(&mut self, n: usize) -> Option<Vec<bool>> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n.div_ceil(8) {
            let b = self.u8()?;
            out.extend((0..8).map(|k| b >> k & 1 == 1));
        }
        out.truncate(n);
        Some(out)
    }
}

fn role_byte(r: Role) -> u8 {
    match r {
        Role::Worker => 0,
        Role::Queen => 1,
        Role::Warrior(Upgrade::Laser) => 2,
        Role::Warrior(Upgrade::Mace) => 3,
        Role::Warrior(_) => 4,
    }
}

fn role_of(b: u8) -> Option<Role> {
    Some(match b {
        0 => Role::Worker,
        1 => Role::Queen,
        2 => Role::Warrior(Upgrade::Laser),
        3 => Role::Warrior(Upgrade::Mace),
        4 => Role::Warrior(Upgrade::Sword),
        _ => return None,
    })
}

/// A pilot as told.
struct Pilot {
    id: Option<u16>,
    role: Role,
    speed: bool,
    shield: u8,
    given: u8,
}

/// Ticks until the host's answer to a new ship must have come.
const HEARD: u32 = 200;

impl Wasp {
    /// The match for everybody else. With `still`, clocks and whatever moves
    /// by itself are left at nothing: two such are the same as long as nothing
    /// happened that others must hear of.
    pub fn told(&self, world: &World, still: bool) -> Vec<u8> {
        let mut w = Writer::default();
        let clock = |v: u32| if still { 0 } else { v };
        w.u8(VERSION);
        let (tag, t, first) = match self.phase {
            Phase::Idle => (0, 0, false),
            Phase::Choosing(t) => (1, t, false),
            Phase::Confirmed(t) => (2, t, false),
            Phase::Countdown(t, first) => (3, t, first),
            Phase::Playing(t) => (4, t, false),
            Phase::Between(t) => (5, t, false),
        };
        w.u8(tag);
        w.u32(clock(t));
        w.u8(first.into());
        for f in 0..2 {
            w.u32(self.lives[f]);
            w.u32(self.rounds[f]);
            w.id(self.queen[f]);
            w.u8(self.seats[f].len() as u8);
            for s in &self.seats[f] {
                w.id(*s);
            }
            w.u8(self.cargo.filled[f].len() as u8);
            w.bits(&self.cargo.filled[f]);
        }
        let f = &self.freighter;
        w.i32(if still { 0 } else { f.along });
        w.id(f.dock[0]);
        w.id(f.dock[1]);
        let (tag, team, a, b) = match f.state {
            State::Empty => (0, 0, 0, 0),
            State::Pushed(t) => (1, t, 0, 0),
            State::Blocked {
                pusher,
                ticks,
                heat,
            } => (2, pusher, ticks, heat),
            State::Cooling { team, left, from } => (3, team, left, from),
        };
        w.u8(tag);
        w.u8(team as u8);
        w.u32(clock(a));
        w.u32(clock(b));
        w.u8(self.stations.owner.len() as u8);
        for (owner, inside) in self.stations.owner.iter().zip(&self.stations.inside) {
            w.u8(owner.map_or(2, |t| t as u8));
            w.id(inside.map(|i| i.player));
            if let Some(i) = inside {
                w.u8(i.pick | u8::from(i.locked) << 1);
                w.u16(clock(i.age) as u16);
                w.u8(((i.way.0 + 1) * 3 + i.way.1 + 1) as u8);
            }
        }
        w.u16(self.cargo.pods.len() as u16);
        for p in &self.cargo.pods {
            match p.place {
                // Most of them lie where they lay at first.
                Place::Lying { x, y } if (x, y) == middle(p.home) => w.u8(0),
                Place::Lying { x, y } => {
                    w.u8(1);
                    w.i32(x);
                    w.i32(y);
                }
                Place::Carried(id) => {
                    w.u8(2);
                    w.u16(id);
                }
                Place::Flying {
                    x,
                    y,
                    vx,
                    vy,
                    by,
                    team,
                    ticks,
                    loose,
                } => {
                    w.u8(if loose { 4 } else { 3 });
                    w.u16(by);
                    w.u8(team as u8);
                    if !still {
                        for v in [x, y, vx, vy] {
                            w.i32(v);
                        }
                        w.u32(ticks);
                    }
                }
                Place::Used(t) => {
                    w.u8(5);
                    w.u32(clock(t));
                }
            }
        }
        let on = |p: &&sim::player::Player| !p.left && !p.spectating && p.frequency < 2;
        let pilots: Vec<u16> = world.players.iter().filter(on).map(|p| p.id).collect();
        w.u16(pilots.len() as u16);
        for id in pilots {
            let i = id as usize;
            let role = self.roles.get(i).copied().unwrap_or_default();
            let speed = self.gear.get(i).is_some_and(|g| g.speed);
            w.u16(id);
            w.u8(role_byte(role) | u8::from(speed) << 4);
            w.u8(world.duty(id).map_or(0, |d| d.shield));
            w.u8(self.given.get(i).copied().unwrap_or(0));
        }
        w.0
    }

    /// The host's word on the match. `ids`: his player ids as they are here.
    /// Nonsense changes nothing.
    pub fn hear(&mut self, world: &mut World, data: &[u8], ids: &dyn Fn(u16) -> Option<u16>) {
        let mut new = self.clone();
        if let Some(pilots) = new.read(Reader { left: data, ids }) {
            let n = world.players.len();
            new.roles.resize(n, Role::Worker);
            new.gear.resize(n, Default::default());
            new.given.resize(n, 0);
            new.roles.fill(Role::Worker);
            new.gear.fill(Default::default());
            for p in pilots {
                let Some(id) = p.id.filter(|&id| (id as usize) < n) else {
                    continue;
                };
                new.roles[id as usize] = p.role;
                new.gear[id as usize].speed = p.speed;
                new.given[id as usize] = p.given;
                // His own shield everybody knows best himself.
                if world.players[id as usize].remote.is_some() && !world.players[id as usize].left {
                    world.on_duty(id, true);
                    if let Some(d) = world.duty_mut(id) {
                        d.shield = p.shield;
                    }
                }
            }
            *self = new;
        }
    }

    fn read(&mut self, mut r: Reader) -> Option<Vec<Pilot>> {
        let l = self.layout.as_ref()?;
        if r.u8()? != VERSION {
            return None;
        }
        let (tag, t, first) = (r.u8()?, r.u32()?, r.u8()? != 0);
        self.phase = match tag {
            0 => Phase::Idle,
            1 => Phase::Choosing(t),
            2 => Phase::Confirmed(t),
            3 => Phase::Countdown(t, first),
            4 => Phase::Playing(t),
            5 => Phase::Between(t),
            _ => return None,
        };
        for f in 0..2 {
            self.lives[f] = r.u32()?;
            self.rounds[f] = r.u32()?;
            self.queen[f] = r.id()?;
            let seats = r.u8()?;
            self.seats[f] = (0..seats).map(|_| r.id()).collect::<Option<_>>()?;
            if r.u8()? as usize != l.bays[f].len() {
                return None;
            }
            self.cargo.filled[f] = r.bits(l.bays[f].len())?;
        }
        let along = r.i32()?;
        let dock = [r.id()?, r.id()?];
        let (tag, team, a, b) = (r.u8()?, r.team()?, r.u32()?, r.u32()?);
        self.freighter.along = along.clamp(0, l.track.length);
        self.freighter.dock = dock;
        self.freighter.state = match tag {
            0 => State::Empty,
            1 => State::Pushed(team),
            2 => State::Blocked {
                pusher: team,
                ticks: a.min(1000),
                heat: b.min(1000),
            },
            3 => State::Cooling {
                team,
                left: a.clamp(1, 1000),
                from: b.min(1000),
            },
            _ => return None,
        };
        if r.u8()? as usize != l.stations.len() {
            return None;
        }
        for i in 0..l.stations.len() {
            let owner = r.u8()?;
            self.stations.owner[i] = (owner < 2).then_some(owner.into());
            let who = r.u16()?;
            self.stations.inside[i] = None;
            if who != NOBODY {
                let (pick, age, way) = (r.u8()?, r.u16()?, i64::from(r.u8()?.min(8)));
                self.stations.inside[i] = (r.ids)(who).map(|player| Inside {
                    player,
                    pick: pick & 1,
                    locked: pick & 2 != 0,
                    age: age.into(),
                    way: (way / 3 - 1, way % 3 - 1),
                });
            }
        }
        if r.u16()? as usize != self.cargo.pods.len() {
            return None;
        }
        for i in 0..self.cargo.pods.len() {
            let (x, y) = middle(self.cargo.pods[i].home);
            self.cargo.pods[i].place = match r.u8()? {
                0 => Place::Lying { x, y },
                1 => Place::Lying {
                    x: r.i32()?,
                    y: r.i32()?,
                },
                2 => match r.id()? {
                    Some(id) => Place::Carried(id),
                    None => Place::Used(0),
                },
                k @ (3 | 4) => Place::Flying {
                    by: r.id()?.unwrap_or(NOBODY),
                    team: r.team()?,
                    x: r.i32()?,
                    y: r.i32()?,
                    vx: r.i32()?.clamp(-10_000, 10_000),
                    vy: r.i32()?.clamp(-10_000, 10_000),
                    ticks: r.u32()?,
                    loose: k == 4,
                },
                5 => Place::Used(r.u32()?),
                _ => return None,
            };
        }
        let n = r.u16()?;
        (0..n)
            .map(|_| {
                let id = r.id()?;
                let b = r.u8()?;
                Some(Pilot {
                    id,
                    role: role_of(b & 15)?,
                    speed: b & 16 != 0,
                    shield: r.u8()?,
                    given: r.u8()?,
                })
            })
            .collect()
    }

    /// One tick on a computer that only watches the match.
    pub fn watch(&mut self, world: &mut World) {
        let Some(l) = self.layout.clone() else { return };
        world.greens = Default::default();
        let n = world.players.len();
        self.roles.resize(n, Role::Worker);
        self.gear.resize(n, Default::default());
        self.given.resize(n, 0);
        self.teams.resize(n, None);
        self.safe.resize(n, 0);
        self.dead.resize(n, false);
        self.dashes.resize(n, (0, 0));
        for d in &mut self.dashes {
            d.1 = d.1.saturating_add(1);
        }
        // The clocks go on, but what comes at their end is the host's to say.
        let down = |t: u32| t.saturating_sub(1).max(1);
        self.phase = match self.phase {
            Phase::Idle => Phase::Idle,
            Phase::Choosing(t) => Phase::Choosing(down(t)),
            Phase::Confirmed(t) => Phase::Confirmed(down(t)),
            Phase::Countdown(t, first) => Phase::Countdown(down(t), first),
            Phase::Playing(t) => Phase::Playing(t + 1),
            Phase::Between(t) => Phase::Between(down(t)),
        };
        let playing = matches!(self.phase, Phase::Playing(_));
        if playing {
            self.freighter
                .watch(&l.track, &self.gear, self.rules.push_time);
            self.cargo.watch(world);
            for i in self.stations.inside.iter_mut().flatten() {
                i.age = (i.age + 1).min(OUT);
            }
        }
        for id in 0..n as u16 {
            let i = id as usize;
            let p = &world.players[i];
            let (left, remote) = (p.left, p.remote.is_some());
            self.teams[i] = (p.frequency < 2 && !left && !p.spectating).then_some(p.frequency);
            world.on_duty(id, !left);
            let thick = has(&l.molasses, tile_of(place(world, id)));
            let homes = [0, 1].map(|f| self.home(id, f));
            if let Some(d) = world.duty_mut(id) {
                d.tight = self.roles[i] == Role::Worker;
                d.through = self.rules.laser_walls == 1;
                d.thick = if thick { self.rules.molasses } else { 0 };
                d.homes = homes;
            }
            if !left && !remote {
                self.fly(world, &l, id);
            }
        }
        self.hatch(world);
    }

    /// The ship that is flown on this computer.
    fn fly(&mut self, world: &mut World, l: &super::scan::Layout, id: u16) {
        let i = id as usize;
        let dead = world.players[i].is_dead();
        let back = std::mem::replace(&mut self.own.was_dead, dead) && !dead;
        if back && self.roles[i] == Role::Queen && !l.pods[0].is_empty() {
            world.players[i].ship.rotation = 20_000;
        }
        let Some(f) = self.teams[i].filter(|_| alive(world, id)) else {
            self.own.held = Held::No;
            return;
        };
        let on = self.phase != Phase::Idle;
        if on && world.players[i].kind != self.roles[i].kind() {
            world.refit(id, self.roles[i].kind());
        }
        // Between matches the ship he picks decides, once the host has heard
        // of it.
        let kind = world.players[i].kind;
        self.own.ship = match self.own.ship {
            (Some(k), t) if k == kind => (Some(k), t + 1),
            _ => (Some(kind), 0),
        };
        let wanted = self.roles[i].kind();
        if !on && kind != wanted && (kind != QUEEN || self.own.ship.1 > HEARD) {
            world.refit(id, wanted);
        }
        let most = world.ships[world.players[i].kind.index()].maximum_speed;
        if on && self.gear[i].speed && world.players[i].ship.speed != most {
            speed_up(world, id);
        }
        if self.own.shields != self.given[i] {
            self.own.shields = self.given[i];
            if let Some(d) = world.duty_mut(id) {
                d.shield = SHIELD;
            }
        }
        self.hold(world, l, id, f);
        // Safe at home for a while; and always until the round begins.
        let playing = matches!(self.phase, Phase::Playing(_));
        let inside = has(&l.bases[f as usize], tile_of(place(world, id)));
        if let Some(d) = world.duty_mut(id) {
            if on && !playing {
                d.protected = true;
                self.safe[i] = 0;
            } else if d.protected {
                self.safe[i] += 1;
                if playing && (!inside || self.safe[i] >= SAFE) {
                    d.protected = false;
                }
            } else {
                self.safe[i] = 0;
            }
        }
        if !playing {
            return;
        }
        for e in world.events.clone() {
            match e {
                Event::Trigger { player, .. } if player == id => self.attack(world, id),
                // Her dash hit: no pause after it.
                Event::Killed { killer, player } if killer == id && player != id => {
                    let queen = world.players[i].kind == QUEEN;
                    if queen && self.rules.dash_reward > 0 {
                        self.dashes[i].0 = 0;
                        if let Some(d) = world.duty_mut(id) {
                            d.ready_in = 0;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// What holds his ship now, and the push when it lets go.
    fn hold(&mut self, world: &mut World, l: &super::scan::Layout, id: u16, f: u16) {
        let station = (self.stations.inside.iter()).position(|s| s.is_some_and(|s| s.player == id));
        let (held, hold) = if let Some(k) = station {
            let way = self.stations.inside[k].map_or((0, 1), |s| s.way);
            let (x, y) = station_centre(&l.stations[k]);
            let direction = direction_of(way.0, way.1);
            (Held::Station(way.0, way.1), Some(Hold { x, y, direction }))
        } else if self.freighter.dock[f as usize] == Some(id) {
            let h = self.freighter.dock_place(&l.track, f);
            (Held::Dock(h.direction), Some(h))
        } else if let (Phase::Countdown(..), false) = (self.phase, l.gated) {
            let h = self.home(id, f).map(middle).map(|(x, y)| Hold {
                x,
                y,
                direction: world.players[id as usize].ship.direction() as u8,
            });
            (Held::No, h)
        } else {
            (Held::No, None)
        };
        let was = std::mem::replace(&mut self.own.held, held);
        let Some(d) = world.duty_mut(id) else { return };
        d.hold = hold;
        let ship = &mut world.players[id as usize].ship;
        match (was, held) {
            (Held::Dock(way), Held::No) => {
                (ship.vx, ship.vy) = scaled((u32::from(way) + 20) % 40, 1200);
            }
            (Held::Station(x, y), Held::No) => (ship.vx, ship.vy) = (x * PUSH, y * PUSH),
            _ => {}
        }
    }

    /// Whether the host believes that player `id` attacks this way now.
    pub fn may_strike(&self, id: u16, kind: StrikeKind) -> bool {
        let role = self.roles.get(id as usize).copied().unwrap_or_default();
        let fits = match kind {
            StrikeKind::Dash => role == Role::Queen,
            StrikeKind::Laser => role == Role::Warrior(Upgrade::Laser),
            StrikeKind::Mace => role == Role::Warrior(Upgrade::Mace),
            StrikeKind::Sword => role == Role::Warrior(Upgrade::Sword),
        };
        fits && matches!(self.phase, Phase::Playing(_))
    }
}

#[cfg(test)]
mod tests {
    use super::super::rules::WaspRules;
    use super::super::testing::{arena, step};
    use super::super::WORKER;
    use super::*;

    fn game() -> (World, Wasp) {
        let at = [
            (0, QUEEN, 50, 120),
            (1, QUEEN, 54, 120),
            (0, WORKER, 58, 120),
            (1, WORKER, 62, 120),
        ];
        let (mut w, _) = arena(&at);
        w.arena.ship_count = 9;
        let g = Wasp::new(WaspRules::default(), &w.map);
        (w, g)
    }

    /// A match some way into its round, as told and as heard.
    fn round() -> (World, Wasp) {
        let (mut w, mut g) = game();
        let name = |id: u16| format!("P{id}");
        g.command(&mut w, 0, ".startkw", &name).unwrap();
        step(&mut w, &[]);
        g.tick(&mut w, &name);
        for id in 0..4u16 {
            let c = format!(".kwpick {} {}", id % 2, id / 2);
            g.command(&mut w, id, &c, &name).unwrap();
        }
        let mut left = 5000;
        while !matches!(g.phase, Phase::Playing(300..)) {
            step(&mut w, &[]);
            g.tick(&mut w, &name);
            left -= 1;
            assert!(left > 0, "{:?}", g.phase);
        }
        (w, g)
    }

    #[test]
    fn what_is_told_is_what_is_heard() {
        let (w, g) = round();
        let (mut w2, mut g2) = game();
        let data = g.told(&w, false);
        g2.hear(&mut w2, &data, &|id| Some(id));
        assert_eq!(g2.told(&w, false), data);
        assert_eq!(g2.view().seats, g.view().seats);
        // The clock alone is no news.
        let (still, mut later) = (g.told(&w, true), g.clone());
        if let Phase::Playing(t) = &mut later.phase {
            *t += 50;
        }
        assert_eq!(later.told(&w, true), still);
        // Somebody we don't know (yet) has no place here.
        g2.hear(&mut w2, &data, &|id| (id != 2).then_some(id));
        assert_eq!(g2.view().seats[0][1], None);
    }

    #[test]
    fn nonsense_changes_nothing_and_breaks_nothing() {
        let (w, g) = round();
        let (mut w2, mut g2) = game();
        let good = g.told(&w, false);
        g2.hear(&mut w2, &good, &|id| Some(id));
        let before = g2.told(&w2, false);
        for n in 0..good.len() {
            g2.hear(&mut w2, &good[..n], &|id| Some(id));
            assert_eq!(g2.told(&w2, false), before, "cut at {n}");
        }
        // Any byte wrong: taken or not, the game goes on.
        let mut seed = 7u32;
        for _ in 0..4000 {
            let mut bad = good.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let i = (seed >> 8) as usize % bad.len();
                bad[i] = (seed >> 20) as u8;
            }
            let mut g3 = g2.clone();
            g3.hear(&mut w2, &bad, &|id| Some(id));
            for _ in 0..3 {
                g3.watch(&mut w2);
                w2.step(&[]);
            }
            g3.view();
        }
    }
}
