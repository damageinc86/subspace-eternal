//! An arena: the map, its settings, the players and their weapons, stepped
//! one tick at a time.
//!
//! Firing and damage rules from plushmonkey's nullspace (C++, MIT licence,
//! `ShipController.cpp`; see `THIRD_PARTY_NOTICES.md`), written for
//! Subspace Eternal on 2026-11-28 and cross-checked against nullspace-rs
//! `ship_controller.rs` (`fire_weapons`, `apply_damage`; no licence: read
//! for the rules only). Ours: integer-only, every player handled the same
//! way (the reference clients only control their own ship), no network or
//! powerball, seeds from the game tick. Brick walls follow the "lateral" rule of the C# port of
//! ASSS (Subspace Server .NET, GPL; read for facts only), since placing
//! bricks is the server's job.
//!
//! Order of one tick (as the reference client):
//! 1. bricks age; every player's timers, enter delay and move;
//! 2. weapons move, hit walls and ships ([`Weapons::tick`]); repels push;
//! 3. each explosion damages the players it reaches (deaths here);
//! 4. each player's controls, then firing; new weapons appear at the ship
//!    (rounded to a pixel) and first move next tick.

use crate::flaggame::FlagGame;
use crate::greens::{Collector, Greens, SeedSource};
use crate::map::{on_radar, Brick, TileMap};
use crate::player::Player;
use crate::prize::{apply_prize, by_continuum, death_prize_id, Prize, LOST_BY_DAMAGE, PRIZE_COUNT};
use crate::remote::{Blow, Role, Sent, Shot};
use crate::rng::VieRng;
use crate::settings::{ArenaSettings, BrickMode, ShipKind, ShipSettings};
use crate::ship::{flags, Input, ENERGY_UNITS};
use crate::spawn::{spawn_tile, spawn_tile_about};
use crate::trig::scaled;
use crate::weapon::{
    BombWeapon, BulletWeapon, Class, Explosion, Repelled, Target, WeaponKind, Weapons,
};
use crate::{UNITS_PER_PIXEL, UNITS_PER_TILE};

/// Ticks a repel blocks the next one.
const REPEL_DELAY_TICKS: u32 = 50;

/// Something that happened this tick, for pictures, sounds and messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A player fired a weapon or used an item that makes one.
    Fired {
        player: u16,
        kind: WeaponKind,
    },
    Explosion(Explosion),
    Killed {
        player: u16,
        killer: u16,
    },
    /// A player's ship took damage from a weapon.
    Damaged {
        player: u16,
        bomb: bool,
        /// The hit's damage in energy points (before it is limited to the
        /// ship's energy), for showing how hard a weapon hits.
        amount: u32,
        /// Who fired it (stats: damage given).
        by: u16,
        weapon: Class,
    },
    Repelled {
        player: u16,
    },
    Warped {
        player: u16,
    },
    PortalPlaced {
        player: u16,
    },
    RocketStarted {
        player: u16,
    },
    BricksDropped {
        player: u16,
        count: usize,
    },
    /// A toggle switched (`flags` bit, or `flags::MULTIFIRE` for multifire).
    Toggled {
        player: u16,
        flag: u8,
        on: bool,
    },
    /// Doors opened or closed this tick.
    DoorsChanged,
    /// Turf (`FlagMode` 2): `player` touched static flag `flag`, which now
    /// belongs to `team`.
    FlagClaimed {
        flag: usize,
        player: u16,
        team: u16,
    },
    /// `[Periodic]` reward: each playing member of `team` got `points`.
    PeriodicReward {
        team: u16,
        points: i64,
    },
    /// `player` attached to `carrier` as a turret.
    Attached {
        player: u16,
        carrier: u16,
    },
    /// `player` stopped riding on its carrier.
    Detached {
        player: u16,
    },
    /// F7 did not attach (the game shows nothing; bots and tests use it).
    AttachRefused {
        player: u16,
        reason: crate::attach::AttachRefusal,
    },
    /// `player` couldn't warp, drop a portal or attach: `by`'s antiwarp.
    AntiwarpEngaged {
        player: u16,
        by: u16,
    },
    /// A message for one player (shown in yellow).
    Notice {
        player: u16,
        text: String,
    },
    /// A player picked up a green.
    /// A new flag game's flags appeared.
    FlagsAppeared {
        count: u16,
    },
    /// `player` took flag `flag` from the map.
    FlagTaken {
        player: u16,
        flag: u16,
    },
    /// `player` dropped `count` flags on the map.
    FlagsDropped {
        player: u16,
        count: u16,
    },
    /// A killer took `count` flags from the player he killed.
    FlagsTransferred {
        from: u16,
        to: u16,
        count: u16,
    },
    /// Team `frequency` won the flag game; each member got `points`.
    FlagGameWon {
        frequency: u16,
        points: i64,
    },
    /// Nobody won in `FlagResetDelay`: the game starts again.
    FlagGameReset,
    /// `player`'s ship is now in map region `region` (an index into the
    /// map's regions), seen at a region check.
    RegionEntered {
        player: u16,
        region: u16,
    },
    /// `player`'s ship left map region `region` (or died, spectated or
    /// left the arena while in it).
    RegionLeft {
        player: u16,
        region: u16,
    },
    /// A region's auto-warp sends `player` to another arena of the zone, to
    /// tile (`x`, `y`) there (negative: keep that coordinate).
    ArenaWarp {
        player: u16,
        arena: String,
        x: i16,
        y: i16,
    },
    /// The fire key of a ship on duty (`crate::duty`) is down; `pressed`: since
    /// this tick.
    Trigger {
        player: u16,
        pressed: bool,
    },
    /// A ship on duty that is held was steered left or right (since this tick).
    Steer {
        player: u16,
        right: bool,
    },
    /// `player` attacked.
    Strikes {
        player: u16,
        kind: crate::duty::StrikeKind,
    },
    /// A strike of `by` killed `player`.
    Struck {
        player: u16,
        by: u16,
        kind: crate::duty::StrikeKind,
    },
    /// `player`'s shield stopped an attack; it takes `left` more.
    ShieldHit {
        player: u16,
        by: u16,
        left: u8,
    },
    /// Two strikes met nose to nose.
    Clash {
        a: u16,
        b: u16,
    },
    PrizeTaken {
        player: u16,
        prize: Prize,
        negative: bool,
        at_limit: bool,
        /// How much of its most the ship has now.
        percent: Option<u8>,
        /// A teammate took the green.
        shared: bool,
    },
}

pub struct World {
    pub map: TileMap,
    pub arena: ArenaSettings,
    /// Settings for every ship, in `ShipKind::ALL` order.
    pub ships: [ShipSettings; 9],
    pub players: Vec<Player>,
    pub weapons: Weapons,
    /// Prizes on the map (none until a seed is set: `greens.set_seed`).
    pub greens: Greens,
    /// Until Milestone 3: the local stand-in for the server's green seeds
    /// (`None` = seeds only come from `greens.set_seed`).
    pub seed_source: Option<SeedSource>,
    /// Test only: count this many players for greens (0 = the real count),
    /// to see a busy arena's greens when playing alone.
    pub green_players: u32,
    /// The flag game (the world plays the server's part until Milestone 3).
    pub flag_game: FlagGame,
    /// Doors opening and closing (`crate::doors`).
    pub doors: crate::doors::Doors,
    pub tick: u32,
    /// The server's clock minus `tick`, in an online game: for what everybody
    /// there must see alike ([`World::shared_clock`]).
    pub clock_ahead: u32,
    /// What happened during the last tick.
    pub events: Vec<Event>,
    /// Each player's map regions (index = player id).
    pub regions: Vec<crate::region::PlayerRegions>,
    /// A game mode turned the flag game off, whatever the settings say
    /// (Base Duel, owner 2026-12-10: no flags on its maps).
    pub flags_off: bool,
    /// A game mode turned warping to a random spot off: the Warp key
    /// (Insert) and the Warp prize (Base Duel: it would take a player out of
    /// the base).
    pub warp_off: bool,
    /// The mode's weapons have rules of its own (Killer Wasp): what was brought
    /// in line with the original on 2027-01-02 leaves it alone.
    pub own_rules: bool,
    /// Bots who make room for people on a full team (Killer Wasp; empty
    /// elsewhere).
    pub yielding: Vec<u16>,
    /// Ships a game mode has in hand, by player id (empty: none, as in
    /// nearly every mode).
    pub duties: Vec<Option<crate::duty::Duty>>,
    /// Who decides what here (LAN play).
    pub role: crate::remote::Role,
    /// What players of this computer did that the others must hear about,
    /// until LAN play takes it (nothing when playing alone).
    pub sent: Vec<crate::remote::Sent>,
    /// Deaths whose shot hasn't come yet: who, by what, and since when.
    pub(crate) blows: Vec<(u16, Blow, u32)>,
    /// What went off lately on a player's screen, and when.
    pub(crate) gone: Vec<(Explosion, u32)>,
    /// For the session log: deaths whose shot was still flying, whose shot had
    /// to be shown again, and whose shot never came.
    pub(crate) blow_log: [u32; 3],
    /// Players who ever came in ([`Player::stay`]).
    stays: u32,
    /// What came from other computers since the last tick: the next one's
    /// `events` start with it.
    pub(crate) arrived: Vec<Event>,
    /// Separate deterministic combat RNG; normal modes never consume it.
    sniper_rng: crate::sniper::SniperRng,
}

/// Radius of the smallest ship, which decides what gaps in walls count.
fn smallest_ship(ships: &[ShipSettings]) -> i64 {
    (ships.iter().map(|s| s.radius_pixels()))
        .min()
        .unwrap_or(14)
}

impl World {
    /// An arena with SVS settings and no players.
    pub fn new(mut map: TileMap) -> Self {
        let ships = ShipKind::ALL.map(ShipSettings::svs);
        map.fit_walls(smallest_ship(&ships));
        Self {
            map,
            arena: ArenaSettings::svs(),
            ships,
            players: Vec::new(),
            weapons: Weapons::default(),
            greens: Greens::default(),
            seed_source: None,
            green_players: 0,
            flag_game: FlagGame::default(),
            doors: crate::doors::Doors::default(),
            tick: 0,
            events: Vec::new(),
            regions: Vec::new(),
            flags_off: false,
            warp_off: false,
            yielding: Vec::new(),
            duties: Vec::new(),
            role: Default::default(),
            clock_ahead: 0,
            own_rules: false,
            sent: Vec::new(),
            blows: Vec::new(),
            gone: Vec::new(),
            blow_log: [0; 3],
            stays: 0,
            arrived: Vec::new(),
            sniper_rng: crate::sniper::SniperRng(1),
        }
    }

    /// Door changes due this tick; a ship on a door that closes is warped
    /// to a start position (zero `Map::SeedDoors`).
    fn update_doors(&mut self) {
        // (A mode that has the ships in hand has the doors, too.)
        if self.role == Role::Member || !self.duties.is_empty() {
            return;
        }
        if let Some(closed) = self.doors.tick(&self.arena, self.tick) {
            self.set_doors(closed);
        }
    }

    /// These doors are closed from now on (bit n = tile 162 + n).
    pub fn set_doors(&mut self, closed: u8) {
        let newly = closed & !self.map.doors_closed;
        let changed = closed != self.map.doors_closed;
        self.map.doors_closed = closed;
        if changed {
            self.events.push(Event::DoorsChanged);
        }
        if newly == 0 {
            return;
        }
        let count = self.start_crowd();
        for i in 0..self.players.len() {
            let p = &self.players[i];
            if !p.in_game || p.is_dead() || p.left || p.remote.is_some() {
                continue;
            }
            let s = self.settings_of(i);
            let r = s.radius_pixels() * crate::UNITS_PER_PIXEL;
            let (x0, x1) = (
                (p.ship.x - r) / UNITS_PER_TILE,
                (p.ship.x + r) / UNITS_PER_TILE,
            );
            let (y0, y1) = (
                (p.ship.y - r) / UNITS_PER_TILE,
                (p.ship.y + r) / UNITS_PER_TILE,
            );
            let caught = (y0..=y1).any(|y| {
                (x0..=x1).any(|x| {
                    let id = self.map.get(x, y);
                    (162..=169).contains(&id) && newly >> (id - 162) & 1 != 0
                })
            });
            if caught {
                let (tx, ty) = spawn_tile(
                    &self.arena,
                    &self.map,
                    s.radius_pixels(),
                    p.frequency,
                    count,
                    self.tick as i32,
                );
                let p = &mut self.players[i];
                p.ship.x = tx * UNITS_PER_TILE;
                p.ship.y = ty * UNITS_PER_TILE;
                p.ship.vx = 0;
                p.ship.vy = 0;
                p.flash();
                self.events.push(Event::Warped { player: i as u16 });
            }
        }
    }

    /// Use the arena and ship settings of a settings file (a zone's ship
    /// settings, or after `?set`).
    pub fn apply_cfg(&mut self, cfg: &crate::cfg::Cfg) {
        let was_sniper = self.arena.sniper_1996;
        let previous_roster = self.arena.available_ships();
        self.arena = ArenaSettings::from_cfg(cfg);
        if self.arena.sniper_1996 && !was_sniper {
            self.sniper_rng =
                crate::sniper::SniperRng(cfg.number("Sniper", "Seed").unwrap_or(1) as u32);
        }
        // The Nightwasp takes the zone's `[Spider]` unless it has its own
        // (it was using the SVS Spider's values in every zone).
        self.ships = ShipSettings::all_from_cfg(cfg);
        self.map.fit_walls(smallest_ship(&self.ships));
        if previous_roster != self.arena.available_ships() {
            for i in 0..self.players.len() {
                let player = &self.players[i];
                if !player.left && !self.allows_ship(player.kind) {
                    self.change_ship(player.id, ShipKind::Warbird);
                }
            }
        }
    }

    /// Whether the active arena allows this ship.
    pub fn allows_ship(&self, kind: ShipKind) -> bool {
        self.arena.available_ships().contains(&kind)
    }

    /// Add a player about to enter in `kind` on team `frequency`; returns
    /// its id.
    ///
    /// The lowest slot of a player who left is reused (same id), so ids of
    /// everyone else never change.
    pub fn add_player(&mut self, kind: ShipKind, frequency: u16) -> u16 {
        let kind = if self.allows_ship(kind) {
            kind
        } else {
            ShipKind::Warbird
        };
        let free = self.players.iter().position(|p| p.left);
        let id = free.unwrap_or(self.players.len()) as u16;
        let mut p = Player::new(kind, frequency, &self.ships[kind.index()]);
        p.id = id;
        self.stays = self.stays.wrapping_add(1);
        p.stay = self.stays;
        p.flagging_delay = self.arena.flags.enter_game_flagging_delay.max(0) as u32;
        match free {
            Some(i) => self.players[i] = p,
            None => self.players.push(p),
        }
        if self.regions.len() < self.players.len() {
            self.regions.resize(self.players.len(), Default::default());
        }
        self.regions[id as usize] = Default::default();
        id
    }

    /// Player `id` leaves the arena: its weapons vanish and its flags drop
    /// belonging to nobody (as on a ship change). Its slot keeps the id, so
    /// no other player's id changes, and may be reused by `add_player`.
    pub fn remove_player(&mut self, id: u16) {
        let i = id as usize;
        if i >= self.players.len() || self.players[i].left {
            return;
        }
        self.drop_flags(i, false);
        self.weapons.clear_owner(id);
        self.unlink(id);
        self.clear_regions(id);
        self.on_duty(id, false);
        let p = &mut self.players[i];
        p.in_game = false;
        p.enter_delay = 0;
        p.explosion_ticks = 0;
        p.left = true;
    }

    /// Players in the arena (not counting those who left).
    pub fn player_count(&self) -> u32 {
        self.players.iter().filter(|p| !p.left).count() as u32
    }

    /// The players [`spawn_tile`] reckons with.
    fn start_crowd(&self) -> u32 {
        crate::spawn::crowd(self.player_count(), self.as_original())
    }

    /// Change a player's ship: its weapons vanish and the new ship appears
    /// at a start position next tick.
    pub fn change_ship(&mut self, id: u16, kind: ShipKind) {
        if !self.allows_ship(kind) {
            return;
        }
        // Flags drop, belonging to nobody (ASSS: "neut").
        self.drop_flags(id as usize, false);
        self.weapons.clear_owner(id);
        self.unlink(id);
        self.clear_regions(id);
        self.duty_over(id);
        self.players[id as usize].change_ship(kind);
    }

    /// Change a player's frequency (Continuum's `=freq`, or a bot's
    /// frequency change): as a ship change, its flags drop, its weapons
    /// vanish, turret links break, and the ship comes back at a start
    /// position next tick.
    pub fn change_frequency(&mut self, id: u16, frequency: u16) {
        let i = id as usize;
        if i >= self.players.len() || self.players[i].left {
            return;
        }
        self.drop_flags(i, false);
        self.weapons.clear_owner(id);
        self.unlink(id);
        self.clear_regions(id);
        self.duty_over(id);
        let p = &mut self.players[i];
        p.frequency = frequency;
        let kind = p.kind;
        p.change_ship(kind);
    }

    /// Warp player `id` to the middle of tile (`tx`, `ty`) (a game mode's
    /// own spot, as a zone bot's `*warpto`); with `reset`, the ship also
    /// starts over, as `*shipreset`.
    pub fn warp_to_tile(&mut self, id: u16, tx: i64, ty: i64, reset: bool) {
        let i = id as usize;
        let p = &self.players[i];
        if !p.in_game || p.left || p.is_dead() {
            return;
        }
        if p.remote.is_some() {
            // His own computer moves him.
            self.sent.push(Sent::Warp {
                player: id,
                x: tx,
                y: ty,
                reset,
            });
            // Until his word of it comes back, he counts as there: a game
            // mode looks at him this very tick.
            self.detach(id);
            let p = &mut self.players[i];
            p.remote = Some(Default::default());
            p.ship.x = tx * UNITS_PER_TILE + UNITS_PER_TILE / 2;
            p.ship.y = ty * UNITS_PER_TILE + UNITS_PER_TILE / 2;
            (p.ship.vx, p.ship.vy) = (0, 0);
            return;
        }
        let s = self.settings_of(i);
        let arena = self.arena;
        let tick = self.tick;
        self.detach(id);
        let p = &mut self.players[i];
        if reset {
            p.reset_ship(&s, &arena, tick);
        }
        p.ship.x = tx * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        p.ship.y = ty * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        p.ship.vx = 0;
        p.ship.vy = 0;
        p.flash();
        self.events.push(Event::Warped { player: id });
    }

    /// Warp player `id` to a start position (a game mode's round start);
    /// with `reset`, the ship also starts over (full energy, starting
    /// prizes), as `*shipreset` does.
    pub fn send_to_start(&mut self, id: u16, reset: bool) {
        let i = id as usize;
        let p = &self.players[i];
        if !p.in_game || p.left || p.is_dead() {
            return;
        }
        if p.remote.is_some() {
            // His own computer moves him.
            self.sent.push(Sent::ToStart { player: id, reset });
            return;
        }
        let s = self.settings_of(i);
        let count = self.start_crowd();
        let (tx, ty) = spawn_tile(
            &self.arena,
            &self.map,
            s.radius_pixels(),
            p.frequency,
            count,
            self.tick as i32,
        );
        let arena = self.arena;
        let tick = self.tick;
        self.detach(id);
        let p = &mut self.players[i];
        if reset {
            p.reset_ship(&s, &arena, tick);
        }
        p.ship.x = tx * UNITS_PER_TILE;
        p.ship.y = ty * UNITS_PER_TILE;
        p.ship.vx = 0;
        p.ship.vy = 0;
        p.flash();
        self.events.push(Event::Warped { player: id });
    }

