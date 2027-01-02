//! Weapons in flight: bullets, bombs, mines, shrapnel, repels, decoys,
//! bursts and thors.
//!
//! Rules from plushmonkey's nullspace (C++, MIT licence, `WeaponManager.cpp`;
//! see `THIRD_PARTY_NOTICES.md`), written for Subspace Eternal on 2026-11-28
//! in the original integer units and cross-checked against nullspace-rs
//! (`weapon.rs`, `simulation/weapon_simulation.rs`; no licence: read for the
//! rules only). Ours: integer-only (the references rotate multifire
//! bullets and aim burst, shrapnel, repel and gravity with floating point;
//! here the exact values are computed in integers, see `trig.rs`), one
//! tick at a time (no network catch-up).
//!
//! Per tick, for each weapon: count down its life (it times out at 1);
//! vanish if its owner is gone or in a safe zone; wormhole gravity on bombs;
//! move x then y, each axis bouncing off walls (or vanishing on a weapon
//! killer tile); react to a wall hit (bullets explode, bombs explode once
//! out of bounces, shrapnel explodes unless bouncing, a burst bullet
//! becomes live); vanish in a wormhole; then hit enemy ships, prox bombs
//! arming instead and exploding once the target moves away or the sensor
//! runs out.

use crate::map::{TileMap, TILE_THOR_KILLER, TILE_WEAPON_KILLER, TILE_WEAPON_SOLID, TILE_WORMHOLE};
use crate::rng::VieRng;
use crate::settings::{ArenaSettings, ShipSettings};
use crate::trig::{scale_to, scaled, scaled_angle, ANGLE_PER_DEGREE};
use crate::{UNITS_PER_PIXEL, UNITS_PER_TILE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BulletWeapon {
    /// 0-2 (L1-L3).
    pub level: u8,
    pub multi: bool,
    /// Bullets fired together (multifire, double barrel): when one hits a
    /// ship, all of them go.
    pub link: Option<u32>,
}

/// An armed proximity sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prox {
    pub hit_player: u16,
    pub highest_offset: u16,
    pub sensor_ticks: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombWeapon {
    /// 0-2 (L1-L3).
    pub level: u8,
    pub shrapnel_count: u8,
    pub shrapnel_level: u8,
    pub shrapnel_bouncing: bool,
    pub mine: bool,
    pub emp: bool,
    pub remaining_bounces: u32,
    /// Fired by a ship whose bombs bounce: `BBombDamagePercent` counts for its
    /// whole flight (Continuum), not only while it has bounces left.
    pub bouncer: bool,
    /// Seeds the random shrapnel directions.
    pub rng_seed: i32,
    pub prox: Option<Prox>,
}

impl BombWeapon {
    pub fn new(level: u8, mine: bool, emp: bool, bounces: u32) -> Self {
        Self {
            level,
            shrapnel_count: 0,
            shrapnel_level: 0,
            shrapnel_bouncing: false,
            mine,
            emp,
            remaining_bounces: bounces,
            bouncer: bounces > 0,
            rng_seed: 0,
            prox: None,
        }
    }

    /// The shrapnel seed: a sum of the bomb's numbers, as the original.
    #[allow(clippy::too_many_arguments)]
    pub fn init_seed(
        &mut self,
        x: i64,
        y: i64,
        vx: i64,
        vy: i64,
        direction: u32,
        speed: i64,
        frequency: u16,
    ) {
        let (hx, hy) = scaled(direction, speed);
        let px = (x / UNITS_PER_PIXEL * UNITS_PER_PIXEL) as i32 as u32;
        let py = (y / UNITS_PER_PIXEL * UNITS_PER_PIXEL) as i32 as u32;
        self.rng_seed = (self.shrapnel_count as u32)
            .wrapping_add(self.level as u32)
            .wrapping_add(px)
            .wrapping_add(py)
            .wrapping_add((vx + hx) as i32 as u32)
            .wrapping_add((vy + hy) as i32 as u32)
            .wrapping_add(frequency as u32) as i32;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponKind {
    Bullet(BulletWeapon),
    BouncingBullet(BulletWeapon),
    Bomb(BombWeapon),
    ProximityBomb(BombWeapon),
    Repel,
    /// A copy of the ship; `rotation` is the direction it was dropped at.
    Decoy {
        rotation: u8,
    },
    /// Burst bullets do nothing until they first bounce.
    Burst {
        active: bool,
    },
    Thor(BombWeapon),
    Shrapnel {
        level: u8,
        bouncing: bool,
    },
}

/// What a weapon is called in the records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Bullet,
    Bomb,
    Mine,
    Thor,
    Burst,
    Shrapnel,
}

impl Class {
    pub const ALL: [Class; 6] = [
        Class::Bullet,
        Class::Bomb,
        Class::Mine,
        Class::Thor,
        Class::Burst,
        Class::Shrapnel,
    ];

    /// `None`: it hurts nobody.
    pub fn of(kind: &WeaponKind) -> Option<Class> {
        Some(match kind {
            WeaponKind::Bullet(_) | WeaponKind::BouncingBullet(_) => Class::Bullet,
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) if b.mine => Class::Mine,
            WeaponKind::Bomb(_) | WeaponKind::ProximityBomb(_) => Class::Bomb,
            WeaponKind::Thor(_) => Class::Thor,
            WeaponKind::Burst { .. } => Class::Burst,
            WeaponKind::Shrapnel { .. } => Class::Shrapnel,
            WeaponKind::Repel | WeaponKind::Decoy { .. } => return None,
        })
    }
}

impl WeaponKind {
    pub fn bomb(&self) -> Option<&BombWeapon> {
        match self {
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => Some(b),
            _ => None,
        }
    }

    fn link(&self) -> Option<u32> {
        match self {
            WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) => b.link,
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weapon {
    pub kind: WeaponKind,
    /// Position and velocity in the ship units (1/1000 pixel; per tick).
    pub x: i64,
    pub y: i64,
    pub vx: i64,
    pub vy: i64,
    /// Who fired it.
    pub owner: u16,
    pub frequency: u16,
    pub remaining_ticks: u32,
    /// Ticks it has been simulated.
    pub age: u32,
    /// Fired from a no-weapons region: it flies, but hits and damages
    /// nobody (ASSS never sends it to other players).
    pub harmless: bool,
    /// The world tick it was fired on (no-receive-weapons regions decide by
    /// it).
    pub fired_tick: u32,
}

/// How a weapon shows on a viewer's radar (zubspace `render/radar`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadarDot {
    /// A bomb or mine (orange).
    Bomb,
    /// A decoy, drawn like a ship: `team` = the viewer's frequency.
    Decoy { team: bool },
}

impl Weapon {
    fn goes_off(&self, hit_player: Option<u16>) -> Explosion {
        Explosion {
            kind: self.kind,
            x: self.x,
            y: self.y,
            owner: self.owner,
            frequency: self.frequency,
            hit_player,
            remaining_ticks: self.remaining_ticks,
            harmless: self.harmless,
            fired_tick: self.fired_tick,
            flown: self.age,
        }
    }

    /// The radar dot this weapon gives a viewer on `frequency` whose ship
    /// has `SeeBombLevel` `see_bomb_level` and `SeeMines` `see_mines`:
    /// bombs (and thors) of that level or higher (0 = none), mines only
    /// with `SeeMines`, and decoys always. Bullets, shrapnel and repels
    /// never show.
    pub fn radar_dot(
        &self,
        frequency: u16,
        see_bomb_level: u16,
        see_mines: bool,
    ) -> Option<RadarDot> {
        match &self.kind {
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => {
                let shown = if b.mine {
                    see_mines
                } else {
                    see_bomb_level > 0 && b.level as u16 + 1 >= see_bomb_level
                };
                shown.then_some(RadarDot::Bomb)
            }
            WeaponKind::Decoy { .. } => Some(RadarDot::Decoy {
                team: self.frequency == frequency,
            }),
            _ => None,
        }
    }
}

/// A weapon going off (wall or ship), for damage, pictures and sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Explosion {
    pub kind: WeaponKind,
    pub x: i64,
    pub y: i64,
    pub owner: u16,
    pub frequency: u16,
    /// The ship it hit directly (bullets, shrapnel, bursts, prox).
    pub hit_player: Option<u16>,
    pub remaining_ticks: u32,
    /// From a harmless weapon: damages nobody.
    pub harmless: bool,
    /// When its weapon was fired.
    pub fired_tick: u32,
    /// How long it flew, in ticks.
    pub flown: u32,
}

/// What the weapons need to know about one player each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub id: u16,
    pub frequency: u16,
    pub x: i64,
    pub y: i64,
    /// Ship radius in pixels.
    pub radius: i64,
    /// On the map and not dead.
    pub alive: bool,
    /// In a safe zone.
    pub safe: bool,
    /// The ship's `Gravity` (pulls its bombs toward wormholes).
    pub gravity: i16,
    /// Its stays in no-receive-weapons regions, (start, end) ticks
    /// (`crate::region::PlayerRegions::no_recv_weapons`).
    pub shield: [(u32, u32); 4],
}

