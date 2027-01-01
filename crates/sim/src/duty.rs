//! Ships a game mode takes in hand (Killer Wasp, owner 2026-12-29): hold one
//! in a dock, change it on the spot, protect it, bring it back home, and
//! close-range strikes that kill what they touch, with a shield against them.
//!
//! All of it is opt-in: with [`World::duties`] empty, as in every other
//! mode, nothing here does anything.

use crate::player::Player;
use crate::remote::{Key, Role, Sent, ToldStrike};
use crate::settings::ShipKind;
use crate::ship::Input;
use crate::trig::{scale_to, scaled, scaled_angle, ANGLE_PER_DEGREE};
use crate::world::{Event, World};
use crate::{UNITS_PER_PIXEL, UNITS_PER_TILE};

/// Where a ship is held, and which of the 40 directions it faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hold {
    pub x: i64,
    pub y: i64,
    pub direction: u8,
}

/// An attack that kills what it touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrikeKind {
    /// The ship itself shoots forward.
    Dash,
    /// A ring around the ship.
    Mace,
    /// A blade from the ship's middle, which swoops left, then right.
    Sword,
    /// A beam from the nose, straight on until a wall. It stays where it was
    /// fired, whatever the ship does.
    Laser,
}

impl StrikeKind {
    /// Ticks it lasts.
    pub fn ticks(self) -> u32 {
        match self {
            StrikeKind::Dash => 30,
            StrikeKind::Mace => 20,
            StrikeKind::Sword => 40,
            StrikeKind::Laser => 40,
        }
    }
}

/// The dash: this far in 30 ticks, the last of them slower and slower.
const DASH_LONG: i64 = 9 * UNITS_PER_TILE;
const DASH_EASE: i64 = 10;

/// The dash's speed at `age` (from 1), if it ends with `out`: even, then
/// down to `out` in equal steps, and always `DASH_LONG` in total.
fn dash_speed(age: u32, out: i64) -> i64 {
    let (long, ease) = (i64::from(StrikeKind::Dash.ticks()), DASH_EASE);
    // long * v - (v - out) * (1 + 2 + ... + ease) / ease = DASH_LONG
    let v = (2 * DASH_LONG - out * (ease + 1)) / (2 * long - ease - 1);
    let k = (i64::from(age) - (long - ease)).max(0);
    v - (v - out) * k / ease
}
/// How far the dash has come at `age`.
fn dash_way(age: u32, out: i64) -> i64 {
    (1..=age.min(StrikeKind::Dash.ticks()))
        .map(|a| dash_speed(a, out))
        .sum()
}

/// The beam: ticks in which it kills (then it only fades), and half its
/// width in pixels.
pub const BEAM_KILLS: u32 = 12;
pub const BEAM_HALF: i64 = 5;
/// The mace: 2.5 tiles beyond the hull, in pixels.
pub const MACE_REACH: i64 = 40;
/// The blade from the ship's middle, in pixels: 3 tiles past the nose.
pub const BLADE: i64 = 68;
/// Degrees to each side of the nose: the blade's swing, the shield, and what
/// counts as nose to nose.
pub const FRONT: i64 = 60;
/// Speed with which two ships are pushed apart (pixels per 10 seconds).
const PUSH: i64 = 2000;
/// How long the shield is down after a shot.
const SHOT_OPEN: u32 = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strike {
    pub kind: StrikeKind,
    pub age: u32,
    /// Ticks it lasts: the usual, or less for who strikes faster.
    pub long: u32,
    /// The dash's direction, where it began, and the speed she glides on with
    /// after it.
    pub direction: u8,
    from: (i64, i64),
    out: i64,
    /// The beam's start and end.
    pub beam: Option<[(i64, i64); 2]>,
    /// Whom it has hit already.
    hit: Vec<u16>,
}

impl Strike {
    /// Where the blade is now ([`blade`]).
    pub fn blade(&self) -> (i64, i64) {
        blade(self.age * StrikeKind::Sword.ticks() / self.long.max(1))
    }
}

/// What a game mode decided for one ship.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Duty {
    pub hold: Option<Hold>,
    /// Nothing hurts it.
    pub protected: bool,
    /// The tile it comes back on after a death or a fall into a wormhole,
    /// protected: on team 0 and on team 1.
    pub homes: [Option<(i64, i64)>; 2],
    /// Hits the shield in front still takes.
    pub shield: u8,
    /// The afterburner only pushes harder, for tight turns: no higher top
    /// speed, and it takes no energy.
    pub tight: bool,
    /// It flies through something thick: this many percent of its top speed at
    /// most; 0: nothing there.
    pub thick: u32,
    /// His beam goes through walls.
    pub through: bool,
    /// Fire the guns on the next tick, whatever the keys.
    pub fire: bool,
    pub strike: Option<Strike>,
    /// Ticks until the next attack.
    pub ready_in: u32,
    /// Ticks the shield is down.
    pub open: u32,
    /// The fire key was down on the last tick, and the keys to turn.
    down: bool,
    turning: [bool; 2],
}

/// Where the blade is `age` ticks into a swing: its length in thousandths, and
/// degrees from the nose (left negative).
pub fn blade(age: u32) -> (i64, i64) {
    // Slow, fast, slow, over 0..=1000.
    let ease = |t: i64| t * t * (3000 - 2 * t) / 1_000_000;
    let part = |from: u32, long: u32| i64::from(age - from) * 1000 / i64::from(long);
    match age {
        0..=7 => (part(0, 7), 0),
        8..=14 => (1000, -FRONT * ease(part(7, 7)) / 1000),
        15..=32 => (1000, 2 * FRONT * ease(part(14, 18)) / 1000 - FRONT),
        33..=40 => {
            let left = 1000 - part(32, 8);
            (left, FRONT * left / 1000)
        }
        _ => (0, 0),
    }
}

/// Whether (`dx`, `dy`) is within [`FRONT`] degrees of `direction`.
pub fn in_front(direction: u32, dx: i64, dy: i64) -> bool {
    let (hx, hy) = scaled(direction, 10_000);
    let (dx, dy) = (dx / 100, dy / 100);
    let dot = i128::from(hx * dx + hy * dy);
    // cos 60 = 1/2
    dot > 0 && 4 * dot * dot >= i128::from(hx * hx + hy * hy) * i128::from(dx * dx + dy * dy)
}

impl Duty {
    /// Nothing holds, protects or drives the ship any more; its home stays.
    pub fn clear(&mut self) {
        *self = Duty {
            homes: self.homes,
            down: self.down,
            turning: self.turning,
            ..Duty::default()
        };
    }
}

impl World {
    /// Take player `id` in hand, or let him go for good.
    pub fn on_duty(&mut self, id: u16, on: bool) {
        let i = id as usize;
        if on {
            if self.duties.len() <= i {
                self.duties.resize(i + 1, None);
            }
            if let Some(d @ None) = self.duties.get_mut(i) {
                *d = Some(Duty::default());
            }
        } else if let Some(d) = self.duties.get_mut(i) {
            *d = None;
            if self.duties.iter().all(Option::is_none) {
                self.duties.clear();
            }
        }
    }

    pub fn duty(&self, id: u16) -> Option<&Duty> {
        self.duties.get(id as usize)?.as_ref()
    }