    /// Start or stop watching (Continuum's Spectate key). Watching drops
    /// flags, weapons and turret links like a ship change; stopping enters
    /// play again in the same ship next tick.
    ///
    /// As ASSS (`freqman.c`): a spectator is moved to the arena's
    /// spectator frequency (`Team:SpectatorFrequency`); leaving it, a
    /// player is put on [`World::entry_frequency`].
    pub fn spectate(&mut self, id: u16, on: bool) {
        let i = id as usize;
        if on && !self.players[i].spectating {
            self.drop_flags(i, false);
            self.weapons.clear_owner(id);
            self.unlink(id);
            self.clear_regions(id);
            self.duty_over(id);
            let spec = self.arena.spectator_frequency;
            let p = &mut self.players[i];
            p.in_game = false;
            p.enter_delay = 0;
            p.explosion_ticks = 0;
            p.frequency = spec;
        } else if !on
            && self.players[i].spectating
            && self.players[i].frequency == self.arena.spectator_frequency
        {
            self.players[i].frequency = self.entry_frequency(id);
        }
        self.players[i].spectating = on;
    }

    /// The team a player leaving spectator mode goes on (ASSS
    /// `find_entry_freq`): of the first `Team:DesiredTeams` teams, the
    /// first empty one, else the one with fewest players that isn't full
    /// (`Team:MaxPerTeam`); failing those, the first team from there on
    /// that is empty or not full.
    pub fn entry_frequency(&self, id: u16) -> u16 {
        let count = |f: u16| {
            self.players
                .iter()
                .filter(|p| p.id != id && !p.left && !p.spectating && p.frequency == f)
                .filter(|p| !self.yielding.contains(&p.id))
                .count()
        };
        let max = self.arena.flags.max_per_team;
        let fits = |n: usize| max <= 0 || n < max as usize;
        let spec = self.arena.spectator_frequency;
        let mut best: Option<(u16, usize)> = None;
        for f in 0..self.arena.desired_teams.min(10000) {
            if f == spec {
                continue;
            }
            let n = count(f);
            if n == 0 {
                return f;
            }
            if fits(n) && best.is_none_or(|(_, b)| n < b) {
                best = Some((f, n));
            }
        }
        if let Some((f, _)) = best {
            return f;
        }
        (self.arena.desired_teams..10000)
            .filter(|&f| f != spec)
            .find(|&f| {
                let n = count(f);
                n == 0 || fits(n)
            })
            .unwrap_or(0)
    }

    fn settings_of(&self, id: usize) -> ShipSettings {
        self.ships[self.players[id].kind.index()]
    }

    /// One tick. `inputs[i]` are player `i`'s controls (missing = none).
    pub fn step(&mut self, inputs: &[Input]) {
        self.events = std::mem::take(&mut self.arrived);
        self.tick = self.tick.wrapping_add(1);
        self.map.tick_bricks();
        self.update_doors();
        self.duties_begin();

        // 1. Timers and movement. A ship whose centre lands on a wormhole's
        // centre goes through: to a start position with 20% of its energy
        // (C nullspace / zero `PlayerManager`).
        let count = self.start_crowd();
        for i in 0..self.players.len() {
            let s = self.settings_of(i);
            self.players[i].move_tick(&s, &self.arena, &self.map);
            let p = &self.players[i];
            if p.remote.is_none() && p.in_game && !p.is_dead() && p.ship.in_wormhole(&self.map) {
                // For `SwitchTime` the place is drawn from the same number,
                // which is the same on all computers (Continuum 0x43c6be).
                let keeps = self.arena.weapons.wormhole_switch_time;
                let (seed, spread) = if keeps > 0 && self.as_original() {
                    let own = self.tick.wrapping_mul(128) ^ u32::from(p.id);
                    (self.shared_clock() / keeps, Some(own))
                } else {
                    (self.tick, None)
                };
                let (tx, ty) = spawn_tile_about(
                    &self.arena,
                    &self.map,
                    s.radius_pixels(),
                    p.frequency,
                    count,
                    seed as i32,
                    spread,
                );
                let p = &mut self.players[i];
                p.ship.x = tx * UNITS_PER_TILE;
                p.ship.y = ty * UNITS_PER_TILE;
                p.ship.wormhole_cost();
                p.flash();
                self.duty_home(i);
                self.events.push(Event::Warped { player: i as u16 });
            }
        }

        self.sniper_safe_timeout();

        // Map regions, every `RegionCheckInterval` ticks.
        self.update_regions();

        // Turrets sit on their carriers.
        self.place_turrets();
        self.duties_hold();
        self.duties_strike();

        // 2. Weapons, 3. Damage.
        let mut weapons = std::mem::take(&mut self.weapons);
        self.weapons_tick(&mut weapons);
        self.weapons = weapons;

        // 4. Controls and firing.
        let original = self.as_original();
        let count = self.start_crowd();
        for i in 0..self.players.len() {
            let mut input = inputs.get(i).copied().unwrap_or_default();
            input = self.duty_input(i, input);
            let was_out = !self.players[i].in_game;
            if self.players[i].in_game && !self.players[i].is_dead() {
                if input.detach_turrets {
                    self.drop_turrets(i as u16);
                }
                if let Some(target) = input.attach {
                    self.attach_key(i, target);
                }
            }
            // A turret's own thrust does nothing; a carrier is slowed.
            if self.players[i].attached_to.is_some() {
                input.forward = false;
                input.backward = false;
                input.afterburner = false;
            }
            let carrying = !self.turrets_of(i as u16).is_empty();
            self.players[i].ship.carrying_turrets = carrying;
            let mut s = self.settings_of(i);
            if self.duty(i as u16).is_some_and(|d| d.tight) {
                s.maximum_speed = self.players[i].ship.speed;
                s.afterburner_energy = 0;
            }
            let (multi, status) = {
                let sh = &self.players[i].ship;
                (sh.multifire, sh.status)
            };
            // Only this tick's turn goes at another rate; the ship keeps its own.
            let p = &mut self.players[i];
            let own = p.ship.rotation_rate;
            let flies = original && p.in_game && !p.is_dead() && !p.left && p.remote.is_none();
            if flies {
                p.ship.rotation_rate = p.ship.turn_rate(input.left != input.right);
            }
            let controlled = p.control_tick(input, &s, &self.arena, &self.map, self.tick, count);
            if flies {
                self.players[i].ship.rotation_rate = own;
            }
            if !controlled {
                if was_out && self.players[i].in_game {
                    self.duty_home(i);
                }
                continue;
            }
            if self.arena.sniper_1996 {
                let ship = &mut self.players[i].ship;
                if ship.status & flags::GHOST != 0 {
                    ship.ghost_ticks = ship.ghost_ticks.saturating_sub(1);
                    if ship.ghost_ticks == 0 {
                        let (ticks, x, y) = self.sniper_rng.ghost_refresh();
                        ship.ghost_ticks = ticks;
                        ship.ghost_offset = (x, y);
                    }
                } else {
                    ship.ghost_ticks = 0;
                    ship.ghost_offset = (0, 0);
                }
            }
            let id = i as u16;
            let sh = self.players[i].ship;
            if sh.multifire != multi {
                self.events.push(Event::Toggled {
                    player: id,
                    flag: flags::MULTIFIRE,
                    on: sh.multifire,
                });
            }
            for flag in [flags::STEALTH, flags::CLOAK, flags::XRADAR, flags::ANTIWARP] {
                if (sh.status ^ status) & flag != 0 {
                    self.events.push(Event::Toggled {
                        player: id,
                        flag,
                        on: sh.status & flag != 0,
                    });
                }
            }
            if let Some(kind) = self.fire(i, input, &s) {
                let harmless = self.regions.get(i).is_some_and(|r| r.no_weapons);
                let first = self.weapons.list.len();
                let p = &self.players[i];
                let (x, y) = (
                    p.ship.x / UNITS_PER_PIXEL * UNITS_PER_PIXEL,
                    p.ship.y / UNITS_PER_PIXEL * UNITS_PER_PIXEL,
                );
                self.weapons.spawn(
                    id,
                    p.frequency,
                    &s,
                    &self.arena,
                    x,
                    y,
                    p.ship.vx,
                    p.ship.vy,
                    p.ship.direction(),
                    kind,
                );
                let tick = self.tick;
                for w in &mut self.weapons.list[first..] {
                    w.harmless = harmless;
                    w.fired_tick = tick;
                }
                if self.role != Role::Alone {
                    let (vx, vy) = (p.ship.vx, p.ship.vy);
                    let direction = p.ship.direction() as u8;
                    self.sent.push(Sent::Shot(Shot {
                        player: id,
                        kind,
                        x: x / UNITS_PER_PIXEL,
                        y: y / UNITS_PER_PIXEL,
                        vx,
                        vy,
                        direction,
                        harmless,
                        tick,
                    }));
                }
                self.events.push(Event::Fired { player: id, kind });
            }
        }

        // Turrets keep riding with their carriers' new velocity.
        self.place_turrets();
        self.duties_hold();

        // 5. Greens: pickups, expiry, spawning.
        let collectors: Vec<Collector> = self
            .players
            .iter()
            .filter(|p| p.in_game && !p.is_dead() && p.remote.is_none())
            .map(|p| Collector {
                id: p.id,
                x: p.ship.x,
                y: p.ship.y,
                radius: self.ships[p.kind.index()].radius_pixels(),
            })
            .collect();
        let green_count = if self.green_players > 0 {
            self.green_players
        } else {
            self.player_count()
        };
        if let Some(seed) = self.seed_source.as_mut().and_then(SeedSource::tick) {
            self.greens.set_seed(seed);
            // The server sends a door seed with the green seed.
            let door_seed = VieRng::xorshift(seed as u32) as i32;
            self.doors.reseed(door_seed, self.tick);
        }
        let taken = self
            .greens
            .tick(&collectors, &self.arena, &self.map, green_count);
        for (player, id) in taken {
            self.take_prize(player as usize, id);
            // (A member's word of it goes to the host: [`Sent::Picked`].)
            if self.role != Role::Member {
                self.share_prize(player, id);
            }
            if self.role == Role::Host {
                self.sent.push(Sent::Took { player, prize: id });
            }
        }
        if self.role == Role::Member {
            for &(px, py) in &self.greens.picked {
                self.sent.push(Sent::Picked { px, py });
            }
        }

        // 6. The flag game.
        self.flag_tick();
    }

    /// Move `weapons` (the arena's, or shots catching up) one tick: what
    /// they hit, push and damage.
    pub(crate) fn weapons_tick(&mut self, weapons: &mut Weapons) {
        weapons.own_rules = self.own_rules;
        let targets = self.targets();
        let mut explosions = Vec::new();
        let mut repelled = Vec::new();
        weapons.tick(
            &self.map,
            &self.arena,
            &targets,
            &mut explosions,
            &mut repelled,
        );
        for Repelled { player, vx, vy } in repelled {
            let p = &mut self.players[player as usize];
            if p.remote.is_some() {
                continue;
            }
            p.ship.vx = vx;
            p.ship.vy = vy;
            p.ship.repel_effect_ticks = self.arena.weapons.repel_time as u32;
            self.events.push(Event::Repelled { player });
        }

        self.explode_all(&explosions);
    }

    /// These went off: everybody takes his damage.
    pub(crate) fn explode_all(&mut self, explosions: &[Explosion]) {
        if self.role == Role::Member && !explosions.is_empty() {
            self.remember_gone(explosions);
        }
        for e in explosions {
            self.events.push(Event::Explosion(*e));
            for i in 0..self.players.len() {
                self.apply_damage(i, e);
            }
        }
    }

    /// Original Sniper leaves the session after two uninterrupted hours in
    /// safety. In the local world a timed-out player stops flying; the
    /// client returns its local player to the existing hangar.
    fn sniper_safe_timeout(&mut self) {
        if !self.arena.sniper_1996 || self.arena.sniper_safe_limit == 0 {
            return;
        }
        let limit = self.arena.sniper_safe_limit;
        for i in 0..self.players.len() {
            let p = &mut self.players[i];
            if p.left || p.spectating || !p.in_game || p.is_dead() || !p.ship.safe {
                p.sniper_safe_ticks = 0;
                continue;
            }
            p.sniper_safe_ticks = p.sniper_safe_ticks.saturating_add(1);
            if p.sniper_safe_ticks >= limit {
                p.sniper_safe_expired = true;
                self.spectate(i as u16, true);
                self.notice(i, "Sniper: safe-zone time limit reached.");
            }
        }
    }

    /// Check which regions each ship is in (ASSS `update_regions`, every
    /// `Misc:RegionCheckInterval` ticks): leave and enter events, auto-warps
    /// (`autowarp.c`), and the region settings in force on each ship.
    fn update_regions(&mut self) {
        if self.map.regions().is_empty()
            || !self
                .tick
                .is_multiple_of(self.arena.region_check_interval.max(1))
        {
            return;
        }
        if self.regions.len() < self.players.len() {
            self.regions.resize(self.players.len(), Default::default());
        }
        let elvl = self.map.elvl.clone();
        for i in 0..self.players.len() {
            let p = &self.players[i];
            if !p.in_game || p.left || p.spectating || p.is_dead() {
                continue;
            }
            let id = i as u16;
            let (tx, ty) = (p.ship.x / UNITS_PER_TILE, p.ship.y / UNITS_PER_TILE);
            let now = elvl.regions_at(tx, ty);
            let before = std::mem::take(&mut self.regions[i].inside);
            for &r in before.iter().filter(|r| !now.contains(r)) {
                self.events.push(Event::RegionLeft {
                    player: id,
                    region: r,
                });
            }
            let entered: Vec<u16> = now
                .iter()
                .copied()
                .filter(|r| !before.contains(r))
                .collect();
            self.set_region_effects(i, now);
            for r in entered {
                self.events.push(Event::RegionEntered {
                    player: id,
                    region: r,
                });
                // Another computer's ship is warped there.
                if self.players[i].remote.is_some() {
                    continue;
                }
                let Some(aw) = elvl.regions[r as usize].autowarp.clone() else {
                    continue;
                };
                match aw.arena {
                    Some(arena) => self.events.push(Event::ArenaWarp {
                        player: id,
                        arena,
                        x: aw.x,
                        y: aw.y,
                    }),
                    None => {
                        let s = &self.players[i].ship;
                        let (cx, cy) = (s.x / UNITS_PER_TILE, s.y / UNITS_PER_TILE);
                        let x = if aw.x < 0 { cx } else { aw.x as i64 };
                        let y = if aw.y < 0 { cy } else { aw.y as i64 };
                        self.warp_to_tile(id, x.clamp(0, 1023), y.clamp(0, 1023), false);
                    }
                }
            }
        }
    }

    /// Player `i` is in regions `inside`: the settings of all of them act
    /// on him.
    fn set_region_effects(&mut self, i: usize, inside: Vec<u16>) {
        let regions = self.map.regions();
        let any =
            |f: fn(&crate::elvl::Region) -> bool| inside.iter().any(|&r| f(&regions[r as usize]));
        let no_antiwarp = any(|r| r.no_antiwarp);
        let no_weapons = any(|r| r.no_weapons);
        let no_recv_antiwarp = any(|r| r.no_recv_antiwarp);
        let shielded = any(|r| r.no_recv_weapons);
        let tick = self.tick;
        let pr = &mut self.regions[i];
        pr.no_antiwarp = no_antiwarp;
        pr.no_weapons = no_weapons;
        pr.no_recv_antiwarp = no_recv_antiwarp;
        pr.set_shielded(shielded, tick);
        pr.inside = inside;
    }

    /// Player `id` is out of every region (died, spectated, changed ship or
    /// team, or left the arena): leave events, and no region settings.
    pub(crate) fn clear_regions(&mut self, id: u16) {
        let i = id as usize;
        if i >= self.regions.len() {
            return;
        }
        for r in std::mem::take(&mut self.regions[i].inside) {
            self.events.push(Event::RegionLeft {
                player: id,
                region: r,
            });
        }
        self.set_region_effects(i, Vec::new());
    }

    fn targets(&self) -> Vec<Target> {
        self.players
            .iter()
            .map(|p| {
                let s = &self.ships[p.kind.index()];
                Target {
                    id: p.id,
                    frequency: p.frequency,
                    x: p.ship.x,
                    y: p.ship.y,
                    radius: s.radius_pixels(),
                    alive: p.in_game && !p.is_dead(),
                    safe: p.in_game && p.ship.safe,
                    gravity: s.weapons.gravity,
                    shield: self
                        .regions
                        .get(p.id as usize)
                        .map_or([(0, 0); 4], |r| r.no_recv_weapons),
                }
            })
            .collect()
    }

    fn notice(&mut self, i: usize, text: &str) {
        self.events.push(Event::Notice {
            player: i as u16,
            text: text.to_owned(),
        });
    }

    /// Whether an enemy's antiwarp (or the settling after a warp) stops
    /// player `i` warping: an enemy less than `AntiWarpPixels` away, across and
    /// down (Killer Wasp: in a straight line, and in the radar's view).
    pub fn antiwarped(&self, i: usize) -> bool {
        self.players[i].ship.fake_antiwarp_ticks > 0 || self.antiwarped_by(i).is_some()
    }

    /// Whether player `i` can't warp, portal or attach now. He tried to: he is
    /// told who stops him. Of the settling nobody is told (nullspace
    /// `PlayerManager::IsAntiwarped`).
    pub(crate) fn stopped_by_antiwarp(&mut self, i: usize) -> bool {
        if self.players[i].ship.fake_antiwarp_ticks > 0 {
            return true;
        }
        let by = self.antiwarped_by(i);
        if let Some(by) = by {
            let player = i as u16;
            self.events.push(Event::AntiwarpEngaged { player, by });
        }
        by.is_some()
    }

    /// The first enemy whose antiwarp stops player `i`.
    fn antiwarped_by(&self, i: usize) -> Option<u16> {
        let me = &self.players[i];
        // Regions (ASSS `game.c`): a ship in a no-receive-antiwarp region
        // isn't stopped; one in a no-antiwarp region stops nobody.
        let region = |j: usize| self.regions.get(j).cloned().unwrap_or_default();
        if region(i).no_recv_antiwarp {
            return None;
        }
        let reach = self.arena.weapons.antiwarp_pixels as i64 * UNITS_PER_PIXEL;
        // A square round him, whatever the radar shows (Continuum, 0x454430).
        let square = self.as_original();
        let stops = |p: &&Player| {
            p.frequency != me.frequency
                && !region(p.id as usize).no_antiwarp
                && p.in_game
                && !p.is_dead()
                && p.ship.status & flags::ANTIWARP != 0
                && {
                    let dx = me.ship.x - p.ship.x;
                    let dy = me.ship.y - p.ship.y;
                    if square {
                        dx.abs() < reach && dy.abs() < reach
                    } else {
                        on_radar(me.ship.x, p.ship.x)
                            && on_radar(me.ship.y, p.ship.y)
                            && dx * dx + dy * dy <= reach * reach
                    }
                }
        };
        self.players.iter().find(stops).map(|p| p.id)
    }

    /// Whether `Bomb:BombSafety` lets player `i` fire a bomb, mine or thor now:
    /// no enemy may be within so many times 18 pixels of him, across or down:
    /// 1 for a plain bomb, `ProximityDistance` and the level for a proximity
    /// bomb, and 3 more for a thor (Continuum, 0x43a950).
    pub fn bomb_safe(&self, i: usize, thor: bool) -> bool {
        let a = &self.arena.weapons;
        if !a.bomb_safety || !self.as_original() {
            return true;
        }
        let me = &self.players[i];
        let set = i64::from(a.proximity_distance);
        let steps = if thor {
            set + 3
        } else if me.ship.capability & flags::PROXIMITY != 0 {
            set + i64::from(me.ship.bombs) - 1
        } else {
            1
        };
        let reach = steps * 18 * UNITS_PER_PIXEL;
        !self.players.iter().any(|p| {
            p.frequency != me.frequency
                && p.in_game
                && !p.left
                && !p.is_dead()
                && (p.ship.x - me.ship.x).abs() < reach
                && (p.ship.y - me.ship.y).abs() < reach
        })
    }