impl Target {
    /// Whether a weapon fired at `tick` can't hit this ship.
    pub fn shielded(&self, tick: u32) -> bool {
        self.shield
            .iter()
            .any(|&(start, end)| start <= tick && tick < end)
    }
}

/// A player pushed by a repel this tick: new velocity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repelled {
    pub player: u16,
    pub vx: i64,
    pub vy: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Continue,
    WallExplosion,
    PlayerExplosion(u16),
    TimedOut,
}

/// Why a mine could not be laid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MineError {
    /// "You cannot lay mines on top of each other."
    Proximity,
    /// "You have too many mines."
    SelfCount,
    /// "Team has too many mines."
    TeamCount,
}

impl MineError {
    pub fn message(self) -> &'static str {
        match self {
            MineError::Proximity => "You cannot lay mines on top of each other.",
            MineError::SelfCount => "You have too many mines.",
            MineError::TeamCount => "Team has too many mines.",
        }
    }
}

/// Size of a weapon for hitting ships (3.5 pixels).
pub const WEAPON_RADIUS: i64 = 3500;

/// How far from a ship's box the sensor of a proximity bomb or thor goes off,
/// as Continuum works it out (its weapon check, 0x422120): 18 pixels for each
/// of `ProximityDistance` and the bomb's level, 14 off; a thor three more.
/// (Below 0: it notices nobody.)
fn sensor_reach(kind: &WeaponKind, arena: &ArenaSettings) -> i64 {
    let set = i64::from(arena.weapons.proximity_distance);
    let steps = match kind {
        WeaponKind::ProximityBomb(b) => set + i64::from(b.level),
        WeaponKind::Thor(b) => set + i64::from(b.level) + 3,
        _ => return WEAPON_RADIUS,
    };
    (steps * 18 - 14) * UNITS_PER_PIXEL
}

/// So long after it was fired a proximity bomb that notices somebody goes off
/// at once, in ticks (the same place).
const YOUNG: u32 = 25;

/// All weapons in the arena.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Weapons {
    pub list: Vec<Weapon>,
    next_link: u32,
    /// The mode has weapon rules of its own ([`crate::world::World::own_rules`]).
    pub(crate) own_rules: bool,
}

impl Weapons {
    /// [`sensor_reach`], or what it is in a mode with weapon rules of its own.
    pub fn sensor_reach(&self, kind: &WeaponKind, arena: &ArenaSettings) -> i64 {
        match kind {
            kind if !arena.sniper_1996 && !self.own_rules => sensor_reach(kind, arena),
            // +2: the base one-tile sensor, and level 0 is L1.
            WeaponKind::ProximityBomb(b) if arena.sniper_1996 => {
                (b.level as i64 + i64::from(arena.weapons.proximity_distance)) * UNITS_PER_TILE
            }
            WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => {
                (b.level as i64 + 2) * UNITS_PER_TILE + WEAPON_RADIUS
            }
            _ => WEAPON_RADIUS,
        }
    }

    /// Whether `owner` may lay a mine at pixel position `(px, py)`.
    pub fn mine_check(
        &self,
        owner: u16,
        frequency: u16,
        px: i64,
        py: i64,
        max_mines: usize,
        team_max_mines: usize,
    ) -> Result<(), MineError> {
        let (mut own, mut team) = (0, 0);
        for w in &self.list {
            if w.frequency != frequency {
                continue;
            }
            let Some(b) = w.kind.bomb() else { continue };
            if matches!(w.kind, WeaponKind::Thor(_)) || !b.mine {
                continue;
            }
            team += 1;
            if w.owner == owner {
                own += 1;
            }
            if own >= max_mines {
                return Err(MineError::SelfCount);
            }
            if team >= team_max_mines {
                return Err(MineError::TeamCount);
            }
            let (dx, dy) = (w.x / UNITS_PER_PIXEL - px, w.y / UNITS_PER_PIXEL - py);
            if dx.abs() < 2 && dy.abs() < 2 {
                return Err(MineError::Proximity);
            }
        }
        Ok(())
    }

    /// Remove every weapon a player owns (on leaving or changing ship).
    pub fn clear_owner(&mut self, owner: u16) {
        self.list.retain(|w| w.owner != owner);
    }

