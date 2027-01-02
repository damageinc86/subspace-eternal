//! One ship's flight and energy: thrust, rotation, speed limit, wall bounce,
//! afterburner, recharge, engine shutdown and safe zones.
//!
//! One tick, in the same order as the integer reference client
//! `nullspace-rs` (`player_simulation::integrate_player`, then
//! `ShipController::tick`):
//!
//! 1. **Move** along x, bouncing off walls; then along y, bouncing. Then
//!    note whether the ship's centre is on a safe-zone tile.
//! 2. **Timers**: an engine shutdown counts down one tick.
//! 3. **Rotate**: left subtracts the rotation rate, right adds it.
//! 4. **Afterburner** is on if its key is held, forward or backward is
//!    held, and energy is *more than* `AfterburnerEnergy` (before anything
//!    else this tick).
//! 5. **Thrust** along the (new) facing direction: `MaximumThrust` with the
//!    afterburner, else the ship's thrust; 0 while the engines are shut
//!    down. Forward and backward are applied independently, so holding both
//!    cancels out.
//! 6. **Cap speed**: if the velocity vector is longer than the top speed
//!    (`MaximumSpeed` with the afterburner, else the ship's speed) it is
//!    scaled down to it (the total, not each axis).
//! 7. **Energy**: the afterburner cost is taken, then recharge is added, up
//!    to the ship's maximum.
//!
//! So input held during a tick changes the velocity at the end of that tick,
//! and the ship moves with it from the next tick on.
//!
//! Energy is kept in 1/1000 energy points, so `InitialRecharge` and
//! `AfterburnerEnergy` (energy per 10 s) are simply added or taken each
//! tick. An engine shutdown stops thrust only: the ship can still turn,
//! the afterburner still uses energy and raises the speed limit, and energy
//! still recharges (as in both reference clients).

use crate::map::{TileMap, TILE_WORMHOLE};
use crate::settings::{ArenaSettings, ShipSettings};
use crate::trig::scaled;
use crate::walls::Facing;
use crate::{isqrt, ROTATION_FULL_TURN, UNITS_PER_PIXEL, UNITS_PER_TILE};

/// Tile id of the safe zone: no damage and no firing while the ship's centre
/// is on it.
pub use crate::map::TILE_SAFE;

/// Energy units per energy point (the number shown on screen).
pub const ENERGY_UNITS: u32 = 1000;

/// Player controls for one tick. The first group are keys held down; the
/// second ("pressed") are actions that happen once per key press and
/// should be set on one tick only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    /// The afterburner key (Shift in Continuum).
    pub afterburner: bool,
    /// Guns (Ctrl), bombs (Tab), mines (Shift+Tab): fire while held.
    pub bullet: bool,
    pub bomb: bool,
    pub mine: bool,
    /// Pressed: repel (Shift+Ctrl), burst (Shift+Delete), thor (F6),
    /// decoy (F5), brick (F4), rocket (F3), portal (Shift+Insert), warp
    /// (Insert); toggles multifire (Delete), stealth (Home), cloak
    /// (Shift+Home), X-radar (End), antiwarp (Shift+End).
    pub repel: bool,
    pub burst: bool,
    pub thor: bool,
    pub decoy: bool,
    pub brick: bool,
    pub rocket: bool,
    pub portal: bool,
    pub warp: bool,
    pub multifire: bool,
    pub stealth: bool,
    pub cloak: bool,
    pub xradar: bool,
    pub antiwarp: bool,
    /// F7 pressed with this player selected in the roster (attach, or
    /// detach/drop turrets: see `crate::attach`).
    pub attach: Option<u16>,
    /// The Detach turrets key: drop everyone riding on this ship.
    pub detach_turrets: bool,
}

impl Input {
    /// No keys at all.
    pub const NONE: Input = Input {
        forward: false,
        backward: false,
        left: false,
        right: false,
        afterburner: false,
        bullet: false,
        bomb: false,
        mine: false,
        repel: false,
        burst: false,
        thor: false,
        decoy: false,
        brick: false,
        rocket: false,
        portal: false,
        warp: false,
        multifire: false,
        stealth: false,
        cloak: false,
        xradar: false,
        antiwarp: false,
        attach: None,
        detach_turrets: false,
    };
}

/// Capability bits (`Ship::capability`: what the ship has) and status bits
/// (`Ship::status`: what is switched on). The four toggles share bits.
pub mod flags {
    pub const STEALTH: u8 = 1;
    pub const CLOAK: u8 = 2;
    pub const XRADAR: u8 = 4;
    pub const ANTIWARP: u8 = 8;
    /// Sniper-only device; separate from modern antiwarp.
    pub const GHOST: u8 = 128;
    /// Capability only.
    pub const MULTIFIRE: u8 = 16;
    pub const PROXIMITY: u8 = 32;
    pub const BOUNCING_BULLETS: u8 = 64;
    /// Status only: show the arrival flash (warp, uncloak).
    pub const FLASH: u8 = 16;
}

/// Upgrade state retained while Sniper's temporary SuperPower is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SniperSuperSnapshot {
    rotation: u16,
    thrust: u16,
    speed: u16,
    max_energy: u32,
    energy: u32,
    recharge: u32,
    guns: u8,
    bombs: u8,
    shrapnel: u8,
    capability: u8,
    status: u8,
    multifire: bool,
}

/// The state of one ship. See the crate docs for units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ship {
    /// Position in 1/1000 pixel.
    pub x: i64,
    pub y: i64,
    /// Velocity in pixels per 10 s (= 1/1000 pixel per tick).
    pub vx: i64,
    pub vy: i64,
    /// Facing in 1/1000 direction step, `0..40_000`.
    pub rotation: i64,
    /// Current rotation rate, thrust and top speed (start at the initial
    /// settings; prizes raise them later).
    pub rotation_rate: u16,
    pub thrust: u16,
    pub speed: u16,
    /// Current energy, in 1/1000 energy points.
    pub energy: u32,
    /// This ship's maximum energy, in 1/1000 energy points (starts at
    /// `InitialEnergy`; Energy prizes raise it).
    pub max_energy: u32,
    /// Energy regained per tick, in 1/1000 energy points (starts at
    /// `InitialRecharge`; Recharge prizes raise it).
    pub recharge: u32,
    /// Ticks left until the engines work again (Engine Shutdown prize).
    pub shutdown_ticks: u32,
    /// Whether the ship's centre is on a safe-zone tile.
    pub safe: bool,
    /// Whether the afterburner was on during the last tick (for the
    /// exhaust).
    pub afterburner: bool,
    /// Whether the ship bounced off a wall during the last tick's move (for
    /// the bounce sound).
    pub bounced: bool,

    /// Gun and bomb level (0 = none, 1-3), shrapnel count.
    pub guns: u8,
    pub bombs: u8,
    pub shrapnel: u8,
    /// Items carried.
    pub repels: u8,
    pub bursts: u8,
    pub decoys: u8,
    pub thors: u8,
    pub bricks: u8,
    pub rockets: u8,
    pub portals: u8,
    /// What the ship has ([`flags`]) and what is switched on.
    pub capability: u8,
    pub status: u8,
    /// Multifire switched on (needs the capability).
    pub multifire: bool,
    pub bounty: u16,
    /// Ticks until each kind of weapon may fire again.
    pub bullet_cooldown: u32,
    pub bomb_cooldown: u32,
    pub repel_cooldown: u32,
    pub item_cooldown: u32,
    /// Ticks left of: rocket, EMP (no recharge), Super (free shots),
    /// Shields, the portal, the fake antiwarp after a warp, a repel push.
    pub rocket_ticks: u32,
    pub emp_ticks: u32,
    pub super_ticks: u32,
    pub sniper_super: Option<SniperSuperSnapshot>,
    pub ghost_ticks: u32,
    pub ghost_offset: (i16, i16),
    pub shield_ticks: u32,
    pub portal_ticks: u32,
    pub fake_antiwarp_ticks: u32,
    /// Set by the world each tick: this ship carries turrets (thrust and
    /// top speed lose `TurretThrustPenalty`/`TurretSpeedPenalty`).
    pub carrying_turrets: bool,
    pub repel_effect_ticks: u32,
    /// Where the portal is (position units).
    pub portal: Option<(i64, i64)>,
    /// Whether the last turn was clockwise (brick walls at 45 degrees).
    pub last_turn_clockwise: bool,
    /// For how many ticks it has been turning without a break.
    pub turning: u32,
    /// Team; other teams' bricks are walls for this ship.
    pub frequency: u16,
    /// Flags carried (the flag game sets this; flaggers get the
    /// `Flagger*` rules).
    pub flags: u16,
    /// Ticks until a flagger drops his flags (0 = no timer).
    pub flag_timer: u32,
}

