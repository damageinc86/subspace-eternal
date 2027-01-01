//! A player in a ship: entering, dying, exploding and coming back.
//!
//! Follows `nullspace-rs` (`player_simulation::integrate_player`,
//! `ShipController::tick` and `apply_damage`):
//!
//! - When energy reaches 0 the ship dies: the enter delay is set to
//!   `Kill:EnterDelay` + 72 ticks (72 = the explosion), and the explosion
//!   plays for 72 ticks.
//! - Each tick the enter delay counts down by one. While it is at least
//!   `EnterDelay` (the explosion), the wreck keeps drifting with its last
//!   velocity but cannot be controlled or recharge. Once it drops below
//!   `EnterDelay` the ship leaves the map and stops.
//! - When it reaches 0 the ship comes back the next tick at a new start
//!   position ([`crate::spawn`]) with its starting values and full energy,
//!   and flashes for 54 ticks.
//! - Entering the game and changing ship work the same way: the ship
//!   appears at a start position on the next tick.
//!
//! With `EnterDelay` 0 (or negative) the reference never takes the ship off
//! the map, so it carries on at 0 energy and recharges; no real zone file
//! seen so far uses that (range 100-700).

use crate::map::TileMap;
use crate::settings::{ArenaSettings, ShipKind, ShipSettings};
use crate::ship::{flags, Input, Ship};
use crate::spawn::spawn_tile;
use crate::UNITS_PER_TILE;

/// Length of the ship explosion, in ticks.
pub const EXPLOSION_TICKS: u32 = 72;

/// How long a ship flashes after appearing, in ticks.
pub const FLASH_TICKS: u32 = 54;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    /// Player number in the arena (index in [`crate::world::World::players`]).
    pub id: u16,
    pub kind: ShipKind,
    /// Team number.
    pub frequency: u16,
    pub ship: Ship,
    /// Whether the ship is on the map (false before it first appears and
    /// while waiting to come back after a death).
    pub in_game: bool,
    /// Ticks until the ship may come back; above 0 means dead.
    pub enter_delay: u32,
    /// Ticks of explosion left to show.
    pub explosion_ticks: u32,
    /// Ticks of the "just appeared" flash left to show.
    pub flash_ticks: u32,
    flash_pending: bool,
    /// Ticks until another "too many mines"-type message may be shown.
    pub notice_cooldown: u32,
    /// Ticks until this player may touch flags (`EnterGameFlaggingDelay`).
    pub flagging_delay: u32,
    /// Points (score): kills, flag games and rewards.
    pub points: i64,
    /// The part of `points` that came from kills.
    pub kill_points: i64,
    /// Kills made, and deaths.
    pub wins: u32,
    pub losses: u32,
    /// Left the arena: the slot keeps its id (so no other player's id
    /// changes) but the player takes no part in the game until the slot is
    /// reused by [`crate::world::World::add_player`].
    pub left: bool,
    /// The carrier this player rides on as a turret (`crate::attach`).
    pub attached_to: Option<u16>,
    /// Watching, not playing (the Spectate key); stays out of play.
    pub spectating: bool,
    /// Consecutive safe-zone ticks, local Sniper rules only.
    pub sniper_safe_ticks: u32,
    pub sniper_safe_expired: bool,
    /// Flown on another computer (LAN play), and the rest of his slide to
    /// where he really is (`crate::remote`). None: flown here.
    pub remote: Option<crate::remote::Slide>,
    /// Nothing was heard of this remote player's ship for a while: it is
    /// nowhere to be seen (not [`Player::in_game`]), but plays on.
    pub unheard: bool,
    /// Counts new ships taken (also of the same kind) and team changes, so
    /// that other computers notice every one.
    pub entries: u8,
    /// This stay's own number: whoever takes the slot of one who left has
    /// another ([`crate::world::World::add_player`]).
    pub stay: u32,
    /// His bounty when he last died.
    pub bounty_at_death: u16,
    /// Flags he carried then.
    pub flags_at_death: u16,
}