    /// Fire `kind` from a ship at `(x, y)` (position units, already rounded
    /// to a pixel), moving at `(vx, vy)` and facing `direction`. Multifire
    /// adds two angled bullets; double barrel fires two side by side; a
    /// burst fires `BurstShrapnel` bullets all round. Returns how many
    /// weapons were made.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        &mut self,
        owner: u16,
        frequency: u16,
        s: &ShipSettings,
        arena: &ArenaSettings,
        x: i64,
        y: i64,
        vx: i64,
        vy: i64,
        direction: u32,
        mut kind: WeaponKind,
    ) -> usize {
        let w = &s.weapons;
        let heading = direction as i64 * 9 * ANGLE_PER_DEGREE;
        let mut count = 0;
        let mut add = |list: &mut Vec<Weapon>, kind: WeaponKind, x: i64, y: i64, angle: i64| {
            list.push(make(owner, frequency, s, arena, x, y, vx, vy, angle, kind));
            count += 1;
        };
        match &mut kind {
            WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) => {
                let multi = b.multi;
                if multi || w.double_barrel {
                    b.link = Some(self.next_link);
                    self.next_link = self.next_link.wrapping_add(1);
                }
                if w.double_barrel {
                    // Offset sideways by 3/4 of the radius, in pixels:
                    // perp(heading) = (cos, sin).
                    let (sx, sy) = scaled(direction, 3 * s.radius_pixels());
                    let ox = -sy / 4 * UNITS_PER_PIXEL;
                    let oy = sx / 4 * UNITS_PER_PIXEL;
                    add(
                        &mut self.list,
                        kind,
                        clamp_pos(x - ox),
                        clamp_pos(y - oy),
                        heading,
                    );
                    add(
                        &mut self.list,
                        kind,
                        clamp_pos(x + ox),
                        clamp_pos(y + oy),
                        heading,
                    );
                } else {
                    add(&mut self.list, kind, x, y, heading);
                }
                if multi {
                    let spread = w.multi_fire_angle as i64 * 1000;
                    add(&mut self.list, kind, x, y, heading + spread);
                    add(&mut self.list, kind, x, y, heading - spread);
                }
            }
            WeaponKind::Burst { .. } => {
                let n = w.burst_shrapnel as i64;
                for i in 0..n {
                    // Thousandths of a degree, as the reference computes.
                    let millidegrees = (i * 40_000) / n * 9;
                    add(&mut self.list, kind, x, y, millidegrees * 111);
                }
            }
            _ => add(&mut self.list, kind, x, y, heading),
        }
        if kind == WeaponKind::Repel && !arena.sniper_1996 && !self.own_rules {
            // (Until its last push, and no more.)
            if let Some(w) = self.list.last_mut() {
                w.remaining_ticks = 62;
            }
        }
        count
    }

    /// Advance every weapon one tick. Explosions go to `explosions`;
    /// players pushed by repels to `repelled`.
    pub fn tick(
        &mut self,
        map: &TileMap,
        arena: &ArenaSettings,
        targets: &[Target],
        explosions: &mut Vec<Explosion>,
        repelled: &mut Vec<Repelled>,
    ) {
        let mut removed_links: Vec<u32> = Vec::new();
        let mut shrapnel: Vec<Weapon> = Vec::new();
        let mut i = 0;
        while i < self.list.len() {
            if let Some(link) = self.list[i].kind.link() {
                if removed_links.contains(&link) {
                    i += 1;
                    continue;
                }
            }
            let before = (self.list[i].x, self.list[i].y);
            let outcome = self.tick_weapon(i, map, arena, targets, repelled);
            self.list[i].age += 1;
            let hit = match outcome {
                Outcome::PlayerExplosion(p) => Some(p),
                _ => None,
            };
            if matches!(
                outcome,
                Outcome::WallExplosion | Outcome::PlayerExplosion(_)
            ) {
                let w = self.list[i];
                let fragments = w.kind.bomb().map_or(0, |b| b.shrapnel_count as usize);
                if !arena.sniper_1996 || self.list.len() + shrapnel.len() + fragments < 512 {
                    // Its shrapnel starts from where it was before this tick
                    // (Continuum, 0x43ae70).
                    let mut from = w;
                    if !arena.sniper_1996 && !self.own_rules {
                        (from.x, from.y) = before;
                    }
                    explode(&from, arena, &mut shrapnel);
                }
                explosions.push(w.goes_off(hit));
                // Only a ship hit takes the linked bullets with it.
                if hit.is_some() {
                    if let Some(link) = w.kind.link() {
                        removed_links.push(link);
                    }
                }
            }
            if outcome != Outcome::Continue {
                self.list.swap_remove(i);
                continue;
            }
            i += 1;
        }
        self.end_linked(&removed_links, explosions);
        // Shrapnel from this tick's explosions starts moving next tick.
        self.list.extend(shrapnel);
    }

    /// Linked bullets of a ship hit explode too (no second hit).
    fn end_linked(&mut self, links: &[u32], explosions: &mut Vec<Explosion>) {
        if !links.is_empty() {
            let mut i = 0;
            while i < self.list.len() {
                let w = self.list[i];
                if w.kind.link().is_some_and(|l| links.contains(&l)) {
                    explosions.push(w.goes_off(None));
                    self.list.swap_remove(i);
                    continue;
                }
                i += 1;
            }
        }
    }

    /// Weapon `i` goes off at `at`, on player `hit`.
    pub(crate) fn go_off(
        &mut self,
        i: usize,
        at: (i64, i64),
        hit: u16,
        arena: &ArenaSettings,
        explosions: &mut Vec<Explosion>,
    ) {
        let mut w = self.list.swap_remove(i);
        (w.x, w.y) = at;
        explode(&w, arena, &mut self.list);
        explosions.push(w.goes_off(Some(hit)));
        if let Some(link) = w.kind.link() {
            self.end_linked(&[link], explosions);
        }
    }

    fn tick_weapon(
        &mut self,
        index: usize,
        map: &TileMap,
        arena: &ArenaSettings,
        targets: &[Target],
        repelled: &mut Vec<Repelled>,
    ) -> Outcome {
        let original = !arena.sniper_1996 && !self.own_rules;
        let radius = self.sensor_reach(&self.list[index].kind, arena);
        let w = &mut self.list[index];
        if w.remaining_ticks > 1 {
            w.remaining_ticks -= 1;
        } else {
            return Outcome::TimedOut;
        }
        let Some(owner) = targets.iter().find(|t| t.id == w.owner) else {
            return Outcome::TimedOut;
        };
        if owner.safe {
            return Outcome::TimedOut;
        }
        let gravity = if arena.weapons.gravity_bombs {
            owner.gravity
        } else {
            0
        };
        let outcome = integrate(map, w, gravity);
        if outcome != Outcome::Continue {
            return outcome;
        }

        match &mut w.kind {
            WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => {
                if let Some(prox) = &mut b.prox {
                    let Some(t) = targets.iter().find(|t| t.id == prox.hit_player && t.alive)
                    else {
                        return Outcome::WallExplosion;
                    };
                    let highest = highest_delta(w.x, w.y, t.x, t.y);
                    prox.sensor_ticks = prox.sensor_ticks.saturating_sub(1);
                    if (!arena.sniper_1996 && highest > prox.highest_offset)
                        || prox.sensor_ticks == 0
                    {
                        return Outcome::PlayerExplosion(t.id);
                    }
                    prox.highest_offset = highest;
                    return Outcome::Continue;
                }
            }
            WeaponKind::Burst { active: false } | WeaponKind::Decoy { .. } => {
                return Outcome::Continue;
            }
            WeaponKind::Repel => {
                let from = *w;
                // Sniper applies the push in the weapon constructor, not
                // throughout the visible animation (0x412c2b–0x412de6).
                // Continuum pushes three times (0x445e70); Killer Wasp keeps on.
                let now = match (arena.sniper_1996, original) {
                    (true, _) => from.age == 0,
                    (_, true) => matches!(from.age, 0 | 30 | 60),
                    _ => true,
                };
                if !from.harmless && now {
                    self.repel(from, arena, targets, repelled);
                }
                return Outcome::Continue;
            }
            _ => {}
        }

        for t in targets {
            if t.frequency == w.frequency || !t.alive || w.harmless || t.shielded(w.fired_tick) {
                continue;
            }
            let r = if arena.sniper_1996 && matches!(w.kind, WeaponKind::ProximityBomb(_)) {
                radius
            } else if arena.sniper_1996 {
                // One tile to each side of its middle (0x4133b3).
                UNITS_PER_TILE
            } else {
                radius + t.radius * UNITS_PER_PIXEL
            };
            let inside = t.x > w.x - r && t.x < w.x + r && t.y > w.y - r && t.y < w.y + r;
            if !inside {
                continue;
            }
            match &mut w.kind {
                WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => {
                    // Fired close to him, it doesn't wait.
                    if original && w.age < YOUNG {
                        return Outcome::PlayerExplosion(t.id);
                    }
                    b.prox = Some(Prox {
                        hit_player: t.id,
                        highest_offset: highest_delta(w.x, w.y, t.x, t.y),
                        sensor_ticks: arena.weapons.bomb_explode_delay as u32,
                    });
                }
                _ => return Outcome::PlayerExplosion(t.id),
            }
        }
        Outcome::Continue
    }

    /// A repel pushes enemy weapons and ships within `RepelDistance` pixels
    /// away at `RepelSpeed`; only the later rules convert mines into bombs.
    fn repel(
        &mut self,
        from: Weapon,
        arena: &ArenaSettings,
        targets: &[Target],
        repelled: &mut Vec<Repelled>,
    ) {
        let (rx, ry, freq, fired_tick) = (from.x, from.y, from.frequency, from.fired_tick);
        let r = arena.weapons.repel_distance as i64 * UNITS_PER_PIXEL;
        let speed = arena.weapons.repel_speed as i64;
        let inside = |x: i64, y: i64| x > rx - r && x < rx + r && y > ry - r && y < ry + r;
        let push = |dx: i64, dy: i64| {
            let len = (dx as i128 * dx as i128 + dy as i128 * dy as i128) as u128;
            (scale_to(dx, len, speed), scale_to(dy, len, speed))
        };
        for w in &mut self.list {
            if w.frequency == freq || matches!(w.kind, WeaponKind::Repel) || !inside(w.x, w.y) {
                continue;
            }
            (w.vx, w.vy) = push(w.x - rx, w.y - ry);
            if !arena.sniper_1996 {
                if let WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) = &mut w.kind {
                    if b.mine {
                        b.mine = false;
                        w.remaining_ticks = arena.weapons.bomb_alive_time as u32;
                    }
                }
                // Its time begins anew (Continuum, 0x454100).
                if !self.own_rules {
                    let a = &arena.weapons;
                    w.remaining_ticks = match &w.kind {
                        WeaponKind::Bomb(_)
                        | WeaponKind::ProximityBomb(_)
                        | WeaponKind::Thor(_) => a.bomb_alive_time,
                        WeaponKind::Decoy { .. } => a.decoy_alive_time,
                        _ => a.bullet_alive_time,
                    } as u32;
                }
            }
        }
        for t in targets {
            if t.frequency == freq
                || !t.alive
                || t.safe
                || t.shielded(fired_tick)
                || !inside(t.x, t.y)
            {
                continue;
            }
            let (vx, vy) = push(t.x - rx, t.y - ry);
            repelled.push(Repelled {
                player: t.id,
                vx,
                vy,
            });
        }
    }
}

/// Keep a position on the map (as the reference's position arithmetic).
fn clamp_pos(v: i64) -> i64 {
    v.clamp(0, 1024 * UNITS_PER_TILE)
}

/// Bigger of the x and y distances, in whole pixels.
fn highest_delta(x: i64, y: i64, tx: i64, ty: i64) -> u16 {
    let dx = (x / UNITS_PER_PIXEL - tx / UNITS_PER_PIXEL).unsigned_abs() as u16;
    let dy = (y / UNITS_PER_PIXEL - ty / UNITS_PER_PIXEL).unsigned_abs() as u16;
    dx.max(dy)
}