impl Ship {
    /// A fresh, stationary ship facing up at pixel position `(px, py)`,
    /// with its starting values and full energy (see [`Ship::reset`]).
    pub fn spawn(settings: &ShipSettings, px: i64, py: i64) -> Self {
        let mut ship = Self {
            x: px * UNITS_PER_PIXEL,
            y: py * UNITS_PER_PIXEL,
            vx: 0,
            vy: 0,
            rotation: 0,
            rotation_rate: 0,
            thrust: 0,
            speed: 0,
            energy: 0,
            max_energy: 0,
            recharge: 0,
            shutdown_ticks: 0,
            safe: false,
            afterburner: false,
            bounced: false,
            guns: 0,
            bombs: 0,
            shrapnel: 0,
            repels: 0,
            bursts: 0,
            decoys: 0,
            thors: 0,
            bricks: 0,
            rockets: 0,
            portals: 0,
            capability: 0,
            status: 0,
            multifire: false,
            bounty: 0,
            bullet_cooldown: 0,
            bomb_cooldown: 0,
            repel_cooldown: 0,
            item_cooldown: 0,
            rocket_ticks: 0,
            emp_ticks: 0,
            super_ticks: 0,
            sniper_super: None,
            ghost_ticks: 0,
            ghost_offset: (0, 0),
            shield_ticks: 0,
            portal_ticks: 0,
            fake_antiwarp_ticks: 0,
            carrying_turrets: false,
            repel_effect_ticks: 0,
            portal: None,
            last_turn_clockwise: false,
            turning: 0,
            frequency: 0,
            flags: 0,
            flag_timer: 0,
        };
        ship.reset(settings);
        ship
    }

    /// Back to the starting values, as when a ship enters or respawns:
    /// each `Initial` value, but never above its `Maximum` (both reference
    /// clients cap it; a file may set Initial above Maximum), then full
    /// energy. Position and facing are kept; velocity is not touched.
    pub fn reset(&mut self, s: &ShipSettings) {
        self.rotation_rate = s.initial_rotation.min(s.maximum_rotation);
        self.thrust = s.initial_thrust.min(s.maximum_thrust);
        self.speed = s.initial_speed.min(s.maximum_speed);
        self.max_energy = s.initial_energy.min(s.maximum_energy) as u32 * ENERGY_UNITS;
        self.recharge = s.initial_recharge.min(s.maximum_recharge) as u32;
        self.energy = self.max_energy;
        self.shutdown_ticks = 0;
        self.afterburner = false;

        // Weapons and items (nullspace-rs `Ship::reset`): Initial values
        // capped at their maximum, no shrapnel, toggles only if the ship
        // starts with them (status 2), everything switched off.
        let w = &s.weapons;
        self.guns = w.initial_guns.min(w.max_guns);
        self.bombs = w.initial_bombs.min(w.max_bombs);
        self.shrapnel = 0;
        self.repels = w.initial_repel.min(w.max_repel);
        self.bursts = w.initial_burst.min(w.max_burst);
        self.decoys = w.initial_decoy.min(w.max_decoy);
        self.thors = w.initial_thor.min(w.max_thor);
        self.bricks = w.initial_brick.min(w.max_brick);
        self.rockets = w.initial_rocket.min(w.max_rocket);
        self.portals = w.initial_portal.min(w.max_portal);
        self.capability = 0;
        for (status, flag) in [
            (w.stealth_status, flags::STEALTH),
            (w.cloak_status, flags::CLOAK),
            (w.xradar_status, flags::XRADAR),
            (w.antiwarp_status, flags::ANTIWARP),
        ] {
            if status == 2 {
                self.capability |= flag;
            }
        }
        self.status = 0;
        self.multifire = false;
        self.bounty = w.initial_bounty;
        self.bullet_cooldown = 0;
        self.bomb_cooldown = 0;
        self.repel_cooldown = 0;
        self.item_cooldown = 0;
        self.rocket_ticks = 0;
        self.emp_ticks = 0;
        self.super_ticks = 0;
        self.sniper_super = None;
        self.ghost_ticks = 0;
        self.ghost_offset = (0, 0);
        self.shield_ticks = 0;
        self.portal_ticks = 0;
        self.fake_antiwarp_ticks = 0;
        self.repel_effect_ticks = 0;
        self.portal = None;
    }

    /// Count down the weapon delays (every tick, even while dead).
    pub fn tick_cooldowns(&mut self) {
        for c in [
            &mut self.bullet_cooldown,
            &mut self.bomb_cooldown,
            &mut self.repel_cooldown,
            &mut self.item_cooldown,
        ] {
            *c = c.saturating_sub(1);
        }
    }

    /// Whole-pixel position (rounded down).
    pub fn pixel_pos(&self) -> (i64, i64) {
        (
            self.x.div_euclid(UNITS_PER_PIXEL),
            self.y.div_euclid(UNITS_PER_PIXEL),
        )
    }

    /// Facing direction `0..40` (0 = up, clockwise).
    pub fn direction(&self) -> u32 {
        (self.rotation / 1000) as u32 % 40
    }

    /// Energy in whole points, as shown on screen (rounded down).
    pub fn energy_points(&self) -> u32 {
        self.energy / ENERGY_UNITS
    }

    /// Whether energy is at this ship's maximum.
    pub fn is_max_energy(&self) -> bool {
        self.energy >= self.max_energy
    }

    /// Shut the engines down for `ticks` (an Engine Shutdown prize gives
    /// `EngineShutdownTime`, the negative prize three times that). A longer
    /// shutdown already running is kept.
    pub fn shut_down_engines(&mut self, ticks: i32) {
        // The reference compares as unsigned, so a negative time (a signed
        // setting) becomes very long.
        let ticks = ticks as u32;
        if ticks > self.shutdown_ticks {
            self.shutdown_ticks = ticks;
        }
    }

    /// How far it turns in this tick in Continuum (0x43b1a2): slowly with the
    /// engines shut down, and at half its rate in the first 14 ticks of a turn.
    pub(crate) fn turn_rate(&mut self, turns: bool) -> u16 {
        self.turning = if turns { self.turning + 1 } else { 0 };
        if self.shutdown_ticks > 1 {
            33
        } else if self.turning < 15 {
            self.rotation_rate / 2
        } else {
            self.rotation_rate
        }
    }