    /// The firing part of the controls (nullspace-rs `fire_weapons`).
    /// Returns the weapon to create, if any; items that don't make a weapon
    /// (rocket, portal, warp, brick) act here.
    fn fire(&mut self, i: usize, input: Input, s: &ShipSettings) -> Option<WeaponKind> {
        let original = self.as_original();
        let w = &s.weapons;
        let a = self.arena.weapons;
        let in_safe = {
            let sh = &self.players[i].ship;
            self.map
                .is_safe_tile(self.map.get(sh.x / UNITS_PER_TILE, sh.y / UNITS_PER_TILE))
        };
        let afterburner = self.players[i].ship.afterburner;
        let can_fast_shoot = !afterburner || !w.disable_fast_shooting;
        // Flaggers (C nullspace `ShipController`): a longer bomb delay,
        // guns / bombs one level up, and their own energy cost.
        let fa = self.arena.flags;
        let flagger = self.players[i].ship.flags > 0;
        let mut bomb_delay = w.bomb_fire_delay as u32;
        if flagger && fa.flagger_bomb_fire_delay > 0 {
            // (In place of the ship's own: Continuum, 0x422f63.)
            let own = if original { 0 } else { bomb_delay };
            bomb_delay = own + fa.flagger_bomb_fire_delay as u32;
        }
        let gun_up = (flagger && fa.flagger_gun_upgrade) as u8;
        let bomb_up = (flagger && fa.flagger_bomb_upgrade) as u8;
        let flagger_cost = |cost: i64| {
            if flagger {
                cost * fa.flagger_fire_cost_percent as i64 / 1000
            } else {
                cost
            }
        };

        let mut kind: Option<WeaponKind> = None;
        let (mut cd_bomb, mut cd_item, mut cd_bullet, mut cd_repel) = (0u32, 0u32, 0u32, 0u32);
        let item_cooldowns = |cb: &mut u32, ci: &mut u32, cu: &mut u32, cr: &mut u32| {
            *cb = bomb_delay;
            *ci = bomb_delay;
            *cu = bomb_delay;
            *cr = REPEL_DELAY_TICKS;
        };

        let thor_safe = self.bomb_safe(i, true);
        {
            let sh = &mut self.players[i].ship;
            if input.repel && sh.repel_cooldown == 0 && sh.repels > 0 {
                kind = Some(WeaponKind::Repel);
                if !in_safe {
                    sh.repels -= 1;
                }
                item_cooldowns(&mut cd_bomb, &mut cd_item, &mut cd_bullet, &mut cd_repel);
            }
            if input.burst && sh.item_cooldown == 0 && sh.bursts > 0 {
                kind = Some(WeaponKind::Burst { active: false });
                if !in_safe {
                    sh.bursts -= 1;
                }
                item_cooldowns(&mut cd_bomb, &mut cd_item, &mut cd_bullet, &mut cd_repel);
            }
            if input.thor && sh.bomb_cooldown == 0 && sh.thors > 0 && can_fast_shoot && thor_safe {
                kind = Some(WeaponKind::Thor(BombWeapon::new(0, false, false, 0)));
                if !in_safe {
                    sh.thors -= 1;
                }
                item_cooldowns(&mut cd_bomb, &mut cd_item, &mut cd_bullet, &mut cd_repel);
            }
            if input.decoy && sh.item_cooldown == 0 && sh.decoys > 0 {
                kind = Some(WeaponKind::Decoy {
                    rotation: sh.direction() as u8,
                });
                if !in_safe {
                    sh.decoys -= 1;
                }
                item_cooldowns(&mut cd_bomb, &mut cd_item, &mut cd_bullet, &mut cd_repel);
            }
        }

        let (item_cd, bricks) = {
            let sh = &self.players[i].ship;
            (sh.item_cooldown, sh.bricks)
        };
        if input.brick && item_cd == 0 && bricks > 0 && !in_safe {
            self.players[i].ship.bricks -= 1;
            if self.role == Role::Member {
                // The host lays them, for everybody alike.
                self.sent.push(Sent::Brick { player: i as u16 });
            }
            let count = if self.role == Role::Member {
                0
            } else {
                self.drop_bricks(i)
            };
            if self.role != Role::Member {
                self.events.push(Event::BricksDropped {
                    player: i as u16,
                    count,
                });
            }
            cd_bomb = bomb_delay;
            cd_item = bomb_delay;
            cd_bullet = bomb_delay;
            if original {
                self.players[i].ship.hold_fire(bomb_delay);
            }
        }

        {
            // (Not before he could fire again: Continuum 0x422fc3.)
            let waits = self.as_original();
            let sh = &mut self.players[i].ship;
            let waits = waits && (sh.item_cooldown > 0 || cd_item > 0);
            if input.rocket && sh.rocket_ticks == 0 && sh.rockets > 0 && !waits {
                sh.rockets -= 1;
                sh.rocket_ticks = w.rocket_time as u32;
                self.events.push(Event::RocketStarted { player: i as u16 });
                if self.role == Role::Member {
                    self.sent.push(Sent::Rocket { player: i as u16 });
                }
            }
        }

        if input.portal && self.players[i].ship.portals > 0 && !self.stopped_by_antiwarp(i) {
            let sh = &mut self.players[i].ship;
            sh.portal = Some((sh.x, sh.y));
            sh.portals -= 1;
            sh.portal_ticks = a.warp_point_delay as u32;
            cd_bomb = cd_bomb.max(60);
            cd_item = cd_item.max(60);
            cd_bullet = cd_bullet.max(60);
            if original {
                self.players[i].ship.hold_fire(REPEL_DELAY_TICKS);
            }
            self.events.push(Event::PortalPlaced { player: i as u16 });
            if self.role == Role::Member {
                self.sent.push(Sent::Portal { player: i as u16 });
            }
        }

        if input.warp && self.warp_off {
            self.notice(i, "Warping is off in this game mode.");
        } else if input.warp
            && !(input.portal && self.as_original())
            && !self.stopped_by_antiwarp(i)
        {
            // (Portal and warp on one key only drop the portal: C nullspace
            // `ShipController`.)
            let warped = self.warp(i);
            if warped && self.as_original() {
                // His weapons wait (Continuum, 0x423c03).
                self.players[i].ship.hold_fire(REPEL_DELAY_TICKS);
            } else if warped {
                cd_bomb = cd_bomb.max(REPEL_DELAY_TICKS);
                cd_item = cd_item.max(REPEL_DELAY_TICKS);
                cd_bullet = cd_bullet.max(REPEL_DELAY_TICKS);
            }
        }

        let mut cost: i64 = 0;
        let sh = self.players[i].ship;
        let super_power = sh.super_ticks > 0;
        let energy_ok = |cost: i64| super_power || sh.energy as i64 >= cost;
        // (Too close to somebody: Continuum 0x423138 asks before the energy.)
        let bomb_safe = self.bomb_safe(i, false);

        if input.bullet && sh.bullet_cooldown == 0 && sh.guns > 0 && can_fast_shoot {
            let multi = sh.multifire && sh.capability & flags::MULTIFIRE != 0;
            let bullet = BulletWeapon {
                level: (sh.guns - 1 + gun_up).min(3),
                multi,
                link: None,
            };
            kind = Some(if sh.capability & flags::BOUNCING_BULLETS != 0 {
                WeaponKind::BouncingBullet(bullet)
            } else {
                WeaponKind::Bullet(bullet)
            });
            let delay = if multi {
                cost = flagger_cost(w.multi_fire_energy as i64 * sh.guns as i64);
                w.multi_fire_delay
            } else {
                cost = flagger_cost(w.bullet_fire_energy as i64 * sh.guns as i64);
                w.bullet_fire_delay
            } as u32;
            // (As the reference: this first check compares the cost in
            // whole points with energy in thousandths; the real check is
            // below.)
            if energy_ok(cost) {
                cd_bullet = delay;
                if delay > sh.bomb_cooldown {
                    cd_bomb = delay;
                }
                if delay > sh.item_cooldown {
                    cd_item = delay;
                }
                cd_repel = REPEL_DELAY_TICKS;
            } else {
                kind = None;
            }
        }

        let bomb_for = |mine: bool, sh: &crate::ship::Ship| {
            let level = (sh.bombs - 1 + bomb_up).min(3);
            let bounces = if mine { 0 } else { w.bomb_bounce_count as u32 };
            let mut b = BombWeapon::new(level, mine, w.emp_bomb, bounces);
            if sh.guns > 0 {
                b.shrapnel_count = sh.shrapnel;
                b.shrapnel_level = sh.guns - 1;
                b.shrapnel_bouncing = sh.capability & flags::BOUNCING_BULLETS != 0;
            }
            b
        };

        if (input.mine || input.bomb) && sh.bomb_cooldown == 0 && sh.bombs > 0 && !bomb_safe {
            kind = None;
        }
        if input.mine && sh.bomb_cooldown == 0 && sh.bombs > 0 && bomb_safe {
            let p = &self.players[i];
            let check = self.weapons.mine_check(
                p.id,
                p.frequency,
                sh.x / UNITS_PER_PIXEL,
                sh.y / UNITS_PER_PIXEL,
                w.max_mines as usize,
                a.team_max_mines as usize,
            );
            match check {
                Ok(()) => {
                    let mut b = bomb_for(true, &sh);
                    b.init_seed(sh.x, sh.y, sh.vx, sh.vy, sh.direction(), 0, p.frequency);
                    // (A flagger's better bomb costs no more.)
                    let paid = if original { sh.bombs - 1 } else { b.level };
                    let level = i64::from(paid);
                    kind = Some(if sh.capability & flags::PROXIMITY != 0 {
                        WeaponKind::ProximityBomb(b)
                    } else {
                        WeaponKind::Bomb(b)
                    });
                    cost = flagger_cost(
                        w.mine_fire_energy as i64 + w.mine_fire_energy_upgrade as i64 * level,
                    );
                    if energy_ok(cost) {
                        // Continuum uses the bomb delay for EMP mines.
                        let delay = if w.emp_bomb {
                            bomb_delay
                        } else {
                            w.mine_fire_delay as u32
                        };
                        cd_bomb = delay;
                        if !w.emp_bomb {
                            if delay > sh.item_cooldown {
                                cd_item = delay;
                            }
                            if delay > sh.bullet_cooldown {
                                cd_bullet = delay;
                            }
                        } else if 60 > sh.bullet_cooldown {
                            cd_bullet = 60;
                        }
                        cd_repel = REPEL_DELAY_TICKS;
                    } else {
                        kind = None;
                    }
                }
                Err(e) => {
                    if self.players[i].notice_cooldown == 0 {
                        self.notice(i, e.message());
                        self.players[i].notice_cooldown = 100;
                    }
                }
            }
        }

        if input.bomb && sh.bomb_cooldown == 0 && sh.bombs > 0 && bomb_safe {
            let b = bomb_for(false, &sh);
            let paid = if original { sh.bombs - 1 } else { b.level };
            let level = i64::from(paid);
            kind = Some(if sh.capability & flags::PROXIMITY != 0 {
                WeaponKind::ProximityBomb(b)
            } else {
                WeaponKind::Bomb(b)
            });
            cost =
                flagger_cost(w.bomb_fire_energy as i64 + w.bomb_fire_energy_upgrade as i64 * level);
            if energy_ok(cost) {
                cd_bomb = bomb_delay;
                if !w.emp_bomb {
                    if bomb_delay > sh.item_cooldown {
                        cd_item = bomb_delay;
                    }
                    if bomb_delay > sh.bullet_cooldown {
                        cd_bullet = bomb_delay;
                    }
                    cd_repel = REPEL_DELAY_TICKS;
                }
            } else {
                kind = None;
            }
        }

        let mut kind = kind?;
        let p = &mut self.players[i];
        let set_cooldowns = |sh: &mut crate::ship::Ship| {
            sh.bomb_cooldown = sh.bomb_cooldown.max(cd_bomb);
            sh.item_cooldown = sh.item_cooldown.max(cd_item);
            sh.bullet_cooldown = sh.bullet_cooldown.max(cd_bullet);
            sh.repel_cooldown = sh.repel_cooldown.max(cd_repel);
        };

        // Nothing fires in a safe zone: the ship stops instead.
        if in_safe {
            p.ship.vx = 0;
            p.ship.vy = 0;
            set_cooldowns(&mut p.ship);
            return None;
        }

        let mut cost = cost * ENERGY_UNITS as i64;
        if super_power {
            cost = 0;
        }
        if (p.ship.energy as i64) < cost {
            return None;
        }

        // Firing uncloaks.
        if p.ship.status & flags::CLOAK != 0 {
            p.ship.status &= !flags::CLOAK;
            p.flash();
        }

        // Bombs (not mines) take their seed now and push the ship back.
        let sh = &mut p.ship;
        if let WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) = &mut kind
        {
            if !b.mine {
                b.init_seed(
                    sh.x,
                    sh.y,
                    sh.vx,
                    sh.vy,
                    sh.direction(),
                    w.bomb_speed as i64,
                    p.frequency,
                );
                let (tx, ty) = scaled(sh.direction(), w.bomb_thrust as i64);
                sh.vx -= tx;
                sh.vy -= ty;
            }
        }