/// One new weapon (nullspace-rs `spawn_weapon`): speed and life by kind;
/// it inherits the ship's velocity (except repels, mines and bursts) plus
/// Where a bomb fired now from `(x, y)` with ship velocity `(vx, vy)` and
/// facing `direction` would go off, for bots to look ahead (zero's
/// `SimulateBomb`): the bomb `spawn` would make, flown tick by tick with the
/// same wall reactions (no wormhole gravity). `hit` is asked at each
/// position (units) whether something is struck there. Returns the
/// position and the tick it goes off, or `None` if it runs out of life.
#[allow(clippy::too_many_arguments)]
pub fn project_bomb(
    map: &TileMap,
    s: &ShipSettings,
    arena: &ArenaSettings,
    frequency: u16,
    (x, y): (i64, i64),
    (vx, vy): (i64, i64),
    direction: u32,
    mut hit: impl FnMut(i64, i64) -> bool,
) -> Option<(i64, i64, u32)> {
    let bomb = BombWeapon::new(0, false, false, s.weapons.bomb_bounce_count as u32);
    // The ship is pushed back (BombThrust) before the bomb takes its speed.
    let (tx, ty) = scaled(direction, s.weapons.bomb_thrust as i64);
    let (vx, vy) = (vx - tx, vy - ty);
    let heading = direction as i64 * 9 * ANGLE_PER_DEGREE;
    let mut w = make(
        u16::MAX,
        frequency,
        s,
        arena,
        x / UNITS_PER_PIXEL * UNITS_PER_PIXEL,
        y / UNITS_PER_PIXEL * UNITS_PER_PIXEL,
        vx,
        vy,
        heading,
        WeaponKind::Bomb(bomb),
    );
    for t in 1..=w.remaining_ticks {
        match integrate(map, &mut w, 0) {
            Outcome::Continue => {}
            Outcome::WallExplosion => return Some((w.x, w.y, t)),
            _ => return None,
        }
        if hit(w.x, w.y) {
            return Some((w.x, w.y, t));
        }
    }
    None
}

/// `speed` along `angle`.
#[allow(clippy::too_many_arguments)]
fn make(
    owner: u16,
    frequency: u16,
    s: &ShipSettings,
    arena: &ArenaSettings,
    x: i64,
    y: i64,
    vx: i64,
    vy: i64,
    angle: i64,
    kind: WeaponKind,
) -> Weapon {
    let w = &s.weapons;
    let a = &arena.weapons;
    let (speed, life, inherit) = match &kind {
        WeaponKind::Bullet(_) | WeaponKind::BouncingBullet(_) => {
            (w.bullet_speed as i64, a.bullet_alive_time, true)
        }
        WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) => {
            if b.mine {
                (0, a.mine_alive_time, false)
            } else {
                (w.bomb_speed as i64, a.bomb_alive_time, true)
            }
        }
        WeaponKind::Thor(_) => (w.bomb_speed as i64, a.bomb_alive_time, true),
        WeaponKind::Repel => (0, if arena.sniper_1996 { 50 } else { 60 }, false),
        WeaponKind::Decoy { .. } => (0, a.decoy_alive_time, true),
        WeaponKind::Burst { .. } => (w.burst_speed as i64, a.bullet_alive_time, false),
        WeaponKind::Shrapnel { .. } => (0, 0, false),
    };
    let (bx, by) = if inherit { (vx, vy) } else { (0, 0) };
    let (hx, hy) = if matches!(kind, WeaponKind::Repel) {
        (0, 0)
    } else {
        scaled_angle(angle, speed)
    };
    Weapon {
        kind,
        x,
        y,
        vx: bx + hx,
        vy: by + hy,
        owner,
        frequency,
        remaining_ticks: life as u32,
        age: 0,
        harmless: false,
        fired_tick: 0,
    }
}

/// The tile under a weapon (positions below 0 are outside the map).
fn tile_at(map: &TileMap, x: i64, y: i64) -> (i64, i64, u8) {
    let (tx, ty) = (x.div_euclid(UNITS_PER_TILE), y.div_euclid(UNITS_PER_TILE));
    (tx, ty, map.get(tx, ty))
}

/// Whether this tick's move comes by a wall that isn't a whole square.
fn near_cut_wall(map: &TileMap, w: &Weapon) -> bool {
    if map.walls().is_none() {
        return false;
    }
    let tiles = |p: i64, v: i64| {
        let (a, b) = (p.min(p + v), p.max(p + v));
        a.div_euclid(UNITS_PER_TILE)..=b.div_euclid(UNITS_PER_TILE)
    };
    tiles(w.y, w.vy).any(|ty| {
        tiles(w.x, w.vx).any(|tx| map.is_cut(tx, ty) && map.is_solid_for(tx, ty, w.frequency))
    })
}

/// A shot's move among walls as solid as they look ([`crate::walls`]):
/// straight ahead in steps of at most half a pixel, so that it can't skip a
/// thin line. At a wall it stays just before it and turns round on the
/// wall's slope. Returns whether it hit, or `None` if something swallowed it.
fn fly_along_walls(map: &TileMap, w: &mut Weapon) -> Option<bool> {
    let wall = |px: i64, py: i64| {
        let id = map.get(px >> 4, py >> 4);
        id == TILE_THOR_KILLER || id == TILE_WEAPON_SOLID || map.is_wall_pixel(px, py, w.frequency)
    };
    let pixel = |v: i64| v.div_euclid(UNITS_PER_PIXEL);
    let steps = w.vx.abs().max(w.vy.abs()) / (UNITS_PER_PIXEL / 2) + 1;
    let (x0, y0) = (w.x, w.y);
    for k in 1..=steps {
        let (x, y) = (x0 + w.vx * k / steps, y0 + w.vy * k / steps);
        let (px, py) = (pixel(x), pixel(y));
        if map.get(px >> 4, py >> 4) == TILE_WEAPON_KILLER {
            return None;
        }
        // Between two wall pixels that touch at their corners there is no
        // way through either.
        let (qx, qy) = (pixel(w.x), pixel(w.y));
        let corner = px != qx && py != qy && wall(px, qy) && wall(qx, py);
        if !wall(px, py) && !corner {
            (w.x, w.y) = (x, y);
            continue;
        }
        let (px, py) = if corner { (px, qy) } else { (px, py) };
        // The sides it can have come in by, the one it crossed first.
        let across = (-w.vx.signum(), 0);
        let down = (0, -w.vy.signum());
        let sides = if px != pixel(w.x) && (py == pixel(w.y) || w.vx.abs() >= w.vy.abs()) {
            [across, down]
        } else {
            [down, across]
        };
        let turned = sides
            .into_iter()
            .filter(|s| *s != (0, 0) && !wall(px + s.0, py + s.1))
            .filter_map(|s| crate::walls::facing(wall, px, py, s))
            .find(|n| w.vx * n.0 + w.vy * n.1 < 0)
            .map(|n| crate::walls::mirror((w.vx, w.vy), n));
        (w.vx, w.vy) = turned.unwrap_or((-w.vx, -w.vy));
        return Some(true);
    }
    Some(false)
}