    /// How many ticks a turn by `units` takes ([`Ship::turn_rate`]), from a
    /// standstill; `original`: with Continuum's slow start.
    pub fn ticks_to_turn(&self, units: i64, original: bool) -> i64 {
        let rate = i64::from(self.rotation_rate).max(1);
        let slow = (rate / 2).max(1);
        if !original {
            units / rate
        } else if units <= 14 * slow {
            units / slow
        } else {
            14 + (units - 14 * slow) / rate
        }
    }

    /// None of its weapons for `ticks`.
    pub(crate) fn hold_fire(&mut self, ticks: u32) {
        for wait in [
            &mut self.bomb_cooldown,
            &mut self.item_cooldown,
            &mut self.bullet_cooldown,
        ] {
            *wait = (*wait).max(ticks);
        }
    }

    /// Sniper's temporary maximum upgrades. Exact inventory interactions
    /// still need runtime confirmation; never overwrite an active snapshot.
    pub fn start_sniper_super(&mut self, s: &ShipSettings, ticks: u32) {
        if self.super_ticks != 0 || ticks == 0 {
            return;
        }
        self.sniper_super = Some(SniperSuperSnapshot {
            rotation: self.rotation_rate,
            thrust: self.thrust,
            speed: self.speed,
            max_energy: self.max_energy,
            energy: self.energy,
            recharge: self.recharge,
            guns: self.guns,
            bombs: self.bombs,
            shrapnel: self.shrapnel,
            capability: self.capability,
            status: self.status,
            multifire: self.multifire,
        });
        self.rotation_rate = s.maximum_rotation;
        self.thrust = s.maximum_thrust;
        self.speed = s.maximum_speed;
        self.max_energy = u32::from(s.maximum_energy) * ENERGY_UNITS;
        self.energy = self.max_energy;
        self.recharge = u32::from(s.maximum_recharge);
        let w = &s.weapons;
        self.guns = w.max_guns;
        self.bombs = w.max_bombs;
        self.shrapnel = w.shrapnel_max;
        // The original snapshot excludes the repel inventory at 0xdc.
        self.capability |= flags::MULTIFIRE | flags::PROXIMITY | flags::BOUNCING_BULLETS;
        for (available, flag) in [
            (w.stealth_status, flags::STEALTH),
            (w.cloak_status, flags::CLOAK),
            (w.xradar_status, flags::XRADAR),
        ] {
            if available != 0 {
                self.capability |= flag;
            }
        }
        self.super_ticks = ticks;
    }

    fn finish_sniper_super(&mut self) {
        if let Some(saved) = self.sniper_super.take() {
            self.rotation_rate = saved.rotation;
            self.thrust = saved.thrust;
            self.speed = saved.speed;
            self.max_energy = saved.max_energy;
            // Original 0x4141ef restores the pre-SuperPower energy (0x5c).
            self.energy = saved.energy;
            self.recharge = saved.recharge;
            self.guns = saved.guns;
            self.bombs = saved.bombs;
            self.shrapnel = saved.shrapnel;
            self.capability = saved.capability;
            self.status = saved.status;
            self.multifire = saved.multifire;
        }
    }

    /// Move one tick along x then y with wall bounces, then update [`safe`].
    ///
    /// [`safe`]: Ship::safe
    pub fn integrate(&mut self, settings: &ShipSettings, arena: &ArenaSettings, map: &TileMap) {
        if arena.sniper_1996 && self.shutdown_ticks > 0 {
            self.vx = 0;
            self.vy = 0;
        }
        let radius = settings.radius_pixels();
        let bounce = arena.effective_bounce_factor();
        // (No real ship is that big; the round one would look at every tile
        // under it.)
        self.bounced = if map.walls().is_some() && radius <= 100 {
            glide(self, radius * UNITS_PER_PIXEL, bounce, map)
        } else {
            move_square(self, radius, bounce, map)
        };
        self.safe = map.is_safe_tile(self.tile(map));
    }

    /// The tile id under the ship's centre.
    pub fn tile(&self, map: &TileMap) -> u8 {
        map.get(self.x / UNITS_PER_TILE, self.y / UNITS_PER_TILE)
    }

    /// The controls part of a tick (nullspace-rs `ShipController::tick`):
    /// timers, rotation, thrust, speed cap, afterburner cost, recharge,
    /// toggles and their energy cost. Firing is done afterwards by
    /// [`crate::world::World`].
    pub fn control(
        &mut self,
        input: Input,
        s: &ShipSettings,
        arena: &ArenaSettings,
        map: &TileMap,
    ) {
        // 2. Timers (tick_effects).
        for t in [
            &mut self.repel_effect_ticks,
            &mut self.emp_ticks,
            &mut self.super_ticks,
            &mut self.shield_ticks,
            &mut self.fake_antiwarp_ticks,
            &mut self.rocket_ticks,
            &mut self.shutdown_ticks,
        ] {
            *t = t.saturating_sub(1);
        }
        if self.super_ticks == 0 {
            self.finish_sniper_super();
        }
        if self.portal_ticks > 0 {
            self.portal_ticks -= 1;
            if self.portal_ticks == 0 {
                self.portal = None;
            }
        }

        // 3. Rotation.
        // (Sniper: slowly while glued or with Shift held, 0x406000.)
        let rate = match arena.sniper_1996 {
            true if self.shutdown_ticks > 0 => 33,
            true if input.afterburner => 66,
            _ => self.rotation_rate as i64,
        };
        if input.left {
            self.rotation -= rate;
        }
        if input.right {
            self.rotation += rate;
        }
        if input.left != input.right {
            self.last_turn_clockwise = input.right;
        }
        self.rotation = self.rotation.rem_euclid(ROTATION_FULL_TURN);

        // 3b. Wormhole gravity (nullspace-rs `perform_gravity`).
        let pulled = self.wormhole_gravity(s, map);

        // 4. Afterburner.
        let ab_cost = s.afterburner_energy as u32;
        let afterburner =
            input.afterburner && self.energy > ab_cost && (input.forward || input.backward);
        let afterburner = afterburner && !(arena.sniper_1996 && self.shutdown_ticks > 0);
        let rocket = self.rocket_ticks > 0;
        let w = &arena.weapons;

        // 5. Thrust along the facing direction. A rocket pushes forward
        // with `RocketThrust` whatever the keys.
        let mut thrust = if afterburner {
            s.maximum_thrust
        } else {
            self.thrust
        } as i64;
        if self.carrying_turrets {
            thrust = (thrust - s.weapons.turret_thrust_penalty as i64).max(0);
        }
        if self.shutdown_ticks > 0 {
            thrust = 0;
        }
        if rocket {
            thrust = w.rocket_thrust as u32 as i64;
        }
        let f = &arena.flags;
        if self.flags > 0 {
            thrust = (thrust + f.flagger_thrust_adjustment as i64).max(0);
        }
        let direction = self.direction();
        if rocket || input.forward {
            let (dx, dy) = scaled(direction, thrust);
            self.vx += dx;
            self.vy += dy;
        }
        if !rocket && input.backward {
            let (dx, dy) = scaled((direction + 20) % 40, thrust);
            self.vx += dx;
            self.vy += dy;
        }

        // 6. Speed cap: MaximumSpeed with the afterburner, RocketSpeed (or
        // more) with a rocket, RepelSpeed while being pushed by a repel.
        let mut speed = if afterburner {
            s.maximum_speed
        } else {
            self.speed
        } as i64;
        if rocket {
            speed = (w.rocket_speed as u32 as i64).max(self.speed as i64);
        }
        if self.carrying_turrets {
            speed -= s.weapons.turret_speed_penalty as i64;
        }
        if self.repel_effect_ticks > 0 {
            speed = w.repel_speed as u32 as i64;
        }
        if self.flags > 0 {
            speed = (speed + f.flagger_speed_adjustment as i64).max(0);
        }
        // While a wormhole pulls, `GravityTopSpeed` more is allowed ("how
        // much faster they can go", ASSS `clientset.def`; nullspace-rs).
        if pulled {
            speed = (speed as u32).wrapping_add_signed(s.weapons.gravity_top_speed as i32) as i64;
        }
        // Sniper 0x406299 skips the speed clamp until the repel timer ends.
        if !arena.sniper_1996 || self.repel_effect_ticks == 0 {
            cap_speed(self, speed);
        }
        if arena.sniper_1996 && self.shutdown_ticks > 0 {
            self.vx = 0;
            self.vy = 0;
        }

        // 7. Energy: afterburner, then recharge (none while EMP'd).
        if afterburner {
            self.energy -= ab_cost;
        }
        if self.emp_ticks == 0 {
            self.energy = (self.energy + self.recharge).min(self.max_energy);
        }
        self.afterburner = afterburner;

        // 8. Toggles (a key press flips them if the ship has them).
        if input.multifire && self.capability & flags::MULTIFIRE != 0 {
            self.multifire = !self.multifire;
        }
        for (pressed, flag) in [
            (input.stealth, flags::STEALTH),
            (input.cloak, flags::CLOAK),
            (input.xradar, flags::XRADAR),
            (
                input.antiwarp,
                if arena.sniper_1996 {
                    flags::GHOST
                } else {
                    flags::ANTIWARP
                },
            ),
        ] {
            if pressed && self.capability & flag != 0 {
                self.status ^= flag;
            }
        }

        // 9. Toggle energy (per tick; switched off when energy runs out,
        // and uncloaking flashes).
        let w = &s.weapons;
        self.tick_status(flags::XRADAR, w.xradar_energy as u32);
        self.tick_status(flags::STEALTH, w.stealth_energy as u32);
        if self.tick_status(flags::CLOAK, w.cloak_energy as u32) {
            self.status |= flags::FLASH;
        }
        if arena.sniper_1996 {
            self.tick_status(flags::GHOST, u32::from(arena.sniper_ghost_energy));
        } else {
            self.tick_status(flags::ANTIWARP, w.antiwarp_energy as u32);
        }
    }