        sh.energy -= cost as u32;
        set_cooldowns(sh);
        Some(kind)
    }

    /// Player `i` dies, killed by `killer`. As in the original, the server
    /// then picks a death prize (ASSS `game.c`: `TeamkillPrize` for a
    /// teamkill if `UseTeamkillPrize`, otherwise a random prize from
    /// `[PrizeWeight]`, never a bad one) and every client drops it where the
    /// ship died, if the ship was moving (C nullspace `OnPlayerDeathPkt`).
    pub fn kill(&mut self, i: usize, killer: u16) {
        self.kill_by(i, killer, None);
    }

    /// The same, by this weapon.
    fn kill_by(&mut self, i: usize, killer: u16, by: Option<(&Explosion, Class)>) {
        let arena = self.arena;
        let tick = self.tick;
        let killer_freq = self.players.get(killer as usize).map(|k| k.frequency);
        let first_death = !self.players[i].is_dead();
        let victim_bounty = self.players[i].ship.bounty;
        let victim_flags = self.players[i].ship.flags;
        let victim_frequency = self.players[i].frequency;
        // The host decides what becomes of the flags, and the death green.
        let member = self.role == Role::Member;
        if self.role != Role::Alone && self.players[i].remote.is_none() {
            self.sent.push(Sent::Died {
                player: i as u16,
                killer,
                tick,
                blow: by.map(|(e, weapon)| Blow {
                    owner: e.owner,
                    weapon,
                    x: e.x / UNITS_PER_PIXEL,
                    y: e.y / UNITS_PER_PIXEL,
                    tick: e.fired_tick,
                }),
            });
        }
        if first_death && killer as usize != i {
            self.killed_for_time(i, killer);
        }
        if !member {
            // The server counts before the flags change hands (ASSS asks
            // `points_kill` first, then `flagcore` moves them).
            if first_death {
                if !arena.sniper_1996 {
                    self.give_kill_points(i, killer);
                }
                // As ASSS (`basicstats.c`): every kill, teammates too.
                self.players[i].losses += 1;
                if let Some(k) = self.players.get_mut(killer as usize).filter(|k| !k.left) {
                    k.wins += 1;
                }
            }
            self.flags_on_death(i, killer);
        }
        self.unlink(i as u16);
        self.clear_regions(i as u16);
        self.duty_over(i as u16);
        let p = &mut self.players[i];
        if first_death {
            p.bounty_at_death = victim_bounty;
            p.flags_at_death = victim_flags;
        }
        p.kill(&arena);
        let (x, y, moving) = (p.ship.x, p.ship.y, p.ship.vx != 0 || p.ship.vy != 0);
        let prize = if arena.weapons.use_teamkill_prize && killer_freq == Some(p.frequency) {
            arena.weapons.teamkill_prize as i32
        } else {
            // Stands in for the server's random numbers until Milestone 3.
            let mut rng = VieRng::new(VieRng::xorshift(tick ^ ((i as u32) << 16) ^ 0x5eed) as i32);
            death_prize_id(&arena, &mut rng)
        };
        // (A mode that has the ships in hand has no greens.)
        if moving && !member && self.duties.is_empty() {
            if arena.sniper_1996 {
                self.greens
                    .drop_sniper_death_green(x, y, prize, &arena, &self.map);
            } else {
                self.greens.drop_death_green(x, y, prize, &arena);
            }
        }
        // Sniper 0x4047ad–0x4047d5: a non-self kill adds the original
        // 0x42826d constant (5) to the killer's bounty. Offline, each
        // simulated pilot receives the same locally applied rule.
        if arena.sniper_1996 && first_death && killer as usize != i {
            if let Some(k) = self.players.get_mut(killer as usize) {
                k.ship.bounty = k.ship.bounty.saturating_add(5);
                // Compatibility scoring (not recovered from Sniper's server):
                // opponents award their pre-death bounty, as in SubSpace.
                if k.frequency != victim_frequency {
                    k.points = k.points.saturating_add(i64::from(victim_bounty));
                    k.kill_points = k.kill_points.saturating_add(i64::from(victim_bounty));
                }
            }
        }
        // The killer's own computer raises his bounty (nullspace and zero,
        // `OnPlayerDeath`: any other ship that had bounty, teammates too).
        if !arena.sniper_1996 && first_death && killer as usize != i && victim_bounty > 0 {
            let k = self.players.get_mut(killer as usize);
            if let Some(k) = k.filter(|k| !k.left && k.remote.is_none()) {
                let more = arena.bounty_increase_for_kill;
                k.ship.bounty = k.ship.bounty.saturating_add_signed(more);
            }
        }
        self.events.push(Event::Killed {
            player: i as u16,
            killer,
        });
    }

    /// A flagger's drop timer starts again when he kills somebody worth
    /// `FlagDropResetReward` points or carrying flags (Continuum, 0x42793e).
    fn killed_for_time(&mut self, i: usize, killer: u16) {
        let fs = self.arena.flags;
        let Some(k) = self.players.get(killer as usize) else {
            return;
        };
        if !self.as_original() || k.ship.flags == 0 || fs.flag_drop_delay <= 0 {
            return;
        }
        let worth = self.kill_worth(i, killer).unwrap_or(0);
        if worth >= i64::from(fs.flag_drop_reset_reward) || self.players[i].ship.flags > 0 {
            self.players[killer as usize].ship.flag_timer = fs.flag_drop_delay as u32;
        }
    }

    /// The points `killer` gets for killing player `i` (ASSS
    /// `points_kill.c`).
    fn give_kill_points(&mut self, i: usize, killer: u16) {
        let Some(points) = self.kill_worth(i, killer) else {
            return;
        };
        let p = &mut self.players[killer as usize];
        p.points = p.points.saturating_add(points);
        p.kill_points = p.kill_points.saturating_add(points);
    }

    /// The same as a number; `None`: no kill that counts.
    fn kill_worth(&self, i: usize, killer: u16) -> Option<i64> {
        let r = self.arena.kill_points;
        let k = killer as usize;
        let by = self.players.get(k).filter(|p| !p.left && k != i)?;
        let team = by.frequency;
        if team == self.players[i].frequency && !r.team_kills {
            return None;
        }
        let bounty = i64::from(self.players[i].ship.bounty);
        let mut points = if r.fixed == -1 { bounty } else { r.fixed };
        if i64::from(by.ship.bounty) >= r.flag_min_bounty {
            let g = &self.flag_game;
            points += g.carried_by(i as u16) as i64 * r.per_killed_flag
                + g.carried_by(killer) as i64 * r.per_carried_flag
                + self.flags_of_team(team) as i64 * r.per_team_flag;
        }
        Some(points)
    }

    /// Player `by` took the prize `id`: his teammates flown here get it too
    /// (`PrizeShareLimit`). As Continuum (0x43a2f0): who has less bounty than
    /// his ship's limit and isn't in a safe zone, and who rides on him in any
    /// case; never a warp, and to the others no glue, super, shields or bricks.
    pub fn share_prize(&mut self, by: u16, id: i32) {
        const WARP: u32 = Prize::Warp as u32;
        let kind = id.unsigned_abs();
        let [thor, burst, brick] = self.arena.weapons.dont_share;
        let kept = (thor && kind == Prize::Thor as u32)
            || (burst && kind == Prize::Burst as u32)
            || (brick && kind == Prize::Brick as u32);
        if !self.as_original() || id == 0 || kind == WARP || kept {
            return;
        }
        let Some(team) = self.players.get(by as usize).map(|p| p.frequency) else {
            return;
        };
        let own = [
            Prize::EngineShutdown,
            Prize::Super,
            Prize::Shields,
            Prize::Brick,
        ];
        let own = own.iter().any(|p| *p as u32 == kind);
        for i in 0..self.players.len() {
            let p = &self.players[i];
            let here = p.remote.is_none() && p.in_game && !p.left && !p.is_dead();
            if !here || p.id == by || p.frequency != team {
                continue;
            }
            let limit = self.ships[p.kind.index()].weapons.prize_share_limit;
            let rides = p.attached_to == Some(by);
            if rides || !own && !p.ship.safe && p.ship.bounty < limit {
                self.give_prize(i, id, true);
            }
        }
    }

    /// Player `i` picks up prize `id`: its effect, bounty accounting, and
    /// a move to a start position for Warp.
    pub fn take_prize(&mut self, i: usize, id: i32) {
        self.give_prize(i, id, false);
    }

    fn give_prize(&mut self, i: usize, id: i32, shared: bool) {
        let original = self.as_original();
        let s = self.settings_of(i);
        let arena = self.arena;
        let tick = self.tick;
        let p = &mut self.players[i];
        // Original negative Warp, Super and Shields share the no-op
        // jump-table entry 0x4151cb. They must not consume a RNG draw.
        if arena.sniper_1996
            && id < 0
            && matches!(
                Prize::from_id(id),
                Some(Prize::Warp | Prize::Super | Prize::Shields)
            )
        {
            return;
        }
        // The Cloak bonus is the Spider's alone; any other ship gets Ghosting
        // from it (0x4154e4).
        let ghost = Prize::from_id(id) == Some(Prize::Antiwarp)
            || id == Prize::Cloak as i32 && s.weapons.cloak_status == 0;
        let result = if arena.sniper_1996 && ghost {
            // The existing prize slot and Shift+End key are reused only as
            // transport for Ghost; it never grants actual antiwarp.
            if id < 0 {
                p.ship.capability &= !flags::GHOST;
                p.ship.status &= !flags::GHOST;
            } else {
                p.ship.capability |= flags::GHOST;
            }
            self.events.push(Event::Notice {
                player: i as u16,
                text: if id < 0 {
                    "Ghosting lost.".into()
                } else {
                    "Ghost device.".into()
                },
            });
            if id > 0 {
                p.ship.bounty = p.ship.bounty.saturating_add(1);
            }
            return;
        } else if arena.sniper_1996
            && matches!(Prize::from_id(id), Some(Prize::Super | Prize::Shields))
        {
            let prize = Prize::from_id(id).unwrap();
            let active = if prize == Prize::Super {
                p.ship.super_ticks
            } else {
                p.ship.shield_ticks
            };
            if active == 0 {
                let duration = (self.sniper_rng.next() * 100) % 15000 + 1;
                if prize == Prize::Super {
                    p.ship.start_sniper_super(&s, duration);
                } else {
                    p.ship.shield_ticks = duration;
                }
            }
            Some(crate::prize::PrizeResult {
                prize,
                negative: id < 0,
                at_limit: active != 0,
                percent: None,
            })
        } else if arena.sniper_1996 && Prize::from_id(id) == Some(Prize::EngineShutdown) {
            // Both original glue paths replace the timer and stop motion
            // immediately (0x4152f2 and 0x415678), rather than extend it.
            let multiplier = if id < 0 { 3 } else { 1 };
            p.ship.shutdown_ticks = arena.engine_shutdown_time.max(0) as u32 * multiplier;
            p.ship.vx = 0;
            p.ship.vy = 0;
            Some(crate::prize::PrizeResult {
                prize: Prize::EngineShutdown,
                negative: id < 0,
                at_limit: false,
                percent: None,
            })
        } else if original {
            by_continuum(&s, &arena, &mut p.ship, tick, id, false)
        } else {
            apply_prize(&s, &arena, &mut p.ship, tick, id)
        };
        let Some(r) = result else {
            return;
        };
        // The original pickup routine increments bounty for positive IDs
        // even at maximum upgrades (0x4159c9), never for negative IDs.
        if arena.sniper_1996 {
            if id > 0 {
                p.ship.bounty = p.ship.bounty.saturating_add(1);
            }
        } else if id > 0 || !original {
            // (A bad one doesn't count: Continuum, 0x430f49.)
            p.ship.bounty = p.ship.bounty.wrapping_add(1);
        }
        if r.prize == Prize::Warp && !r.negative && !self.warp_off {
            let count = self.start_crowd();
            let (tx, ty) = spawn_tile(
                &self.arena,
                &self.map,
                s.radius_pixels(),
                self.players[i].frequency,
                count,
                tick as i32,
            );
            let p = &mut self.players[i];
            p.ship.x = tx * UNITS_PER_TILE;
            p.ship.y = ty * UNITS_PER_TILE;
            p.ship.vx = 0;
            p.ship.vy = 0;
            p.flash();
        }
        self.events.push(Event::PrizeTaken {
            player: i as u16,
            prize: r.prize,
            negative: r.negative,
            at_limit: r.at_limit,
            percent: r.percent,
            shared,
        });
    }

    /// The server's clock: the same for everybody in an online game.
    pub fn shared_clock(&self) -> u32 {
        self.tick.wrapping_add(self.clock_ahead)
    }

    /// Whether what was brought in line with the original on 2027-01-02 counts
    /// here: not in Killer Wasp, nor in Sniper, which plays as the program of
    /// 1996 did (owner, 2027-01-02).
    pub fn as_original(&self) -> bool {
        !self.own_rules && !self.arena.sniper_1996
    }

    /// The warp key: to the portal if one is set (free), otherwise to a
    /// start position, which needs full energy and leaves 1 point. Whether he
    /// went.
    fn warp(&mut self, i: usize) -> bool {
        let original = self.as_original();
        let sniper = self.arena.sniper_1996;
        let count = self.start_crowd();
        let s = self.settings_of(i);
        let p = &self.players[i];
        let (target, use_energy) = match p.ship.portal {
            Some(pos) => (pos, false),
            None => {
                let (tx, ty) = spawn_tile(
                    &self.arena,
                    &self.map,
                    s.radius_pixels(),
                    p.frequency,
                    count,
                    self.tick as i32,
                );
                ((tx * UNITS_PER_TILE, ty * UNITS_PER_TILE), true)
            }
        };
        if use_energy && !p.ship.is_max_energy() {
            self.notice(i, "Not enough energy to warp.");
            return false;
        }
        let settle = self.arena.weapons.antiwarp_settle_delay as u32;
        let p = &mut self.players[i];
        if !use_energy {
            p.ship.portal = None;
            p.ship.portal_ticks = 0;
        }
        p.ship.x = target.0;
        p.ship.y = target.1;
        p.flash();
        if use_energy {
            // (Nothing is left, in the program of 1996 as well.)
            p.ship.energy = if sniper || original { 0 } else { ENERGY_UNITS };
            p.ship.vx = 0;
            p.ship.vy = 0;
        }
        if use_energy || original {
            p.ship.fake_antiwarp_ticks = settle;
        }
        self.events.push(Event::Warped { player: i as u16 });
        true
    }

    /// Lay the bricks a ship drops, as the ASSS server does
    /// (`bricks.c` `DoBrickModeCallback`, GPL-2.0-or-later, ported) by
    /// `BrickMode`: VIE (the default), ahead, lateral or cage, at most
    /// `BrickSpan` long. Returns how many brick tiles were placed.
    pub(crate) fn drop_bricks(&mut self, i: usize) -> usize {
        let p = &self.players[i];
        let (dropx, dropy) = self.map.tile_to_lay_on(p.ship.x, p.ship.y);
        let (freq, direction) = (p.frequency, p.ship.direction() as i64);
        let weapons = self.arena.weapons;
        let length = weapons.brick_span as i64;
        let map = &self.map;
        // ASSS `GetTile`: a wall, or a brick when bricks count as walls.
        let solid = |x: i64, y: i64| {
            map.get(x, y) != 0 || (weapons.count_bricks_as_walls && map.brick_at(x, y).is_some())
        };
        if solid(dropx, dropy) {
            return 0;
        }
        let inside = |x: i64, y: i64| (0..1024).contains(&x) && (0..1024).contains(&y);
        // Directions as in bricks.c: up, right, down, left.
        const STEP: [(i64, i64); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        // Walk from the drop tile while free; the last free tile and the
        // number of steps.
        let walk = |dir: usize, more: &dyn Fn(i64) -> bool| {
            let (mut x, mut y, mut last, mut count) = (dropx, dropy, (dropx, dropy), 0);
            while inside(x, y) && !solid(x, y) && more(count) {
                last = (x, y);
                x += STEP[dir].0;
                y += STEP[dir].1;
                count += 1;
            }
            (last, count)
        };
        let mut segments: Vec<((i64, i64), (i64, i64))> = Vec::new();
        let start = match weapons.brick_mode {
            BrickMode::Vie => {
                // The closest wall and the free tile next to it.
                let mut best: Option<(i64, usize, (i64, i64))> = None;
                for dir in 0..4 {
                    let (last, count) = walk(dir, &|c| c < length);
                    if best.is_none_or(|b| count < b.0) {
                        best = Some((count, dir, last));
                    }
                }
                let Some((count, dir, last)) = best else {
                    return 0;
                };
                if count == length {
                    // No wall in reach: centred, sideways or up-down.
                    let tick = self.tick;
                    let mut rng =
                        VieRng::new(VieRng::xorshift(tick ^ ((i as u32) << 16) ^ 0xb71c) as i32);
                    if rng.next() & 1 != 0 {
                        Some(((dropx - length / 2, dropy), 3))
                    } else {
                        Some(((dropx, dropy - length / 2), 0))
                    }
                } else {
                    Some((last, dir))
                }
            }
            BrickMode::Ahead => {
                let dir = (((direction + 5) % 40) / 10) as usize;
                Some((walk(dir, &|c| c < length).0, dir))
            }
            BrickMode::Lateral => {
                let dir = (((direction + 15) % 40) / 10) as usize;
                Some((walk(dir, &|c| c <= length / 2).0, dir))
            }
            BrickMode::Cage => {
                let (sx, sy) = ((dropx - length / 2).max(0), (dropy - length / 2).max(0));
                let (ex, ey) = (
                    (dropx + (length + 1) / 2).min(1023),
                    (dropy + (length + 1) / 2).min(1023),
                );
                // Each side: from its first free tile to the next wall.
                let side = |fixed: i64, from: i64, to: i64, across: bool| {
                    let at = |v: i64| if across { (v, fixed) } else { (fixed, v) };
                    let mut v = from;
                    while v <= to && solid(at(v).0, at(v).1) {
                        v += 1;
                    }
                    if v > to {
                        return ((dropx, dropy), (dropx, dropy));
                    }
                    let first = v;
                    v += 1;
                    while v <= to && !solid(at(v).0, at(v).1) {
                        v += 1;
                    }
                    (at(first), at(v - 1))
                };
                segments.push(side(sy, sx, ex, true));
                segments.push(side(ey, sx, ex, true));
                segments.push(side(sx, sy, ey, false));
                segments.push(side(ex, sy, ey, false));
                None
            }
        };
        if let Some(((x1, y1), dir)) = start {
            // From the start back the other way, up to `length` tiles.
            let back = (-STEP[dir].0, -STEP[dir].1);
            let (mut x, mut y, mut end) = (x1, y1, (x1, y1));
            let mut n = 0;
            while inside(x, y) && !solid(x, y) && n < length {
                end = (x, y);
                x += back.0;
                y += back.1;
                n += 1;
            }
            segments.push(((x1, y1), end));
        }
        let life = weapons.brick_time.max(0) as u32;
        let mut placed = 0;
        let mut tiles = Vec::new();
        for ((x1, y1), (x2, y2)) in segments {
            for x in x1.min(x2)..=x1.max(x2) {
                for y in y1.min(y2)..=y1.max(y2) {
                    if self.map.brick_at(x, y).is_none() {
                        self.map.bricks.push(Brick {
                            x,
                            y,
                            frequency: freq,
                            remaining_ticks: life,
                        });
                        placed += 1;
                        tiles.push((x, y));
                    }
                }
            }
        }
        if self.role == Role::Host {
            self.sent.push(Sent::Bricks {
                player: i as u16,
                frequency: freq,
                ticks: life,
                tiles,
            });
        }
        placed
    }

    /// Damage to player `i` from an explosion (nullspace-rs `apply_damage`).
    fn apply_damage(&mut self, i: usize, e: &Explosion) {
        let a = self.arena.weapons;
        let tick = self.tick;
        let sniper = self.arena.sniper_1996;
        // A blast is round: by the true distance (C nullspace `OnWeaponHit`).
        let original = self.as_original();
        let distance = |dx: i64, dy: i64| {
            if !original {
                return dx.abs().max(dy.abs()) / UNITS_PER_PIXEL;
            }
            let (dx, dy) = (i128::from(dx), i128::from(dy));
            crate::isqrt((dx * dx + dy * dy) as u128) as i64 / UNITS_PER_PIXEL
        };
        let shooter = self
            .players
            .get(e.owner as usize)
            .map(|p| (p.ship.x, p.ship.y, p.in_game));
        // Region rules (ASSS): a harmless weapon, or one fired while this
        // ship was in a no-receive-weapons region, never reaches it.
        if e.harmless
            || self
                .regions
                .get(i)
                .is_some_and(|r| r.shielded_at(e.fired_tick))
        {
            return;
        }
        let p = &self.players[i];
        // (In Continuum and the program of 1996 a ship lives on with exactly 0.)
        let empty = self.own_rules && p.ship.energy == 0;
        if p.remote.is_some() || !p.in_game || p.is_dead() || empty {
            return;
        }
        if let Some(d) = self.duty(i as u16) {
            if d.protected
                || (e.hit_player == Some(i as u16) && self.shield_stops(i, e.owner, e.x, e.y))
            {
                return;
            }
        }
        let p = &mut self.players[i];
        let s = self.ships[p.kind.index()];
        let me = p.id;
        let hit_me = e.hit_player == Some(me);
        let in_safe = p.ship.safe;
        let (mx, my) = (p.ship.x, p.ship.y);

        let mut damage: i64 = match &e.kind {
            WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) if hit_me => {
                if sniper {
                    self.sniper_rng
                        .bullet_damage(b.level, a.bullet_damage_level.saturating_add(1000))
                } else {
                    a.bullet_damage_level as i64 + a.bullet_damage_upgrade as i64 * b.level as i64
                }
            }
            WeaponKind::Shrapnel { level, .. } if hit_me => {
                // (A repel gives it its time again, but not its youth.)
                let alive = if original {
                    i64::from(e.flown)
                } else {
                    a.bullet_alive_time as i64 - e.remaining_ticks as i64
                };
                if alive <= 25 {
                    a.inactive_shrap_damage as i64 * *level as i64
                } else if sniper {
                    // As a bullet of its level (0x41344f).
                    self.sniper_rng
                        .bullet_damage(*level, a.bullet_damage_level.saturating_add(1000))
                } else {
                    let d = a.bullet_damage_level as i64
                        + a.bullet_damage_upgrade as i64 * *level as i64;
                    d * a.shrapnel_damage_percent as i64 / 1000
                }
            }
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => {
                let mut full = a.bomb_damage_level as i64;
                let level = if matches!(e.kind, WeaponKind::Thor(_)) {
                    3
                } else {
                    b.level as i64
                };
                if b.emp {
                    full = full * a.ebomb_damage_percent as i64 / 1000;
                }
                let bounces = if original {
                    b.bouncer && !matches!(e.kind, WeaponKind::Thor(_))
                } else {
                    b.remaining_bounces > 0
                };
                if bounces {
                    full = full * a.bouncing_bomb_damage_percent as i64 / 1000;
                }
                // (A thor's is 5 steps wide: Continuum, 0x43aee4.)
                let thor = original && matches!(e.kind, WeaponKind::Thor(_));
                let pixels = a.bomb_explode_pixels as i64 * (1 + level + i64::from(thor));
                let dist = distance(mx - e.x, my - e.y);
                if sniper {
                    crate::sniper::bomb_damage(full, pixels, mx - e.x, my - e.y)
                } else if pixels > 0 && dist < pixels {
                    let mut d = (pixels - dist) * (full / pixels);
                    // The shooter's own closeness takes off half (when not
                    // hitting itself).
                    if e.owner != me {
                        if let Some((sx, sy, true)) = shooter {
                            let sd = distance(sx - e.x, sy - e.y);
                            if sd < pixels {
                                d = (d - (pixels - sd) * (full / pixels) / 2).max(0);
                            }
                        }
                    }
                    if d > 0 && b.emp && e.owner != me && full != 0 {
                        let emp = a.ebomb_shutdown_time as i64 * d / full;
                        if emp > 0 && !in_safe {
                            // (The longer one stays: Continuum, 0x43ad2f.)
                            let left = if original { p.ship.emp_ticks } else { 0 };
                            p.ship.emp_ticks = left.max(emp as u32);
                        }
                    }
                    d
                } else {
                    0
                }
            }
            WeaponKind::Burst { .. } if hit_me => a.burst_damage_level as i64,
            _ => 0,
        };

        if damage > 0 && p.ship.shield_ticks > 0 {
            if sniper {
                damage = 0;
            } else if s.weapons.shield_time > 0 {
                damage -= damage * p.ship.shield_ticks as i64 / s.weapons.shield_time as i64;
            }
        }
        if !sniper && !a.exact_damage && damage > 0 {
            if let WeaponKind::Bullet(_)
            | WeaponKind::BouncingBullet(_)
            | WeaponKind::Burst { .. } = e.kind
            {
                // Random damage up to the full amount (sqrt of a random
                // number below damage squared, in whole points).
                let mut rng = VieRng::new(tick as i32 ^ me as i32);
                let d = damage as u32;
                let r = rng.next() % (d / 1000 * d / 1000 + 1);
                damage = crate::isqrt(r as u128) as i64 * 1000;
            }
        }
        if damage <= 0 {
            return;
        }
        // Flaggers take `FlaggerDamagePercent` of it (C nullspace).
        if p.ship.flags > 0 {
            damage = damage * self.arena.flags.flagger_damage_percent as i64 / 1000;
        }

        let is_bomb = e.kind.bomb().is_some();
        let weapon = Class::of(&e.kind).unwrap_or(Class::Bullet);
        let energy = p.ship.energy as i64;
        // Your own bomb can't kill you: it leaves nothing, which is enough to
        // live on (Killer Wasp, Sniper: 1 point).
        if damage > energy && !in_safe && is_bomb && e.owner == me {
            p.ship.energy = if original { 0 } else { ENERGY_UNITS };
            self.events.push(Event::Damaged {
                player: me,
                bomb: true,
                amount: (damage / ENERGY_UNITS as i64) as u32,
                by: e.owner,
                weapon,
            });
            self.tell_hurt(me, e.owner, weapon, damage);
            return;
        }
        if in_safe {
            return;
        }
        p.ship.energy = p.ship.energy.saturating_sub(damage as u32);
        self.events.push(Event::Damaged {
            player: me,
            bomb: is_bomb,
            amount: (damage / ENERGY_UNITS as i64) as u32,
            by: e.owner,
            weapon,
        });
        let dead = if self.own_rules {
            p.ship.energy == 0
        } else {
            damage > energy
        };
        self.tell_hurt(me, e.owner, weapon, damage);
        let p = &mut self.players[i];
        if dead {
            self.kill_by(me as usize, e.owner, Some((e, weapon)));
            return;
        }

        // A hit may knock a prize off a ship with bounty.
        let factor = s.weapons.damage_factor as i64;
        // (Not off a ship that had all its energy, or all but 10 points:
        // Continuum, 0x444e53.)
        let full = original && energy >= i64::from(p.ship.max_energy) - 10 * ENERGY_UNITS as i64;
        if sniper {
            if let Some(choice) = self.sniper_rng.downgrade_choice(
                damage,
                a.bullet_damage_level.saturating_add(1000),
                u32::from(self.arena.sniper_damage_loss_factor),
            ) {
                if let Some(message) = crate::sniper::downgrade(&mut p.ship, choice, &s) {
                    self.events.push(Event::Notice {
                        player: me,
                        text: format!("DAMAGE: {message}"),
                    });
                }
            }
        } else if (original || p.ship.bounty > 0) && factor > 0 && !full {
            let chance = ((factor * 200_000) / damage + 1) as u32;
            let mut rng = VieRng::xorshift((mx as i32 ^ my as i32 ^ tick as i32) as u32);
            if chance > 0 && rng.is_multiple_of(chance) {
                let arena = self.arena;
                let result = if original {
                    // It costs 1 bounty, whether there is something to lose or
                    // not (Continuum, 0x4450c6).
                    rng = VieRng::xorshift(rng);
                    p.ship.bounty = p.ship.bounty.saturating_sub(1);
                    let id = LOST_BY_DAMAGE[rng as usize % LOST_BY_DAMAGE.len()];
                    by_continuum(&s, &arena, &mut p.ship, tick, -id, true)
                } else {
                    let mut id = 7;
                    while matches!(id, 7 | 13 | 14 | 17 | 18 | 25) {
                        rng = VieRng::xorshift(rng);
                        id = (rng % PRIZE_COUNT as u32) as i32;
                    }
                    apply_prize(&s, &arena, &mut p.ship, tick, -id)
                };
                if let Some(r) = result {
                    if r.prize != Prize::None && !r.prize.message(true).is_empty() {
                        let text = format!("DAMAGE: {}{}", r.prize.message(true), r.suffix());
                        self.events.push(Event::Notice { player: me, text });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn spectators_go_to_the_spectator_freq_and_back_to_the_emptiest_team() {
        let mut w = World::new(TileMap::empty());
        w.arena.spectator_frequency = 8025;
        w.arena.desired_teams = 2;
        let a = w.add_player(ShipKind::Warbird, 0);
        let b = w.add_player(ShipKind::Warbird, 0);
        let c = w.add_player(ShipKind::Warbird, 1);
        let me = w.add_player(ShipKind::Spider, 1);
        w.spectate(me, true);
        assert_eq!(w.players[me as usize].frequency, 8025);
        // 0 has two players, 1 has one: back on 1.
        w.spectate(me, false);
        assert_eq!(w.players[me as usize].frequency, 1);
        // An empty team comes first.
        w.spectate(me, true);
        w.spectate(c, true);
        w.spectate(me, false);
        assert_eq!(w.players[me as usize].frequency, 1, "1 is empty");
        // Team:MaxPerTeam full: the next team past DesiredTeams.
        w.arena.flags.max_per_team = 1;
        w.spectate(me, true);
        w.spectate(c, false); // c -> 1 (empty)
        w.spectate(me, false);
        assert_eq!(w.players[me as usize].frequency, 2, "0 and 1 full");
        let _ = (a, b);
        // Moved off the spectator freq while watching: it stays there.
        w.spectate(me, true);
        w.players[me as usize].frequency = 7;
        w.spectate(me, false);
        assert_eq!(w.players[me as usize].frequency, 7);
    }

    #[test]
    fn sniper_powerups_restore_and_do_not_refresh() {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&crate::cfg::Cfg::parse(include_str!(
            "../../../assets/ships/sniper.conf"
        )));
        let id = w.add_player(ShipKind::Warbird, 0) as usize;
        w.step(&[]);
        let original = w.players[id].ship;
        w.take_prize(id, Prize::Super as i32);
        assert_eq!(w.players[id].ship.super_ticks, 4101);
        assert_eq!(w.players[id].ship.guns, 3);
        assert_eq!(w.players[id].ship.max_energy, 2600000);
        w.take_prize(id, Prize::Super as i32);
        assert_eq!(w.players[id].ship.super_ticks, 4101);
        w.players[id].ship.super_ticks = 1;
        w.step(&[]);
        assert_eq!(w.players[id].ship.guns, original.guns);
        assert_eq!(w.players[id].ship.max_energy, original.max_energy);
        assert_eq!(w.players[id].ship.speed, original.speed);
        w.take_prize(id, Prize::Shields as i32);
        // Second RNG draw is 18467: (18467 * 100) % 15000 + 1.
        assert_eq!(w.players[id].ship.shield_ticks, 1701);
    }

    #[test]
    fn sniper_bounty_and_negative_bonus_rules() {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&crate::cfg::Cfg::parse(include_str!(
            "../../../assets/ships/sniper.conf"
        )));
        let id = w.add_player(ShipKind::Warbird, 0) as usize;
        let enemy = w.add_player(ShipKind::Javelin, 1) as usize;
        w.step(&[]);
        assert_eq!(w.players[id].ship.bounty, 0);
        w.take_prize(id, Prize::Antiwarp as i32);
        w.take_prize(id, Prize::Antiwarp as i32);
        assert_eq!(w.players[id].ship.bounty, 2);
        w.take_prize(id, -(Prize::Antiwarp as i32));
        assert_eq!(w.players[id].ship.bounty, 2);
        assert_eq!(w.players[id].ship.capability & flags::GHOST, 0);
        w.take_prize(id, -(Prize::Energy as i32));
        assert_eq!(w.players[id].ship.bounty, 2);
        w.kill(enemy, id as u16);
        assert_eq!(w.players[id].ship.bounty, 7);
        w.kill(enemy, id as u16);
        assert_eq!(w.players[id].ship.bounty, 7);
        w.kill(id, id as u16);
        assert_eq!(w.players[id].ship.bounty, 7);

        let mut normal = world();
        let bounty = normal.players[0].ship.bounty;
        normal.take_prize(0, -(Prize::Energy as i32));
        assert_eq!(normal.players[0].ship.bounty, bounty);
        normal.own_rules = true;
        normal.take_prize(0, -(Prize::Energy as i32));
        assert_eq!(normal.players[0].ship.bounty, bounty + 1);
    }

    #[test]
    fn sniper_kill_score_uses_victim_bounty_without_changing_other_modes() {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&crate::cfg::Cfg::parse(include_str!(
            "../../../assets/ships/sniper.conf"
        )));
        let pilot = w.add_player(ShipKind::Warbird, 0) as usize;
        let enemy = w.add_player(ShipKind::Javelin, 1) as usize;
        let teammate = w.add_player(ShipKind::Spider, 0) as usize;
        w.step(&[]);
        w.players[enemy].ship.bounty = 37;
        w.players[teammate].ship.bounty = 20;
        w.kill(enemy, pilot as u16);
        assert_eq!(w.players[pilot].points, 37);
        assert_eq!(w.players[pilot].ship.bounty, 5);
        w.kill(enemy, pilot as u16);
        w.kill(teammate, pilot as u16);
        w.kill(pilot, pilot as u16);
        assert_eq!(w.players[pilot].points, 37);
        let mut normal = world();
        let enemy = normal.add_player(ShipKind::Javelin, 1) as usize;
        normal.players[enemy].ship.bounty = 37;
        normal.kill(enemy, 0);
        assert_eq!(normal.players[0].points, 37);
        assert_eq!(normal.players[0].ship.bounty, 6, "SVS");
    }

    #[test]
    fn a_kill_raises_the_killers_bounty_and_counts_for_both() {
        let mut w = world();
        w.arena.bounty_increase_for_kill = 6;
        w.add_player(ShipKind::Javelin, 1);
        w.add_player(ShipKind::Spider, 0);
        w.step(&[]);
        let score = |w: &World, i: usize| {
            let p = &w.players[i];
            (p.ship.bounty, p.wins, p.losses)
        };
        w.players[0].ship.bounty = 10;
        for p in &mut w.players[1..] {
            p.ship.bounty = 3;
        }
        w.kill(1, 0);
        w.kill(1, 0);
        assert_eq!(score(&w, 0), (16, 1, 0));
        assert_eq!(score(&w, 1), (3, 0, 1));
        // A teammate counts just the same, but for the points.
        let points = w.players[0].points;
        w.kill(2, 0);
        assert_eq!(score(&w, 0), (22, 2, 0));
        assert_eq!(w.players[0].points, points);
        assert_eq!(w.players[0].kill_points, points);
        // Worth nothing, or himself: no more bounty.
        let id = w.add_player(ShipKind::Javelin, 1) as usize;
        w.step(&[]);
        w.players[id].ship.bounty = 0;
        w.kill(id, 0);
        w.kill(0, 0);
        assert_eq!(score(&w, 0), (22, 4, 1));
    }

    #[test]
    fn a_kill_gives_the_victims_bounty_in_points() {
        use crate::flaggame::FlagState;
        let scored = |cfg: &str, flags: Vec<FlagState>, victim: usize| {
            let mut w = World::new(TileMap::empty());
            w.apply_cfg(&crate::cfg::Cfg::parse(cfg));
            w.add_player(ShipKind::Warbird, 0);
            w.add_player(ShipKind::Javelin, 1);
            w.add_player(ShipKind::Spider, 0);
            w.step(&[]);
            w.players[0].ship.bounty = 10;
            for p in &mut w.players[1..] {
                p.ship.bounty = 37;
            }
            w.set_flags(flags);
            w.kill(victim, 0);
            // Dying twice at once counts once.
            w.kill(victim, 0);
            w.players[0].points
        };
        const SVS: &str = include_str!("../../../assets/ships/svs.conf");
        const TRENCH: &str = include_str!("../../../assets/ships/trench.conf");
        let flags = || {
            let on_map = |owner| FlagState::OnMap { x: 5, y: 5, owner };
            vec![
                FlagState::Carried { player: 1 },
                FlagState::Carried { player: 1 },
                FlagState::Carried { player: 0 },
                on_map(Some(0)),
                on_map(None),
            ]
        };
        for zone in [SVS, TRENCH] {
            assert_eq!(scored(zone, vec![], 1), 37, "an enemy");
            assert_eq!(scored(zone, flags(), 1), 37, "flags add nothing there");
            assert_eq!(scored(zone, vec![], 2), 0, "a teammate");
            assert_eq!(scored(zone, vec![], 0), 0, "himself");
        }
        assert_eq!(scored("[Kill]\nFixedKillReward=100", vec![], 1), 100);
        assert_eq!(scored("[Misc]\nTeamKillPoints=1", vec![], 2), 37);
        // Two taken with him, one carried, and two of the team's (the one
        // carried and the one on the map), before the flags change hands.
        let all = "[Kill]\nPointsPerKilledFlag=100\nPointsPerCarriedFlag=1000\n\
                   PointsPerTeamFlag=10000\n";
        assert_eq!(scored(all, flags(), 1), 37 + 200 + 1000 + 20_000);
        let rich = format!("{all}FlagMinimumBounty=11");
        assert_eq!(scored(&rich, flags(), 1), 37, "too little bounty himself");
    }

    #[test]
    fn sniper_negative_powerups_are_noops_and_glue_replaces_timer() {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&crate::cfg::Cfg::parse(include_str!(
            "../../../assets/ships/sniper.conf"
        )));
        let id = w.add_player(ShipKind::Warbird, 0) as usize;
        w.step(&[]);
        let original = w.players[id].ship;
        for prize in [Prize::Warp, Prize::Super, Prize::Shields] {
            w.take_prize(id, -(prize as i32));
        }
        assert_eq!(w.players[id].ship.energy, original.energy);
        assert_eq!(w.players[id].ship.bounty, 0);
        assert_eq!(w.players[id].ship.super_ticks, 0);
        assert_eq!(w.players[id].ship.shield_ticks, 0);
        w.take_prize(id, Prize::Shields as i32);
        assert_eq!(w.players[id].ship.shield_ticks, 4101);
        w.players[id].ship.vx = 100;
        w.players[id].ship.vy = -200;
        w.take_prize(id, -(Prize::EngineShutdown as i32));
        assert_eq!(w.players[id].ship.shutdown_ticks, 3000);
        assert_eq!((w.players[id].ship.vx, w.players[id].ship.vy), (0, 0));
        assert_eq!(w.players[id].ship.bounty, 1);
        w.take_prize(id, Prize::EngineShutdown as i32);
        assert_eq!(w.players[id].ship.shutdown_ticks, 1000);
        assert_eq!(w.players[id].ship.bounty, 2);
    }

    #[test]
    fn sniper_safe_timeout_resets_when_leaving_safety() {
        let mut w = World::new(TileMap::empty());
        w.arena.sniper_1996 = true;
        w.arena.sniper_safe_limit = 3;
        let id = w.add_player(ShipKind::Warbird, 0) as usize;
        w.players[id].in_game = true;
        w.players[id].ship.safe = true;
        w.sniper_safe_timeout();
        w.sniper_safe_timeout();
        assert_eq!(w.players[id].sniper_safe_ticks, 2);
        w.players[id].ship.safe = false;
        w.sniper_safe_timeout();
        assert_eq!(w.players[id].sniper_safe_ticks, 0);
        w.players[id].ship.safe = true;
        for _ in 0..3 {
            w.sniper_safe_timeout();
        }
        assert!(w.players[id].sniper_safe_expired);
        assert!(w.players[id].spectating);
    }

    #[test]
    fn sniper_ship_slots_do_not_leak_into_normal_arenas() {
        let mut w = World::new(TileMap::empty());
        assert!(w.allows_ship(ShipKind::Shark));
        w.apply_cfg(&crate::cfg::Cfg::parse("[Sniper]\nEnabled=1\n"));
        assert!(w.allows_ship(ShipKind::Leviathan));
        assert!(!w.allows_ship(ShipKind::Terrier));
        let id = w.add_player(ShipKind::Shark, 0);
        assert_eq!(w.players[id as usize].kind, ShipKind::Warbird);
        w.change_ship(id, ShipKind::Shark);
        assert_eq!(w.players[id as usize].kind, ShipKind::Warbird);
        w.apply_cfg(&crate::cfg::Cfg::parse(
            "[Sniper]\nEnabled=1\nEnableFifthShip=1\n[Terrier]\nInitialEnergy=1000\n",
        ));
        assert!(
            !w.allows_ship(ShipKind::Terrier),
            "Sniper stays at four ships even with an old slot-five override"
        );
        assert!(!w.allows_ship(ShipKind::Weasel));
        w.apply_cfg(&crate::cfg::Cfg::parse(""));
        assert!(w.allows_ship(ShipKind::Shark));
    }

    #[test]
    fn bundled_svs_allows_only_the_first_eight_ships() {
        let mut w = World::new(TileMap::empty());
        assert_eq!(w.arena.available_ships(), &ShipKind::CLASSIC);
        let player = w.add_player(ShipKind::Nightwasp, 0);
        assert_eq!(w.players[player as usize].kind, ShipKind::Warbird);
        w.change_ship(player, ShipKind::Nightwasp);
        assert_eq!(w.players[player as usize].kind, ShipKind::Warbird);
        let legacy = crate::cfg::Cfg::parse("");
        w.apply_cfg(&legacy);
        w.change_ship(player, ShipKind::Nightwasp);
        assert_eq!(w.players[player as usize].kind, ShipKind::Nightwasp);

        let svs = crate::cfg::Cfg::parse(crate::settings::SVS_CFG);
        assert!(!svs.has_section("Nightwasp"));
        w.apply_cfg(&svs);
        assert_eq!(w.players[player as usize].kind, ShipKind::Warbird);
    }

    #[test]
    fn a_zones_nightwasp_flies_its_spider_settings() {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&crate::cfg::Cfg::parse(
            "[Spider]\nInitialSpeed=111\nInitialBounty=3\n",
        ));
        let wasp = &w.ships[ShipKind::Nightwasp.index()];
        assert_eq!(wasp.initial_speed, 111);
        assert_eq!(wasp.weapons.initial_bounty, 3);
    }

    use super::*;
    use crate::flaggame::FlagState;

    fn world() -> World {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Warbird, 0);
        w.step(&[Input::NONE]); // appear
        w
    }

    fn press(f: impl Fn(&mut Input)) -> Input {
        let mut i = Input::NONE;
        f(&mut i);
        i
    }

    fn three_players() -> World {
        let mut w = World::new(TileMap::empty());
        for f in 0..3 {
            w.add_player(ShipKind::Warbird, f);
        }
        w.step(&[]); // appear
        w
    }

    #[test]
    fn remove_keeps_other_ids() {
        let mut w = three_players();
        w.remove_player(1);
        assert_eq!(w.players.len(), 3);
        assert_eq!(w.players[2].id, 2);
        assert!(w.players[1].left);
        assert!(!w.players[1].in_game);
        assert!(!w.players[0].left && !w.players[2].left);
    }

    #[test]
    fn remove_clears_weapons_and_drops_flags() {
        let mut w = three_players();
        let fire = press(|i| i.bullet = true);
        w.step(&[Input::NONE, fire]);
        assert!(w.weapons.list.iter().any(|x| x.owner == 1));
        w.flag_game.flags = vec![FlagState::Carried { player: 1 }; 2];
        w.players[1].ship.flags = 2;
        w.remove_player(1);
        assert!(!w.weapons.list.iter().any(|x| x.owner == 1));
        for f in &w.flag_game.flags {
            assert!(matches!(f, FlagState::OnMap { owner: None, .. }), "{f:?}");
        }
    }

    #[test]
    fn add_reuses_left_slot() {
        let mut w = three_players();
        w.remove_player(1);
        let id = w.add_player(ShipKind::Spider, 5);
        assert_eq!(id, 1);
        assert_eq!(w.players.len(), 3);
        let p = &w.players[1];
        assert!(!p.left);
        assert_eq!((p.id, p.kind, p.frequency), (1, ShipKind::Spider, 5));
    }

    #[test]
    fn left_player_is_skipped() {
        let mut w = three_players();
        w.remove_player(1);
        let (x, y) = (w.players[1].ship.x, w.players[1].ship.y);
        let go = press(|i| i.forward = true);
        for _ in 0..100 {
            w.step(&[Input::NONE, go, Input::NONE]);
        }
        let p = &w.players[1];
        assert!(!p.in_game, "a left player must not come back");
        assert_eq!((p.ship.x, p.ship.y), (x, y));
    }

    #[test]
    fn ship_starts_with_svs_weapons() {
        let w = world();
        let sh = &w.players[0].ship;
        let s = &w.ships[0].weapons;
        // SVS Warbird: L1 guns, no bombs until a prize (InitialBounty 0).
        assert_eq!((sh.guns, sh.bombs), (s.initial_guns, s.initial_bombs));
        assert_eq!((sh.guns, sh.bombs), (1, 0));
        assert!(sh.is_max_energy());
    }

    #[test]
    fn guns_fire_cost_energy_and_wait_for_the_delay() {
        let mut w = world();
        let e0 = w.players[0].ship.energy;
        let fire = press(|i| i.bullet = true);
        w.step(&[fire]);
        assert_eq!(
            w.weapons.list.len(),
            1 + 2 * w.players[0].ship.multifire as usize
        );
        assert!(matches!(w.events.last(), Some(Event::Fired { .. })));
        let sh = &w.players[0].ship;
        let s = &w.ships[0].weapons;
        let cost = s.bullet_fire_energy as u32 * sh.guns as u32 * 1000;
        // Recharge added this tick, then the shot paid.
        assert_eq!(sh.energy, (e0 + sh.recharge).min(sh.max_energy) - cost);
        assert_eq!(sh.bullet_cooldown, s.bullet_fire_delay as u32);
        // Held down: the next shot only after the delay.
        let n = w.weapons.list.len();
        for _ in 0..s.bullet_fire_delay - 1 {
            w.step(&[fire]);
        }
        assert_eq!(w.weapons.list.len(), n);
        w.step(&[fire]);
        assert!(w.weapons.list.len() > n);
    }

    #[test]
    fn bomb_recoil_and_own_bomb_never_kills() {
        let mut w = world();
        w.ships[0].weapons.bomb_thrust = 300;
        w.players[0].ship.bombs = 1;
        let fire = press(|i| i.bomb = true);
        let (vx, vy) = (w.players[0].ship.vx, w.players[0].ship.vy);
        w.step(&[fire]);
        let sh = &w.players[0].ship;
        assert!(w.weapons.list.iter().any(|x| x.kind.bomb().is_some()));
        // Facing up: pushed down by BombThrust.
        assert_eq!((sh.vx, sh.vy), (vx, vy + 300));
        // A bomb going off right on the ship at low energy leaves nothing, and it lives.
        let me = w.players[0].ship;
        w.players[0].ship.energy = 10_000;
        let e = Explosion {
            kind: WeaponKind::Bomb(BombWeapon::new(2, false, false, 0)),
            x: me.x,
            y: me.y,
            owner: 0,
            frequency: 0,
            hit_player: None,
            remaining_ticks: 100,
            harmless: false,
            fired_tick: 0,
            flown: 100,
        };
        w.apply_damage(0, &e);
        assert_eq!(w.players[0].ship.energy, 0);
        assert!(!w.players[0].is_dead());
    }

    #[test]
    fn enemy_bomb_kills() {
        let mut w = world();
        w.add_player(ShipKind::Warbird, 1);
        w.step(&[]);
        let me = w.players[0].ship;
        w.players[0].ship.energy = 10_000;
        let e = Explosion {
            kind: WeaponKind::Bomb(BombWeapon::new(2, false, false, 0)),
            x: me.x,
            y: me.y,
            owner: 1,
            frequency: 1,
            hit_player: None,
            remaining_ticks: 100,
            harmless: false,
            fired_tick: 0,
            flown: 100,
        };
        w.events.clear();
        w.apply_damage(0, &e);
        assert!(w.players[0].is_dead());
        assert!(w.events.contains(&Event::Killed {
            player: 0,
            killer: 1
        }));
    }

    #[test]
    fn bullet_damage_rules() {
        let mut w = world();
        w.arena.weapons.exact_damage = true;
        let me = w.players[0].ship;
        let full = w.players[0].ship.energy;
        let shot = |level| Explosion {
            kind: WeaponKind::Bullet(BulletWeapon {
                level,
                multi: false,
                link: None,
            }),
            x: me.x,
            y: me.y,
            owner: 1,
            frequency: 1,
            hit_player: Some(0),
            remaining_ticks: 100,
            harmless: false,
            fired_tick: 0,
            flown: 100,
        };
        w.apply_damage(0, &shot(1));
        // BulletDamageLevel 200 + BulletDamageUpgrade 100 x level 1.
        assert_eq!(w.players[0].ship.energy, full - 300_000);
        // Not aimed at me: nothing.
        let mut miss = shot(0);
        miss.hit_player = Some(5);
        w.apply_damage(0, &miss);
        assert_eq!(w.players[0].ship.energy, full - 300_000);
    }

    #[test]
    fn damage_event_carries_amount() {
        let mut w = world();
        w.arena.weapons.exact_damage = true;
        let me = w.players[0].ship;
        let full = me.energy;
        let shot = Explosion {
            kind: WeaponKind::Bullet(BulletWeapon {
                level: 1,
                multi: false,
                link: None,
            }),
            x: me.x,
            y: me.y,
            owner: 1,
            frequency: 1,
            hit_player: Some(0),
            remaining_ticks: 100,
            harmless: false,
            fired_tick: 0,
            flown: 100,
        };
        w.events.clear();
        w.apply_damage(0, &shot);
        // 200 + 100 x level 1, in energy points.
        assert!(w.events.contains(&Event::Damaged {
            player: 0,
            bomb: false,
            amount: 300,
            by: 1,
            weapon: Class::Bullet,
        }));
        assert_eq!((full - w.players[0].ship.energy) / ENERGY_UNITS, 300);
    }

    #[test]
    fn mines_stay_and_are_limited() {
        let mut w = world();
        w.ships[0].weapons.max_mines = 1;
        w.players[0].ship.bombs = 1;
        let mine = press(|i| i.mine = true);
        w.step(&[mine]);
        assert_eq!(w.weapons.list.len(), 1);
        assert!(w.weapons.list[0].kind.bomb().unwrap().mine);
        for _ in 0..200 {
            w.step(&[mine]);
        }
        assert_eq!(w.weapons.list.len(), 1);
        assert!(w.events.iter().all(|e| !matches!(e, Event::Fired { .. })));
    }

    #[test]
    fn nothing_fires_in_a_safe_zone() {
        let mut w = world();
        let (x, y) = (w.players[0].ship.x, w.players[0].ship.y);
        w.map.set(
            x / UNITS_PER_TILE,
            y / UNITS_PER_TILE,
            crate::map::TILE_SAFE,
        );
        w.players[0].ship.vx = 500;
        w.step(&[press(|i| i.bullet = true)]);
        assert!(w.weapons.list.is_empty());
        assert_eq!(w.players[0].ship.vx, 0);
    }

    #[test]
    fn original_sniper_safe_tile_blocks_firing() {
        let mut w = world();
        w.arena.sniper_1996 = true;
        w.map.sniper_safe_tiles = true;
        let (x, y) = (w.players[0].ship.x, w.players[0].ship.y);
        w.map.set(x / UNITS_PER_TILE, y / UNITS_PER_TILE, 152);
        w.step(&[press(|i| i.bullet = true)]);
        assert!(w.players[0].ship.safe);
        assert!(w.weapons.list.is_empty());
    }

    #[test]
    fn warp_needs_full_energy_portal_does_not() {
        let mut w = world();
        let warp = press(|i| i.warp = true);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 2;
        w.step(&[warp]);
        assert!(w
            .events
            .iter()
            .any(|e| matches!(e, Event::Notice { text, .. } if text.contains("Not enough"))));
        // He may try again at once, his bomb loaded or not; then his weapons
        // wait half a second (Continuum).
        let ship = &mut w.players[0].ship;
        (ship.energy, ship.recharge, ship.bomb_cooldown) = (ship.max_energy, 0, 20);
        w.step(&[warp]);
        assert!(w.events.contains(&Event::Warped { player: 0 }));
        let ship = w.players[0].ship;
        assert_eq!((ship.bomb_cooldown, ship.bullet_cooldown), (50, 50));
        assert_eq!(ship.energy, 0);

        // Portal: drop it, fly away, warp back for free.
        w.players[0].ship.portals = 1;
        w.step(&[press(|i| i.portal = true)]);
        let here = (w.players[0].ship.x, w.players[0].ship.y);
        assert_eq!(w.players[0].ship.portal, Some(here));
        w.players[0].ship.x += 50 * UNITS_PER_TILE;
        w.players[0].ship.energy = 5000;
        w.step(&[warp]);
        let p = &w.players[0].ship;
        assert_eq!(
            (p.x - p.vx, p.y - p.vy).0 / UNITS_PER_TILE,
            here.0 / UNITS_PER_TILE
        );
        assert!(p.portal.is_none());
    }

    #[test]
    fn the_settling_begins_at_a_portal_too() {
        for portal in [false, true] {
            let mut w = world();
            w.arena.weapons.antiwarp_settle_delay = 30;
            let ship = &mut w.players[0].ship;
            ship.energy = ship.max_energy;
            ship.portal = portal.then_some((ship.x, ship.y));
            ship.portal_ticks = 1000;
            w.step(&[press(|i| i.warp = true)]);
            assert!(w.events.contains(&Event::Warped { player: 0 }));
            let waits = (0..100).take_while(|_| {
                w.step(&[]);
                w.antiwarped(0)
            });
            assert!((28..=31).contains(&waits.count()), "portal {portal}");
        }
    }

    #[test]
    fn portal_and_warp_on_one_key_only_drop_the_portal() {
        let mut w = world();
        w.players[0].ship.portals = 1;
        w.players[0].ship.energy = w.players[0].ship.max_energy;
        let both = press(|i| (i.portal, i.warp) = (true, true));
        w.step(&[both]);
        assert!(w.events.contains(&Event::PortalPlaced { player: 0 }));
        assert!(!w.events.contains(&Event::Warped { player: 0 }));
        // None left: the key still doesn't warp.
        w.step(&[both]);
        assert!(!w.events.contains(&Event::Warped { player: 0 }));
        assert!(w.players[0].ship.portal.is_some());
    }

    /// Ships start all over the middle 256 tiles, not in one small spot (owner,
    /// 2027-01-02).
    #[test]
    fn sniper_ships_start_spread_out() {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&crate::cfg::Cfg::parse(include_str!(
            "../../../assets/ships/sniper.conf"
        )));
        let (mut low, mut high) = ((1024, 1024), (0, 0));
        for seed in 1..3000 {
            let (x, y) = spawn_tile(&w.arena, &w.map, 14, 0, 4, seed * 7919);
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        }
        for (low, high) in [(low.0, high.0), (low.1, high.1)] {
            assert!((240..=276).contains(&(high - low)), "{low} to {high}");
            assert!((low + high - 1024).abs() < 20, "{low} to {high}");
        }
    }

    /// Sniper and Killer Wasp warp as they did before.
    #[test]
    fn modes_of_their_own_warp_as_before() {
        for sniper in [false, true] {
            let mut w = world();
            (w.own_rules, w.arena.sniper_1996) = (!sniper, sniper);
            w.arena.weapons.antiwarp_settle_delay = 30;
            let ship = &mut w.players[0].ship;
            (ship.energy, ship.bomb_cooldown) = (ship.max_energy / 2, 20);
            let warp = press(|i| i.warp = true);
            w.step(&[warp]);
            assert_eq!(w.players[0].ship.bomb_cooldown, 19, "a try costs nothing");
            w.step(&[]);
            w.players[0].ship.energy = w.players[0].ship.max_energy;
            w.step(&[warp]);
            assert!(w.events.contains(&Event::Warped { player: 0 }), "{sniper}");
            w.step(&[]);
            // Both keys: the portal is laid and used at once, with no settling.
            let ship = &mut w.players[0].ship;
            (ship.portals, ship.fake_antiwarp_ticks) = (1, 0);
            w.step(&[press(|i| (i.portal, i.warp) = (true, true))]);
            assert!(w.events.contains(&Event::Warped { player: 0 }));
            assert!(w.players[0].ship.portal.is_none() && !w.antiwarped(0));
        }
    }

    #[test]
    fn a_rocket_waits_until_the_ship_can_fire() {
        for own_rules in [false, true] {
            let mut w = world();
            w.own_rules = own_rules;
            w.players[0].ship.rockets = 1;
            w.step(&[press(|i| i.bullet = true)]);
            w.step(&[press(|i| i.rocket = true)]);
            let started = |w: &World| w.events.contains(&Event::RocketStarted { player: 0 });
            assert_eq!(started(&w), own_rules);
            for _ in 0..200 {
                w.step(&[]);
            }
            w.step(&[press(|i| i.rocket = true)]);
            assert_eq!(started(&w), !own_rules);
        }
    }

    #[test]
    fn bomb_safety_holds_bombs_back_while_somebody_is_close() {
        // Whether it leaves, with an enemy `off` pixels away.
        let fires = |off: i64, prox: bool, safety: bool, key: fn(&mut Input)| {
            let mut w = three_players();
            let (x, y) = (w.players[0].ship.x, w.players[0].ship.y);
            w.arena.weapons.bomb_safety = safety;
            w.arena.weapons.proximity_distance = 3;
            w.players[2].ship.x = 0;
            let other = &mut w.players[1].ship;
            (other.x, other.y, other.vx, other.vy) = (x + off * UNITS_PER_PIXEL, y, 0, 0);
            let ship = &mut w.players[0].ship;
            (ship.bombs, ship.thors, ship.vx, ship.vy) = (1, 1, 0, 0);
            if prox {
                ship.capability |= flags::PROXIMITY;
            }
            w.step(&[press(key)]);
            w.events.iter().any(|e| matches!(e, Event::Fired { .. }))
        };
        let bomb = |i: &mut Input| i.bomb = true;
        assert!(!fires(53, true, true, bomb) && fires(54, true, true, bomb));
        assert!(!fires(17, false, true, bomb) && fires(18, false, true, bomb));
        let mine = |i: &mut Input| i.mine = true;
        assert!(!fires(53, true, true, mine) && fires(54, true, true, mine));
        let thor = |i: &mut Input| i.thor = true;
        assert!(!fires(107, true, true, thor) && fires(108, true, true, thor));
        assert!(fires(5, true, false, bomb), "the zone doesn't ask for it");
    }

    #[test]
    fn a_green_goes_to_teammates_of_little_bounty() {
        let mut w = World::new(TileMap::empty());
        for f in [0, 0, 0, 0, 1, 0] {
            w.add_player(ShipKind::Warbird, f);
        }
        w.ships[0].weapons.prize_share_limit = 10;
        for _ in 0..2 {
            w.step(&[]);
        }
        for p in &mut w.players {
            p.ship.bounty = 0;
            p.ship.repels = 0;
        }
        w.players[2].ship.bounty = 10;
        w.players[3].ship.safe = true;
        (w.players[5].ship.bounty, w.players[5].attached_to) = (10, Some(0));
        let repel = Prize::Repel as i32;
        w.share_prize(0, repel);
        let has: Vec<u8> = w.players.iter().map(|p| p.ship.repels).collect();
        // Not the taker himself, a rich one, one in a safe zone or an enemy; but
        // whoever rides on him.
        assert_eq!(has, [0, 1, 0, 0, 0, 1]);
        assert_eq!(w.players[1].ship.bounty, 1);
        assert!(w
            .events
            .iter()
            .all(|e| !matches!(e, Event::PrizeTaken { shared: false, .. })));
        // Warps, and for all but the rider super, shields, glue and bricks.
        w.share_prize(0, Prize::Shields as i32);
        assert_eq!(w.players[1].ship.shield_ticks, 0);
        let at = (w.players[1].ship.x, w.players[1].ship.y);
        w.share_prize(0, Prize::Warp as i32);
        assert_eq!((w.players[1].ship.x, w.players[1].ship.y), at);
        // The zone keeps thors to who takes them.
        w.arena.weapons.dont_share = [true, false, false];
        w.share_prize(0, Prize::Thor as i32);
        assert_eq!(w.players[1].ship.thors, 0);
        // Killer Wasp as it was.
        w.own_rules = true;
        w.share_prize(0, repel);
        assert_eq!(w.players[1].ship.repels, 1);
    }

    #[test]
    fn a_ship_lives_on_with_nothing_left() {
        for (own_rules, lives) in [(false, true), (true, false)] {
            let mut w = three_players();
            w.own_rules = own_rules;
            w.arena.weapons.exact_damage = true;
            let hit = |w: &World| Explosion {
                kind: WeaponKind::Bullet(BulletWeapon {
                    level: 0,
                    multi: false,
                    link: None,
                }),
                x: w.players[1].ship.x,
                y: w.players[1].ship.y,
                owner: 0,
                frequency: 0,
                hit_player: Some(1),
                remaining_ticks: 100,
                harmless: false,
                fired_tick: 0,
                flown: 100,
            };
            w.players[1].ship.energy = w.arena.weapons.bullet_damage_level as u32;
            let e = hit(&w);
            w.apply_damage(1, &e);
            assert_eq!(w.players[1].ship.energy, 0);
            assert_eq!(!w.players[1].is_dead(), lives);
            if lives {
                let e = hit(&w);
                w.apply_damage(1, &e);
                assert!(w.players[1].is_dead(), "the next one kills");
            }
        }
    }

    #[test]
    fn a_hit_on_a_full_ship_knocks_nothing_off() {
        // Whether any of many hits cost something, at so much less than all.
        let loses = |less: u32| {
            let mut w = three_players();
            w.ships[0].weapons.damage_factor = 1;
            w.arena.weapons.exact_damage = true;
            (0..3000u32).any(|t| {
                w.tick = t;
                w.events.clear();
                let ship = &mut w.players[1].ship;
                (ship.bounty, ship.max_energy) = (50, 20_000_000);
                ship.energy = ship.max_energy - less * ENERGY_UNITS;
                let e = Explosion {
                    kind: WeaponKind::Bullet(BulletWeapon {
                        level: 2,
                        multi: false,
                        link: None,
                    }),
                    x: ship.x,
                    y: ship.y,
                    owner: 0,
                    frequency: 0,
                    hit_player: Some(1),
                    remaining_ticks: 100,
                    harmless: false,
                    fired_tick: 0,
                    flown: 100,
                };
                w.apply_damage(1, &e);
                (w.events.iter())
                    .any(|e| matches!(e, Event::Notice { text, .. } if text.contains("DAMAGE")))
            })
        };
        assert!(!loses(0) && !loses(10) && loses(11));
    }

    #[test]
    fn bouncing_bombs_hurt_by_their_percentage_all_the_way() {
        let damage = |bounces: u32, left: u32, own_rules: bool| {
            let mut w = three_players();
            w.own_rules = own_rules;
            w.arena.weapons.bouncing_bomb_damage_percent = 500;
            let ship = &mut w.players[1].ship;
            (ship.max_energy, ship.energy) = (20_000_000, 20_000_000);
            let (x, y) = (ship.x, ship.y);
            let mut b = BombWeapon::new(0, false, false, bounces);
            b.remaining_bounces = left;
            w.players[0].ship.x = 0;
            let e = Explosion {
                kind: WeaponKind::Bomb(b),
                x,
                y,
                owner: 0,
                frequency: 0,
                hit_player: Some(1),
                remaining_ticks: 100,
                harmless: false,
                fired_tick: 0,
                flown: 100,
            };
            w.apply_damage(1, &e);
            20_000 - w.players[1].ship.energy / ENERGY_UNITS
        };
        let whole = damage(0, 0, false);
        assert!(damage(1, 1, false) < whole && damage(1, 0, false) < whole);
        assert_eq!(
            damage(1, 0, true),
            damage(0, 0, true),
            "Killer Wasp as it was"
        );
    }

    #[test]
    fn a_good_kill_gives_a_flagger_his_time_back() {
        let time = |bounty: u16, flags: u16, own_rules: bool| {
            let mut w = three_players();
            w.own_rules = own_rules;
            (
                w.arena.flags.flag_drop_delay,
                w.arena.flags.flag_drop_reset_reward,
            ) = (1000, 20);
            w.arena.kill_points.fixed = -1;
            let ship = &mut w.players[0].ship;
            (ship.flags, ship.flag_timer) = (1, 5);
            let other = &mut w.players[1].ship;
            (other.bounty, other.flags) = (bounty, flags);
            w.kill(1, 0);
            w.players[0].ship.flag_timer
        };
        assert_eq!((time(19, 0, false), time(20, 0, false)), (5, 1000));
        assert_eq!(time(1, 2, false), 1000, "he carried flags");
        assert_eq!(time(50, 0, true), 5, "Killer Wasp as it was");
    }

    #[test]
    fn damage_costs_bounty_and_takes_without_it_too() {
        // (bounty left, something lost) after the first hit that takes.
        let after = |bounty: u16| {
            let mut w = three_players();
            w.ships[0].weapons.damage_factor = 1;
            (0..5000u32).find_map(|t| {
                w.tick = t;
                let ship = &mut w.players[1].ship;
                (ship.bounty, ship.max_energy, ship.energy) = (bounty, 90_000_000, 20_000_000);
                (ship.repels, ship.guns) = (3, 3);
                let e = Explosion {
                    kind: WeaponKind::Bullet(BulletWeapon {
                        level: 2,
                        multi: false,
                        link: None,
                    }),
                    x: ship.x,
                    y: ship.y,
                    owner: 0,
                    frequency: 0,
                    hit_player: Some(1),
                    remaining_ticks: 100,
                    harmless: false,
                    fired_tick: 0,
                    flown: 100,
                };
                w.apply_damage(1, &e);
                let ship = &w.players[1].ship;
                let lost = ship.repels == 2 || ship.guns == 2;
                lost.then_some(ship.bounty)
            })
        };
        assert_eq!((after(50), after(0)), (Some(49), Some(0)));
    }

    #[test]
    fn a_bad_green_adds_no_bounty() {
        let mut w = world();
        w.players[0].ship.bounty = 7;
        w.take_prize(0, -(Prize::FullCharge as i32));
        assert_eq!(w.players[0].ship.bounty, 7);
        w.take_prize(0, Prize::FullCharge as i32);
        assert_eq!(w.players[0].ship.bounty, 8);
    }

    #[test]
    fn your_own_bomb_leaves_nothing_and_you_live_on() {
        let mut w = world();
        let ship = &mut w.players[0].ship;
        ship.energy = 5_000;
        let e = Explosion {
            kind: WeaponKind::Bomb(BombWeapon::new(2, false, false, 0)),
            x: ship.x,
            y: ship.y,
            owner: 0,
            frequency: 0,
            hit_player: None,
            remaining_ticks: 100,
            harmless: false,
            fired_tick: 0,
            flown: 100,
        };
        w.apply_damage(0, &e);
        assert!(w.players[0].ship.energy == 0 && !w.players[0].is_dead());
        // And it comes back.
        for _ in 0..200 {
            w.step(&[]);
        }
        assert_eq!(w.players[0].ship.energy, 80 * ENERGY_UNITS);
    }

    #[test]
    fn a_flaggers_bombs_have_their_own_delay_and_the_usual_price() {
        let fire = |flags: u16, own_rules: bool| {
            let mut w = world();
            w.own_rules = own_rules;
            (
                w.arena.flags.flagger_bomb_fire_delay,
                w.arena.flags.flagger_bomb_upgrade,
            ) = (30, true);
            w.arena.flags.flagger_fire_cost_percent = 1000;
            let weapons = &mut w.ships[0].weapons;
            (weapons.bomb_fire_delay, weapons.bomb_fire_energy_upgrade) = (100, 50);
            let ship = &mut w.players[0].ship;
            (ship.bombs, ship.flags, ship.recharge) = (1, flags, 0);
            let before = ship.energy;
            w.step(&[press(|i| i.bomb = true)]);
            let ship = &w.players[0].ship;
            let level = w.weapons.list[0].kind.bomb().unwrap().level;
            (ship.bomb_cooldown, before - ship.energy, level)
        };
        let (wait, cost, _) = fire(0, false);
        assert_eq!(wait, 100);
        assert_eq!(fire(1, false), (30, cost, 1));
        assert_eq!(
            fire(1, true),
            (130, cost + 50_000, 1),
            "Killer Wasp as it was"
        );
    }

    #[test]
    fn a_thors_blast_is_five_steps_wide() {
        let hurts = |off: i64, own_rules: bool| {
            let mut w = three_players();
            w.own_rules = own_rules;
            w.arena.weapons.bomb_explode_pixels = 80;
            w.players[0].ship.x = 0;
            let ship = w.players[1].ship;
            let e = Explosion {
                kind: WeaponKind::Thor(BombWeapon::new(0, false, false, 0)),
                x: ship.x - off * UNITS_PER_PIXEL,
                y: ship.y,
                owner: 0,
                frequency: 0,
                hit_player: None,
                remaining_ticks: 100,
                harmless: false,
                fired_tick: 0,
                flown: 100,
            };
            w.apply_damage(1, &e);
            w.players[1].ship.energy < ship.energy
        };
        assert!(hurts(399, false) && !hurts(400, false));
        assert!(hurts(319, true) && !hurts(320, true));
    }

    #[test]
    fn weapons_wait_after_a_portal_and_a_brick() {
        for own_rules in [false, true] {
            let wait = |f: fn(&mut Input)| {
                let mut w = world();
                w.own_rules = own_rules;
                w.ships[0].weapons.bomb_fire_delay = 120;
                let ship = &mut w.players[0].ship;
                (ship.portals, ship.bricks) = (1, 1);
                w.step(&[press(f)]);
                let ship = &w.players[0].ship;
                assert_eq!(ship.portals + ship.bricks, 1);
                ship.bullet_cooldown
            };
            let (portal, brick) = if own_rules { (0, 0) } else { (50, 120) };
            assert_eq!(wait(|i| i.portal = true), portal);
            assert_eq!(wait(|i| i.brick = true), brick);
        }
    }

    #[test]
    fn of_two_emps_the_longer_stays() {
        for (own_rules, longer) in [(false, true), (true, false)] {
            let mut w = three_players();
            w.own_rules = own_rules;
            w.arena.weapons.ebomb_shutdown_time = 100;
            w.players[0].ship.x = 0;
            let ship = &mut w.players[1].ship;
            (ship.max_energy, ship.energy, ship.emp_ticks) = (90_000_000, 90_000_000, 5000);
            let e = Explosion {
                kind: WeaponKind::Bomb(BombWeapon::new(0, false, true, 0)),
                x: ship.x,
                y: ship.y,
                owner: 0,
                frequency: 0,
                hit_player: None,
                remaining_ticks: 100,
                harmless: false,
                fired_tick: 0,
                flown: 100,
            };
            w.apply_damage(1, &e);
            assert_eq!(w.players[1].ship.emp_ticks == 5000, longer);
        }
    }

    #[test]
    fn a_turn_begins_at_half_speed() {
        let steps = |own_rules: bool| {
            let mut w = world();
            w.own_rules = own_rules;
            w.players[0].ship.rotation = 20_000;
            let rate = i64::from(w.players[0].ship.rotation_rate);
            let mut turn = |go: bool| {
                let before = w.players[0].ship.rotation;
                w.step(&[press(|i| i.right = go)]);
                w.players[0].ship.rotation - before
            };
            let slow = (0..30).take_while(|_| turn(true) == rate / 2).count();
            assert_eq!(turn(true), rate);
            turn(false);
            (slow, turn(true) == rate / 2)
        };
        assert_eq!(steps(false), (14, true), "and again after a break");
        assert_eq!(steps(true), (0, false), "Killer Wasp as it was");
        // What the bots count on.
        for units in [300, 1_500, 9_000] {
            let mut w = world();
            w.players[0].ship.rotation = 20_000;
            let wants = w.players[0].ship.ticks_to_turn(units, true);
            for _ in 0..wants {
                w.step(&[press(|i| i.right = true)]);
            }
            let ship = &w.players[0].ship;
            let left = units - (ship.rotation - 20_000);
            assert!(
                (0..=i64::from(ship.rotation_rate)).contains(&left),
                "{units}: {left}"
            );
        }
    }

    #[test]
    fn a_ship_with_its_engines_shut_down_turns_slowly() {
        let turn = |shut: u32, own_rules: bool| {
            let mut w = world();
            w.own_rules = own_rules;
            let ship = &mut w.players[0].ship;
            (ship.shutdown_ticks, ship.rotation, ship.turning) = (shut, 20_000, 20);
            let rate = ship.rotation_rate;
            w.step(&[press(|i| i.right = true)]);
            let ship = &w.players[0].ship;
            assert_eq!(ship.rotation_rate, rate, "it gets its own back");
            (ship.rotation - 20_000, i64::from(rate))
        };
        assert_eq!(turn(100, false).0, 33);
        let (by, rate) = turn(0, false);
        assert!(by == rate && rate > 33);
        let (by, rate) = turn(100, true);
        assert_eq!(by, rate, "Killer Wasp as it was");
    }

    #[test]
    fn the_start_square_grows_with_the_crowd() {
        use crate::spawn::crowd;
        let arena = crate::settings::ArenaSettings::svs();
        let map = TileMap::empty();
        let wide = |players: u32, original: bool| {
            let x = |s: i32| spawn_tile(&arena, &map, 14, 0, crowd(players, original), s * 7919).0;
            let all: Vec<i64> = (1..3000).map(x).collect();
            all.iter().max().unwrap() - all.iter().min().unwrap()
        };
        assert_eq!(wide(7, true), wide(7, false));
        // 0x2000 / 96 = 85 tiles more for every eight.
        let more = wide(8, true) - wide(7, true);
        assert!((75..=95).contains(&more), "{more}");
        assert!(wide(16, false) - wide(7, false) < 15);
    }

    fn sniper() -> World {
        let mut w = World::new(TileMap::empty());
        w.apply_cfg(&crate::cfg::Cfg::parse(include_str!(
            "../../../assets/ships/sniper.conf"
        )));
        w.add_player(ShipKind::Warbird, 0);
        w.add_player(ShipKind::Spider, 1);
        for _ in 0..3 {
            w.step(&[]);
        }
        w
    }

    /// What the program of 1996 does (owner, 2027-01-02: yes).
    #[test]
    fn sniper_ships_turn_as_in_1996() {
        let turn = |glued: u32, shift: bool| {
            let mut w = sniper();
            let ship = &mut w.players[0].ship;
            (ship.shutdown_ticks, ship.rotation, ship.recharge) = (glued, 20_000, 0);
            ship.energy = ship.max_energy;
            let before = ship.energy;
            w.step(&[press(|i| {
                (i.right, i.forward, i.afterburner) = (true, true, shift);
            })]);
            let ship = &w.players[0].ship;
            (ship.rotation - 20_000, before - ship.energy)
        };
        let own = i64::from(sniper().players[0].ship.rotation_rate);
        assert_eq!(turn(0, false), (own, 0));
        let (by, cost) = turn(0, true);
        assert!(by == 66 && cost > 0);
        assert_eq!(
            turn(500, true),
            (33, 0),
            "glued: slowly, and no afterburner"
        );
    }

    #[test]
    fn sniper_bonuses_and_shrapnel_are_as_in_1996() {
        let mut w = sniper();
        for id in [0, 1] {
            w.take_prize(id, Prize::Cloak as i32);
        }
        let has = |w: &World, id: usize| w.players[id].ship.capability;
        assert!(has(&w, 0) & flags::GHOST != 0 && has(&w, 0) & flags::CLOAK == 0);
        assert!(has(&w, 1) & flags::CLOAK != 0);

        // Warping leaves nothing, and nothing is enough to live.
        let ship = &mut w.players[0].ship;
        (ship.energy, ship.recharge) = (ship.max_energy, 0);
        w.step(&[press(|i| i.warp = true)]);
        assert!(w.events.contains(&Event::Warped { player: 0 }));
        assert!(w.players[0].ship.energy == 0 && !w.players[0].is_dead());

        let mut damage = |flown: u32| {
            let ship = &mut w.players[0].ship;
            ship.energy = ship.max_energy;
            let e = Explosion {
                kind: WeaponKind::Shrapnel {
                    level: 0,
                    bouncing: false,
                },
                x: ship.x,
                y: ship.y,
                owner: 1,
                frequency: 1,
                hit_player: Some(0),
                remaining_ticks: 500 - flown,
                harmless: false,
                fired_tick: 0,
                flown,
            };
            w.apply_damage(0, &e);
            (w.players[0].ship.max_energy - w.players[0].ship.energy) / ENERGY_UNITS
        };
        let all: Vec<u32> = (0..300).map(|_| damage(100)).collect();
        assert!(all.iter().max().unwrap() > &200 && all.iter().min().unwrap() < &20);
        assert_eq!(damage(20), 0, "its first quarter second");

        // Ordinary bonuses: one try every five seconds, in the middle, never a
        // bad one, for 60 to 130 seconds.
        let mut w = sniper();
        w.greens.list.clear();
        w.greens.set_seed(99);
        for p in &mut w.players {
            p.ship.x = 0;
        }
        let mut seen = std::collections::BTreeSet::new();
        for t in 0..60_000 {
            w.greens.tick(&[], &w.arena, &w.map, 2);
            assert!(w.greens.list.len() <= 16);
            for g in &w.greens.list {
                assert!((380..=643).contains(&g.x) && (380..=643).contains(&g.y));
                assert!((1..=21).contains(&g.prize_id) && g.remaining_ticks < 13_000);
                if g.age_ticks == 0 {
                    assert!(g.remaining_ticks >= 6_000 && t % 500 == 499, "{t}");
                }
                seen.insert(g.prize_id);
            }
        }
        assert!(seen.len() > 15, "{seen:?}");
    }

    #[test]
    fn rocket_pushes_forward_fast() {
        let mut w = world();
        w.players[0].ship.rockets = 1;
        w.step(&[press(|i| i.rocket = true)]);
        assert!(w.events.contains(&Event::RocketStarted { player: 0 }));
        for _ in 0..300 {
            w.step(&[Input::NONE]);
        }
        let sh = &w.players[0].ship;
        let speed_sq = sh.vx * sh.vx + sh.vy * sh.vy;
        assert!(
            speed_sq > (sh.speed as i64).pow(2),
            "rocket should beat top speed"
        );
    }

    #[test]
    fn toggles_cost_energy_and_report() {
        let mut w = world();
        w.players[0].ship.capability |= flags::STEALTH;
        w.step(&[press(|i| i.stealth = true)]);
        assert!(w.events.contains(&Event::Toggled {
            player: 0,
            flag: flags::STEALTH,
            on: true
        }));
        assert!(w.players[0].ship.status & flags::STEALTH != 0);
        // No capability: nothing happens.
        w.step(&[press(|i| i.cloak = true)]);
        assert!(w.players[0].ship.status & flags::CLOAK == 0);
    }

    #[test]
    fn bricks_make_a_wall_across_the_ship() {
        let mut w = world();
        w.arena.weapons.brick_mode = BrickMode::Lateral;
        w.players[0].ship.bricks = 1;
        w.players[0].ship.rotation = 0; // facing up: wall goes sideways
        w.step(&[press(|i| i.brick = true)]);
        let n = w.map.bricks.len();
        assert_eq!(n, w.arena.weapons.brick_span as usize);
        let y = w.map.bricks[0].y;
        assert!(w.map.bricks.iter().all(|b| b.y == y && b.frequency == 0));
        // Own team passes, others don't.
        let b = w.map.bricks[0];
        assert!(!w.map.is_solid_for(b.x, b.y, 0));
        assert!(w.map.is_solid_for(b.x, b.y, 1));
    }

    /// Drop a 10-tile brick from tile (512, 512) facing `rotation`; the bricks'
    /// tiles, sorted.
    fn drop_at(w: &mut World, rotation: i64) -> Vec<(i64, i64)> {
        w.arena.weapons.brick_span = 10;
        let s = &mut w.players[0].ship;
        s.x = 512 * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        s.y = 512 * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        (s.vx, s.vy, s.rotation, s.bricks) = (0, 0, rotation, 1);
        w.step(&[press(|i| i.brick = true)]);
        let mut t: Vec<_> = w.map.bricks.iter().map(|b| (b.x, b.y)).collect();
        t.sort();
        t
    }

    fn tiles(xs: impl Iterator<Item = i64>, y: impl Fn(i64) -> (i64, i64)) -> Vec<(i64, i64)> {
        let mut t: Vec<_> = xs.map(y).collect();
        t.sort();
        t
    }

    #[test]
    fn bricks_default_to_vie_and_seal_to_the_nearest_wall() {
        // ASSS bricks.c BRICK_VIE (the default, owner 2026-12-08): the
        // wall starts beside the closest wall within BrickSpan and runs
        // away from it.
        let mut w = world();
        assert_eq!(w.arena.weapons.brick_mode, BrickMode::Vie);
        for y in 490..540 {
            w.map.set(510, y, 1);
        }
        let got = drop_at(&mut w, 0);
        assert_eq!(got, tiles(511..=520, |x| (x, 512)));
    }

    #[test]
    fn vie_bricks_count_bricks_as_walls() {
        let mut w = world();
        for y in 500..525 {
            w.map.bricks.push(Brick {
                x: 514,
                y,
                frequency: 0,
                remaining_ticks: 999,
            });
        }
        drop_at(&mut w, 0);
        let new: Vec<_> = w
            .map
            .bricks
            .iter()
            .filter(|b| b.x != 514)
            .map(|b| (b.x, b.y))
            .collect();
        // Closest wall is the brick column to the right: the wall runs left.
        assert_eq!(new.len(), 10);
        assert!(new
            .iter()
            .all(|&(x, y)| y == 512 && (504..=513).contains(&x)));
    }

    #[test]
    fn ahead_lateral_and_cage_bricks() {
        let mut w = world();
        w.arena.weapons.brick_mode = BrickMode::Ahead;
        assert_eq!(drop_at(&mut w, 0), tiles(503..=512, |y| (512, y)));
        let mut w = world();
        w.arena.weapons.brick_mode = BrickMode::Lateral;
        assert_eq!(drop_at(&mut w, 0), tiles(508..=517, |x| (x, 512)));
        let mut w = world();
        w.arena.weapons.brick_mode = BrickMode::Cage;
        let got = drop_at(&mut w, 0);
        let mut want: Vec<(i64, i64)> = (507..=517)
            .flat_map(|i| [(i, 507), (i, 517), (507, i), (517, i)])
            .collect();
        want.sort();
        want.dedup();
        assert_eq!(got, want);
    }

    #[test]
    fn greens_appear_and_are_picked_up() {
        let mut w = world();
        w.greens.set_seed(7);
        for _ in 0..301 {
            w.step(&[Input::NONE]);
        }
        assert_eq!(w.greens.list.len(), 1);
        // Put the ship on the green.
        let g = w.greens.list[0];
        w.players[0].ship.x = g.x * UNITS_PER_TILE + 8000;
        w.players[0].ship.y = g.y * UNITS_PER_TILE + 8000;
        w.players[0].ship.vx = 0;
        w.players[0].ship.vy = 0;
        let bounty = w.players[0].ship.bounty;
        w.step(&[Input::NONE]);
        assert!(w
            .events
            .iter()
            .any(|e| matches!(e, Event::PrizeTaken { player: 0, .. })));
        assert_eq!(w.players[0].ship.bounty, bounty + 1);
        assert!(w.greens.list.iter().all(|x| (x.x, x.y) != (g.x, g.y)));
    }

    #[test]
    fn deterministic() {
        let run = || {
            let mut w = world();
            let mut log = Vec::new();
            for t in 0..2000u32 {
                let i = Input {
                    forward: t % 300 < 200,
                    right: t % 70 < 20,
                    bullet: t % 5 == 0,
                    bomb: t % 97 == 0,
                    ..Input::NONE
                };
                w.step(&[i]);
                log.push((w.players[0].ship, w.weapons.list.len()));
            }
            log
        };
        assert_eq!(run(), run());
    }

    fn svs_world() -> World {
        let map = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
        let mut w = World::new(map);
        w.add_player(ShipKind::Warbird, 0);
        w.step(&[Input::NONE]); // appear
        w
    }

    #[test]
    fn svs_wormhole_pulls_a_ship_in_and_sends_it_away() {
        let mut w = svs_world();
        let wh = *w
            .map
            .objects
            .iter()
            .find(|o| o.id == crate::map::TILE_WORMHOLE)
            .unwrap();
        let (cx, cy) = ((wh.x + 2) * 16 + 8, (wh.y + 2) * 16 + 8);
        // Resting 10 tiles to the right of the centre, keys untouched.
        let p = &mut w.players[0];
        p.ship.x = (cx + 160) * UNITS_PER_PIXEL;
        p.ship.y = cy * UNITS_PER_PIXEL;
        p.ship.vx = 0;
        p.ship.vy = 0;
        w.step(&[Input::NONE]);
        assert!(w.players[0].ship.vx < 0, "pulled left");
        // Left alone it falls in, comes out somewhere else and keeps 20%
        // of its (full) energy.
        let full = w.players[0].ship.max_energy;
        let mut warped = false;
        for _ in 0..2000 {
            w.step(&[Input::NONE]);
            if w.events.contains(&Event::Warped { player: 0 }) {
                warped = true;
                break;
            }
        }
        assert!(warped, "never reached the centre");
        let sh = &w.players[0].ship;
        assert!(!sh.in_wormhole(&w.map));
        assert_eq!((sh.vx, sh.vy), (0, 0));
        assert!(sh.energy <= full / 5 + 1000, "energy {}", sh.energy);
    }

    #[test]
    fn a_wormhole_keeps_its_destination_for_switch_time() {
        // Where a ship comes out that goes in at `clock`, by its own count
        // `tick` (tiles).
        let out = |keeps: u32, clock: u32, tick: u32, own_rules: bool| {
            let mut w = svs_world();
            w.arena.weapons.wormhole_switch_time = keeps;
            w.own_rules = own_rules;
            (w.tick, w.clock_ahead) = (tick, clock.wrapping_sub(tick));
            let holes = &w.map.objects;
            let wh = *(holes.iter().find(|o| o.id == crate::map::TILE_WORMHOLE)).unwrap();
            let ship = &mut w.players[0].ship;
            ship.x = (wh.x + 2) * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
            ship.y = (wh.y + 2) * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
            (ship.vx, ship.vy) = (0, 0);
            w.step(&[Input::NONE]);
            assert!(w.events.contains(&Event::Warped { player: 0 }));
            let ship = &w.players[0].ship;
            (ship.x / UNITS_PER_TILE, ship.y / UNITS_PER_TILE)
        };
        let far = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs().max((a.1 - b.1).abs());
        // (A wall where he would come out means another place, as in
        // Continuum: so most, not all.)
        let near = |keeps, own_rules| {
            let all = (0..40u32).filter(|n| {
                let first = 1_000_000 + n * 1000;
                let one = out(keeps, first + 3, 77 + n, own_rules);
                let other = out(keeps, first + 990, 50_000 + 7 * n, own_rules);
                far(one, other) < 20
            });
            all.count()
        };
        assert!(near(1000, false) >= 30, "{}", near(1000, false));
        assert!(near(0, false) <= 8, "another each time");
        assert!(near(1000, true) <= 8, "Killer Wasp as it was");
        // And then it changes.
        let places: Vec<_> = (0..10).map(|n| out(1000, 1000 * n + 5, 9, false)).collect();
        assert!(places.windows(2).filter(|p| far(p[0], p[1]) >= 20).count() >= 7);
    }

    #[test]
    fn a_moving_ship_drops_a_death_green_where_it_died() {
        let mut w = world();
        let (x, y) = (500 * UNITS_PER_TILE + 3_456, 520 * UNITS_PER_TILE + 7_890);
        let p = &mut w.players[0];
        p.ship.x = x;
        p.ship.y = y;
        p.ship.vx = 300;
        w.kill(0, 0);
        assert!(w.players[0].is_dead());
        assert_eq!(w.greens.list.len(), 1);
        let g = w.greens.list[0];
        assert_eq!((g.px, g.py, g.x, g.y), (x, y, 500, 520));
        // SVS DeathPrizeTime 800 (8 s), never a bad prize.
        assert_eq!(g.remaining_ticks, 800);
        assert!(g.prize_id > 0);
        // It lasts 8 s, then it's gone.
        for _ in 0..800 {
            w.step(&[Input::NONE]);
        }
        assert!(w.greens.list.iter().all(|x| (x.px, x.py) != (g.px, g.py)));
        // A resting ship drops nothing.
        let mut w = world();
        w.players[0].ship.vx = 0;
        w.players[0].ship.vy = 0;
        w.kill(0, 0);
        assert!(w.greens.list.is_empty());
    }

    #[test]
    fn sniper_moving_enemy_drops_a_tile_aligned_bonus() {
        let mut w = world();
        w.apply_cfg(&crate::cfg::Cfg::parse(include_str!(
            "../../../assets/ships/sniper.conf"
        )));
        let enemy = w.add_player(ShipKind::Javelin, 1) as usize;
        let (x, y) = (500 * UNITS_PER_TILE + 3456, 520 * UNITS_PER_TILE + 7890);
        w.players[enemy].ship.x = x;
        w.players[enemy].ship.y = y;
        w.players[enemy].ship.vx = 300;
        w.kill(enemy, 0);
        assert_eq!(w.greens.list.len(), 1);
        let g = w.greens.list[0];
        assert_eq!((g.x, g.y), (500, 520));
        assert_eq!((g.px, g.py), (500 * UNITS_PER_TILE, 520 * UNITS_PER_TILE));
        assert_eq!(g.remaining_ticks, 800);
        assert_eq!(g.age_ticks, 0);
        assert!(g.prize_id > 0);
        w.greens.tick(&[], &w.arena, &w.map, 1);
        assert_eq!(w.greens.list[0].age_ticks, 1);
        w.kill(enemy, 0);
        assert_eq!(
            w.greens.list.len(),
            1,
            "no duplicate bonus on the same tile"
        );
        w.greens.list.clear();
        w.map.set(500, 520, 1);
        w.kill(enemy, 0);
        assert!(w.greens.list.is_empty(), "no bonus on an occupied tile");
        w.map.set(500, 520, 0);
        w.players[enemy].ship.vx = 0;
        w.players[enemy].ship.vy = 0;
        w.kill(enemy, 0);
        assert!(w.greens.list.is_empty(), "stationary ship drops nothing");
    }

    #[test]
    fn teamkill_prize_when_the_zone_asks_for_it() {
        let mut w = world();
        w.arena.weapons.use_teamkill_prize = true;
        w.arena.weapons.teamkill_prize = 5; // Cloak
        w.players[0].ship.vx = 100;
        w.kill(0, 0); // killed by itself: same team
        assert_eq!(w.greens.list[0].prize_id, 5);
    }

    #[test]
    fn death_greens_are_picked_up_at_their_exact_place() {
        let mut w = world();
        let g = (511 * UNITS_PER_TILE + 8_000, 511 * UNITS_PER_TILE + 8_000);
        let arena = w.arena;
        w.greens.drop_death_green(g.0, g.1, 3, &arena);
        // Ship (radius 14 px) with its edge exactly at the green's corner.
        let p = &mut w.players[0];
        p.ship.x = g.0 - 14_000;
        p.ship.y = g.1 + 8_000;
        p.ship.vx = 0;
        p.ship.vy = 0;
        w.step(&[Input::NONE]);
        assert_eq!(w.greens.list.len(), 1, "not touching yet");
        w.players[0].ship.x += 1;
        w.step(&[Input::NONE]);
        assert!(w.greens.list.is_empty());
    }
}