    pub fn duty_mut(&mut self, id: u16) -> Option<&mut Duty> {
        self.duties.get_mut(id as usize)?.as_mut()
    }

    /// He left, died, or took another ship: nothing holds on to him.
    pub(crate) fn duty_over(&mut self, id: u16) {
        if let Some(d) = self.duty_mut(id) {
            d.clear();
        }
    }

    /// Change player `id`'s ship where it is: place, speed and direction stay,
    /// the rest is as new.
    pub fn refit(&mut self, id: u16, kind: ShipKind) {
        let s = self.ships[kind.index()];
        let p = &mut self.players[id as usize];
        p.kind = kind;
        // Other computers notice a new ship.
        p.entries = p.entries.wrapping_add(1);
        p.ship.reset(&s);
        p.ship.energy = p.ship.max_energy;
    }

    /// Player `id` attacks; `ready_in` ticks until he can again. False if he
    /// can't now.
    pub fn strike(&mut self, id: u16, kind: StrikeKind, ready_in: u32) -> bool {
        if !self.begin_strike(id, kind, ready_in) {
            return false;
        }
        let p = &self.players[id as usize];
        if self.role != Role::Alone && p.remote.is_none() {
            let told = ToldStrike {
                player: id,
                kind,
                x: p.ship.x.div_euclid(UNITS_PER_PIXEL),
                y: p.ship.y.div_euclid(UNITS_PER_PIXEL),
                direction: p.ship.direction() as u8,
                ready_in,
                tick: self.tick,
            };
            self.sent.push(Sent::Strike(told));
        }
        true
    }

    /// Remote player `s.player` attacked, `age` ticks ago. Whoever is hit here
    /// sees it begin first: it counts as at most a few ticks old, or a beam
    /// would be over before it is heard of.
    pub fn strike_remote(&mut self, s: &ToldStrike, age: u32) -> bool {
        const OLDEST: u32 = 3;
        let i = s.player as usize;
        let Some(p) = self.players.get(i) else {
            return false;
        };
        if p.remote.is_none() || p.is_dead() || !p.in_game {
            return false;
        }
        let was = p.ship;
        let ship = &mut self.players[i].ship;
        (ship.x, ship.y) = (s.x * UNITS_PER_PIXEL, s.y * UNITS_PER_PIXEL);
        ship.rotation = i64::from(s.direction) * 1000;
        if let Some(d) = self.duty_mut(s.player) {
            // (His own computer knows what is ready.)
            (d.ready_in, d.strike, d.hold) = (0, None, None);
        }
        let ok = self.begin_strike(s.player, s.kind, s.ready_in);
        if ok {
            let (player, kind) = (s.player, s.kind);
            self.events.push(Event::Strikes { player, kind });
        }
        let ship = &mut self.players[i].ship;
        (ship.x, ship.y) = (was.x, was.y);
        if let Some(k) = self.duty_mut(s.player).and_then(|d| d.strike.as_mut()) {
            k.age = age.min(OLDEST);
        }
        ok
    }

    /// Remote player `id`'s shield stopped an attack by `by`: what is left of
    /// it. If the attack came from here it ends, and pushes back.
    pub fn shield_remote(&mut self, id: u16, by: u16, left: u8) {
        let Some(d) = self.duty_mut(id) else { return };
        d.shield = left;
        self.events.push(Event::ShieldHit {
            player: id,
            by,
            left,
        });
        let here = |p: &Player| p.remote.is_none() && !p.is_dead() && p.in_game;
        let i = by as usize;
        if !self.players.get(i).is_some_and(here) {
            return;
        }
        let kind = self
            .duty(by)
            .and_then(|d| d.strike.as_ref())
            .map(|s| s.kind);
        match kind {
            None | Some(StrikeKind::Laser) => return,
            Some(StrikeKind::Dash) => self.end_strike(i),
            Some(_) => {}
        }
        let at = self.players[id as usize].ship;
        self.push_from(i, at.x, at.y);
    }

    /// A game mode blows player `id` up. A remote ship's own computer does it.
    pub fn doom(&mut self, id: u16) {
        if self.players[id as usize].remote.is_some() {
            self.sent.push(Sent::Doom { player: id });
        } else {
            self.kill(id as usize, id);
        }
    }

    fn begin_strike(&mut self, id: u16, kind: StrikeKind, ready_in: u32) -> bool {
        let Some(p) = self.players.get(id as usize) else {
            return false;
        };
        let direction = p.ship.direction() as u8;
        let from = (p.ship.x, p.ship.y);
        // After a dash she keeps what she flew forward before it, half her
        // top speed at least; never what she drifted aside or backwards.
        let (hx, hy) = scaled(u32::from(direction), 1000);
        let top = i64::from(p.ship.speed);
        let out = ((p.ship.vx * hx + p.ship.vy * hy) / 1000).clamp(top / 2, top);
        let through = self.duty(id).is_some_and(|d| d.through);
        let beam = (kind == StrikeKind::Laser).then(|| self.beam(id as usize, through));
        let fit = p.in_game && !p.is_dead();
        let Some(d) = self.duty_mut(id) else {
            return false;
        };
        let busy = d.strike.as_ref().is_some_and(|s| s.age < s.long);
        if !fit || d.ready_in > 0 || busy || d.hold.is_some() {
            return false;
        }
        let long = match ready_in {
            0 => kind.ticks(),
            n => kind.ticks().min(n),
        };
        d.ready_in = ready_in;
        d.open = long;
        d.strike = Some(Strike {
            kind,
            age: 0,
            long,
            direction,
            from,
            out,
            beam,
            hit: Vec::new(),
        });
        true
    }

    /// The beam player `i` would fire: from his nose to the first wall, or to
    /// the edge of the map.
    fn beam(&self, i: usize, through: bool) -> [(i64, i64); 2] {
        let p = &self.players[i];
        let nose = self.ships[p.kind.index()].radius_pixels() * UNITS_PER_PIXEL;
        // (`scaled` itself can't go across a whole map.)
        const ONE: i64 = 100_000;
        let (hx, hy) = scaled(p.ship.direction(), ONE);
        let at = |far: i64| (p.ship.x + hx * far / ONE, p.ship.y + hy * far / ONE);
        let edge = 1024 * UNITS_PER_TILE;
        let open = |(x, y): (i64, i64)| {
            (0..edge).contains(&x)
                && (0..edge).contains(&y)
                && (through
                    || !self.map.is_wall_pixel(
                        x.div_euclid(UNITS_PER_PIXEL),
                        y.div_euclid(UNITS_PER_PIXEL),
                        p.frequency,
                    ))
        };
        // From the middle on, so that a nose in a wall shoots nowhere.
        let step = 2 * UNITS_PER_PIXEL;
        let mut far = 0;
        while open(at(far + step)) {
            far += step;
        }
        [at(nose.min(far)), at(far)]
    }

    /// Player `id` fires his guns once; `ready_in` ticks until he can again.
    pub fn shoot(&mut self, id: u16, ready_in: u32) -> bool {
        match self.duty_mut(id) {
            Some(d) if d.ready_in == 0 && d.hold.is_none() => {
                d.ready_in = ready_in;
                d.open = SHOT_OPEN;
                d.fire = true;
                true
            }
            _ => false,
        }
    }