/// What a score reset sets back to nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub points: i64,
    pub kill_points: i64,
    pub wins: u32,
    pub losses: u32,
}

impl Player {
    /// A player about to enter in ship `kind`; the ship appears on the
    /// first tick.
    pub fn new(kind: ShipKind, frequency: u16, settings: &ShipSettings) -> Self {
        let mut ship = Ship::spawn(settings, 512 * 16, 512 * 16);
        ship.frequency = frequency;
        Self {
            id: 0,
            kind,
            frequency,
            ship,
            in_game: false,
            enter_delay: 0,
            explosion_ticks: 0,
            flash_ticks: 0,
            flash_pending: false,
            notice_cooldown: 0,
            flagging_delay: 0,
            points: 0,
            kill_points: 0,
            wins: 0,
            losses: 0,
            left: false,
            attached_to: None,
            spectating: false,
            sniper_safe_ticks: 0,
            sniper_safe_expired: false,
            remote: None,
            unheard: false,
            entries: 0,
            stay: 0,
            bounty_at_death: 0,
            flags_at_death: 0,
        }
    }

    pub fn score(&self) -> Score {
        Score {
            points: self.points,
            kill_points: self.kill_points,
            wins: self.wins,
            losses: self.losses,
        }
    }

    pub fn set_score(&mut self, s: Score) {
        (self.points, self.kill_points) = (s.points, s.kill_points);
        (self.wins, self.losses) = (s.wins, s.losses);
    }

    /// Whether the ship is dead (exploding or waiting to come back).
    pub fn is_dead(&self) -> bool {
        self.enter_delay > 0
    }

    /// Change ship: the new ship appears at a start position on the next
    /// tick, with its starting values.
    pub fn change_ship(&mut self, kind: ShipKind) {
        self.entries = self.entries.wrapping_add(1);
        self.kind = kind;
        self.in_game = false;
        self.enter_delay = 0;
        self.explosion_ticks = 0;
    }

    /// Take `amount` damage in 1/1000 energy points. Returns true if this
    /// killed the ship. No effect in a safe zone or while already dead.
    /// (Self-damage, bounty and prize-loss rules come with weapons.)
    pub fn damage(&mut self, amount: u32, arena: &ArenaSettings) -> bool {
        if self.is_dead() || !self.in_game || self.ship.energy == 0 || self.ship.safe {
            return false;
        }
        self.ship.energy = self.ship.energy.saturating_sub(amount);
        if self.ship.energy == 0 {
            self.kill(arena);
            true
        } else {
            false
        }
    }

    /// The ship dies now.
    pub fn kill(&mut self, arena: &ArenaSettings) {
        self.ship.energy = 0;
        self.ship.afterburner = false;
        // 16-bit, as in the reference.
        self.enter_delay = (arena.enter_delay as u16).wrapping_add(EXPLOSION_TICKS as u16) as u32;
        self.explosion_ticks = EXPLOSION_TICKS;
    }