#[cfg(test)]
mod region_effect_tests {
    use super::*;
    use crate::elvl::Region;
    use crate::region::world_with;
    use crate::weapon::BombWeapon;

    fn flagged(f: impl Fn(&mut Region)) -> Region {
        let mut r = Region::rect("R", 595, 595, 605, 605);
        f(&mut r);
        r
    }

    /// Run until the next region check.
    fn to_check(w: &mut World) {
        loop {
            w.step(&[]);
            if w.tick.is_multiple_of(w.arena.region_check_interval) {
                return;
            }
        }
    }

    /// Me (0, freq 0) at (600, 600) and an enemy (1, freq 1) at `enemy`.
    fn duel(regions: Vec<Region>, enemy: (i64, i64)) -> World {
        let mut w = world_with(regions);
        w.add_player(ShipKind::Warbird, 1);
        w.step(&[]);
        w.warp_to_tile(1, enemy.0, enemy.1, false);
        w.warp_to_tile(0, 600, 600, false);
        to_check(&mut w);
        w
    }

    #[test]
    fn no_antiwarp_region_stops_nobody() {
        for (region, stopped) in [(true, false), (false, true)] {
            let regions = if region {
                vec![Region {
                    no_antiwarp: true,
                    ..Region::rect("N", 610, 600, 610, 600)
                }]
            } else {
                vec![]
            };
            let mut w = duel(regions, (610, 600));
            w.players[1].ship.status |= flags::ANTIWARP;
            assert_eq!(w.antiwarped(0), stopped, "region {region}");
        }
    }