    /// Before the ships move: time passes, a dash drives its ship.
    pub(crate) fn duties_begin(&mut self) {
        for i in 0..self.duties.len() {
            let Some(d) = &mut self.duties[i] else {
                continue;
            };
            d.ready_in = d.ready_in.saturating_sub(1);
            d.open = d.open.saturating_sub(1);
            let p = &mut self.players[i];
            if !p.in_game || p.is_dead() || p.left {
                (d.strike, d.fire) = (None, false);
                continue;
            }
            if d.thick > 0 {
                // A tenth of what is too fast goes with every tick.
                let most = i64::from(p.ship.speed) * i64::from(d.thick) / 100;
                let (vx, vy) = (p.ship.vx, p.ship.vy);
                if vx * vx + vy * vy > most * most {
                    (p.ship.vx, p.ship.vy) = (vx * 9 / 10, vy * 9 / 10);
                }
            }
            if let Some(s) = &mut d.strike {
                s.age += 1;
                let dash = s.kind == StrikeKind::Dash;
                if s.age > s.long {
                    d.strike = None;
                } else if dash {
                    let speed = dash_speed(s.age, s.out);
                    let slowed = match d.thick {
                        0 => speed,
                        n => speed * i64::from(n) / 100,
                    };
                    (p.ship.vx, p.ship.vy) = scaled(u32::from(s.direction), slowed);
                }
            }
        }
    }

    /// Held ships are where they are held.
    pub(crate) fn duties_hold(&mut self) {
        for (d, p) in self.duties.iter().zip(&mut self.players) {
            let Some(h) = d.as_ref().and_then(|d| d.hold) else {
                continue;
            };
            if p.in_game && !p.is_dead() && p.remote.is_none() {
                (p.ship.x, p.ship.y) = (h.x, h.y);
                (p.ship.vx, p.ship.vy) = (0, 0);
                p.ship.rotation = i64::from(h.direction) * 1000;
            }
        }
    }

    /// The keys of a ship on duty: fire goes to the mode, items to nobody.
    pub(crate) fn duty_input(&mut self, i: usize, input: Input) -> Input {
        let flying = self.players[i].in_game && !self.players[i].is_dead();
        let Some(d) = self.duties.get_mut(i).and_then(Option::as_mut) else {
            return input;
        };
        let (pressed, fire) = (input.bullet && !d.down, d.fire);
        d.down = input.bullet;
        d.fire = false;
        let held = d.hold.is_some();
        let turn = [input.left, input.right];
        let tapped = [0, 1].map(|k| held && turn[k] && !d.turning[k]);
        d.turning = turn;
        let dashing = matches!(&d.strike, Some(s) if s.kind == StrikeKind::Dash);
        for right in [false, true] {
            if tapped[usize::from(right)] && flying {
                self.events.push(Event::Steer {
                    player: i as u16,
                    right,
                });
                if self.role == Role::Member {
                    let key = if right { Key::Right } else { Key::Left };
                    self.sent.push(Sent::Press(key));
                }
            }
        }
        if pressed && flying && self.role == Role::Member {
            self.sent.push(Sent::Press(Key::Fire));
        }
        if input.bullet && flying {
            self.events.push(Event::Trigger {
                player: i as u16,
                pressed,
            });
        }
        Input {
            forward: input.forward && !held && !dashing,
            backward: input.backward && !held && !dashing,
            left: input.left && !held,
            right: input.right && !held,
            afterburner: input.afterburner && !held && !dashing,
            bullet: fire,
            ..Input::NONE
        }
    }

    /// A ship on duty that just came back goes home, protected.
    pub(crate) fn duty_home(&mut self, i: usize) {
        let Some(d) = self.duties.get_mut(i).and_then(Option::as_mut) else {
            return;
        };
        let team = self.players[i].frequency as usize;
        let Some((tx, ty)) = d.homes.get(team).copied().flatten() else {
            return;
        };
        d.protected = true;
        let ship = &mut self.players[i].ship;
        ship.x = tx * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        ship.y = ty * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        (ship.vx, ship.vy) = (0, 0);
    }

    /// Whether `a`'s strike touches `b` now.
    fn strike_touches(&self, a: usize, b: usize) -> bool {
        let Some(s) = self.duties[a].as_ref().and_then(|d| d.strike.as_ref()) else {
            return false;
        };
        let (p, q) = (&self.players[a], &self.players[b]);
        let radius = |p: &Player| self.ships[p.kind.index()].radius_pixels() * UNITS_PER_PIXEL;
        let (dx, dy) = (q.ship.x - p.ship.x, q.ship.y - p.ship.y);
        let reach = match s.kind {
            StrikeKind::Laser => {
                let Some([(x0, y0), (x1, y1)]) = s.beam.filter(|_| s.age <= BEAM_KILLS) else {
                    return false;
                };
                let (bx, by) = (i128::from(x1 - x0), i128::from(y1 - y0));
                let (dx, dy) = (i128::from(q.ship.x - x0), i128::from(q.ship.y - y0));
                let r = i128::from(radius(q) + BEAM_HALF * UNITS_PER_PIXEL);
                let sq = bx * bx + by * by;
                // The point of the beam nearest the other ship.
                let dot = (bx * dx + by * dy).clamp(0, sq);
                let (ex, ey) = match sq {
                    0 => (dx, dy),
                    _ => (dx - bx * dot / sq, dy - by * dot / sq),
                };
                return ex * ex + ey * ey < r * r;
            }
            StrikeKind::Dash if p.remote.is_some() => {
                // Where his own computer has him by now, not where the last
                // news of him left him: that jumps over whom he meets.
                let thick = self.duties[a].as_ref().map_or(0, |d| d.thick);
                let way = dash_way(s.age, s.out);
                let way = if thick > 0 {
                    way * i64::from(thick) / 100
                } else {
                    way
                };
                let (hx, hy) = scaled(u32::from(s.direction), 10_000);
                let at = (s.from.0 + hx * way / 10_000, s.from.1 + hy * way / 10_000);
                let (dx, dy) = (q.ship.x - at.0, q.ship.y - at.1);
                let r = radius(p) + radius(q);
                return dx * dx + dy * dy < r * r && self.open_line(s.from, at, p.frequency);
            }
            StrikeKind::Dash => radius(p) + radius(q),
            StrikeKind::Mace => radius(p) + radius(q) + MACE_REACH * UNITS_PER_PIXEL,
            StrikeKind::Sword => {
                let (long, degrees) = s.blade();
                let angle = (i64::from(p.ship.direction()) * 9 + degrees) * ANGLE_PER_DEGREE;
                let (bx, by) = scaled_angle(angle, BLADE * UNITS_PER_PIXEL * long / 1000);
                // The point of the blade nearest the other ship.
                let sq = i128::from(bx) * i128::from(bx) + i128::from(by) * i128::from(by);
                let dot = i128::from(bx) * i128::from(dx) + i128::from(by) * i128::from(dy);
                let t = if sq == 0 {
                    0
                } else {
                    (dot * 1000 / sq).clamp(0, 1000) as i64
                };
                let (ex, ey) = (dx - bx * t / 1000, dy - by * t / 1000);
                let r = radius(q);
                return sq > 0 && ex * ex + ey * ey < r * r && self.open_between(a, b);
            }
        };
        dx * dx + dy * dy < reach * reach && self.open_between(a, b)
    }