/// Wormhole gravity, then the move with wall reactions.
fn integrate(map: &TileMap, w: &mut Weapon, gravity: i16) -> Outcome {
    if gravity != 0 {
        if let WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) = &mut w.kind {
            let (wx, wy) = (w.x / UNITS_PER_PIXEL, w.y / UNITS_PER_PIXEL);
            for o in map.objects.iter().filter(|o| o.id == TILE_WORMHOLE) {
                let (hx, hy) = ((o.x + 2) * 16 + 8, (o.y + 2) * 16 + 8);
                let (dx, dy) = (hx - wx, hy - wy);
                let dist_sq = dx * dx + dy * dy + 1;
                if dist_sq < (gravity as i64).abs() * 1000 {
                    let pull = (gravity as i64 * 1000) / dist_sq;
                    let len = (dx * dx + dy * dy) as u128;
                    w.vx += scale_to(dx, len, pull);
                    w.vy += scale_to(dy, len, pull);
                    if pull != 0 && b.mine {
                        b.mine = false;
                    }
                }
            }
        }
    }

    const OUT_MIN: i64 = -50 * UNITS_PER_TILE;
    const OUT_MAX: i64 = (1024 + 50) * UNITS_PER_TILE;
    if w.x < OUT_MIN || w.y < OUT_MIN || w.x > OUT_MAX || w.y > OUT_MAX {
        return Outcome::TimedOut;
    }

    let thor = matches!(w.kind, WeaponKind::Thor(_));
    let mut hit_wall = false;
    let follow = !thor && near_cut_wall(map, w);
    if follow {
        match fly_along_walls(map, w) {
            Some(hit) => hit_wall = hit,
            None => return Outcome::TimedOut,
        }
    }
    for axis in 0..if follow { 0 } else { 2 } {
        let prev = if axis == 0 { w.x } else { w.y };
        if axis == 0 {
            w.x += w.vx;
        } else {
            w.y += w.vy;
        }
        let (tx, ty, tile) = tile_at(map, w.x, w.y);
        if thor {
            if tile == TILE_THOR_KILLER {
                return Outcome::TimedOut;
            }
            continue;
        }
        if tile == TILE_WEAPON_KILLER {
            return Outcome::TimedOut;
        }
        if tile == TILE_THOR_KILLER
            || tile == TILE_WEAPON_SOLID
            || map.is_solid_for(tx, ty, w.frequency)
        {
            if axis == 0 {
                w.x = prev;
                w.vx = -w.vx;
            } else {
                w.y = prev;
                w.vy = -w.vy;
            }
            hit_wall = true;
        }
    }

    if hit_wall {
        match &mut w.kind {
            WeaponKind::Shrapnel { bouncing, .. } => {
                // Shrapnel hitting a wall in its first quarter second vanishes.
                if w.age <= 25 {
                    return Outcome::TimedOut;
                }
                if !*bouncing {
                    return Outcome::WallExplosion;
                }
            }
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) => {
                if b.remaining_bounces == 0 {
                    return Outcome::WallExplosion;
                }
                b.remaining_bounces -= 1;
            }
            WeaponKind::Burst { active } => *active = true,
            WeaponKind::Bullet(_) => return Outcome::WallExplosion,
            _ => {}
        }
    }

    if tile_at(map, w.x, w.y).2 == TILE_WORMHOLE {
        return Outcome::TimedOut;
    }
    Outcome::Continue
}

/// What happened to a shot flown ahead by [`fly`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flight {
    Flying,
    /// It went off against a wall.
    Wall,
    /// It ran out, or something swallowed it.
    Gone,
}

/// Fly `w` one tick on, looking for no targets: for bots to see where a
/// shot goes. The very rules [`Weapons::tick`] flies it by (`gravity`: its
/// owner's, where bombs feel it).
pub fn fly(map: &TileMap, w: &mut Weapon, gravity: i16) -> Flight {
    if w.remaining_ticks <= 1 {
        return Flight::Gone;
    }
    w.remaining_ticks -= 1;
    let out = integrate(map, w, gravity);
    w.age += 1;
    match out {
        Outcome::Continue => Flight::Flying,
        Outcome::WallExplosion => Flight::Wall,
        _ => Flight::Gone,
    }
}