    /// Warp, portal and attaching say whose antiwarp it is; the settling
    /// after a warp says nothing, and neither does a warp that works.
    #[test]
    fn who_is_stopped_by_antiwarp_is_told_by_whom() {
        let warp = Input {
            warp: true,
            ..Input::NONE
        };
        let portal = Input {
            portal: true,
            ..Input::NONE
        };
        let engaged = Event::AntiwarpEngaged { player: 0, by: 1 };
        for input in [warp, portal] {
            let mut w = duel(vec![], (610, 600));
            w.players[0].ship.portals = 1;
            w.players[1].ship.status |= flags::ANTIWARP;
            w.step(&[input]);
            assert_eq!(w.events.iter().filter(|e| **e == engaged).count(), 1);
            assert!(!w.events.contains(&Event::Warped { player: 0 }));
            assert_eq!(w.players[0].ship.portals, 1);
            w.players[0].ship.fake_antiwarp_ticks = 50;
            w.step(&[input]);
            assert!(!w.events.contains(&engaged));
            let mut w = duel(vec![], (610, 600));
            w.players[0].ship.portals = 1;
            w.step(&[input]);
            assert!(!w.events.contains(&engaged));
        }
        // To a teammate.
        let mut w = duel(vec![], (610, 600));
        let mate = w.add_player(ShipKind::Warbird, 0);
        w.step(&[]);
        w.players[1].ship.status |= flags::ANTIWARP;
        w.ships[ShipKind::Warbird.index()].weapons.turret_limit = 2;
        w.players[0].ship.energy = w.players[0].ship.max_energy;
        w.players[0].ship.bounty = 999;
        w.step(&[Input {
            attach: Some(mate),
            ..Input::NONE
        }]);
        assert!(w.events.contains(&engaged), "{:?}", w.events);
        assert_eq!(w.players[0].attached_to, None);
    }