    /// No wall on the straight line between two ships.
    fn open_between(&self, a: usize, b: usize) -> bool {
        let (p, q) = (&self.players[a].ship, &self.players[b].ship);
        self.open_line((p.x, p.y), (q.x, q.y), p.frequency)
    }

    fn open_line(&self, p: (i64, i64), q: (i64, i64), frequency: u16) -> bool {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let steps = dx.abs().max(dy.abs()) / (4 * UNITS_PER_PIXEL) + 1;
        (1..steps).all(|k| {
            !self.map.is_wall_pixel(
                (p.0 + dx * k / steps).div_euclid(UNITS_PER_PIXEL),
                (p.1 + dy * k / steps).div_euclid(UNITS_PER_PIXEL),
                frequency,
            )
        })
    }

    /// A dash from here meets the shield of a remote ship: it ends at once and
    /// not only when that ship's computer says so.
    fn dash_meets_shield(&mut self, a: usize) {
        let dash = |d: &Duty| matches!(&d.strike, Some(s) if s.kind == StrikeKind::Dash);
        if self.players[a].remote.is_some() || !self.duties[a].as_ref().is_some_and(dash) {
            return;
        }
        let me = self.players[a].ship;
        let hit = (0..self.players.len()).find(|&b| {
            let q = &self.players[b];
            let shield = self
                .duty(b as u16)
                .is_some_and(|d| d.shield > 0 && d.open == 0);
            shield
                && q.remote.is_some()
                && q.frequency != self.players[a].frequency
                && q.in_game
                && !q.is_dead()
                && in_front(q.ship.direction(), me.x - q.ship.x, me.y - q.ship.y)
                && self.strike_touches(a, b)
        });
        if let Some(b) = hit {
            let at = self.players[b].ship;
            self.end_strike(a);
            self.push_from(a, at.x, at.y);
        }
    }

    /// Whether `b`'s shield stops something that comes from (`x`, `y`), and
    /// if so, what that does: one hit less, and a push.
    pub(crate) fn shield_stops(&mut self, b: usize, by: u16, x: i64, y: i64) -> bool {
        let ship = &self.players[b].ship;
        let (dx, dy, direction) = (x - ship.x, y - ship.y, ship.direction());
        let Some(d) = self.duties.get_mut(b).and_then(Option::as_mut) else {
            return false;
        };
        if d.shield == 0 || d.open > 0 || !in_front(direction, dx, dy) {
            return false;
        }
        d.shield -= 1;
        let left = d.shield;
        self.events.push(Event::ShieldHit {
            player: b as u16,
            by,
            left,
        });
        if self.role != Role::Alone {
            self.sent.push(Sent::Shield {
                player: b as u16,
                by,
                left,
            });
        }
        self.push_from(b, x, y);
        true
    }

    /// Push ship `i` away from a point.
    fn push_from(&mut self, i: usize, x: i64, y: i64) {
        if self.duties[i].as_ref().is_some_and(|d| d.hold.is_some()) {
            return;
        }
        let ship = &mut self.players[i].ship;
        let (dx, dy) = (ship.x - x, ship.y - y);
        let sq = (dx * dx + dy * dy) as u128;
        ship.vx += scale_to(dx, sq, PUSH);
        ship.vy += scale_to(dy, sq, PUSH);
    }

    /// Ship `i` touched a wall on this tick. If it was dashing: running into
    /// the wall ends the dash and it bounces off as from its ordinary top
    /// speed; brushing along the wall, up to 27 degrees, it slides on without
    /// a bounce (owner, 2026-12-30).
    fn dash_meets_wall(&mut self, i: usize) {
        let Some(s) = self.duties[i].as_ref().and_then(|d| d.strike.as_ref()) else {
            return;
        };
        if s.kind != StrikeKind::Dash {
            return;
        }
        const ONE: i64 = 1000;
        let (dx, dy) = scaled(u32::from(s.direction), ONE);
        let speed = dash_speed(s.age.max(1), s.out);
        let bounce = self.arena.effective_bounce_factor();
        let ship = &mut self.players[i].ship;
        // Which way the wall sent it: the dash's direction, mirrored.
        let long = (ship.vx * ship.vx + ship.vy * ship.vy).isqrt();
        if long == 0 {
            self.end_strike(i);
            return;
        }
        let (bx, by) = (ship.vx * ONE / long, ship.vy * ONE / long);
        // It turns by twice the angle to the wall: 0.485 is the cosine of twice
        // 30.5 degrees, halfway to the next of the 40 directions.
        if dx * bx + dy * by >= 485 * ONE {
            // Halfway between the two is along the wall, and as long as the
            // angle's cosine: what is left of the speed.
            let (ax, ay) = (dx + bx, dy + by);
            ship.vx = speed * ax / (2 * ONE);
            ship.vy = speed * ay / (2 * ONE);
            ship.bounced = false;
            return;
        }
        let back = i64::from(ship.speed) * 16 / bounce;
        let v = (bx * back / ONE, by * back / ONE);
        self.end_strike(i);
        let ship = &mut self.players[i].ship;
        (ship.vx, ship.vy) = v;
    }

    /// Something stops a strike short. Whoever dashed stands still then.
    fn end_strike(&mut self, i: usize) {
        if let Some(d) = self.duties[i].as_mut() {
            if let Some(s) = d.strike.take() {
                if s.kind == StrikeKind::Dash {
                    let ship = &mut self.players[i].ship;
                    (ship.vx, ship.vy) = (0, 0);
                }
            }
        }
    }