/// A bomb going off releases its shrapnel: evenly round, or in random
/// directions (`Shrapnel:Random`) from the bomb's seed.
fn explode(w: &Weapon, arena: &ArenaSettings, out: &mut Vec<Weapon>) {
    let (WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b)) = &w.kind else {
        return;
    };
    let a = &arena.weapons;
    let mut rng = VieRng::new(b.rng_seed);
    let n = b.shrapnel_count as u32;
    for i in 0..n {
        let millidegrees = if !a.shrapnel_random {
            (i * 40_000) / n * 9
        } else {
            (rng.next() % 40_000) * 9
        };
        let (vx, vy) = scaled_angle(millidegrees as i64 * 111, a.shrapnel_speed as i64);
        out.push(Weapon {
            kind: WeaponKind::Shrapnel {
                level: b.shrapnel_level,
                bouncing: b.shrapnel_bouncing,
            },
            x: w.x,
            y: w.y,
            vx,
            vy,
            owner: w.owner,
            frequency: w.frequency,
            remaining_ticks: a.bullet_alive_time as u32,
            age: 0,
            harmless: w.harmless,
            fired_tick: w.fired_tick,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ShipKind;

    const CENTER: i64 = 512 * UNITS_PER_TILE;

    fn me(x: i64, y: i64) -> Target {
        Target {
            id: 0,
            frequency: 0,
            x,
            y,
            radius: 14,
            alive: true,
            safe: false,
            gravity: 0,
            shield: [(0, 0); 4],
        }
    }

    fn enemy(x: i64, y: i64) -> Target {
        Target {
            id: 1,
            frequency: 1,
            ..me(x, y)
        }
    }

    fn bullet(level: u8) -> WeaponKind {
        WeaponKind::Bullet(BulletWeapon {
            level,
            multi: false,
            link: None,
        })
    }

    fn run(
        weapons: &mut Weapons,
        map: &TileMap,
        arena: &ArenaSettings,
        targets: &[Target],
        ticks: u32,
    ) -> Vec<Explosion> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            weapons.tick(map, arena, targets, &mut out, &mut Vec::new());
        }
        out
    }

    #[test]
    fn a_shot_flown_ahead_goes_where_the_real_one_does() {
        let mut map = TileMap::empty();
        for i in 0..300 {
            map.set(500 + i, 530, 1);
            map.set(500 + i, 505, 1);
        }
        let mut s = ShipSettings::svs(ShipKind::Javelin);
        s.weapons.bomb_bounce_count = 3;
        let arena = ArenaSettings::svs();
        let bomb = WeaponKind::Bomb(BombWeapon::new(1, false, false, 3));
        let mut w = Weapons::default();
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 300, 150, 17, bomb);
        let mut ahead = w.list[0];
        for t in 0..3000 {
            let how = fly(&map, &mut ahead, 0);
            run(&mut w, &map, &arena, &[me(CENTER, CENTER)], 1);
            match w.list.first() {
                Some(real) => assert_eq!((real.x, real.y), (ahead.x, ahead.y), "tick {t}"),
                None => {
                    assert_ne!(how, Flight::Flying, "tick {t}");
                    return;
                }
            }
        }
        panic!("it never went off");
    }

    #[test]
    fn bullet_flies_at_bullet_speed_plus_ship_speed() {
        let s = ShipSettings::svs(ShipKind::Warbird); // BulletSpeed 2000
        let arena = ArenaSettings::svs();
        let mut w = Weapons::default();
        assert_eq!(
            w.spawn(0, 0, &s, &arena, CENTER, CENTER, 100, 0, 0, bullet(0)),
            1
        );
        assert_eq!(
            (w.list[0].vx, w.list[0].vy),
            (100, -(s.weapons.bullet_speed as i64))
        );
        run(&mut w, &TileMap::empty(), &arena, &[me(CENTER, CENTER)], 10);
        assert_eq!(w.list[0].y, CENTER - 10 * s.weapons.bullet_speed as i64);
        assert_eq!(w.list[0].x, CENTER + 1000);
    }

    #[test]
    fn bullet_times_out_after_its_alive_time() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs(); // 550 ticks
        let mut w = Weapons::default();
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 10, bullet(0));
        let map = TileMap::empty();
        // Open space far from walls? Facing right from the centre, 550
        // ticks x 20 px = 11000 px: it reaches the map edge first. Use a
        // slow bullet instead.
        w.list[0].vx = 1;
        // Counts down to 1 and is removed on the tick after: 549 ticks.
        run(&mut w, &map, &arena, &[me(CENTER, CENTER)], 549);
        assert_eq!(w.list.len(), 1);
        run(&mut w, &map, &arena, &[me(CENTER, CENTER)], 1);
        assert!(w.list.is_empty());
    }

    #[test]
    fn bullet_explodes_on_a_wall_bouncing_bullet_bounces() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let mut map = TileMap::empty();
        for x in 0..1024 {
            map.set(x, 500, 1);
        }
        let mut w = Weapons::default();
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, bullet(1));
        w.spawn(
            0,
            0,
            &s,
            &arena,
            CENTER + 5000,
            CENTER,
            0,
            0,
            0,
            WeaponKind::BouncingBullet(BulletWeapon {
                level: 1,
                multi: false,
                link: None,
            }),
        );
        let ex = run(&mut w, &map, &arena, &[me(CENTER, CENTER)], 120);
        assert_eq!(ex.len(), 1);
        assert!(matches!(ex[0].kind, WeaponKind::Bullet(_)));
        assert!(ex[0].y >= 501 * UNITS_PER_TILE);
        // The bouncing one is now going down.
        assert_eq!(w.list.len(), 1);
        assert!(w.list[0].vy > 0);
    }

    #[test]
    fn own_bullets_never_hit_own_team_enemy_is_hit() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        let mut w = Weapons::default();
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, bullet(0));
        let target = enemy(CENTER, CENTER - 100 * UNITS_PER_PIXEL);
        let ex = run(&mut w, &map, &arena, &[me(CENTER, CENTER), target], 100);
        assert_eq!(ex.len(), 1);
        assert_eq!(ex[0].hit_player, Some(1));
    }

    #[test]
    fn multifire_and_double_barrel_and_burst_counts() {
        let arena = ArenaSettings::svs();
        let mut w = Weapons::default();
        let mut s = ShipSettings::svs(ShipKind::Warbird);
        s.weapons.multi_fire_angle = 500;
        let multi = WeaponKind::Bullet(BulletWeapon {
            level: 0,
            multi: true,
            link: None,
        });
        assert_eq!(w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, multi), 3);
        // Side bullets angled +-4.5 degrees.
        let speed = s.weapons.bullet_speed as i64;
        assert_eq!((w.list[1].vx, w.list[1].vy), scaled_angle(500_000, speed));
        assert!(w.list[1].vx > 0 && w.list[2].vx < 0);
        let terrier = ShipSettings::svs(ShipKind::Terrier); // DoubleBarrel
        let mut w = Weapons::default();
        assert_eq!(
            w.spawn(0, 0, &terrier, &arena, CENTER, CENTER, 0, 0, 0, bullet(0)),
            2
        );
        // Side by side across the ship, facing up: x differs, y same.
        assert_eq!(w.list[0].y, w.list[1].y);
        assert_eq!(
            w.list[1].x - w.list[0].x,
            2 * (3 * 14 / 4) * UNITS_PER_PIXEL
        );
        let mut w = Weapons::default();
        let n = s.weapons.burst_shrapnel as usize;
        assert_eq!(
            w.spawn(
                0,
                0,
                &s,
                &arena,
                CENTER,
                CENTER,
                500,
                500,
                0,
                WeaponKind::Burst { active: false }
            ),
            n
        );
        // Bursts ignore the ship's speed.
        assert_eq!(w.list[0].vx, 0);
    }

    #[test]
    fn bomb_explodes_on_wall_with_shrapnel_after_its_bounces() {
        let mut s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let mut map = TileMap::empty();
        for x in 0..1024 {
            map.set(x, 500, 1);
            map.set(x, 524, 1);
        }
        s.weapons.bomb_speed = 2000;
        let mut bomb = BombWeapon::new(1, false, false, 1);
        bomb.shrapnel_count = 6;
        let mut w = Weapons::default();
        w.spawn(
            0,
            0,
            &s,
            &arena,
            CENTER,
            CENTER,
            0,
            0,
            0,
            WeaponKind::Bomb(bomb),
        );
        let ex = run(&mut w, &map, &arena, &[me(CENTER, CENTER)], 300);
        // Bounced once off the top wall, then exploded on the bottom one.
        assert_eq!(ex.len(), 1);
        assert!(ex[0].y > CENTER);
        let shrapnel = w
            .list
            .iter()
            .filter(|w| matches!(w.kind, WeaponKind::Shrapnel { .. }))
            .count();
        assert!(shrapnel <= 6);
    }

    #[test]
    fn shrapnel_spreads_evenly_when_not_random() {
        let mut arena = ArenaSettings::svs();
        arena.weapons.shrapnel_random = false;
        let mut bomb = BombWeapon::new(0, false, false, 0);
        bomb.shrapnel_count = 4;
        let w = Weapon {
            kind: WeaponKind::Bomb(bomb),
            x: CENTER,
            y: CENTER,
            vx: 0,
            vy: 0,
            owner: 0,
            frequency: 0,
            remaining_ticks: 10,
            age: 0,
            harmless: false,
            fired_tick: 0,
        };
        let mut out = Vec::new();
        explode(&w, &arena, &mut out);
        let v: Vec<_> = out.iter().map(|s| (s.vx, s.vy)).collect();
        assert_eq!(v, vec![(0, -3000), (3000, 0), (0, 3000), (-3000, 0)]);
    }

    #[test]
    fn prox_bomb_arms_then_explodes_when_target_moves_away() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        let mut w = Weapons::default();
        let mut bomb = BombWeapon::new(0, true, false, 0);
        bomb.mine = true;
        w.spawn(
            0,
            0,
            &s,
            &arena,
            CENTER,
            CENTER,
            0,
            0,
            0,
            WeaponKind::ProximityBomb(bomb),
        );
        // (Not just fired.)
        w.list[0].age = YOUNG;
        let close = enemy(CENTER + 30 * UNITS_PER_PIXEL, CENTER);
        let ex = run(&mut w, &map, &arena, &[me(0, 0), close], 3);
        assert!(ex.is_empty());
        let WeaponKind::ProximityBomb(b) = w.list[0].kind else {
            panic!()
        };
        assert_eq!(b.prox.unwrap().hit_player, 1);
        let further = enemy(CENTER + 40 * UNITS_PER_PIXEL, CENTER);
        let ex = run(&mut w, &map, &arena, &[me(0, 0), further], 1);
        assert_eq!(ex.len(), 1);
        assert_eq!(ex[0].hit_player, Some(1));
    }

    #[test]
    fn a_prox_bomb_fired_close_to_somebody_goes_off_at_once() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let mut arena = ArenaSettings::svs();
        arena.weapons.bomb_explode_delay = 50;
        let map = TileMap::empty();
        // Ticks until it goes off on one `off` pixels away who stays there.
        let waits = |off: i64, age: u32, own_rules: bool| {
            let mut w = Weapons {
                own_rules,
                ..Weapons::default()
            };
            let bomb = WeaponKind::ProximityBomb(BombWeapon::new(0, true, false, 0));
            w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, bomb);
            w.list[0].age = age;
            let t = enemy(CENTER + off * UNITS_PER_PIXEL, CENTER);
            (1..200).find(|_| !run(&mut w, &map, &arena, &[me(0, 0), t], 1).is_empty())
        };
        assert_eq!(waits(5, 0, false), Some(1), "just fired");
        assert_eq!(waits(30, 24, false), Some(1), "its first quarter second");
        assert_eq!(waits(30, 25, false), Some(51), "the sensor waits");
        assert_eq!(waits(5, 25, false), Some(51), "touching him, too");
        assert_eq!(waits(5, 0, true), Some(51), "Killer Wasp as it was");
    }

    #[test]
    fn the_sensor_reaches_as_far_as_the_zone_says() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let map = TileMap::empty();
        // How many pixels away a ship (14 pixels to its side) is noticed.
        let reach = |set: i16, level: u8, thor: bool, own_rules: bool| {
            let mut arena = ArenaSettings::svs();
            arena.weapons.proximity_distance = set;
            (0..200).rev().find(|off| {
                let mut w = Weapons {
                    own_rules,
                    ..Weapons::default()
                };
                let b = BombWeapon::new(level, false, false, 0);
                let kind = if thor {
                    WeaponKind::Thor(b)
                } else {
                    WeaponKind::ProximityBomb(b)
                };
                w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, kind);
                (w.list[0].vx, w.list[0].vy) = (0, 0);
                let t = enemy(CENTER + off * UNITS_PER_PIXEL, CENTER);
                let gone = !run(&mut w, &map, &arena, &[me(0, 0), t], 1).is_empty();
                gone || w.list[0].kind.bomb().unwrap().prox.is_some()
            })
        };
        // (Up to, not at, 18 pixels a step, 14 off, and the ship's 14.)
        assert_eq!(reach(3, 0, false, false), Some(3 * 18 - 1));
        assert_eq!(reach(3, 2, false, false), Some(5 * 18 - 1));
        assert_eq!(reach(3, 0, true, false), Some(6 * 18 - 1));
        assert_eq!(reach(1, 1, false, false), Some(2 * 18 - 1));
        assert_eq!(reach(0, 0, false, false), None);
        // Killer Wasp as it was, whatever the setting.
        assert_eq!(reach(3, 0, false, true), Some(2 * 16 + 17));
        assert_eq!(reach(0, 0, false, true), Some(2 * 16 + 17));
    }

    #[test]
    fn a_repelled_shot_has_its_whole_time_again() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        for own_rules in [false, true] {
            let mut w = Weapons {
                own_rules,
                ..Weapons::default()
            };
            let bullet = WeaponKind::Bullet(BulletWeapon {
                level: 0,
                multi: false,
                link: None,
            });
            w.spawn(1, 1, &s, &arena, CENTER + 50_000, CENTER, 0, 0, 0, bullet);
            w.list[0].remaining_ticks = 30;
            w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, WeaponKind::Repel);
            run(&mut w, &map, &arena, &[me(0, 0), enemy(0, 0)], 2);
            let left = w.list[0].remaining_ticks;
            let all = arena.weapons.bullet_alive_time as u32;
            assert_eq!(left >= all - 2, !own_rules, "{left}");
        }
    }

    #[test]
    fn a_repel_pushes_three_times() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        for own_rules in [false, true] {
            let mut w = Weapons {
                own_rules,
                ..Weapons::default()
            };
            w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, WeaponKind::Repel);
            let targets = [me(0, 0), enemy(CENTER + 50_000, CENTER)];
            let pushes: Vec<u32> = (0..100)
                .filter(|_| {
                    let (mut ex, mut pushed) = (vec![], vec![]);
                    w.tick(&map, &arena, &targets, &mut ex, &mut pushed);
                    !pushed.is_empty()
                })
                .collect();
            if own_rules {
                assert!(pushes.len() > 50, "Killer Wasp as it was");
            } else {
                assert_eq!(pushes, [0, 30, 60]);
            }
            assert!(w.list.is_empty());
        }
    }

    #[test]
    fn shrapnel_starts_where_the_bomb_was_a_tick_before() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        for own_rules in [false, true] {
            let mut w = Weapons {
                own_rules,
                ..Weapons::default()
            };
            let mut b = BombWeapon::new(0, false, false, 0);
            b.shrapnel_count = 1;
            w.spawn(
                0,
                0,
                &s,
                &arena,
                CENTER,
                CENTER,
                0,
                0,
                0,
                WeaponKind::Bomb(b),
            );
            let speed = w.list[0].vy;
            let ex = run(&mut w, &map, &arena, &[me(0, 0), enemy(CENTER, CENTER)], 1);
            assert_eq!(ex[0].y, CENTER + speed, "the blast is where it hit");
            let from = if own_rules { CENTER + speed } else { CENTER };
            assert_eq!(w.list[0].y, from);
        }
    }

    #[test]
    fn mine_limits() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let mut w = Weapons::default();
        let mine = WeaponKind::Bomb(BombWeapon::new(0, true, false, 0));
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, mine);
        let px = CENTER / UNITS_PER_PIXEL;
        assert_eq!(w.mine_check(0, 0, px, px, 5, 12), Err(MineError::Proximity));
        assert_eq!(w.mine_check(0, 0, px + 10, px, 5, 12), Ok(()));
        assert_eq!(
            w.mine_check(0, 0, px + 10, px, 1, 12),
            Err(MineError::SelfCount)
        );
        assert_eq!(
            w.mine_check(2, 0, px + 10, px, 5, 1),
            Err(MineError::TeamCount)
        );
        // Mines stay put (no ship speed).
        assert_eq!((w.list[0].vx, w.list[0].vy), (0, 0));
    }

    #[test]
    fn repel_pushes_enemies_and_turns_mines_into_bombs() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        let mut w = Weapons::default();
        let enemy_mine = Weapon {
            kind: WeaponKind::Bomb(BombWeapon::new(0, true, false, 0)),
            x: CENTER + 100 * UNITS_PER_PIXEL,
            y: CENTER,
            vx: 0,
            vy: 0,
            owner: 1,
            frequency: 1,
            remaining_ticks: 5000,
            age: 0,
            harmless: false,
            fired_tick: 0,
        };
        w.list.push(enemy_mine);
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, WeaponKind::Repel);
        let target = enemy(CENTER, CENTER + 50 * UNITS_PER_PIXEL);
        let mut repelled = Vec::new();
        w.tick(
            &map,
            &arena,
            &[me(CENTER, CENTER), target],
            &mut Vec::new(),
            &mut repelled,
        );
        assert_eq!(
            repelled,
            vec![Repelled {
                player: 1,
                vx: 0,
                vy: 5000
            }]
        );
        let m = w.list.iter().find(|w| w.owner == 1).unwrap();
        assert_eq!((m.vx, m.vy), (5000, 0));
        assert!(!m.kind.bomb().unwrap().mine);
    }

    #[test]
    fn sniper_repel_pushes_once_preserves_mines_and_uses_strict_range() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let mut arena = ArenaSettings::svs();
        arena.sniper_1996 = true;
        arena.weapons.repel_distance = 512;
        arena.weapons.repel_speed = 5000;
        let map = TileMap::empty();
        let mut w = Weapons::default();
        w.list.push(Weapon {
            kind: WeaponKind::Bomb(BombWeapon::new(0, true, false, 0)),
            x: CENTER + 100 * UNITS_PER_PIXEL,
            y: CENTER,
            vx: 0,
            vy: 0,
            owner: 1,
            frequency: 1,
            remaining_ticks: 5000,
            age: 0,
            harmless: false,
            fired_tick: 0,
        });
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, WeaponKind::Repel);
        let target = enemy(CENTER, CENTER + 511 * UNITS_PER_PIXEL);
        let boundary = Target {
            id: 2,
            ..enemy(CENTER + 512 * UNITS_PER_PIXEL, CENTER)
        };
        let mut pushed = Vec::new();
        w.tick(
            &map,
            &arena,
            &[me(CENTER, CENTER), target, boundary],
            &mut Vec::new(),
            &mut pushed,
        );
        assert_eq!(
            pushed,
            vec![Repelled {
                player: 1,
                vx: 0,
                vy: 5000
            }]
        );
        let mine = w.list.iter().find(|w| w.owner == 1).unwrap();
        assert!(mine.kind.bomb().unwrap().mine);
        assert_eq!(mine.remaining_ticks, 4999);
        assert_eq!((mine.vx, mine.vy), (5000, 0));
        pushed.clear();
        w.tick(
            &map,
            &arena,
            &[me(CENTER, CENTER), target, boundary],
            &mut Vec::new(),
            &mut pushed,
        );
        assert!(pushed.is_empty());
    }

    #[test]
    fn weapons_vanish_when_owner_is_in_safe_zone() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let mut w = Weapons::default();
        w.spawn(0, 0, &s, &arena, CENTER, CENTER, 0, 0, 0, bullet(0));
        let mut owner = me(CENTER, CENTER);
        owner.safe = true;
        run(&mut w, &TileMap::empty(), &arena, &[owner], 1);
        assert!(w.list.is_empty());
    }

    #[test]
    fn weapon_killer_tile_and_wormhole_remove_weapons() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let mut map = TileMap::empty();
        map.set(512, 510, TILE_WEAPON_KILLER);
        let mut w = Weapons::default();
        w.spawn(0, 0, &s, &arena, CENTER + 8000, CENTER, 0, 0, 0, bullet(0));
        let ex = run(&mut w, &map, &arena, &[me(CENTER, CENTER)], 30);
        assert!(ex.is_empty() && w.list.is_empty());
    }

    #[test]
    fn radar_shows_bombs_by_see_bomb_level_and_mines_by_see_mines() {
        let bomb = |level: u8, mine: bool| Weapon {
            kind: WeaponKind::Bomb(BombWeapon {
                level,
                shrapnel_count: 0,
                shrapnel_level: 0,
                shrapnel_bouncing: false,
                mine,
                emp: false,
                remaining_bounces: 0,
                bouncer: false,
                rng_seed: 0,
                prox: None,
            }),
            x: 0,
            y: 0,
            vx: 0,
            vy: 0,
            owner: 1,
            frequency: 1,
            remaining_ticks: 100,
            age: 0,
            harmless: false,
            fired_tick: 0,
        };
        // SeeBombLevel 0: no bombs; 1: all; 2: L2 and L3; 3: L3 only.
        assert_eq!(bomb(2, false).radar_dot(0, 0, true), None);
        assert_eq!(bomb(0, false).radar_dot(0, 1, false), Some(RadarDot::Bomb));
        assert_eq!(bomb(0, false).radar_dot(0, 2, false), None);
        assert_eq!(bomb(1, false).radar_dot(0, 2, false), Some(RadarDot::Bomb));
        assert_eq!(bomb(1, false).radar_dot(0, 3, false), None);
        // Mines need SeeMines, whatever SeeBombLevel says.
        assert_eq!(bomb(2, true).radar_dot(0, 1, false), None);
        assert_eq!(bomb(0, true).radar_dot(0, 0, true), Some(RadarDot::Bomb));
        // Decoys always; bullets never.
        let mut decoy = bomb(0, false);
        decoy.kind = WeaponKind::Decoy { rotation: 0 };
        assert_eq!(
            decoy.radar_dot(1, 0, false),
            Some(RadarDot::Decoy { team: true })
        );
        assert_eq!(
            decoy.radar_dot(2, 0, false),
            Some(RadarDot::Decoy { team: false })
        );
        let mut bullet = bomb(0, false);
        bullet.kind = WeaponKind::Repel;
        assert_eq!(bullet.radar_dot(1, 3, true), None);
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;
    use crate::settings::ShipKind;
    use crate::ship::Input;
    use crate::world::{Event, World};

    #[test]
    fn project_bomb_matches_the_real_bounce_and_explosion() {
        // Walls left and right of the ship: a Javelin bomb (one bounce in
        // this test) hits the right wall, bounces, and goes off on the left.
        let mut map = TileMap::empty();
        for y in 490..540 {
            map.set(520, y, 1);
            map.set(500, y, 1);
        }
        let mut w = World::new(map);
        w.ships[ShipKind::Javelin.index()].weapons.bomb_bounce_count = 1;
        w.add_player(ShipKind::Javelin, 0);
        w.step(&[Input::NONE]);
        let p = &mut w.players[0];
        (p.ship.x, p.ship.y) = (510 * UNITS_PER_TILE, 515 * UNITS_PER_TILE);
        (p.ship.vx, p.ship.vy) = (0, 0);
        p.ship.rotation = 11_000; // just right of straight right: rises a bit
        p.ship.energy = p.ship.max_energy;
        p.ship.bombs = 1;
        let s = w.ships[ShipKind::Javelin.index()];
        let sh = &w.players[0].ship;
        let predicted = project_bomb(
            &w.map,
            &s,
            &w.arena,
            0,
            (sh.x, sh.y),
            (sh.vx, sh.vy),
            sh.direction(),
            |_, _| false,
        )
        .expect("goes off on the wall");
        assert!(predicted.0 < 510 * UNITS_PER_TILE, "came back left");
        let fire = Input {
            bomb: true,
            ..Input::NONE
        };
        w.step(&[fire]);
        assert!(
            w.events.iter().any(|e| matches!(e, Event::Fired { .. })),
            "{:?} bombs {}",
            w.events,
            w.players[0].ship.bombs
        );
        let mut actual = None;
        for _ in 0..predicted.2 + 5 {
            w.step(&[Input::NONE]);
            for e in &w.events {
                if let Event::Explosion(x) = e {
                    if x.kind.bomb().is_some() {
                        actual.get_or_insert((x.x, x.y));
                    }
                }
            }
        }
        assert_eq!(actual, Some((predicted.0, predicted.1)));
    }
}