    /// A circle around the enemy's ship, within what the radar shows
    /// (nullspace `IsAntiwarped`, `Radar::InRadarView`).
    #[test]
    fn antiwarp_reaches_in_a_square() {
        let stopped = |enemy: (i64, i64)| {
            let mut w = duel(vec![], (610, 600));
            w.arena.weapons.antiwarp_pixels = 3200;
            w.players[1].ship.status |= flags::ANTIWARP;
            for (i, at) in [(500, 500), enemy].into_iter().enumerate() {
                w.players[i].ship.x = at.0 * UNITS_PER_TILE;
                w.players[i].ship.y = at.1 * UNITS_PER_TILE;
            }
            w.antiwarped(0)
        };
        // 200 tiles across and down, the last one not; more than the radar shows.
        for (enemy, yes) in [
            ((699, 500), true),
            ((700, 500), false),
            ((699, 301), true),
            ((500, 300), false),
        ] {
            assert_eq!(stopped(enemy), yes, "{enemy:?}");
        }
    }

    #[test]
    fn killer_wasps_antiwarp_reaches_in_a_circle_and_on_the_radar() {
        let stopped = |px: i16, me: (i64, i64), enemy: (i64, i64)| {
            let mut w = duel(vec![], (610, 600));
            w.own_rules = true;
            w.arena.weapons.antiwarp_pixels = px;
            w.players[1].ship.status |= flags::ANTIWARP;
            for (i, at) in [me, enemy].into_iter().enumerate() {
                w.players[i].ship.x = at.0 * UNITS_PER_TILE;
                w.players[i].ship.y = at.1 * UNITS_PER_TILE;
            }
            w.antiwarped(0)
        };
        // 1600 pixels: 100 tiles, the last one too.
        let mid = (500, 500);
        for (enemy, yes) in [
            ((600, 500), true),
            ((601, 500), false),
            ((500, 400), true),
            ((560, 580), true),
            ((561, 580), false),
            // At my height, far away: this one used to stop me.
            ((900, 500), false),
            ((500, 20), false),
        ] {
            assert_eq!(stopped(1600, mid, enemy), yes, "{enemy:?}");
        }
        // The radar shows 213 tiles: 106 to each side, however far it reaches.
        for (enemy, yes) in [
            ((606, 500), true),
            ((607, 500), false),
            ((394, 394), true),
            ((500, 393), false),
        ] {
            assert_eq!(stopped(3000, mid, enemy), yes, "{enemy:?}");
        }
        // At the map's edge it shows more of the one side.
        assert!(stopped(3000, (10, 500), (190, 500)));
        assert!(stopped(3000, (1014, 1014), (1014, 830)));
        assert!(!stopped(3000, (110, 500), (220, 500)));
    }