    /// Pay for a switched-on toggle; returns true if it just ran out.
    /// Pull toward every wormhole within reach, as the original: with the
    /// ship's `Gravity` g and the squared distance d (pixels, +1) from the
    /// wormhole's centre, a ship with d < |g| x 1000 gains g x 1000 / d
    /// speed toward it (negative g pushes away). Returns whether any pull
    /// was felt (then `GravityTopSpeed` applies). Exact integer direction,
    /// like bomb gravity in `weapon.rs`.
    fn wormhole_gravity(&mut self, s: &ShipSettings, map: &TileMap) -> bool {
        let g = s.weapons.gravity as i64;
        if g == 0 {
            return false;
        }
        let (px, py) = (self.x / UNITS_PER_PIXEL, self.y / UNITS_PER_PIXEL);
        let mut pulled = false;
        for o in map.objects.iter().filter(|o| o.id == TILE_WORMHOLE) {
            let (hx, hy) = ((o.x + 2) * 16 + 8, (o.y + 2) * 16 + 8);
            let (dx, dy) = (hx - px, hy - py);
            let dist_sq = dx * dx + dy * dy + 1;
            if dist_sq < g.abs() * 1000 {
                let pull = (g * 1000) / dist_sq;
                let len = (dx * dx + dy * dy) as u128;
                self.vx += crate::trig::scale_to(dx, len, pull);
                self.vy += crate::trig::scale_to(dy, len, pull);
                if pull != 0 {
                    pulled = true;
                }
            }
        }
        pulled
    }

    /// Whether the ship's centre is on a wormhole's centre tile (it then
    /// goes through: C nullspace and zero `PlayerManager`).
    pub fn in_wormhole(&self, map: &TileMap) -> bool {
        map.get(self.x / UNITS_PER_TILE, self.y / UNITS_PER_TILE) == TILE_WORMHOLE
    }

    /// Going through a wormhole costs 80% of the energy (at least 1 point
    /// is left) and stops the ship.
    pub fn wormhole_cost(&mut self) {
        let cost = (self.energy as u64 * 4 / 5) as u32;
        self.energy = if self.energy > cost {
            self.energy - cost
        } else {
            ENERGY_UNITS
        };
        self.vx = 0;
        self.vy = 0;
    }

    fn tick_status(&mut self, flag: u8, cost: u32) -> bool {
        if self.status & flag != 0 {
            if self.energy > cost {
                self.energy -= cost;
            } else {
                self.status &= !flag;
                return true;
            }
        }
        false
    }
}

/// Advance one living ship by one tick (1/100 s): [`Ship::integrate`] then
/// [`Ship::control`]. Death and respawn are handled by
/// [`crate::player::Player::tick`].
pub fn step(
    ship: &mut Ship,
    input: Input,
    settings: &ShipSettings,
    arena: &ArenaSettings,
    map: &TileMap,
) {
    ship.integrate(settings, arena, map);
    ship.control(input, settings, arena, map);
}