#[cfg(test)]
mod wall_tests {
    use super::*;

    fn bullet() -> WeaponKind {
        WeaponKind::Bullet(BulletWeapon {
            level: 1,
            multi: false,
            link: None,
        })
    }

    /// Tiles whose picture is only the lower right half, and full ones.
    fn slanted() -> TileMap {
        let mut b = vec![0u8; 54 + 304 * 160 * 4];
        b[..2].copy_from_slice(b"BM");
        let size = b.len() as u32;
        b[2..6].copy_from_slice(&size.to_le_bytes());
        (b[10], b[14], b[28]) = (54, 40, 32);
        b[18..22].copy_from_slice(&304i32.to_le_bytes());
        b[22..26].copy_from_slice(&(-160i32).to_le_bytes());
        for i in 0..512 {
            let (x, y) = (i % 32, i / 32);
            b[54 + (y * 304 + x) * 4] = u8::from(x > 15 || x + y >= 15);
        }
        for i in 0..20u32 {
            let (x, y) = (500 + i, 520 - i);
            for (x, id) in [(x, 1u32), (x + 1, 2), (x + 2, 2)] {
                b.extend_from_slice(&(x | y << 12 | id << 24).to_le_bytes());
            }
        }
        let mut m = TileMap::from_lvl(&b).unwrap();
        m.fit_walls(14);
        m
    }