    /// Everything the strikes touch this tick. Strikes nose to nose are found
    /// first: they push both ships back and kill nobody.
    pub(crate) fn duties_strike(&mut self) {
        let striking =
            |w: &World, i: usize| matches!(w.duties.get(i), Some(Some(d)) if d.strike.is_some());
        let n = self.duties.len();
        if !(0..n).any(|i| striking(self, i)) {
            return;
        }
        for i in 0..n {
            if self.players[i].ship.bounced {
                self.dash_meets_wall(i);
            }
        }
        if self.role != Role::Alone {
            for a in 0..n {
                self.dash_meets_shield(a);
            }
        }
        let mut hits = Vec::new();
        for a in 0..n {
            for b in 0..self.players.len() {
                let (p, q) = (&self.players[a], &self.players[b]);
                if a != b
                    && p.frequency != q.frequency
                    && q.in_game
                    && !q.is_dead()
                    && !q.left
                    && !q.ship.safe
                    && q.remote.is_none()
                    && !self.duty(b as u16).is_some_and(|d| d.protected)
                    && striking(self, a)
                    && self.strike_touches(a, b)
                {
                    hits.push((a, b));
                }
            }
        }
        let beams = |w: &World, i: usize| matches!(w.duties[i].as_ref().and_then(|d| d.strike.as_ref()), Some(s) if s.kind == StrikeKind::Laser);
        for &(a, b) in &hits {
            // A beam is nothing to push against.
            if beams(self, a) || self.duty(b as u16).is_some() && beams(self, b) {
                continue;
            }
            let (p, q) = (self.players[a].ship, self.players[b].ship);
            if striking(self, a)
                && striking(self, b)
                && in_front(p.direction(), q.x - p.x, q.y - p.y)
                && in_front(q.direction(), p.x - q.x, p.y - q.y)
            {
                self.end_strike(a);
                self.end_strike(b);
                self.push_from(a, q.x, q.y);
                self.push_from(b, p.x, p.y);
                self.events.push(Event::Clash {
                    a: a as u16,
                    b: b as u16,
                });
            }
        }
        // Who strikes counts before anybody falls: two who hit each other in
        // the same tick both do.
        let mut kinds = Vec::new();
        for (a, b) in hits {
            let Some(s) = self.duties[a].as_mut().and_then(|d| d.strike.as_mut()) else {
                continue;
            };
            if !s.hit.contains(&(b as u16)) {
                s.hit.push(b as u16);
                kinds.push((a, b, s.kind));
            }
        }
        let mut stopped = Vec::new();
        for (a, b, kind) in kinds {
            if self.players[b].is_dead() || stopped.contains(&a) {
                continue;
            }
            let from = self.players[a].ship;
            if self.shield_stops(b, a as u16, from.x, from.y) {
                if kind == StrikeKind::Laser {
                    continue;
                }
                if kind == StrikeKind::Dash {
                    stopped.push(a);
                    self.end_strike(a);
                }
                let at = self.players[b].ship;
                self.push_from(a, at.x, at.y);
                continue;
            }
            self.events.push(Event::Struck {
                player: b as u16,
                by: a as u16,
                kind,
            });
            self.kill(b, a as u16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::TileMap;

    const T: i64 = UNITS_PER_TILE;

    /// Two teams on an empty map (or `map`), all on duty: Warbirds, facing
    /// up at the given tiles.
    fn world_on(map: TileMap, at: &[(u16, i64, i64)]) -> World {
        let mut w = World::new(map);
        for &(f, ..) in at {
            let id = w.add_player(ShipKind::Warbird, f);
            w.on_duty(id, true);
        }
        w.step(&[]);
        w.step(&[]);
        for (i, &(_, x, y)) in at.iter().enumerate() {
            place(&mut w, i, x * T, y * T);
        }
        w
    }
    fn world(at: &[(u16, i64, i64)]) -> World {
        world_on(TileMap::empty(), at)
    }
    fn place(w: &mut World, i: usize, x: i64, y: i64) {
        let s = &mut w.players[i].ship;
        (s.x, s.y, s.vx, s.vy) = (x, y, 0, 0);
    }
    fn face(w: &mut World, i: usize, d: i64) {
        w.players[i].ship.rotation = d * 1000;
    }
    fn dead(w: &World, i: usize) -> bool {
        w.players[i].is_dead()
    }
    fn run(w: &mut World, n: u32) -> Vec<Event> {
        let mut out = Vec::new();
        for _ in 0..n {
            w.step(&[]);
            out.append(&mut w.events.clone());
        }
        out
    }
    const FIRE: Input = Input {
        bullet: true,
        ..Input::NONE
    };

    #[test]
    fn a_world_without_duties_is_the_same_as_ever() {
        let play = |touch: bool| {
            let map = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
            let mut w = World::new(map);
            for f in 0..4 {
                let id = w.add_player(ShipKind::Warbird, f % 2);
                if touch {
                    w.on_duty(id, true);
                    w.on_duty(id, false);
                }
            }
            assert!(w.duties.is_empty());
            for t in 0..2000u32 {
                let keys: Vec<Input> = (0..4)
                    .map(|i| Input {
                        forward: (t / 50 + i) % 3 != 0,
                        left: (t / 30 + i) % 4 == 0,
                        bullet: (t + i) % 5 == 0,
                        bomb: (t + i) % 90 == 0,
                        ..Input::NONE
                    })
                    .collect();
                w.step(&keys);
            }
            (w.players, w.weapons.list)
        };
        assert_eq!(play(false), play(true));
    }

    #[test]
    fn a_held_ship_stays_and_turns_as_told() {
        let mut w = world(&[(0, 512, 512)]);
        w.duty_mut(0).unwrap().hold = Some(Hold {
            x: 500 * T,
            y: 400 * T,
            direction: 10,
        });
        let push = Input {
            forward: true,
            left: true,
            ..Input::NONE
        };
        for _ in 0..200 {
            w.step(&[push]);
        }
        let s = &w.players[0].ship;
        assert_eq!((s.x, s.y, s.vx, s.vy), (500 * T, 400 * T, 0, 0));
        assert_eq!(s.direction(), 10);
    }

    #[test]
    fn a_held_ship_tells_once_that_it_was_steered() {
        let mut w = world(&[(0, 512, 512)]);
        let left = Input {
            left: true,
            ..Input::NONE
        };
        let steered = |w: &World| {
            let is = |e: &&Event| matches!(e, Event::Steer { right: false, .. });
            w.events.iter().filter(is).count()
        };
        // Flying free, it just turns.
        w.step(&[left]);
        assert_eq!(steered(&w), 0);
        w.step(&[]);
        let (x, y) = (w.players[0].ship.x, w.players[0].ship.y);
        w.duty_mut(0).unwrap().hold = Some(Hold { x, y, direction: 0 });
        let n: usize = (0..5)
            .map(|_| {
                w.step(&[left]);
                steered(&w)
            })
            .sum();
        assert_eq!(n, 1);
        assert_eq!(w.players[0].ship.direction(), 0);
    }

    #[test]
    fn a_tight_afterburner_pushes_harder_but_no_faster_and_costs_nothing() {
        let fly = |tight: bool, afterburner: bool, ticks: u32| {
            let mut w = world(&[(0, 512, 512)]);
            w.duty_mut(0).unwrap().tight = tight;
            let full = w.players[0].ship.energy;
            let push = Input {
                forward: true,
                afterburner,
                ..Input::NONE
            };
            for _ in 0..ticks {
                w.step(&[push]);
            }
            let s = &w.players[0].ship;
            (-s.vy, s.energy == full)
        };
        // Sooner up to the same speed.
        assert!(fly(true, true, 20).0 > fly(true, false, 20).0);
        assert_eq!(fly(true, true, 400), fly(false, false, 400));
        // An ordinary one is faster, and is paid for.
        let ordinary = fly(false, true, 120);
        assert!(ordinary.0 > fly(true, true, 120).0 && !ordinary.1);
    }

    #[test]
    fn refit_keeps_place_speed_and_direction() {
        let mut w = world(&[(0, 512, 512)]);
        let s = &mut w.players[0].ship;
        (s.vx, s.vy, s.rotation, s.energy) = (900, -300, 7_500, 5);
        let (before, entries) = (w.players[0].ship, w.players[0].entries);
        w.refit(0, ShipKind::Lancaster);
        let p = &w.players[0];
        let s = &p.ship;
        assert_eq!(p.kind, ShipKind::Lancaster);
        assert_eq!(
            (s.x, s.y, s.vx, s.vy, s.rotation),
            (before.x, before.y, before.vx, before.vy, before.rotation)
        );
        assert_eq!(s.energy, s.max_energy);
        assert!(p.in_game && p.entries != entries);
        // An ordinary ship change is as ever: out, and back at a start.
        w.change_ship(0, ShipKind::Spider);
        assert!(!w.players[0].in_game);
    }

    #[test]
    fn nothing_hurts_a_protected_ship() {
        let mut w = world(&[(0, 512, 512), (1, 512, 508)]);
        w.duty_mut(1).unwrap().protected = true;
        for _ in 0..5 {
            w.shoot(0, 0);
            run(&mut w, 40);
        }
        let s = &w.players[1].ship;
        assert_eq!(s.energy, s.max_energy);
        w.strike(0, StrikeKind::Sword, 0);
        run(&mut w, 45);
        assert!(!dead(&w, 1));
    }

    #[test]
    fn the_fire_key_is_reported_not_fired() {
        let mut w = world(&[(0, 512, 512)]);
        let mut seen = Vec::new();
        for _ in 0..3 {
            w.step(&[FIRE]);
            seen.extend(w.events.iter().filter_map(|e| match e {
                Event::Trigger { pressed, .. } => Some(*pressed),
                _ => None,
            }));
        }
        assert_eq!(seen, vec![true, false, false]);
        assert!(w.weapons.list.is_empty());
        // Told to, it fires once.
        assert!(w.shoot(0, 100));
        assert!(!w.shoot(0, 100));
        let fired = run(&mut w, 50)
            .iter()
            .filter(|e| matches!(e, Event::Fired { .. }))
            .count();
        assert_eq!(fired, 1);
    }

    #[test]
    fn items_and_bombs_do_nothing() {
        let mut w = world(&[(0, 512, 512)]);
        w.players[0].ship.repels = 3;
        for _ in 0..10 {
            w.step(&[Input {
                bomb: true,
                mine: true,
                repel: true,
                warp: true,
                ..Input::NONE
            }]);
        }
        assert!(w.weapons.list.is_empty());
        assert_eq!(w.players[0].ship.repels, 3);
    }

    #[test]
    fn he_comes_back_at_home_protected() {
        let mut w = world(&[(0, 512, 512)]);
        w.duty_mut(0).unwrap().homes[0] = Some((100, 200));
        w.kill(0, 0);
        let wait = w.arena.enter_delay as u32 + 80;
        run(&mut w, wait);
        assert!(!dead(&w, 0) && w.players[0].in_game);
        let s = &w.players[0].ship;
        assert_eq!((s.x / T, s.y / T), (100, 200));
        assert!(w.duty(0).unwrap().protected);
    }

    #[test]
    fn home_goes_with_the_team() {
        let mut w = world(&[(0, 512, 512)]);
        w.duty_mut(0).unwrap().homes = [Some((100, 200)), Some((300, 400))];
        w.change_frequency(0, 1);
        run(&mut w, 400);
        assert_eq!(w.players[0].ship.x / T, 300);
        assert!(w.duty(0).unwrap().protected);
    }

    #[test]
    fn a_wormhole_takes_him_home_too() {
        let mut map = TileMap::empty();
        map.set(300, 300, crate::map::TILE_WORMHOLE);
        let mut w = world_on(map, &[(0, 512, 512)]);
        w.duty_mut(0).unwrap().homes[0] = Some((100, 200));
        place(&mut w, 0, 300 * T + 8000, 300 * T + 8000);
        w.step(&[]);
        assert_eq!(w.players[0].ship.x / T, 100);
        assert!(w.events.contains(&Event::Warped { player: 0 }));
        assert!(w.duty(0).unwrap().protected);
    }

    #[test]
    fn the_blade_goes_out_left_right_and_back() {
        assert_eq!(blade(0), (0, 0));
        assert_eq!(blade(7), (1000, 0));
        assert_eq!(blade(14), (1000, -60));
        assert_eq!(blade(23), (1000, 0));
        assert_eq!(blade(32), (1000, 60));
        assert_eq!(blade(40), (0, 0));
        assert_eq!(blade(41), (0, 0));
    }

    #[test]
    fn the_dash_goes_nine_tiles_and_kills_what_it_touches() {
        let mut w = world(&[(0, 512, 512), (1, 512, 508), (0, 512, 510)]);
        w.players[0].ship.vx = 40;
        assert!(w.strike(0, StrikeKind::Dash, 35));
        let y = w.players[0].ship.y;
        let e = run(&mut w, 31);
        let gone = y - w.players[0].ship.y;
        assert!((143_000..=145_000).contains(&gone), "{gone}");
        assert!(dead(&w, 1) && !dead(&w, 2));
        assert!(e.contains(&Event::Struck {
            player: 1,
            by: 0,
            kind: StrikeKind::Dash
        }));
        // Out of it she glides on, and doesn't drift aside.
        let (s, half) = (w.players[0].ship, i64::from(w.players[0].ship.speed) / 2);
        assert!(
            s.vx == 0 && (-half - 5..=-half + 5).contains(&s.vy),
            "{}",
            s.vy
        );
        // Ready again after 35.
        assert!(!w.strike(0, StrikeKind::Dash, 30));
        run(&mut w, 4);
        assert!(w.strike(0, StrikeKind::Dash, 30));
    }

    /// Owner, 2026-12-30: "sometimes ... at the end i get sent backwards
    /// without flying in reverse". She got her old speed back, whatever way
    /// that was.
    #[test]
    fn a_dash_never_ends_backwards_or_sideways_nor_with_a_jolt() {
        for (vx, vy) in [(0, 0), (0, 2000), (0, -2000), (2000, 0), (-1500, 1500)] {
            let mut w = world(&[(0, 512, 512)]);
            let top = i64::from(w.players[0].ship.speed);
            (w.players[0].ship.vx, w.players[0].ship.vy) = (vx, vy);
            let y = w.players[0].ship.y;
            assert!(w.strike(0, StrikeKind::Dash, 30));
            let mut speeds = Vec::new();
            let mut at = y;
            for _ in 0..40 {
                w.step(&[]);
                let now = w.players[0].ship.y;
                speeds.push(at - now);
                at = now;
            }
            let s = &w.players[0].ship;
            assert!(s.vx.abs() < 5, "{vx},{vy}: {}", s.vx);
            assert!(
                (top / 2 - 5..=top).contains(&-s.vy),
                "{vx},{vy}: {} of {top}",
                -s.vy
            );
            // Always forward, and it slows down bit by bit.
            assert!(speeds.iter().all(|&v| v > 0), "{speeds:?}");
            assert!(
                speeds.windows(2).all(|p| (p[0] - p[1]).abs() < 700),
                "{speeds:?}"
            );
            let gone: i64 = speeds[..30].iter().sum();
            assert!((142_000..=146_000).contains(&gone), "{gone}");
        }
    }

    #[test]
    fn the_dash_stops_at_a_wall() {
        let mut map = TileMap::empty();
        for x in 500..525 {
            map.set(x, 509, 1);
        }
        let mut w = world_on(map, &[(0, 512, 512), (1, 512, 507)]);
        w.strike(0, StrikeKind::Dash, 30);
        run(&mut w, 26);
        assert!(w.players[0].ship.y > 510 * T);
        assert!(!dead(&w, 1));
        assert!(w.duty(0).unwrap().strike.is_none());
    }

    /// Owner, 2026-12-30: running into a wall she bounces off as in ordinary
    /// flight without afterburner; brushing along it she doesn't.
    #[test]
    fn a_dash_bounces_off_a_wall_but_slides_along_it() {
        let dash = |d: i64| {
            let mut map = TileMap::empty();
            for x in 400..625 {
                map.set(x, 509, 1);
            }
            let mut w = world_on(map, &[(0, 512, 512)]);
            w.arena.bounce_factor = 32;
            // Just under the wall.
            w.players[0].ship.y = 510 * T + 15_000;
            face(&mut w, 0, d);
            let x = w.players[0].ship.x;
            assert!(w.strike(0, StrikeKind::Dash, 30));
            let mut loud = 0;
            for _ in 0..31 {
                w.step(&[]);
                loud += u32::from(w.players[0].ship.bounced);
            }
            let s = w.players[0].ship;
            (s.vx, s.vy, s.x - x, loud, i64::from(s.speed))
        };
        // Straight up into it: back down with half her ordinary speed.
        let (vx, vy, far, loud, top) = dash(0);
        assert!((top / 2 - 5..=top / 2 + 5).contains(&vy), "{vy} of {top}");
        assert!(
            vx.abs() < 5 && far.abs() < 1000 && loud == 1,
            "{vx} {far} {loud}"
        );
        // At 45 degrees: off to the side, just as fast.
        let (vx, vy, _, loud, _) = dash(5);
        let fast = (vx * vx + vy * vy).isqrt();
        assert!(vx > 0 && (vx - vy).abs() < 10 && loud == 1, "{vx} {vy}");
        assert!(
            (top / 2 - 9..=top / 2 + 9).contains(&fast),
            "{fast} of {top}"
        );
        // At 9, 18 and 27 degrees: along it, nearly all nine tiles.
        for d in [9, 8, 7] {
            let (vx, vy, far, loud, _) = dash(d);
            assert!(far > 7 * T + T / 2, "{d}: {far}");
            assert!(vx > top / 3 && vy.abs() < 5, "{d}: {vx} {vy}");
            assert_eq!(loud, 0, "{d}");
        }
    }

    #[test]
    fn the_beam_kills_everybody_on_its_way_however_far() {
        // Up from (512, 900): one near, one far, a friend, one beside it.
        let at = [
            (0, 512, 900),
            (1, 512, 890),
            (1, 512, 30),
            (0, 512, 700),
            (1, 515, 600),
        ];
        let mut w = world(&at);
        assert!(w.strike(0, StrikeKind::Laser, 400));
        run(&mut w, 2);
        let down: Vec<bool> = (0..5).map(|i| dead(&w, i)).collect();
        assert_eq!(down, [false, true, true, false, false]);
        // It stays where it was fired, and only fades later.
        let beam = w.duty(0).unwrap().strike.as_ref().unwrap().beam;
        face(&mut w, 0, 10);
        run(&mut w, BEAM_KILLS);
        assert_eq!(w.duty(0).unwrap().strike.as_ref().unwrap().beam, beam);
        place(&mut w, 4, 512 * T, 600 * T);
        run(&mut w, 10);
        assert!(!dead(&w, 4));
        run(&mut w, 40);
        assert!(w.duty(0).unwrap().strike.is_none());
    }

    #[test]
    fn walls_stop_the_beam_unless_the_mode_says_otherwise() {
        for through in [false, true] {
            let mut map = TileMap::empty();
            map.set(512, 700, 1);
            let mut w = world_on(map, &[(0, 512, 800), (1, 512, 600)]);
            w.duty_mut(0).unwrap().through = through;
            w.strike(0, StrikeKind::Laser, 400);
            let end = w.duty(0).unwrap().strike.as_ref().unwrap().beam.unwrap()[1].1;
            run(&mut w, 3);
            assert_eq!(dead(&w, 1), through);
            assert_eq!(end < 700 * T, through);
        }
    }

    #[test]
    fn a_shield_stops_the_beam() {
        let mut w = shielded(20);
        w.strike(0, StrikeKind::Laser, 400);
        let e = run(&mut w, 30);
        assert!(!dead(&w, 1));
        let hits = e.iter().filter(|e| matches!(e, Event::ShieldHit { .. }));
        assert_eq!(hits.count(), 1);
    }

    #[test]
    fn what_is_thick_slows_ships_and_dashes() {
        let go = |thick: u32, dash: bool| {
            let mut w = world(&[(0, 512, 512)]);
            let y = w.players[0].ship.y;
            if dash {
                w.strike(0, StrikeKind::Dash, 30);
            }
            let up = Input {
                forward: true,
                ..Input::NONE
            };
            for _ in 0..if dash { 30 } else { 300 } {
                w.duty_mut(0).unwrap().thick = thick;
                w.step(&[up]);
            }
            (y - w.players[0].ship.y, -w.players[0].ship.vy)
        };
        let (free, slow) = (go(0, false).1, go(40, false).1);
        assert!(slow > 0 && slow <= free * 42 / 100, "{slow} of {free}");
        let (free, slow) = (go(0, true).0, go(40, true).0);
        assert!(
            (free * 38..=free * 42).contains(&(slow * 100)),
            "{slow} of {free}"
        );
    }

    #[test]
    fn the_mace_hits_all_round_not_beyond() {
        // Warbirds have a radius of 14 pixels: 40 + 28 from middle to middle.
        for (d, hit) in [(67, true), (69, false)] {
            let mut w = world(&[(0, 512, 512), (1, 100, 100)]);
            let y = w.players[0].ship.y;
            place(&mut w, 1, 512 * T, y + d * 1000);
            w.strike(0, StrikeKind::Mace, 60);
            run(&mut w, 21);
            assert_eq!(dead(&w, 1), hit, "{d}");
        }
    }

    #[test]
    fn two_who_hit_each_other_at_once_both_die() {
        for (x0, x1) in [(512, 514), (514, 512)] {
            let mut w = world(&[(0, x0, 512), (1, x1, 512)]);
            w.strike(0, StrikeKind::Mace, 60);
            w.strike(1, StrikeKind::Mace, 60);
            run(&mut w, 3);
            assert!(dead(&w, 0) && dead(&w, 1));
        }
    }

    #[test]
    fn the_sword_kills_where_the_blade_is() {
        // 45 degrees to the left, 60 pixels away.
        let mut w = world(&[(0, 512, 512), (1, 100, 100), (1, 100, 100)]);
        let (x, y) = (512 * T, 512 * T);
        place(&mut w, 1, x - 42_000, y - 42_000);
        place(&mut w, 2, x, y + 40_000);
        w.strike(0, StrikeKind::Sword, 40);
        run(&mut w, 5);
        assert!(!dead(&w, 1));
        run(&mut w, 9);
        assert!(dead(&w, 1));
        run(&mut w, 30);
        assert!(!dead(&w, 2));
    }

    #[test]
    fn walls_and_team_mates_stop_strikes() {
        let mut map = TileMap::empty();
        for x in 500..525 {
            map.set(x, 510, 1);
        }
        let mut w = world_on(map, &[(0, 512, 512), (1, 512, 508), (0, 514, 512)]);
        w.strike(0, StrikeKind::Mace, 60);
        run(&mut w, 25);
        run(&mut w, 40);
        w.strike(0, StrikeKind::Sword, 60);
        run(&mut w, 45);
        assert!(!dead(&w, 1) && !dead(&w, 2));
    }

    /// Player 0 below player 1, who faces direction `d`, with a shield.
    fn shielded(d: i64) -> World {
        let mut w = world(&[(0, 512, 512), (1, 512, 509)]);
        face(&mut w, 1, d);
        w.duty_mut(1).unwrap().shield = 4;
        w
    }

    #[test]
    fn a_shield_stops_four_from_the_front() {
        let mut w = shielded(20);
        let mut left = Vec::new();
        for _ in 0..5 {
            place(&mut w, 0, 512 * T, 512 * T);
            if !dead(&w, 1) {
                place(&mut w, 1, 512 * T, 509 * T);
            }
            face(&mut w, 0, 0);
            w.strike(0, StrikeKind::Mace, 0);
            for e in run(&mut w, 22) {
                if let Event::ShieldHit { left: l, .. } = e {
                    left.push(l);
                }
            }
        }
        // One less for each strike, not for each tick of it.
        assert_eq!(left, vec![3, 2, 1, 0]);
        assert!(dead(&w, 1));
    }

    #[test]
    fn a_shield_does_nothing_from_the_side_or_while_striking() {
        // 54 degrees off the nose holds, 63 doesn't.
        for (d, hit) in [(14, false), (13, true), (0, true)] {
            let mut w = shielded(d);
            w.strike(0, StrikeKind::Mace, 0);
            run(&mut w, 3);
            assert_eq!(dead(&w, 1), hit, "{d}");
        }
        let mut w = shielded(20);
        // His own sword is out (and still points past the other ship).
        w.duty_mut(1).unwrap().open = 30;
        w.strike(0, StrikeKind::Mace, 0);
        run(&mut w, 3);
        assert!(dead(&w, 1));
    }

    #[test]
    fn a_shield_stops_a_bullet_too() {
        let mut w = shielded(20);
        w.arena.weapons.bullet_damage_level = 90_000_000;
        w.arena.weapons.exact_damage = true;
        w.shoot(0, 0);
        let e = run(&mut w, 60);
        assert!(!dead(&w, 1), "{:?}", w.duty(1));
        assert!(e
            .iter()
            .any(|e| matches!(e, Event::ShieldHit { left: 3, .. })));
        let mut w = shielded(0);
        w.arena.weapons.bullet_damage_level = 90_000_000;
        w.arena.weapons.exact_damage = true;
        w.shoot(0, 0);
        run(&mut w, 60);
        assert!(dead(&w, 1));
    }

    #[test]
    fn head_on_strikes_push_back_and_kill_nobody() {
        let mut w = world(&[(0, 512, 512), (1, 512, 508)]);
        face(&mut w, 1, 20);
        w.strike(0, StrikeKind::Dash, 30);
        w.strike(1, StrikeKind::Sword, 40);
        let e = run(&mut w, 30);
        assert!(!dead(&w, 0) && !dead(&w, 1));
        assert_eq!(
            e.iter()
                .filter(|e| matches!(e, Event::Clash { .. }))
                .count(),
            1
        );
        assert!(w.players[0].ship.vy > 0 && w.players[1].ship.vy < 0);
    }

    #[test]
    fn leaving_and_changing_ship_ends_what_was_held() {
        let hold = Some(Hold {
            x: 500 * T,
            y: 500 * T,
            direction: 0,
        });
        for what in 0..4 {
            let mut w = world(&[(0, 512, 512)]);
            let d = w.duty_mut(0).unwrap();
            (d.hold, d.shield, d.homes[0]) = (hold, 4, Some((1, 2)));
            match what {
                0 => w.change_ship(0, ShipKind::Shark),
                1 => w.change_frequency(0, 1),
                2 => w.spectate(0, true),
                _ => w.kill(0, 0),
            }
            let d = w.duty(0).unwrap();
            assert_eq!(
                (d.hold, d.shield, d.homes[0]),
                (None, 0, Some((1, 2))),
                "{what}"
            );
        }
        let mut w = world(&[(0, 512, 512)]);
        w.remove_player(0);
        assert!(w.duties.is_empty());
    }

    /// Two computers: 0 is flown there, 1 here.
    fn apart(at: &[(u16, i64, i64)]) -> World {
        let mut w = world(at);
        w.role = Role::Member;
        w.players[0].remote = Some(Default::default());
        for d in w.duties.iter_mut().flatten() {
            d.protected = false;
        }
        w
    }

    fn told(kind: StrikeKind, x: i64, y: i64, direction: u8) -> ToldStrike {
        ToldStrike {
            player: 0,
            kind,
            x: x * T / UNITS_PER_PIXEL,
            y: y * T / UNITS_PER_PIXEL,
            direction,
            ready_in: 0,
            tick: 0,
        }
    }

    #[test]
    fn a_dash_told_kills_who_is_in_its_way() {
        // Whatever the last news of the dasher's place was.
        for shown in [512, 509, 520] {
            let mut w = apart(&[(0, 512, 512), (1, 516, 512)]);
            place(&mut w, 0, shown * T, 512 * T);
            assert!(w.strike_remote(&told(StrikeKind::Dash, 512, 512, 10), 9));
            run(&mut w, 60);
            assert!(dead(&w, 1), "{shown}");
            assert!((w.sent.iter()).any(|s| matches!(s, Sent::Died { killer: 0, .. })));
        }
        // Not who is beside it, or behind a wall.
        let mut w = apart(&[(0, 512, 512), (1, 516, 516)]);
        w.strike_remote(&told(StrikeKind::Dash, 512, 512, 10), 0);
        run(&mut w, 60);
        assert!(!dead(&w, 1));
    }

    #[test]
    fn a_shield_here_stops_a_dash_from_there_and_says_so() {
        let mut w = apart(&[(0, 512, 512), (1, 516, 512)]);
        face(&mut w, 1, 30);
        w.duty_mut(1).unwrap().shield = 4;
        w.strike_remote(&told(StrikeKind::Dash, 512, 512, 10), 0);
        run(&mut w, 60);
        assert!(!dead(&w, 1));
        assert_eq!(w.duty(1).unwrap().shield, 3);
        let said = |s: &Sent| {
            matches!(
                s,
                Sent::Shield {
                    player: 1,
                    by: 0,
                    left: 3
                }
            )
        };
        assert_eq!(w.sent.iter().filter(|s| said(s)).count(), 1);
    }

    #[test]
    fn nobody_strikes_for_a_ship_flown_here_or_a_dead_one() {
        let mut w = apart(&[(0, 512, 512), (1, 516, 512)]);
        let mut s = told(StrikeKind::Sword, 512, 512, 10);
        s.player = 1;
        assert!(!w.strike_remote(&s, 0));
        s.player = 77;
        assert!(!w.strike_remote(&s, 0));
        w.kill(0, 1);
        s.player = 0;
        assert!(!w.strike_remote(&s, 0));
    }
}