/// Scale the velocity down to `max` if it is longer, truncating each axis
/// toward zero: `v' = trunc(v * max / |v|)`, computed exactly in integers.
fn cap_speed(ship: &mut Ship, max: i64) {
    let len_sq = (ship.vx * ship.vx + ship.vy * ship.vy) as u128;
    let max = max.max(0) as u128;
    if len_sq <= max * max {
        return;
    }
    // trunc(|v| * max / sqrt(L)) = isqrt(floor((|v| * max)^2 / L)).
    let scale = |v: i64| -> i64 {
        let a = v.unsigned_abs() as u128 * max;
        let q = isqrt(a * a / len_sq) as i64;
        if v < 0 {
            -q
        } else {
            q
        }
    };
    ship.vx = scale(ship.vx);
    ship.vy = scale(ship.vy);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

/// Continuum's move: a square ship among square tiles.
fn move_square(ship: &mut Ship, radius: i64, bounce: i64, map: &TileMap) -> bool {
    let bx = move_axis(ship, Axis::X, radius, bounce, map);
    let by = move_axis(ship, Axis::Y, radius, bounce, map);
    bx || by
}

/// How far a ship is nudged off a wall to get over a bump in it.
const BUMP: i64 = 2;

/// Move a round ship among walls as solid as they look
/// ([`crate::walls`]). Straight walls bounce it exactly as [`move_axis`]
/// does: the move into the wall is undone, that speed is reversed, both
/// speeds lose `16 / BounceFactor`, and the move along the wall goes on.
/// Slanted walls do the same along their slant. Returns whether it bounced.
fn glide(ship: &mut Ship, r: i64, bounce: i64, map: &TileMap) -> bool {
    let f = ship.frequency;
    let free = |x, y| map.touched(x, y, r, f).is_none();
    if !free(ship.x, ship.y) {
        // Inside a wall: a door has shut, a brick was dropped, or the ship
        // is a bigger one now. A small step out if that will do, else as
        // Continuum: out the way it is flying, once clear ahead.
        let step = (1..=4).flat_map(|k| {
            [
                (0, -k),
                (0, k),
                (-k, 0),
                (k, 0),
                (-k, -k),
                (k, -k),
                (-k, k),
                (k, k),
            ]
        });
        let out = step
            .map(|(x, y)| (ship.x + x * UNITS_PER_PIXEL, ship.y + y * UNITS_PER_PIXEL))
            .find(|&(x, y)| free(x, y));
        match out {
            Some((x, y)) => (ship.x, ship.y) = (x, y),
            None => return move_square(ship, r / UNITS_PER_PIXEL, bounce, map),
        }
    }

    // The first wall on a way from here, and where the ship touches it. A
    // very fast ship looks every ship's radius, so as not to jump a thin one.
    let ahead = |from: (i64, i64), by: (i64, i64)| {
        let steps = (by.0.abs().max(by.1.abs()) / r + 1).min(1000);
        (1..=steps).find_map(|k| {
            let c = (from.0 + by.0 * k / steps, from.1 + by.1 * k / steps);
            Some((c, map.touched(c.0, c.1, r, f)?))
        })
    };
    let before = (ship.vx, ship.vy);
    let Some(((x, y), at)) = ahead((ship.x, ship.y), before) else {
        ship.x += ship.vx;
        ship.y += ship.vy;
        return false;
    };
    let mut n = facing_ship(map, (x, y), at, f);
    // Flying along the wall, and only a bump in the way: over it.
    if into(ship, n) >= 0 {
        if let Some(to) = off_wall(&free, (x, y), n) {
            (ship.x, ship.y) = to;
            return false;
        }
        n = if free(x, ship.y) && ship.vy != 0 {
            (0, -ship.vy.signum())
        } else if ship.vx != 0 {
            (-ship.vx.signum(), 0)
        } else {
            (0, -ship.vy.signum())
        };
    }
    // In a corner of straight walls Continuum looks at the x wall first.
    if n.0 == 0 {
        if let Some(at) = map.touched(x, ship.y, r, f) {
            let side = facing_ship(map, (x, ship.y), at, f);
            if side.1 == 0 && into(ship, side) < 0 {
                n = side;
            }
        }
    }
    let along = bounce_off(ship, n, bounce);
    let Some((c, at)) = ahead((ship.x, ship.y), along) else {
        ship.x += along.0;
        ship.y += along.1;
        return true;
    };
    if let Some(to) = off_wall(&free, c, n) {
        (ship.x, ship.y) = to;
        return true;
    }
    // A second wall in a corner.
    let second = facing_ship(map, c, at, f);
    if into(ship, second) < 0 {
        bounce_off(ship, second, bounce);
        if into(ship, n) < 0 {
            // Into the first one again: in a notch, back the way it came.
            let slower = |v: i64| -v * 16 / bounce;
            (ship.vx, ship.vy) = (slower(before.0), slower(before.1));
        }
    }
    true
}

/// Below 0 if the ship flies towards a wall facing `n`.
fn into(ship: &Ship, n: Facing) -> i64 {
    ship.vx * n.0 + ship.vy * n.1
}

/// Turn the ship's speed round on a wall facing `n`, with the loss. Returns
/// the part of this tick's move that goes along the wall.
fn bounce_off(ship: &mut Ship, n: Facing, bounce: i64) -> (i64, i64) {
    let slower = |v: i64| v * 16 / bounce;
    if n.0 == 0 {
        // (Continuum moves along x before y loses speed.)
        let along = (ship.vx, 0);
        (ship.vx, ship.vy) = (slower(ship.vx), slower(-ship.vy));
        return along;
    }
    if n.1 == 0 {
        (ship.vx, ship.vy) = (slower(-ship.vx), slower(ship.vy));
        return (0, ship.vy);
    }
    let v = crate::walls::mirror((ship.vx, ship.vy), n);
    (ship.vx, ship.vy) = (slower(v.0), slower(v.1));
    let len = n.0 * n.0 + n.1 * n.1;
    let out = into(ship, n);
    (ship.vx - out * n.0 / len, ship.vy - out * n.1 / len)
}

/// `(x, y)`, or the nearest free place up to [`BUMP`] pixels off the wall.
fn off_wall(free: &impl Fn(i64, i64) -> bool, (x, y): (i64, i64), n: Facing) -> Option<(i64, i64)> {
    let len = isqrt((n.0 * n.0 + n.1 * n.1) as u128) as i64;
    const STEP: i64 = UNITS_PER_PIXEL / 4;
    (0..=BUMP * UNITS_PER_PIXEL / STEP)
        .map(|k| (x + n.0 * k * STEP / len, y + n.1 * k * STEP / len))
        .find(|&(x, y)| free(x, y))
}

/// How the wall faces that a ship at `c` touches at the wall pixel `at`.
fn facing_ship(map: &TileMap, c: (i64, i64), at: (i64, i64), frequency: u16) -> Facing {
    let far = |c: i64, p: i64| c - crate::walls::nearest(c, p, p);
    let (dx, dy) = (far(c.0, at.0), far(c.1, at.1));
    let (first, second) = if dx.abs() > dy.abs() {
        ((dx.signum(), 0), (0, dy.signum()))
    } else {
        ((0, dy.signum()), (dx.signum(), 0))
    };
    let wall = |x, y| map.is_wall_pixel(x, y, frequency);
    [first, second]
        .into_iter()
        .filter(|s| *s != (0, 0))
        .find_map(|s| crate::walls::facing(wall, at.0, at.1, s))
        .unwrap_or(if first == (0, 0) { (0, -1) } else { first })
}

/// Move along one axis. If the leading edge of the ship lands in a solid
/// tile, the move is undone, velocity on this axis is reversed, and both
/// components are multiplied by `16 / BounceFactor` (truncating). Returns
/// whether it bounced.
fn move_axis(ship: &mut Ship, axis: Axis, radius: i64, bounce: i64, map: &TileMap) -> bool {
    let (pos, vel, other) = match axis {
        Axis::X => (ship.x, ship.vx, ship.y),
        Axis::Y => (ship.y, ship.vy, ship.x),
    };
    let new_pos = pos + vel;
    let r = radius * UNITS_PER_PIXEL;

    // Leading edge (a stationary ship checks its positive side).
    let edge = if vel >= 0 { new_pos + r } else { new_pos - r };
    // Negative coordinates are outside the map (and so solid).
    let check = if edge < 0 { -1 } else { edge / UNITS_PER_TILE };

    // Tiles spanned on the other axis. Truncating division, as the
    // reference does; a negative start can only mean the map edge.
    let first = (other - r) / UNITS_PER_TILE;
    let last = (other + r) / UNITS_PER_TILE;

    let f = ship.frequency;
    let collided = (first..=last).any(|t| match axis {
        Axis::X => map.is_solid_for(check, t, f),
        Axis::Y => map.is_solid_for(t, check, f),
    });

    let (v_axis, v_other) = match axis {
        Axis::X => (&mut ship.vx, &mut ship.vy),
        Axis::Y => (&mut ship.vy, &mut ship.vx),
    };
    if collided {
        *v_axis = (-*v_axis * 16) / bounce;
        *v_other = (*v_other * 16) / bounce;
    } else {
        match axis {
            Axis::X => ship.x = new_pos,
            Axis::Y => ship.y = new_pos,
        }
    }
    collided
}

#[cfg(test)]
mod tests {
    use super::*;

    const CENTER: i64 = 512 * 16; // middle of the map, in pixels
    const PX: i64 = UNITS_PER_PIXEL;

    /// Settings for tests: SVS Warbird.
    fn settings() -> ShipSettings {
        ShipSettings::svs(crate::settings::ShipKind::Warbird) // rotation 210, thrust 16, speed 2010
    }

    fn no_loss() -> ArenaSettings {
        ArenaSettings {
            bounce_factor: 16,
            ..ArenaSettings::svs()
        }
    }

    fn run(ship: &mut Ship, input: Input, ticks: u32, s: &ShipSettings, map: &TileMap) {
        for _ in 0..ticks {
            step(ship, input, s, &no_loss(), map);
        }
    }

    const FWD: Input = Input {
        forward: true,
        ..Input::NONE
    };
    const NONE: Input = Input::NONE;

    #[test]
    fn thrust_changes_velocity_then_ship_moves_next_tick() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        run(&mut ship, FWD, 1, &s, &map);
        assert_eq!((ship.vx, ship.vy), (0, -16)); // facing up, thrust 16
        assert_eq!(ship.y, CENTER * PX); // not moved yet
        run(&mut ship, NONE, 1, &s, &map);
        assert_eq!(ship.y, CENTER * PX - 16); // 16/1000 px
    }

    #[test]
    fn velocity_unit_is_pixels_per_ten_seconds() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        ship.vx = 1000; // 1000 px / 10 s = 100 px / s
        run(&mut ship, NONE, 100, &s, &map);
        assert_eq!(ship.x, (CENTER + 100) * PX); // exact
    }

    #[test]
    fn thrust_accumulates_until_speed_cap() {
        let s = settings(); // thrust 16, speed 2010
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        run(&mut ship, FWD, 100, &s, &map);
        assert_eq!((ship.vx, ship.vy), (0, -1600));
        // Moved with 0, 16, 32, ..., 1584: 16 * 4950 = 79_200 = 79.2 px.
        assert_eq!(ship.y, CENTER * PX - 79_200);
        run(&mut ship, FWD, 100, &s, &map);
        assert_eq!((ship.vx, ship.vy), (0, -2010));
    }

    #[test]
    fn diagonal_thrust_truncates_each_axis() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        ship.rotation = 5000; // direction 5 = 45 degrees (up-right)
        run(&mut ship, FWD, 1, &s, &map);
        assert_eq!((ship.vx, ship.vy), (11, -11)); // trunc(16 * 0.7071)
    }

    #[test]
    fn speed_cap_limits_vector_length_not_each_axis() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        ship.rotation = 5000;
        run(&mut ship, FWD, 1000, &s, &map);
        let len_sq = ship.vx * ship.vx + ship.vy * ship.vy;
        assert!(len_sq <= 2010 * 2010 && len_sq > 2008 * 2008, "{ship:?}");
        // Each axis is ~1421, well under 2010.
        assert!((1415..=1422).contains(&ship.vx), "{ship:?}");
        assert_eq!(ship.vy, -ship.vx);
    }

    #[test]
    fn speed_cap_exact_values() {
        let mut ship = Ship::spawn(&settings(), CENTER, CENTER);
        ship.vx = 3000;
        ship.vy = 4000; // length 5000
        cap_speed(&mut ship, 2000);
        assert_eq!((ship.vx, ship.vy), (1200, 1600));
        ship.vx = -1;
        ship.vy = 2000; // just over: (-1 * 2000 / 2000.00025) truncates to 0
        cap_speed(&mut ship, 2000);
        assert_eq!((ship.vx, ship.vy), (0, 1999));
    }

    #[test]
    fn backward_thrust_and_both_cancel() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        let back = Input {
            backward: true,
            ..NONE
        };
        run(&mut ship, back, 10, &s, &map);
        assert_eq!((ship.vx, ship.vy), (0, 160));
        let both = Input {
            forward: true,
            backward: true,
            ..NONE
        };
        run(&mut ship, both, 10, &s, &map);
        assert_eq!((ship.vx, ship.vy), (0, 160));
    }

    #[test]
    fn rotation_400_is_one_turn_per_second() {
        let mut s = settings();
        s.initial_rotation = 400;
        s.maximum_rotation = 400;
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        let right = Input {
            right: true,
            ..NONE
        };
        run(&mut ship, right, 25, &s, &map);
        assert_eq!(ship.direction(), 10); // quarter turn: facing right
        run(&mut ship, right, 75, &s, &map);
        assert_eq!(ship.rotation, 0); // full turn
    }

    #[test]
    fn rotation_left_wraps_around() {
        let mut s = settings();
        s.initial_rotation = 200; // half a turn per second
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        let left = Input { left: true, ..NONE };
        run(&mut ship, left, 1, &s, &map);
        assert_eq!(ship.rotation, 39_800);
        assert_eq!(ship.direction(), 39);
        run(&mut ship, left, 49, &s, &map);
        assert_eq!(ship.direction(), 30); // quarter turn left: facing left
        let both = Input {
            left: true,
            right: true,
            ..NONE
        };
        run(&mut ship, both, 10, &s, &map);
        assert_eq!(ship.direction(), 30);
    }

    #[test]
    fn thrust_uses_direction_after_this_ticks_rotation() {
        let mut s = settings();
        s.initial_rotation = 1000; // one direction step per tick
        s.maximum_rotation = 1000;
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        let fwd_right = Input {
            forward: true,
            right: true,
            ..NONE
        };
        run(&mut ship, fwd_right, 1, &s, &map);
        assert_eq!(ship.direction(), 1);
        // 9 degrees: trunc(16 * sin 9°) = 2, trunc(-16 * cos 9°) = -15.
        assert_eq!((ship.vx, ship.vy), (2, -15));
    }

    /// A vertical wall of tiles at tile column `col`.
    fn wall_column(col: i64) -> TileMap {
        let mut map = TileMap::empty();
        for y in 0..1024 {
            map.set(col, y, 1);
        }
        map
    }

    /// Ticks until the ship's x velocity turns negative.
    fn ticks_until_bounce(
        ship: &mut Ship,
        s: &ShipSettings,
        arena: &ArenaSettings,
        map: &TileMap,
    ) -> u32 {
        let mut ticks = 0;
        while ship.vx > 0 {
            step(ship, NONE, s, arena, map);
            ticks += 1;
            assert!(ticks < 1000);
        }
        ticks
    }

    #[test]
    fn wall_bounce_reverses_velocity() {
        let s = settings();
        let map = wall_column(520); // wall starts at pixel 8320
        let mut ship = Ship::spawn(&s, 8300, CENTER);
        ship.vx = 1000;
        ship.vy = 300;
        // Right edge 8314 px; leading edge enters the wall after 6 px = 6 ticks.
        assert_eq!(ticks_until_bounce(&mut ship, &s, &no_loss(), &map), 6);
        assert_eq!((ship.vx, ship.vy), (-1000, 300)); // BounceFactor 16: no loss
        assert_eq!(ship.x, 8305 * PX); // the 6th move was undone
    }

    #[test]
    fn bounce_factor_scales_both_axes() {
        let s = settings();
        let map = wall_column(520);
        let mut ship = Ship::spawn(&s, 8300, CENTER);
        ship.vx = 1000;
        ship.vy = 400;
        let arena = ArenaSettings {
            bounce_factor: 32,
            ..ArenaSettings::svs()
        };
        ticks_until_bounce(&mut ship, &s, &arena, &map);
        assert_eq!((ship.vx, ship.vy), (-500, 200));
    }

    #[test]
    fn svs_bounce_factor_22_truncates() {
        let s = settings();
        let map = wall_column(520);
        let mut ship = Ship::spawn(&s, 8300, CENTER);
        ship.vx = 1000;
        ship.vy = -300;
        ticks_until_bounce(&mut ship, &s, &ArenaSettings::svs(), &map);
        // -16000/22 = -727.27 -> -727; -4800/22 = -218.18 -> -218.
        assert_eq!((ship.vx, ship.vy), (-727, -218));
    }

    #[test]
    fn bounce_factor_zero_means_sixteen() {
        let s = settings();
        let map = wall_column(520);
        let mut ship = Ship::spawn(&s, 8300, CENTER);
        ship.vx = 1000;
        ticks_until_bounce(
            &mut ship,
            &s,
            &ArenaSettings {
                bounce_factor: 0,
                ..ArenaSettings::svs()
            },
            &map,
        );
        assert_eq!(ship.vx, -1000);
    }

    #[test]
    fn map_edge_is_a_wall() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, 20, CENTER);
        ship.vx = -1000;
        run(&mut ship, NONE, 10, &s, &map);
        assert!(ship.vx > 0);
        assert!(ship.x - 14 * PX >= 0);
    }

    #[test]
    fn radius_setting_changes_contact_point() {
        let mut s = settings();
        s.radius = 6;
        let map = wall_column(520);
        let mut ship = Ship::spawn(&s, 8300, CENTER);
        ship.vx = 1000;
        // Edge at 8306 px reaches 8320 after 14 ticks.
        assert_eq!(ticks_until_bounce(&mut ship, &s, &no_loss(), &map), 14);
    }

    /// Small deterministic pseudo-random generator (no dependencies).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }
    }

    /// A box room with some pillars, used by the long-run tests.
    fn arena_map() -> TileMap {
        let mut map = TileMap::empty();
        for i in 480..=544 {
            map.set(i, 480, 1);
            map.set(i, 544, 1);
            map.set(480, i, 1);
            map.set(544, i, 1);
        }
        for (x, y) in [(500, 500), (520, 510), (530, 530), (505, 535), (512, 512)] {
            map.set(x, y, 1);
            map.set(x + 1, y, 1);
        }
        map
    }

    fn random_flight(seed: u64, ticks: u32) -> Vec<Ship> {
        let s = settings();
        let arena = ArenaSettings::svs();
        let map = arena_map();
        let mut rng = Lcg(seed);
        let mut ship = Ship::spawn(&s, 490 * 16, 490 * 16);
        let mut input = NONE;
        let mut trail = Vec::new();
        for t in 0..ticks {
            if t % 20 == 0 {
                let r = rng.next();
                input = Input {
                    forward: r & 1 != 0,
                    backward: r & 6 == 6,
                    left: r & 8 != 0,
                    right: r & 16 != 0,
                    ..Input::NONE
                };
            }
            step(&mut ship, input, &s, &arena, &map);
            trail.push(ship);
        }
        trail
    }

    #[test]
    fn ship_never_overlaps_a_wall() {
        let map = arena_map();
        let r = 14 * PX;
        for seed in 1..=5 {
            for ship in random_flight(seed, 6000) {
                for ty in (ship.y - r) / UNITS_PER_TILE..=(ship.y + r) / UNITS_PER_TILE {
                    for tx in (ship.x - r) / UNITS_PER_TILE..=(ship.x + r) / UNITS_PER_TILE {
                        assert!(
                            !map.is_solid(tx, ty),
                            "seed {seed}: {ship:?} overlaps ({tx},{ty})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn simulation_is_deterministic() {
        assert_eq!(random_flight(42, 3000), random_flight(42, 3000));
        assert_ne!(random_flight(42, 3000), random_flight(43, 3000));
    }

    // ---- Energy, afterburner, engine shutdown (Milestone 4 phase 1) ----

    fn ab(forward: bool) -> Input {
        Input {
            forward,
            afterburner: true,
            ..NONE
        }
    }

    #[test]
    fn spawn_has_full_initial_energy() {
        let s = settings();
        let ship = Ship::spawn(&s, CENTER, CENTER);
        assert_eq!((ship.energy, ship.max_energy), (1_000_000, 1_000_000));
        assert_eq!((ship.energy_points(), ship.recharge), (1000, 400));
        assert!(ship.is_max_energy());
    }

    #[test]
    fn initial_values_above_maximum_are_capped_at_spawn() {
        // Real files do this (e.g. a Javelin with InitialSpeed 3700 and
        // MaximumSpeed 3550); both references cap at spawn.
        let s = ShipSettings {
            initial_speed: 3700,
            maximum_speed: 3550,
            initial_energy: 2000,
            maximum_energy: 1500,
            initial_recharge: 900,
            maximum_recharge: 800,
            initial_rotation: 300,
            maximum_rotation: 250,
            initial_thrust: 30,
            maximum_thrust: 20,
            ..settings()
        };
        let ship = Ship::spawn(&s, CENTER, CENTER);
        assert_eq!(
            (ship.speed, ship.rotation_rate, ship.thrust),
            (3550, 250, 20)
        );
        assert_eq!(
            (ship.max_energy, ship.energy, ship.recharge),
            (1_500_000, 1_500_000, 800)
        );
    }

    #[test]
    fn recharge_is_energy_per_ten_seconds() {
        let s = settings(); // InitialRecharge 400
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        ship.energy = 0;
        run(&mut ship, NONE, 1, &s, &map);
        assert_eq!(ship.energy, 400);
        // 10 s = 1000 ticks gives back 400 points.
        run(&mut ship, NONE, 999, &s, &map);
        assert_eq!(ship.energy_points(), 400);
        // Never above the ship's maximum.
        run(&mut ship, NONE, 5000, &s, &map);
        assert_eq!(ship.energy, ship.max_energy);
    }

    #[test]
    fn sniper_super_restores_exact_energy_without_resetting_repellers() {
        let cfg = crate::cfg::Cfg::parse(include_str!("../../../assets/ships/sniper.conf"));
        let settings = ShipSettings::from_cfg(&cfg, crate::settings::ShipKind::Warbird).unwrap();
        let mut ship = Ship::spawn(&settings, 100, 100);
        ship.energy = 412_345;
        ship.repels = 1;
        ship.start_sniper_super(&settings, 10);
        assert_eq!(ship.energy, ship.max_energy);
        assert_eq!(ship.repels, 1);
        ship.energy = 2_000_000;
        ship.repels = 2;
        ship.super_ticks = 0;
        ship.finish_sniper_super();
        assert_eq!(ship.energy, 412_345);
        assert_eq!(ship.max_energy, 1_000_000);
        assert_eq!(ship.repels, 2);
        assert!(ship.sniper_super.is_none());
    }

    #[test]
    fn sniper_repel_suppresses_normal_speed_cap_until_expiry() {
        let s = settings();
        let mut arena = ArenaSettings::svs();
        arena.sniper_1996 = true;
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        ship.vx = 5100;
        ship.repel_effect_ticks = 2;
        ship.control(Input::NONE, &s, &arena, &map);
        assert_eq!(ship.vx, 5100);
        ship.control(Input::NONE, &s, &arena, &map);
        assert_eq!(ship.vx, i64::from(ship.speed));
    }

    #[test]
    fn afterburner_uses_maximum_thrust_and_speed() {
        let s = settings(); // thrust 16/19, speed 2010/3250
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        run(&mut ship, ab(true), 1, &s, &map);
        assert_eq!((ship.vx, ship.vy), (0, -19));
        assert!(ship.afterburner);
        // Without it the ship caps at 2010; with it, at 3250.
        let mut slow = Ship::spawn(&s, CENTER, CENTER);
        run(&mut slow, FWD, 400, &s, &map);
        assert_eq!(slow.vy, -2010);
        let mut fast = Ship::spawn(&s, CENTER, CENTER);
        fast.recharge = 2000; // keep the afterburner going
        run(&mut fast, ab(true), 400, &s, &map);
        assert_eq!(fast.vy, -3250);
        // Letting go of the afterburner caps the speed again at once.
        run(&mut fast, FWD, 1, &s, &map);
        assert_eq!(fast.vy, -2010);
    }

    #[test]
    fn afterburner_costs_energy_before_recharge() {
        let s = settings(); // AfterburnerEnergy 1200, recharge 400
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        let full = ship.energy;
        run(&mut ship, ab(true), 1, &s, &map);
        // 1200 taken, then 400 added: a net 800 per tick.
        assert_eq!(ship.energy, full - 800);
        // With recharge above the cost, it stays at full energy (zero notes
        // Continuum does this).
        ship.energy = full;
        ship.recharge = 1500;
        run(&mut ship, ab(true), 10, &s, &map);
        assert_eq!(ship.energy, full);
    }

    #[test]
    fn afterburner_needs_thrust_and_more_energy_than_its_cost() {
        let s = settings();
        let map = TileMap::empty();
        // Held alone (no forward/backward): nothing, no cost.
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        ship.energy = 500_000;
        run(&mut ship, ab(false), 1, &s, &map);
        assert!(!ship.afterburner);
        assert_eq!(ship.energy, 500_400);
        // Backward counts.
        run(
            &mut ship,
            Input {
                backward: true,
                afterburner: true,
                ..NONE
            },
            1,
            &s,
            &map,
        );
        assert!(ship.afterburner);
        assert_eq!(ship.vy, 19);
        // Energy exactly equal to the cost is not enough ("more than").
        ship.energy = 1200;
        run(&mut ship, ab(true), 1, &s, &map);
        assert!(!ship.afterburner);
        assert_eq!(ship.energy, 1600);
        ship.energy = 1201;
        run(&mut ship, ab(true), 1, &s, &map);
        assert!(ship.afterburner);
        assert_eq!(ship.energy, 401);
    }

    #[test]
    fn afterburner_runs_down_then_stops() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        let mut ticks = 0;
        while {
            run(&mut ship, ab(true), 1, &s, &map);
            ship.afterburner
        } {
            ticks += 1;
        }
        // 1 000 000 at a net -800 per tick lasts 1249 ticks (~12.5 s) until
        // energy is no longer above 1200.
        assert_eq!(ticks, 1249);
        assert!(ship.energy <= 1200 + 400);
    }

    #[test]
    fn engine_shutdown_stops_thrust_only() {
        let s = settings();
        let map = TileMap::empty();
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        ship.shut_down_engines(3);
        ship.shut_down_engines(1); // a shorter one does not cut it short
        assert_eq!(ship.shutdown_ticks, 3);
        let turn = Input { left: true, ..FWD };
        ship.energy = 0;
        run(&mut ship, turn, 2, &s, &map);
        // No thrust, but turning and recharge carry on.
        assert_eq!((ship.vx, ship.vy), (0, 0));
        assert_eq!(ship.rotation, 40_000 - 420);
        assert_eq!(ship.energy, 800);
        // The timer counts down before thrust, so the 3rd tick thrusts.
        run(&mut ship, FWD, 1, &s, &map);
        assert_ne!((ship.vx, ship.vy), (0, 0));
        assert_eq!(ship.shutdown_ticks, 0);
    }

    #[test]
    fn safe_zone_is_the_tile_under_the_centre() {
        let s = settings();
        let mut map = TileMap::empty();
        map.set(CENTER / 16, CENTER / 16, TILE_SAFE);
        let mut ship = Ship::spawn(&s, CENTER, CENTER);
        run(&mut ship, NONE, 1, &s, &map);
        assert!(ship.safe);
        ship.x += 16 * PX;
        run(&mut ship, NONE, 1, &s, &map);
        assert!(!ship.safe);
    }

    #[test]
    fn bounced_flag_marks_the_bounce_tick_only() {
        let s = settings();
        let map = wall_column(520);
        let mut ship = Ship::spawn(&s, 8300, CENTER);
        ship.vx = 1000;
        let mut flags = Vec::new();
        for _ in 0..16 {
            let before = ship.vx;
            run(&mut ship, NONE, 1, &s, &map);
            flags.push(ship.bounced);
            // Set exactly on the tick the ship turns around.
            assert_eq!(ship.bounced, before > 0 && ship.vx < 0);
        }
        assert_eq!(flags.iter().filter(|&&b| b).count(), 1);
    }

    /// An empty map with one wormhole whose centre is at pixel (8200, 8200).
    fn wormhole_map() -> TileMap {
        let mut map = TileMap::empty();
        map.objects.push(crate::map::MapObject {
            x: 510,
            y: 510,
            id: TILE_WORMHOLE,
        });
        map
    }

    #[test]
    fn wormhole_pulls_with_the_original_formula() {
        // SVS Warbird: Gravity 1500. 100 px to the right of the centre:
        // d = 100^2 + 1 = 10001, pull = 1500 x 1000 / 10001 = 149.
        let s = settings();
        assert_eq!(s.weapons.gravity, 1500);
        let map = wormhole_map();
        let mut ship = Ship::spawn(&s, 8300, 8200);
        ship.control(NONE, &s, &no_loss(), &map);
        assert_eq!((ship.vx, ship.vy), (-149, 0));
        // Diagonal: 60 px right and 80 px down (100 px away): the same pull,
        // split 3:4 exactly.
        let mut ship = Ship::spawn(&s, 8260, 8280);
        ship.control(NONE, &s, &no_loss(), &map);
        assert_eq!((ship.vx, ship.vy), (-89, -119));
        // Out of reach (d >= 1 500 000, about 1225 px): nothing.
        let mut ship = Ship::spawn(&s, 8200 + 1225, 8200);
        ship.control(NONE, &s, &no_loss(), &map);
        assert_eq!((ship.vx, ship.vy), (0, 0));
        // Negative gravity pushes away.
        let mut away = s;
        away.weapons.gravity = -1500;
        let mut ship = Ship::spawn(&away, 8300, 8200);
        ship.control(NONE, &away, &no_loss(), &map);
        assert_eq!((ship.vx, ship.vy), (149, 0));
    }

    #[test]
    fn gravity_top_speed_is_extra_speed_while_pulled() {
        let s = settings();
        let map = wormhole_map();
        // At top speed (2010) heading straight for the wormhole: the pull
        // may take it GravityTopSpeed (100) faster, no more.
        let mut ship = Ship::spawn(&s, 8200 + 400, 8200);
        ship.vx = -(s.initial_speed as i64);
        for _ in 0..50 {
            ship.control(NONE, &s, &no_loss(), &map);
        }
        assert_eq!(ship.vx, -(s.initial_speed as i64 + 100));
        // Far from any wormhole the normal cap applies.
        let mut ship = Ship::spawn(&s, 1000, 1000);
        ship.vx = -(s.initial_speed as i64);
        ship.control(FWD, &s, &no_loss(), &map);
        assert!(ship.vx * ship.vx + ship.vy * ship.vy <= (s.initial_speed as i64).pow(2));
    }

    #[test]
    fn going_through_a_wormhole_keeps_a_fifth_of_the_energy() {
        let s = settings();
        let mut ship = Ship::spawn(&s, 8200, 8200);
        assert!(ship.in_wormhole(&{
            let mut m = wormhole_map();
            m.set(512, 512, TILE_WORMHOLE);
            m
        }));
        ship.energy = 1_000_000;
        ship.vx = 500;
        ship.wormhole_cost();
        assert_eq!((ship.energy, ship.vx, ship.vy), (200_000, 0, 0));
        ship.energy = 0;
        ship.wormhole_cost();
        assert_eq!(ship.energy, ENERGY_UNITS); // at least 1 point
    }
}