    fn shot(kind: WeaponKind, x: i64, y: i64, vx: i64, vy: i64) -> Weapon {
        Weapon {
            kind,
            x: x * UNITS_PER_PIXEL,
            y: y * UNITS_PER_PIXEL,
            vx,
            vy,
            owner: 0,
            frequency: 0,
            remaining_ticks: 1000,
            age: 0,
            harmless: false,
            fired_tick: 0,
        }
    }

    #[test]
    fn shots_pass_the_black_part_and_hit_the_artwork() {
        let m = slanted();
        // Down along x = 4 in tile (510, 510): the picture begins at y = 11.
        let mut w = shot(bullet(), 510 * 16 + 4, 505 * 16, 0, 3000);
        while fly(&m, &mut w, 0) == Flight::Flying {}
        let y = w.y / UNITS_PER_PIXEL - 510 * 16;
        assert_eq!(y, 10);
        // Along the slant, 3 pixels off it: past every tile of it.
        let mut w = shot(bullet(), 503 * 16 + 4, 517 * 16 + 8, 5000, -5000);
        for _ in 0..40 {
            assert_eq!(fly(&m, &mut w, 0), Flight::Flying);
        }
        // In Continuum it goes off at the first square.
        let old = m.with_square_walls();
        let mut w = shot(bullet(), 503 * 16 + 4, 517 * 16 + 8, 5000, -5000);
        assert_eq!(fly(&old, &mut w, 0), Flight::Wall);
    }

    #[test]
    fn a_burst_bounces_off_the_slope() {
        let m = slanted();
        let kind = WeaponKind::Burst { active: false };
        let mut w = shot(kind, 508 * 16, 510 * 16 + 5, 2700, 0);
        while w.vx != 0 {
            assert_eq!(fly(&m, &mut w, 0), Flight::Flying);
        }
        assert_eq!((w.vx, w.vy), (0, -2700));
        assert_eq!(w.kind, WeaponKind::Burst { active: true });
    }

    #[test]
    fn shots_never_slip_between_two_pixels_of_a_line() {
        // A slant one pixel wide: only the edge of the usual one.
        let mut b = vec![0u8; 54 + 304 * 160 * 4];
        b[..2].copy_from_slice(b"BM");
        let size = b.len() as u32;
        b[2..6].copy_from_slice(&size.to_le_bytes());
        (b[10], b[14], b[28]) = (54, 40, 32);
        b[18..22].copy_from_slice(&304i32.to_le_bytes());
        b[22..26].copy_from_slice(&(-160i32).to_le_bytes());
        for x in 0..16 {
            b[54 + ((15 - x) * 304 + x) * 4] = 1;
        }
        for i in 0..40u32 {
            b.extend_from_slice(&((490 + i) | (530 - i) << 12 | 1 << 24).to_le_bytes());
        }
        let mut m = TileMap::from_lvl(&b).unwrap();
        m.fit_walls(14);
        for dx in 0..300 {
            for v in [(3000, 3000), (3000, 2100), (700, 4100), (5300, 5290)] {
                let mut w = shot(bullet(), 505 * 16 + 8, 507 * 16, v.0, v.1);
                w.x += dx * 97;
                let end = loop {
                    match fly(&m, &mut w, 0) {
                        Flight::Flying if w.y < 520 * UNITS_PER_TILE => {}
                        end => break end,
                    }
                };
                assert_eq!(end, Flight::Wall, "{dx} at {v:?}");
            }
        }
    }

    #[test]
    fn fast_shots_never_skip_a_thin_line() {
        // The fences of Continuum's own tileset, thin crossing lines.
        let mut m = TileMap::from_lvl(&[]).unwrap();
        for x in 500..520 {
            m.set(x, 500, 106);
        }
        m.fit_walls(14);
        assert!(m.is_cut(510, 500) || m.is_solid(510, 500));
        for dx in 0..160 {
            for v in [2100, 6300, 15700] {
                let mut w = shot(bullet(), 505 * 16 + dx, 497 * 16, 0, v);
                let end = loop {
                    match fly(&m, &mut w, 0) {
                        Flight::Flying if w.y < 502 * UNITS_PER_TILE => {}
                        end => break end,
                    }
                };
                assert_eq!(end, Flight::Wall, "{dx} at {v}");
            }
        }
    }
}