    #[test]
    fn no_receive_antiwarp_lets_me_warp() {
        let mut w = duel(vec![flagged(|r| r.no_recv_antiwarp = true)], (610, 600));
        w.players[1].ship.status |= flags::ANTIWARP;
        assert!(!w.antiwarped(0));
        w.players[0].ship.fake_antiwarp_ticks = 5;
        assert!(w.antiwarped(0), "the settle after a warp still applies");
    }

    fn damaged(w: &World, who: u16) -> bool {
        w.events
            .iter()
            .any(|e| matches!(e, Event::Damaged { player, .. } if *player == who))
    }

    #[test]
    fn shots_from_no_weapons_region_cost_energy_and_never_hit() {
        for (region, hits) in [(true, false), (false, true)] {
            let regions = if region {
                vec![flagged(|r| r.no_weapons = true)]
            } else {
                vec![]
            };
            // The enemy straight ahead (ships start facing up).
            let mut w = duel(regions, (600, 585));
            let before = w.players[0].ship.energy;
            let fire = Input {
                bullet: true,
                ..Input::NONE
            };
            w.step(&[fire]);
            assert!(w.players[0].ship.energy < before, "the shot costs energy");
            let shot = w.weapons.list.iter().find(|x| x.owner == 0).copied();
            assert_eq!(shot.map(|s| s.harmless), Some(region));
            let mut hit = false;
            for _ in 0..150 {
                w.step(&[]);
                hit |= damaged(&w, 1);
            }
            assert_eq!(hit, hits, "region {region}");
        }
    }

    fn bomb_on(w: &World, target: usize, fired_tick: u32) -> Explosion {
        let t = w.players[target].ship;
        Explosion {
            kind: WeaponKind::Bomb(BombWeapon::new(2, false, false, 0)),
            x: t.x,
            y: t.y,
            owner: 0,
            frequency: 0,
            hit_player: None,
            remaining_ticks: 100,
            harmless: false,
            fired_tick,
            flown: 100,
        }
    }

    /// What a bomb `off` pixels away on both axes takes.
    fn blast(off: i64, own_rules: bool) -> u32 {
        let mut w = duel(vec![], (600, 585));
        w.own_rules = own_rules;
        w.players[1].ship.energy = 1_000_000_000;
        w.players[1].ship.shield_ticks = 0;
        w.players[0].ship.x = 0;
        let mut e = bomb_on(&w, 1, w.tick);
        e.x += off * UNITS_PER_PIXEL;
        e.y += off * UNITS_PER_PIXEL;
        w.apply_damage(1, &e);
        1_000_000_000 - w.players[1].ship.energy
    }

    #[test]
    fn a_blast_is_round() {
        let w = duel(vec![], (600, 585));
        let pixels = w.arena.weapons.bomb_explode_pixels as i64 * 3;
        let corner = pixels * 8 / 10;
        assert_eq!(blast(corner, false), 0, "out of the circle");
        assert!(blast(corner, true) > 0, "in Killer Wasp's square");
        assert_eq!(blast(0, false), blast(0, true));
        let full = w.arena.weapons.bomb_damage_level as i64;
        let far = crate::isqrt((2 * 30 * 30) as u128) as i64;
        let want = (pixels - far) * (full / pixels);
        assert_eq!(i64::from(blast(30, false)), want);
    }

    #[test]
    fn shot_fired_before_entering_still_hits() {
        let mut w = duel(vec![], (600, 585));
        let fired = w.tick;
        w.step(&[]);
        w.regions[1].set_shielded(true, w.tick);
        let e = bomb_on(&w, 1, fired);
        w.events.clear();
        w.apply_damage(1, &e);
        assert!(damaged(&w, 1) || w.players[1].is_dead());
    }

    #[test]
    fn shot_fired_while_shielded_never_hits_even_after_leaving() {
        let mut w = duel(vec![], (600, 585));
        w.regions[1].set_shielded(true, w.tick);
        let fired = w.tick;
        w.step(&[]);
        w.regions[1].set_shielded(false, w.tick);
        let e = bomb_on(&w, 1, fired);
        w.events.clear();
        w.apply_damage(1, &e);
        assert!(!damaged(&w, 1) && !w.players[1].is_dead());
    }

    #[test]
    fn shielded_targets_are_not_detected_by_bullets() {
        for (region, hits) in [(true, false), (false, true)] {
            let regions = if region {
                vec![flagged(|r| r.no_recv_weapons = true)]
            } else {
                vec![]
            };
            let mut w = duel(regions, (600, 600));
            // Me (inside) shielded; the enemy shoots me from above.
            w.warp_to_tile(1, 600, 585, false);
            w.players[1].ship.rotation = 20_000; // facing down
            let fire = Input {
                bullet: true,
                ..Input::NONE
            };
            w.step(&[Input::NONE, fire]);
            let mut hit = false;
            for _ in 0..150 {
                w.step(&[]);
                hit |= w
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Explosion(x) if x.hit_player == Some(0)));
            }
            assert_eq!(hit, hits, "region {region}");
        }
    }

    #[test]
    fn harmless_explosions_damage_nobody() {
        let w0 = duel(vec![], (600, 585));
        let mut w = w0;
        let mut e = bomb_on(&w, 1, w.tick);
        e.harmless = true;
        w.events.clear();
        w.apply_damage(1, &e);
        assert!(!damaged(&w, 1) && !w.players[1].is_dead());
    }

    #[test]
    fn overlapping_regions_keep_the_other_effect() {
        let big = Region {
            no_weapons: true,
            ..Region::rect("big", 580, 580, 620, 620)
        };
        let small = Region {
            no_weapons: true,
            ..Region::rect("small", 598, 598, 602, 602)
        };
        let mut w = world_with(vec![big, small]);
        to_check(&mut w);
        assert_eq!(w.regions[0].inside, vec![0, 1]);
        w.warp_to_tile(0, 610, 610, false);
        to_check(&mut w);
        assert_eq!(w.regions[0].inside, vec![0]);
        assert!(w.regions[0].no_weapons);
    }

    #[test]
    fn deterministic_on_bdeg() {
        let run = || {
            let map = TileMap::from_lvl(include_bytes!("../../../testdata/bdeg/bdeg.lvl")).unwrap();
            let mut w = World::new(map);
            w.arena.region_check_interval = 7;
            w.add_player(ShipKind::Warbird, 0);
            w.step(&[]);
            w.warp_to_tile(0, 128, 44, false);
            let mut log = Vec::new();
            for t in 0..1500u32 {
                let i = Input {
                    forward: t % 300 < 30,
                    right: t % 70 < 20,
                    bullet: t % 5 == 0,
                    ..Input::NONE
                };
                w.step(&[i]);
                log.push((w.players[0].ship, w.weapons.list.len(), w.events.clone()));
            }
            log
        };
        assert_eq!(run(), run());
    }
}

#[cfg(test)]
mod mode_rule_tests {
    use super::*;

    #[test]
    fn flags_off_means_no_flag_game() {
        for turf in [false, true] {
            let mut w = World::new(TileMap::empty());
            w.map.set(500, 500, 170); // a flag tile
            w.arena.flags.flag_mode = if turf { 2 } else { 0 };
            w.arena.flags.max_flags = 5;
            w.flags_off = true;
            w.add_player(ShipKind::Warbird, 0);
            for _ in 0..20_000 {
                w.step(&[]);
            }
            assert!(w.flag_game.flags.is_empty(), "turf {turf}");
            assert!(!w
                .events
                .iter()
                .any(|e| matches!(e, Event::FlagsAppeared { .. })));
        }
    }

    #[test]
    fn warp_off_stops_the_warp_key_and_the_warp_prize() {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Warbird, 0);
        w.step(&[]);
        w.warp_off = true;
        let before = (w.players[0].ship.x, w.players[0].ship.y);
        let warp = Input {
            warp: true,
            ..Input::NONE
        };
        w.step(&[warp]);
        assert!(!w.events.iter().any(|e| matches!(e, Event::Warped { .. })));
        assert!(w.events.iter().any(
            |e| matches!(e, Event::Notice { text, .. } if text == "Warping is off in this game mode.")
        ));
        w.take_prize(0, crate::prize::Prize::Warp as i32);
        let s = w.players[0].ship;
        assert_eq!((s.x / 1000, s.y / 1000), (before.0 / 1000, before.1 / 1000));
    }
}