    /// Advance one tick on its own (no weapons): [`Player::move_tick`]
    /// then [`Player::control_tick`]. `tick` is the game clock (it seeds
    /// the start position and start-up prizes) and `player_count` the
    /// number of players in the arena.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        input: Input,
        settings: &ShipSettings,
        arena: &ArenaSettings,
        map: &TileMap,
        tick: u32,
        player_count: u32,
    ) {
        self.move_tick(settings, arena, map);
        self.control_tick(input, settings, arena, map, tick, player_count);
    }

    /// First half of a tick (`integrate_player`): timers, the enter delay
    /// and the move.
    pub fn move_tick(&mut self, settings: &ShipSettings, arena: &ArenaSettings, map: &TileMap) {
        if self.left {
            return;
        }
        let delay = arena.enter_delay;
        self.ship.tick_cooldowns();
        self.notice_cooldown = self.notice_cooldown.saturating_sub(1);
        if self.flash_pending {
            self.flash_pending = false;
            self.flash_ticks = FLASH_TICKS;
        }
        self.flash_ticks = self.flash_ticks.saturating_sub(1);
        self.explosion_ticks = self.explosion_ticks.saturating_sub(1);
        if self.enter_delay > 0 {
            self.enter_delay -= 1;
            if delay > 0 && self.enter_delay < delay as u32 {
                self.in_game = false;
            }
        }
        if self.in_game {
            self.ship.integrate(settings, arena, map);
            if let Some(slide) = &mut self.remote {
                let (x, y) = slide.step();
                self.ship.x += x;
                self.ship.y += y;
            }
        }
    }

    /// Second half of a tick (`ShipController::tick`): come back after a
    /// death, or run the ship's controls. Returns true if the ship was
    /// controlled this tick (so it may fire).
    #[allow(clippy::too_many_arguments)]
    pub fn control_tick(
        &mut self,
        input: Input,
        settings: &ShipSettings,
        arena: &ArenaSettings,
        map: &TileMap,
        tick: u32,
        player_count: u32,
    ) -> bool {
        if self.left || self.remote.is_some() {
            return false;
        }
        let delay = arena.enter_delay;
        if self.enter_delay > 0 && delay > 0 {
            if self.enter_delay < delay as u32 {
                self.ship.vx = 0;
                self.ship.vy = 0;
            }
            return false;
        }
        if !self.in_game {
            if self.spectating {
                return false;
            }
            let radius = settings.radius_pixels();
            let (tx, ty) = spawn_tile(
                arena,
                map,
                radius,
                self.frequency,
                player_count,
                tick as i32,
            );
            self.ship.x = tx * UNITS_PER_TILE;
            self.ship.y = ty * UNITS_PER_TILE;
            self.ship.vx = 0;
            self.ship.vy = 0;
            self.reset_ship(settings, arena, tick);
            self.ship.safe = false;
            self.in_game = true;
            self.flash_pending = true;
            return false;
        }
        self.ship.control(input, settings, arena, map);
        if self.ship.status & flags::FLASH != 0 {
            self.ship.status &= !flags::FLASH;
            self.flash_pending = true;
        }
        true
    }

    /// Starting values, the start-up prizes (`InitialBounty`), full energy.
    pub fn reset_ship(&mut self, settings: &ShipSettings, arena: &ArenaSettings, tick: u32) {
        self.sniper_safe_ticks = 0;
        self.sniper_safe_expired = false;
        self.ship.reset(settings);
        self.ship.frequency = self.frequency;
        let bounty = settings.weapons.initial_bounty;
        if arena.weapons.prize_weights.iter().any(|&w| w > 0) {
            crate::prize::apply_random_prizes(settings, arena, &mut self.ship, tick, bounty as i32);
        }
        self.ship.energy = self.ship.max_energy;
        self.ship.bounty = bounty;
    }

    /// Show the arrival flash (after a warp).
    pub fn flash(&mut self) {
        self.flash_pending = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svs_map() -> TileMap {
        TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap()
    }

    #[test]
    fn enters_on_first_tick_with_full_energy() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let map = svs_map();
        let mut p = Player::new(ShipKind::Warbird, 0, &s);
        assert!(!p.in_game);
        p.tick(Input::default(), &s, &arena, &map, 1, 1);
        assert!(p.in_game && !p.is_dead());
        assert_eq!((p.ship.energy, p.ship.max_energy), (1_000_000, 1_000_000));
        // The start tile is clear of walls.
        let (tx, ty) = (p.ship.x / UNITS_PER_TILE, p.ship.y / UNITS_PER_TILE);
        assert!(crate::spawn::can_fit(&map, tx as u16, ty as u16, 14));
        // Flashes for 54 ticks from the next tick.
        p.tick(Input::default(), &s, &arena, &map, 2, 1);
        assert_eq!(p.flash_ticks, FLASH_TICKS - 1);
    }

    #[test]
    fn death_explosion_wait_and_respawn_timing() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs(); // EnterDelay 200
        let map = TileMap::empty();
        let mut p = Player::new(ShipKind::Warbird, 0, &s);
        let mut t = 0;
        let mut tick = |p: &mut Player, input| {
            t += 1;
            p.tick(input, &s, &arena, &map, t, 1);
        };
        tick(&mut p, Input::default());
        p.ship.vx = 1000; // drifting right at 1 px per tick
        p.ship.energy = 500_000;
        assert!(!p.damage(400_000, &arena));
        assert_eq!(p.ship.energy, 100_000);
        assert!(p.damage(400_000, &arena)); // more than is left: dies
        assert!(p.is_dead());
        assert_eq!((p.enter_delay, p.explosion_ticks), (272, 72));
        assert!(!p.damage(1, &arena)); // can't die twice

        // The wreck drifts during the 72-tick explosion; controls and
        // recharge do nothing.
        let x0 = p.ship.x;
        let fwd = Input {
            forward: true,
            left: true,
            ..Input::default()
        };
        for i in 1..=72 {
            tick(&mut p, fwd);
            assert!(p.in_game, "tick {i}");
            assert_eq!(p.ship.x, x0 + 1000 * i);
            assert_eq!((p.ship.energy, p.ship.rotation, p.ship.vy), (0, 0, 0));
        }
        assert_eq!((p.enter_delay, p.explosion_ticks), (200, 0));
        // Then off the map and stopped...
        for _ in 0..199 {
            tick(&mut p, fwd);
            assert!(!p.in_game);
            assert_eq!((p.ship.vx, p.ship.vy), (0, 0));
        }
        // ...and back EnterDelay + 72 ticks after dying, at a start
        // position, as new.
        tick(&mut p, fwd);
        assert!(p.in_game && !p.is_dead());
        assert_eq!(p.ship.energy, p.ship.max_energy);
        assert_eq!(p.ship.x % UNITS_PER_TILE, 0);
        // And controllable after that.
        tick(&mut p, fwd);
        assert_ne!((p.ship.vx, p.ship.vy), (0, 0));
    }

    #[test]
    fn no_damage_in_safe_zone() {
        let s = ShipSettings::svs(ShipKind::Warbird);
        let arena = ArenaSettings::svs();
        let mut map = TileMap::empty();
        let mut p = Player::new(ShipKind::Warbird, 0, &s);
        p.tick(Input::default(), &s, &arena, &map, 1, 1);
        let (tx, ty) = (p.ship.x / UNITS_PER_TILE, p.ship.y / UNITS_PER_TILE);
        map.set(tx, ty, crate::ship::TILE_SAFE);
        p.tick(Input::default(), &s, &arena, &map, 2, 1);
        assert!(p.ship.safe);
        assert!(!p.damage(5_000_000, &arena));
        assert_eq!(p.ship.energy, p.ship.max_energy);
        // Leaving the safe tile makes the ship vulnerable again.
        map.set(tx, ty, 0);
        p.tick(Input::default(), &s, &arena, &map, 3, 1);
        assert!(!p.ship.safe);
        assert!(p.damage(5_000_000, &arena));
    }

    #[test]
    fn ship_change_respawns_as_the_new_ship() {
        let w = ShipSettings::svs(ShipKind::Warbird);
        let sh = ShipSettings::svs(ShipKind::Shark);
        let arena = ArenaSettings::svs();
        let map = svs_map();
        let mut p = Player::new(ShipKind::Warbird, 0, &w);
        p.tick(Input::default(), &w, &arena, &map, 1, 1);
        p.ship.energy = 10;
        p.change_ship(ShipKind::Shark);
        p.tick(Input::default(), &sh, &arena, &map, 2, 1);
        assert_eq!(p.kind, ShipKind::Shark);
        assert!(p.in_game);
        assert_eq!(p.ship.energy, 1_000_000);
        assert_eq!(p.ship.rotation_rate, sh.initial_rotation);
    }
}
