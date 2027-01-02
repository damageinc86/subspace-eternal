//! Ship and arena settings, named after the classic `.cfg` keys.
//!
//! Only the settings the simulation uses so far are here; the rest arrive
//! with the milestones that need them. Each field has the same 16-bit type
//! (signed or not) as in the original settings packet, as recorded by the
//! integer reference client `nullspace-rs` (`arena_settings.rs`).

use crate::cfg::Cfg;

/// The bundled SVS settings, based on the original in `testdata/svs/svs.cfg`.
pub const SVS_CFG: &str = include_str!("../../../assets/ships/svs.conf");

/// `SVS_CFG`, read once.
fn svs_cfg() -> &'static Cfg {
    static CFG: std::sync::OnceLock<Cfg> = std::sync::OnceLock::new();
    CFG.get_or_init(|| Cfg::parse(SVS_CFG))
}

/// Per-ship settings (`[Warbird]`, `[Javelin]`, ... sections).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShipSettings {
    /// `InitialRotation`: 400 = one full turn per second.
    pub initial_rotation: u16,
    /// `MaximumRotation`: upper limit reachable with prizes.
    pub maximum_rotation: u16,
    /// `UpgradeRotation`: added per Rotation prize.
    pub upgrade_rotation: u16,
    /// `InitialThrust`: velocity added per tick, in pixels per 10 s.
    pub initial_thrust: u16,
    /// `MaximumThrust`: upper limit reachable with prizes, and the thrust
    /// used while the afterburner is on.
    pub maximum_thrust: u16,
    /// `UpgradeThrust`: added per Thruster prize.
    pub upgrade_thrust: u16,
    /// `InitialSpeed`: top speed, in pixels per 10 s.
    pub initial_speed: u16,
    /// `MaximumSpeed`: upper limit reachable with prizes, and the top speed
    /// while the afterburner is on.
    pub maximum_speed: u16,
    /// `UpgradeSpeed`: added per Top Speed prize.
    pub upgrade_speed: u16,
    /// `InitialEnergy`: energy at spawn (whole energy points).
    pub initial_energy: u16,
    /// `MaximumEnergy`: upper limit reachable with prizes.
    pub maximum_energy: u16,
    /// `UpgradeEnergy`: added per Energy prize.
    pub upgrade_energy: u16,
    /// `InitialRecharge`: energy regained per 10 s (= 1/1000 energy point
    /// per tick).
    pub initial_recharge: u16,
    /// `MaximumRecharge`: upper limit reachable with prizes.
    pub maximum_recharge: u16,
    /// `UpgradeRecharge`: added per Recharge prize.
    pub upgrade_recharge: u16,
    /// `AfterburnerEnergy`: energy used per 10 s while the afterburner is on
    /// (same unit as recharge).
    pub afterburner_energy: u16,
    /// `Radius`: ship radius in pixels. 0 means the original default of 14.
    pub radius: u16,
    /// Weapons, items and everything else a ship section holds.
    pub weapons: ShipWeapons,
}

/// The rest of a ship's section: weapons, items, toggles and prizes. Names
/// as in the `.cfg` (`Landmine*` keys are called mine here); types as in the
/// original settings packet (nullspace-rs `arena_settings.rs`, ASSS
/// `clientset.def`). Bit-field settings are cut to their bit width as the
/// packet does (e.g. `InitialGuns` 2 bits, `ShrapnelMax` 5 bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ShipWeapons {
    /// `SuperTime`: longest Super (free shots), ticks.
    pub super_time: u32,
    /// `ShieldsTime`: how long Shields last, ticks.
    pub shield_time: u32,
    /// `Gravity`, `GravityTopSpeed`: wormhole pull and the extra top speed
    /// allowed while pulled.
    pub gravity: i16,
    pub gravity_top_speed: i16,
    /// Energy to fire: one L1 bullet, multifire L1 bullets, a bomb, extra
    /// per bomb level, a mine, extra per mine level.
    pub bullet_fire_energy: u16,
    pub multi_fire_energy: u16,
    pub bomb_fire_energy: u16,
    pub bomb_fire_energy_upgrade: u16,
    pub mine_fire_energy: u16,
    pub mine_fire_energy_upgrade: u16,
    /// `BulletSpeed`, `BombSpeed` (pixels per 10 s; signed).
    pub bullet_speed: i16,
    pub bomb_speed: i16,
    /// `SeeBombLevel`: bombs shown on radar (0 none, 1 all, 2 L2+, ...).
    pub see_bomb_level: u16,
    /// `DisableFastShooting`: no guns, bombs or thors while afterburning.
    pub disable_fast_shooting: bool,
    /// `MultiFireAngle`: 111 = 1 degree.
    pub multi_fire_angle: u16,
    /// Energy per tick (thousandths) for Cloak, Stealth, AntiWarp, X-Radar.
    pub cloak_energy: u16,
    pub stealth_energy: u16,
    pub antiwarp_energy: u16,
    pub xradar_energy: u16,
    /// `BombThrust`: recoil when firing a bomb.
    pub bomb_thrust: u16,
    /// `BurstSpeed`.
    pub burst_speed: u16,
    pub turret_thrust_penalty: i16,
    pub turret_speed_penalty: i16,
    /// Ticks before another weapon may be fired after a bullet, multifire,
    /// bomb or mine.
    pub bullet_fire_delay: u16,
    pub multi_fire_delay: u16,
    pub bomb_fire_delay: u16,
    pub mine_fire_delay: u16,
    /// `RocketTime`, ticks.
    pub rocket_time: u16,
    /// `InitialBounty`: random prizes given at the start.
    pub initial_bounty: u16,
    pub damage_factor: u16,
    pub prize_share_limit: u16,
    pub attach_bounty: u16,
    pub turret_limit: u8,
    /// `BurstShrapnel`: bullets in a Burst.
    pub burst_shrapnel: u8,
    /// `MaxMines` per ship.
    pub max_mines: u8,
    /// Item limits (`RepelMax`, `BurstMax`, ...).
    pub max_repel: u8,
    pub max_burst: u8,
    pub max_decoy: u8,
    pub max_thor: u8,
    pub max_brick: u8,
    pub max_rocket: u8,
    pub max_portal: u8,
    /// Items at the start (`InitialRepel`, ...).
    pub initial_repel: u8,
    pub initial_burst: u8,
    pub initial_brick: u8,
    pub initial_rocket: u8,
    pub initial_thor: u8,
    pub initial_decoy: u8,
    pub initial_portal: u8,
    /// `BombBounceCount`.
    pub bomb_bounce_count: u8,
    /// `ShrapnelMax`, `ShrapnelRate` (per Shrapnel prize).
    pub shrapnel_max: u8,
    pub shrapnel_rate: u8,
    /// 0 = never, 1 = can be prized, 2 = start with it.
    pub cloak_status: u8,
    pub stealth_status: u8,
    pub xradar_status: u8,
    pub antiwarp_status: u8,
    /// Gun and bomb levels (0-3).
    pub initial_guns: u8,
    pub max_guns: u8,
    pub initial_bombs: u8,
    pub max_bombs: u8,
    pub double_barrel: bool,
    pub emp_bomb: bool,
    pub see_mines: bool,
}

impl ShipWeapons {
    /// Read from a ship's section.
    pub fn from_cfg(cfg: &Cfg, s: &str) -> Self {
        let u = |k| cfg.u16(s, k);
        let i = |k| cfg.i16(s, k);
        // Bit fields and bytes: cut to their width, as the packet does.
        let bits =
            |k, width: u32| (cfg.number(s, k).unwrap_or(0) as u32 & ((1 << width) - 1)) as u8;
        let byte = |k| cfg.number(s, k).unwrap_or(0) as u8;
        Self {
            super_time: cfg.number(s, "SuperTime").unwrap_or(0) as u32,
            shield_time: cfg.number(s, "ShieldsTime").unwrap_or(0) as u32,
            gravity: i("Gravity"),
            gravity_top_speed: i("GravityTopSpeed"),
            bullet_fire_energy: u("BulletFireEnergy"),
            multi_fire_energy: u("MultiFireEnergy"),
            bomb_fire_energy: u("BombFireEnergy"),
            bomb_fire_energy_upgrade: u("BombFireEnergyUpgrade"),
            mine_fire_energy: u("LandmineFireEnergy"),
            mine_fire_energy_upgrade: u("LandmineFireEnergyUpgrade"),
            bullet_speed: i("BulletSpeed"),
            bomb_speed: i("BombSpeed"),
            see_bomb_level: bits("SeeBombLevel", 2) as u16,
            disable_fast_shooting: bits("DisableFastShooting", 1) != 0,
            multi_fire_angle: u("MultiFireAngle"),
            cloak_energy: u("CloakEnergy"),
            stealth_energy: u("StealthEnergy"),
            antiwarp_energy: u("AntiWarpEnergy"),
            xradar_energy: u("XRadarEnergy"),
            bomb_thrust: u("BombThrust"),
            burst_speed: u("BurstSpeed"),
            turret_thrust_penalty: i("TurretThrustPenalty"),
            turret_speed_penalty: i("TurretSpeedPenalty"),
            bullet_fire_delay: u("BulletFireDelay"),
            multi_fire_delay: u("MultiFireDelay"),
            bomb_fire_delay: u("BombFireDelay"),
            mine_fire_delay: u("LandmineFireDelay"),
            rocket_time: u("RocketTime"),
            initial_bounty: u("InitialBounty"),
            damage_factor: u("DamageFactor"),
            prize_share_limit: u("PrizeShareLimit"),
            attach_bounty: u("AttachBounty"),
            turret_limit: byte("TurretLimit"),
            burst_shrapnel: byte("BurstShrapnel"),
            max_mines: byte("MaxMines"),
            max_repel: byte("RepelMax"),
            max_burst: byte("BurstMax"),
            max_decoy: byte("DecoyMax"),
            max_thor: byte("ThorMax"),
            max_brick: byte("BrickMax"),
            max_rocket: byte("RocketMax"),
            max_portal: byte("PortalMax"),
            initial_repel: byte("InitialRepel"),
            initial_burst: byte("InitialBurst"),
            initial_brick: byte("InitialBrick"),
            initial_rocket: byte("InitialRocket"),
            initial_thor: byte("InitialThor"),
            initial_decoy: byte("InitialDecoy"),
            initial_portal: byte("InitialPortal"),
            bomb_bounce_count: byte("BombBounceCount"),
            shrapnel_max: bits("ShrapnelMax", 5),
            shrapnel_rate: bits("ShrapnelRate", 5),
            cloak_status: bits("CloakStatus", 2),
            stealth_status: bits("StealthStatus", 2),
            xradar_status: bits("XRadarStatus", 2),
            antiwarp_status: bits("AntiWarpStatus", 2),
            initial_guns: bits("InitialGuns", 2),
            max_guns: bits("MaxGuns", 2),
            initial_bombs: bits("InitialBombs", 2),
            max_bombs: bits("MaxBombs", 2),
            double_barrel: bits("DoubleBarrel", 1) != 0,
            emp_bomb: bits("EmpBomb", 1) != 0,
            see_mines: bits("SeeMines", 1) != 0,
        }
    }
}

impl ShipSettings {
    /// Collision radius in pixels, applying the "0 means 14" rule.
    pub fn radius_pixels(&self) -> i64 {
        if self.radius == 0 {
            14
        } else {
            self.radius as i64
        }
    }

    /// Read one ship's section from a settings file. Missing keys are 0, as
    /// in the original. Returns `None` if the file has no section for the
    /// ship (e.g. 1990s files have no `[Shark]`).
    pub fn from_cfg(cfg: &Cfg, kind: ShipKind) -> Option<Self> {
        let s = kind.section_name();
        if !cfg.has_section(s) {
            return None;
        }
        let v = |key| cfg.u16(s, key);
        Some(Self {
            initial_rotation: v("InitialRotation"),
            maximum_rotation: v("MaximumRotation"),
            upgrade_rotation: v("UpgradeRotation"),
            initial_thrust: v("InitialThrust"),
            maximum_thrust: v("MaximumThrust"),
            upgrade_thrust: v("UpgradeThrust"),
            initial_speed: v("InitialSpeed"),
            maximum_speed: v("MaximumSpeed"),
            upgrade_speed: v("UpgradeSpeed"),
            initial_energy: v("InitialEnergy"),
            maximum_energy: v("MaximumEnergy"),
            upgrade_energy: v("UpgradeEnergy"),
            initial_recharge: v("InitialRecharge"),
            maximum_recharge: v("MaximumRecharge"),
            upgrade_recharge: v("UpgradeRecharge"),
            afterburner_energy: v("AfterburnerEnergy"),
            radius: v("Radius"),
            weapons: ShipWeapons::from_cfg(cfg, s),
        })
    }

    /// Standard SubSpace (SVS) values for one ship, read from the bundled file.
    /// Zones load their own `.cfg` values instead of these.
    ///
    /// No original Nightwasp settings survive; it held the Spider's slot in
    /// 1997, so it uses the Spider's values until the owner sets its own.
    pub fn svs(kind: ShipKind) -> Self {
        let section = match kind {
            ShipKind::Nightwasp => ShipKind::Spider,
            k => k,
        };
        Self::from_cfg(svs_cfg(), section).expect("svs.cfg has all 8 ships")
    }

    /// Settings for every ship from one file; ships without a section (and
    /// the Nightwasp, unless the file has `[Nightwasp]`) use the Spider's
    /// section, then the SVS values.
    pub fn all_from_cfg(cfg: &Cfg) -> [ShipSettings; 9] {
        ShipKind::ALL.map(|kind| {
            ShipSettings::from_cfg(cfg, kind)
                .or_else(|| {
                    (kind == ShipKind::Nightwasp)
                        .then(|| ShipSettings::from_cfg(cfg, ShipKind::Spider))
                        .flatten()
                })
                .unwrap_or_else(|| ShipSettings::svs(kind))
        })
    }
}

/// The ships: the classic eight in the original order, then the Nightwasp,
/// a ship removed from early SubSpace that the owner is bringing back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShipKind {
    Warbird,
    Javelin,
    Spider,
    Leviathan,
    Terrier,
    Weasel,
    Lancaster,
    Shark,
    Nightwasp,
}

impl ShipKind {
    /// All ships, in order (keys 1-9).
    pub const ALL: [ShipKind; 9] = [
        ShipKind::Warbird,
        ShipKind::Javelin,
        ShipKind::Spider,
        ShipKind::Leviathan,
        ShipKind::Terrier,
        ShipKind::Weasel,
        ShipKind::Lancaster,
        ShipKind::Shark,
        ShipKind::Nightwasp,
    ];

    /// The eight ships of classic SubSpace/Continuum settings files.
    pub const CLASSIC: [ShipKind; 8] = [
        ShipKind::Warbird,
        ShipKind::Javelin,
        ShipKind::Spider,
        ShipKind::Leviathan,
        ShipKind::Terrier,
        ShipKind::Weasel,
        ShipKind::Lancaster,
        ShipKind::Shark,
    ];

    /// The number of playable ships in the 1996 Sniper rules.
    pub const SNIPER_COUNT: usize = 4;

    /// The `.cfg` section name, e.g. `Warbird`.
    pub fn section_name(self) -> &'static str {
        match self {
            ShipKind::Warbird => "Warbird",
            ShipKind::Javelin => "Javelin",
            ShipKind::Spider => "Spider",
            ShipKind::Leviathan => "Leviathan",
            ShipKind::Terrier => "Terrier",
            ShipKind::Weasel => "Weasel",
            ShipKind::Lancaster => "Lancaster",
            ShipKind::Shark => "Shark",
            ShipKind::Nightwasp => "Nightwasp",
        }
    }

    /// Position in [`ShipKind::ALL`] (0 = Warbird).
    pub fn index(self) -> usize {
        ShipKind::ALL.iter().position(|&k| k == self).unwrap()
    }
}

impl Default for ShipSettings {
    fn default() -> Self {
        Self::svs(ShipKind::Warbird)
    }
}

/// One team's start area (`[Spawn]` `Team0-X`, `Team0-Y`, `Team0-Radius`;
/// teams 0-3). Coordinates are tiles; 0 means the map centre (512) and a
/// negative value counts from the right/bottom edge (`x + 1024`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpawnArea {
    pub x: i16,
    pub y: i16,
    pub radius: u16,
}

impl SpawnArea {
    /// Whether this entry is set at all (all three 0 = unused).
    pub fn is_set(&self) -> bool {
        self.x != 0 || self.y != 0 || self.radius != 0
    }
}

/// Arena-wide settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArenaSettings {
    /// Opt-in historical Sniper rules; other arenas keep Continuum behavior.
    pub sniper_1996: bool,
    /// `Misc:ShipCount`: available ships in their original slot order.
    pub ship_count: usize,
    pub sniper_ghost_energy: u16,
    pub sniper_damage_loss_factor: u16,
    pub sniper_safe_limit: u32,
    /// `Misc:BounceFactor`: on hitting a wall, velocity is multiplied by
    /// `16 / BounceFactor` (16 = no speed lost; higher = less bouncy).
    /// 0 is treated as 16. Signed, as in the original: a negative value
    /// flips the direction on every bounce.
    pub bounce_factor: i16,
    /// `Kill:EnterDelay`: ticks after the death explosion before the ship
    /// comes back.
    pub enter_delay: i16,
    /// `Prize:EngineShutdownTime`: ticks the engines stay off after an
    /// Engine Shutdown prize (three times as long for the negative prize).
    pub engine_shutdown_time: i16,
    /// `Misc:WarpRadiusLimit`: largest random start area, in tiles.
    pub warp_radius_limit: i16,
    /// `Radar:RadarMode`: 0 normal, 1/3 half and half, 2/4 quarters. Teams
    /// start in their own half/quarter in modes 1-4.
    pub radar_mode: u8,
    /// `[Spawn]` start areas for up to four teams.
    pub spawns: [SpawnArea; 4],
    /// Weapons, items and prizes (arena-wide).
    pub weapons: ArenaWeapons,
    /// The flag game (`[Flag]`).
    pub flags: ArenaFlags,
    /// `Misc:VictoryMusic`: winners of the flag game hear the victory
    /// music.
    pub victory_music: bool,
    /// `[Door] DoorDelay` (ticks between door changes) and `DoorMode`
    /// (-2 random, -1 weighted random, 0-255 fixed closed-door bits).
    pub door_delay: i16,
    pub door_mode: i16,
    /// `[Periodic]` (ASSS `scoring/periodic.c`, `points_periodic.c`):
    /// every `RewardDelay` ticks (0 = never), with at least
    /// `RewardMinimumPlayers` playing, each team gets `RewardPoints` per
    /// flag it owns (negative: that times the players in the arena).
    pub reward_delay: i32,
    pub reward_min_players: i32,
    pub reward_points: i32,
    pub reward_include_safe: bool,
    /// Points for a kill.
    pub kill_points: KillPoints,
    /// `Misc:SeeEnergy` and `Misc:SpecSeeEnergy`: whose energy is shown
    /// beside their ships to those who fly, and to spectators (owner,
    /// 2026-12-30: only where a file says so).
    pub see_energy: SeeEnergy,
    pub spec_see_energy: SeeEnergy,
    /// `[King]`: crowns (`modes::king`).
    pub king: KingSettings,
    /// `Kill:BountyIncreaseForKill`: what a kill adds to the killer's
    /// bounty.
    pub bounty_increase_for_kill: i16,
    /// `Team:SpectatorFrequency` (ASSS `arenaman.c`, 0-9999, default
    /// 8025): spectators' frequency.
    pub spectator_frequency: u16,
    /// `Team:DesiredTeams` (ASSS `freqman.c`, default 2): the teams a
    /// player leaving spectator mode is put on, the emptiest first.
    pub desired_teams: u16,
    /// `Misc:RegionCheckInterval` (ASSS `game.c`, default 100): ticks
    /// between checks of which map regions each ship is in.
    pub region_check_interval: u32,
}

/// `[Flag]` settings. The game-side ones as ASSS `clientset.def`; the
/// server-side ones by their original SubGame names, meanings from ASSS
/// `doc/flagstuff.txt` (which maps them to ASSS's names).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ArenaFlags {
    /// Flaggers show on radar (in red).
    pub flagger_on_radar: bool,
    /// Kill points times this +1 for killing a flagger (needs kill points).
    pub flagger_kill_multiplier: i16,
    /// Flaggers' guns / bombs one level up.
    pub flagger_gun_upgrade: bool,
    pub flagger_bomb_upgrade: bool,
    /// Flaggers' weapon energy cost and damage taken, in 0.1% (1000 =
    /// normal).
    pub flagger_fire_cost_percent: i16,
    pub flagger_damage_percent: i16,
    /// Extra ticks between a flagger's bombs.
    pub flagger_bomb_fire_delay: i16,
    /// Added to a flagger's top speed and thrust (negative = less).
    pub flagger_speed_adjustment: i16,
    pub flagger_thrust_adjustment: i16,
    /// 0 no carrying, 1 any number, 2 one at a time, 3 two, ...
    pub carry_flags: i16,
    /// Ticks until a flagger drops his flags (0 = never).
    pub flag_drop_delay: i16,
    /// A kill worth at least this resets the drop timer (0 = any kill).
    pub flag_drop_reset_reward: i16,
    /// Ticks a player who just entered must wait before touching flags.
    pub enter_game_flagging_delay: i16,
    /// 0: dropped flags belong to nobody, a team carrying all flags wins;
    /// 1: dropped flags stay the team's, a team owning all wins; 2: turf.
    pub flag_mode: i16,
    /// Ticks before a game nobody won starts again (`FlagResetDelay`, as an
    /// unsigned number of ticks: SVS 1 440 000 = 4 hours).
    pub flag_reset_delay: u32,
    /// Flags in a game (0 = no flag game); `RandomFlags` = a random
    /// number from 1 up to it.
    pub max_flags: i16,
    pub random_flags: bool,
    /// Win reward: players in game squared x this / 1000, for each member
    /// (`FlagRewardMode` 0), or scaled by team size against
    /// `Team:MaxPerTeam` (1).
    pub flag_reward: i16,
    pub flag_reward_mode: i16,
    /// Dropped flags scatter this far (tiles) around a point up to
    /// `FlagTerritoryRadiusCentroid` tiles from the flagger.
    pub flag_territory_radius: i16,
    pub flag_territory_radius_centroid: i16,
    /// Killing a teammate takes his flags too.
    pub friendly_transfer: bool,
    /// `Team:MaxPerTeam` (for `FlagRewardMode` 1).
    pub max_per_team: i16,
}

impl ArenaFlags {
    pub fn from_cfg(cfg: &Cfg) -> Self {
        let i = |k| cfg.i16("Flag", k);
        let on = |k| cfg.number("Flag", k).unwrap_or(0) != 0;
        Self {
            flagger_on_radar: on("FlaggerOnRadar"),
            flagger_kill_multiplier: i("FlaggerKillMultiplier"),
            flagger_gun_upgrade: on("FlaggerGunUpgrade"),
            flagger_bomb_upgrade: on("FlaggerBombUpgrade"),
            flagger_fire_cost_percent: i("FlaggerFireCostPercent"),
            flagger_damage_percent: i("FlaggerDamagePercent"),
            flagger_bomb_fire_delay: i("FlaggerBombFireDelay"),
            flagger_speed_adjustment: i("FlaggerSpeedAdjustment"),
            flagger_thrust_adjustment: i("FlaggerThrustAdjustment"),
            carry_flags: i("CarryFlags"),
            flag_drop_delay: i("FlagDropDelay"),
            flag_drop_reset_reward: i("FlagDropResetReward"),
            enter_game_flagging_delay: i("EnterGameFlaggingDelay"),
            flag_mode: i("FlagMode"),
            flag_reset_delay: cfg.number("Flag", "FlagResetDelay").unwrap_or(0).max(0) as u32,
            max_flags: i("MaxFlags"),
            random_flags: on("RandomFlags"),
            // Missing = ASSS scoring/points_flag.c's default.
            flag_reward: cfg.number("Flag", "FlagReward").unwrap_or(5000) as i16,
            flag_reward_mode: i("FlagRewardMode"),
            flag_territory_radius: i("FlagTerritoryRadius"),
            flag_territory_radius_centroid: i("FlagTerritoryRadiusCentroid"),
            friendly_transfer: on("FriendlyTransfer"),
            max_per_team: cfg.i16("Team", "MaxPerTeam"),
        }
    }

    /// Most flags one ship may carry.
    pub fn carry_limit(&self) -> u16 {
        match self.carry_flags {
            c if c <= 0 => 0,
            1 => u16::MAX,
            c => (c - 1) as u16,
        }
    }
}

/// `[King]`: King of the Hill (owner, 2026-12-30). The server reads them,
/// so a missing one is ASSS's `def:` (`koth.c`); times in ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KingSettings {
    /// Deaths a pilot is allowed before his crown goes.
    pub death_count: u32,
    /// How long a crown lasts; 0: there are no crowns.
    pub expire_time: u32,
    pub reward_factor: i64,
    /// Added for killing somebody without a crown...
    pub adjust_time: u32,
    /// ...who had at least this bounty.
    pub min_bounty: u32,
    /// Crowned pilots to kill to win a crown back; 0: it can't be.
    pub recover_kills: u32,
}

impl KingSettings {
    pub fn from_cfg(cfg: &Cfg) -> Self {
        let n = |key, def: i64| cfg.number("King", key).unwrap_or(def).max(0);
        let u = |key, def| n(key, def).min(u32::MAX as i64) as u32;
        Self {
            death_count: u("DeathCount", 0),
            expire_time: u("ExpireTime", 18000),
            reward_factor: n("RewardFactor", 1000).min(u32::MAX as i64),
            adjust_time: u("NonCrownAdjustTime", 1500),
            min_bounty: u("NonCrownMinimumBounty", 0),
            recover_kills: u("CrownRecoverKills", 0),
        }
    }
}

/// Points for a kill, given by the server (ASSS `scoring/points_kill.c`,
/// with its defaults). ASSS leaves the older `KillPointsPerFlag`,
/// `KillPointsMinimumBounty`, `BountyRewardPercent`, `NoRewardKillDelay` and
/// `FlaggerKillMultiplier` out of the sum, and so do we.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KillPoints {
    /// `Kill:FixedKillReward`; -1: the bounty of the ship killed.
    pub fixed: i64,
    /// `Kill:FlagMinimumBounty`: the bounty the killer needs for the points
    /// for flags.
    pub flag_min_bounty: i64,
    /// `Kill:PointsPerKilledFlag`: for each flag the dead player carried.
    pub per_killed_flag: i64,
    /// `Kill:PointsPerCarriedFlag`: for each flag the killer carries.
    pub per_carried_flag: i64,
    /// `Kill:PointsPerTeamFlag`: for each flag the killer's team has.
    pub per_team_flag: i64,
    /// `Misc:TeamKillPoints`: teammates count too.
    pub team_kills: bool,
}

impl KillPoints {
    fn from_cfg(cfg: &Cfg) -> Self {
        // An `int` on the server.
        let n = |section, key, default: i64| {
            let v = cfg.number(section, key).unwrap_or(default);
            v.clamp(i32::MIN.into(), i32::MAX.into())
        };
        Self {
            fixed: n("Kill", "FixedKillReward", -1),
            flag_min_bounty: n("Kill", "FlagMinimumBounty", 0),
            per_killed_flag: n("Kill", "PointsPerKilledFlag", 0),
            per_carried_flag: n("Kill", "PointsPerCarriedFlag", 0),
            per_team_flag: n("Kill", "PointsPerTeamFlag", 0),
            team_kills: n("Misc", "TeamKillPoints", 0) != 0,
        }
    }
}

/// `Brick:BrickMode` (server side, ASSS `bricks.c`): how a dropped brick
/// is laid. Missing or unknown = `Vie`, as in ASSS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BrickMode {
    /// From beside the closest wall within `BrickSpan`, away from it.
    #[default]
    Vie,
    /// In a line ahead of the ship.
    Ahead,
    /// Across the ship.
    Lateral,
    /// Four walls round the ship.
    Cage,
}

impl BrickMode {
    fn parse(text: Option<&str>) -> Self {
        match text.map(|t| t.trim().to_ascii_uppercase()).as_deref() {
            Some("BRICK_AHEAD") => Self::Ahead,
            Some("BRICK_LATERAL") => Self::Lateral,
            Some("BRICK_CAGE") => Self::Cage,
            _ => Self::Vie,
        }
    }
}

/// Arena-wide weapon, item and prize settings. Damage settings are stored
/// x1000 (in thousandths of energy), as the original client receives them
/// (ASSS `clientset.def`: `BulletDamageLevel`, `BombDamageLevel`,
/// `BurstDamageLevel`, `BulletDamageUpgrade`, `InactiveShrapDamage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ArenaWeapons {
    pub bullet_damage_level: i32,
    pub bullet_damage_upgrade: i32,
    pub bomb_damage_level: i32,
    pub burst_damage_level: i32,
    pub inactive_shrap_damage: i32,
    /// Lifetimes in ticks.
    pub bullet_alive_time: i32,
    pub bomb_alive_time: i32,
    pub mine_alive_time: i32,
    pub decoy_alive_time: i32,
    pub repel_speed: i32,
    pub rocket_thrust: i32,
    pub rocket_speed: i32,
    pub shrapnel_speed: i32,
    /// `Bullet:ExactDamage`: bullets always do full damage.
    pub exact_damage: bool,
    pub bomb_explode_delay: i16,
    /// `BombExplodePixels`: L1 blast radius (L2 twice, L3 three times).
    pub bomb_explode_pixels: i16,
    pub jitter_time: i16,
    pub proximity_distance: i16,
    /// `Bomb:BombSafety`: no bomb leaves while an enemy is close.
    pub bomb_safety: bool,
    pub repel_time: i16,
    pub repel_distance: i16,
    pub multi_prize_count: i16,
    pub brick_time: i16,
    pub ebomb_shutdown_time: i16,
    /// Percentages in 0.1% (1000 = 100%).
    pub ebomb_damage_percent: i16,
    pub bouncing_bomb_damage_percent: i16,
    pub shrapnel_damage_percent: i16,
    pub warp_point_delay: i16,
    pub antiwarp_pixels: i16,
    pub prize_negative_factor: i16,
    /// `Shrapnel:Random`: random directions instead of an even circle.
    pub shrapnel_random: bool,
    pub team_max_mines: u8,
    pub gravity_bombs: bool,
    /// `Wormhole:SwitchTime`: for so many ticks a wormhole sends everybody
    /// round the same place (0: another each time).
    pub wormhole_switch_time: u32,
    pub antiwarp_settle_delay: u8,
    /// `Brick:BrickSpan` (server side): longest brick wall, tiles.
    pub brick_span: i16,
    /// `Brick:BrickMode` (server side).
    pub brick_mode: BrickMode,
    /// `Brick:CountBricksAsWalls` (server side, default on): a brick
    /// being laid stops at bricks too.
    pub count_bricks_as_walls: bool,
    /// `[PrizeWeight]` in prize order (Recharge = `QuickCharge` ... Portal).
    pub prize_weights: [u8; 28],
    /// `[DPrizeWeight]`, for the greens killed ships leave, where
    /// `Prize:UseDeathPrizeWeights` is on (Gigamon's server; owner,
    /// 2026-12-30): the weight of no green at all, then the prizes'.
    pub death_prize_weights: Option<(u8, [u8; 28])>,
    /// Greens on the map (`[Prize]`): how many per player (1000 = one),
    /// ticks between spawn rounds, spots tried per round, the spawn square
    /// (`MinimumVirtual` + `UpgradeVirtual` per player, in tiles) and how
    /// long a green lasts (ticks, between min and max).
    pub prize_factor: i16,
    pub prize_delay: i16,
    pub prize_hide_count: u8,
    pub minimum_virtual: i16,
    pub upgrade_virtual: i16,
    pub prize_min_exist: i16,
    pub prize_max_exist: i16,
    pub death_prize_time: i16,
    /// Server settings: `Prize:UseTeamkillPrize` and `Prize:TeamkillPrize`
    /// (a fixed prize for killing a teammate, ASSS `game.c`).
    pub use_teamkill_prize: bool,
    pub teamkill_prize: i16,
    /// Server settings: thors, bursts and bricks stay with who took them
    /// (`Prize:DontShareThor` and so on, ASSS `game.c`).
    pub dont_share: [bool; 3],
}

/// Whose energy one sees (ASSS `game.c`, `SEE_ENERGY_MAP`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeeEnergy {
    #[default]
    Nobody,
    Everybody,
    Team,
    /// Only the one a spectator watches.
    Watched,
}

impl SeeEnergy {
    /// ASSS's names (`SEE_TEAM`; `$SEE_TEAM` in its files), Gigamon's
    /// (`Team`), or ASSS's numbers. Anything else: nobody's.
    pub fn parse(v: Option<&str>) -> SeeEnergy {
        let v = v.unwrap_or_default().trim().trim_start_matches('$');
        let v = v.to_ascii_lowercase();
        match v.strip_prefix("see_").unwrap_or(&v) {
            "all" | "1" => SeeEnergy::Everybody,
            "team" | "2" => SeeEnergy::Team,
            "spec" | "3" => SeeEnergy::Watched,
            _ => SeeEnergy::Nobody,
        }
    }
}

/// `[PrizeWeight]` key names, in prize-id order (id = index + 1).
pub const PRIZE_WEIGHT_KEYS: [&str; 28] = [
    "QuickCharge",
    "Energy",
    "Rotation",
    "Stealth",
    "Cloak",
    "XRadar",
    "Warp",
    "Gun",
    "Bomb",
    "BouncingBullets",
    "Thruster",
    "TopSpeed",
    "Recharge",
    "Glue",
    "MultiFire",
    "Proximity",
    "AllWeapons",
    "Shields",
    "Shrapnel",
    "AntiWarp",
    "Repel",
    "Burst",
    "Decoy",
    "Thor",
    "MultiPrize",
    "Brick",
    "Rocket",
    "Portal",
];

impl ArenaWeapons {
    pub fn from_cfg(cfg: &Cfg) -> Self {
        let int = |s, k| cfg.number(s, k).unwrap_or(0) as i32;
        let dmg = |s, k| int(s, k).wrapping_mul(1000);
        let i = |s, k| cfg.i16(s, k);
        let flag = |s, k| cfg.number(s, k).unwrap_or(0) & 1 != 0;
        let byte = |s, k| cfg.number(s, k).unwrap_or(0) as u8;
        Self {
            bullet_damage_level: dmg("Bullet", "BulletDamageLevel"),
            bullet_damage_upgrade: dmg("Bullet", "BulletDamageUpgrade"),
            bomb_damage_level: dmg("Bomb", "BombDamageLevel"),
            burst_damage_level: dmg("Burst", "BurstDamageLevel"),
            inactive_shrap_damage: dmg("Shrapnel", "InactiveShrapDamage"),
            bullet_alive_time: int("Bullet", "BulletAliveTime"),
            bomb_alive_time: int("Bomb", "BombAliveTime"),
            mine_alive_time: int("Mine", "MineAliveTime"),
            decoy_alive_time: int("Misc", "DecoyAliveTime"),
            repel_speed: int("Repel", "RepelSpeed"),
            rocket_thrust: int("Rocket", "RocketThrust"),
            rocket_speed: int("Rocket", "RocketSpeed"),
            shrapnel_speed: int("Shrapnel", "ShrapnelSpeed"),
            exact_damage: flag("Bullet", "ExactDamage"),
            bomb_explode_delay: i("Bomb", "BombExplodeDelay"),
            bomb_explode_pixels: i("Bomb", "BombExplodePixels"),
            jitter_time: i("Bomb", "JitterTime"),
            proximity_distance: i("Bomb", "ProximityDistance"),
            bomb_safety: flag("Bomb", "BombSafety"),
            repel_time: i("Repel", "RepelTime"),
            repel_distance: i("Repel", "RepelDistance"),
            multi_prize_count: i("Prize", "MultiPrizeCount"),
            // Server-side settings: missing = ASSS bricks.c's defaults.
            brick_time: cfg.number("Brick", "BrickTime").unwrap_or(6000) as i16,
            ebomb_shutdown_time: i("Bomb", "EBombShutdownTime"),
            ebomb_damage_percent: i("Bomb", "EBombDamagePercent"),
            bouncing_bomb_damage_percent: i("Bomb", "BBombDamagePercent"),
            shrapnel_damage_percent: i("Shrapnel", "ShrapnelDamagePercent"),
            warp_point_delay: i("Misc", "WarpPointDelay"),
            antiwarp_pixels: i("Toggle", "AntiWarpPixels"),
            prize_negative_factor: i("Prize", "PrizeNegativeFactor"),
            shrapnel_random: flag("Shrapnel", "Random"),
            team_max_mines: byte("Mine", "TeamMaxMines"),
            gravity_bombs: flag("Wormhole", "GravityBombs"),
            wormhole_switch_time: cfg.number("Wormhole", "SwitchTime").unwrap_or(0).max(0) as u32,
            antiwarp_settle_delay: byte("Misc", "AntiWarpSettleDelay"),
            brick_span: cfg.number("Brick", "BrickSpan").unwrap_or(10) as i16,
            brick_mode: BrickMode::parse(cfg.get("Brick", "BrickMode")),
            count_bricks_as_walls: cfg.number("Brick", "CountBricksAsWalls").unwrap_or(1) != 0,
            prize_weights: PRIZE_WEIGHT_KEYS.map(|k| byte("PrizeWeight", k)),
            death_prize_weights: (cfg.number("Prize", "UseDeathPrizeWeights").unwrap_or(0) != 0)
                .then(|| {
                    let weights = PRIZE_WEIGHT_KEYS.map(|k| byte("DPrizeWeight", k));
                    (byte("DPrizeWeight", "NullPrize"), weights)
                }),
            prize_factor: i("Prize", "PrizeFactor"),
            prize_delay: i("Prize", "PrizeDelay"),
            prize_hide_count: byte("Prize", "PrizeHideCount"),
            minimum_virtual: i("Prize", "MinimumVirtual"),
            upgrade_virtual: i("Prize", "UpgradeVirtual"),
            prize_min_exist: i("Prize", "PrizeMinExist"),
            prize_max_exist: i("Prize", "PrizeMaxExist"),
            death_prize_time: if cfg.number("Sniper", "Enabled") == Some(1) {
                cfg.number("Prize", "DeathPrizeTime")
                    .unwrap_or(800)
                    .clamp(0, i16::MAX as i64) as i16
            } else {
                i("Prize", "DeathPrizeTime")
            },
            use_teamkill_prize: i("Prize", "UseTeamkillPrize") != 0,
            teamkill_prize: i("Prize", "TeamkillPrize"),
            dont_share: ["DontShareThor", "DontShareBurst", "DontShareBrick"]
                .map(|k| cfg.number("Prize", k).unwrap_or(0) != 0),
        }
    }
}

impl ArenaSettings {
    pub fn available_ships(&self) -> &'static [ShipKind] {
        let count = if self.sniper_1996 {
            ShipKind::SNIPER_COUNT
        } else {
            self.ship_count.min(ShipKind::ALL.len())
        };
        &ShipKind::ALL[..count]
    }

    /// Read the arena settings from a settings file (missing keys are 0).
    pub fn from_cfg(cfg: &Cfg) -> Self {
        let spawn = |t: u8| SpawnArea {
            x: cfg.i16("Spawn", &format!("Team{t}-X")),
            y: cfg.i16("Spawn", &format!("Team{t}-Y")),
            radius: cfg.u16("Spawn", &format!("Team{t}-Radius")),
        };
        Self {
            sniper_1996: cfg.number("Sniper", "Enabled").unwrap_or(0) == 1,
            ship_count: cfg
                .number("Misc", "ShipCount")
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| (1..=ShipKind::ALL.len()).contains(n))
                .unwrap_or(ShipKind::ALL.len()),
            sniper_ghost_energy: cfg
                .number("Sniper", "GhostEnergy")
                .unwrap_or(500)
                .clamp(0, 65535) as u16,
            sniper_damage_loss_factor: cfg
                .number("Sniper", "DamageLossFactor")
                .unwrap_or(8)
                .clamp(0, 65535) as u16,
            sniper_safe_limit: cfg.number("Misc", "SafetyLimit").unwrap_or(720000).max(0) as u32,
            bounce_factor: cfg.i16("Misc", "BounceFactor"),
            enter_delay: cfg.i16("Kill", "EnterDelay"),
            engine_shutdown_time: cfg.i16("Prize", "EngineShutdownTime"),
            warp_radius_limit: cfg.i16("Misc", "WarpRadiusLimit"),
            radar_mode: cfg.u16("Radar", "RadarMode") as u8,
            spawns: [spawn(0), spawn(1), spawn(2), spawn(3)],
            weapons: ArenaWeapons::from_cfg(cfg),
            flags: ArenaFlags::from_cfg(cfg),
            victory_music: cfg.number("Misc", "VictoryMusic").unwrap_or(0) != 0,
            door_delay: cfg.number("Door", "DoorDelay").unwrap_or(0) as i16,
            door_mode: cfg.number("Door", "DoorMode").unwrap_or(0) as i16,
            reward_delay: cfg.number("Periodic", "RewardDelay").unwrap_or(0) as i32,
            reward_min_players: cfg.number("Periodic", "RewardMinimumPlayers").unwrap_or(0) as i32,
            reward_points: cfg.number("Periodic", "RewardPoints").unwrap_or(100) as i32,
            reward_include_safe: cfg.number("Periodic", "IncludeSafeZones").unwrap_or(0) != 0,
            kill_points: KillPoints::from_cfg(cfg),
            see_energy: SeeEnergy::parse(cfg.get("Misc", "SeeEnergy")),
            spec_see_energy: SeeEnergy::parse(cfg.get("Misc", "SpecSeeEnergy")),
            king: KingSettings::from_cfg(cfg),
            bounty_increase_for_kill: cfg.i16("Kill", "BountyIncreaseForKill"),
            spectator_frequency: cfg
                .number("Team", "SpectatorFrequency")
                .filter(|f| (0..=9999).contains(f))
                .unwrap_or(8025) as u16,
            desired_teams: cfg
                .number("Team", "DesiredTeams")
                .filter(|t| (0..=10000).contains(t))
                .unwrap_or(2) as u16,
            region_check_interval: cfg
                .number("Misc", "RegionCheckInterval")
                .unwrap_or(100)
                .clamp(1, u32::MAX as i64) as u32,
        }
    }

    /// Standard SubSpace (SVS) arena settings, read from `svs.cfg`
    /// (`BounceFactor=22`, `EnterDelay=200`, ...).
    pub fn svs() -> Self {
        Self::from_cfg(svs_cfg())
    }

    /// Bounce factor with the "0 means 16" rule applied.
    pub fn effective_bounce_factor(&self) -> i64 {
        if self.bounce_factor == 0 {
            16
        } else {
            self.bounce_factor as i64
        }
    }
}

impl Default for ArenaSettings {
    fn default() -> Self {
        Self::svs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_energy_is_seen() {
        let read = |t: &str| ArenaSettings::from_cfg(&Cfg::parse(t));
        let a = read("[Misc]\nBounceFactor=22\n");
        assert_eq!((a.see_energy, a.spec_see_energy), Default::default());
        let a = read("[Misc]\nSeeEnergy = $SEE_TEAM\nSpecSeeEnergy=All\n");
        assert_eq!(a.see_energy, SeeEnergy::Team);
        assert_eq!(a.spec_see_energy, SeeEnergy::Everybody);
        assert_eq!(SeeEnergy::parse(Some("SEE_SPEC")), SeeEnergy::Watched);
        assert_eq!(SeeEnergy::parse(Some("0")), SeeEnergy::Nobody);
        assert_eq!(ArenaSettings::svs().see_energy, SeeEnergy::Nobody);
    }

    const ORIGINAL_CD: [(&str, &str); 5] = [
        (
            "hello-dolly",
            include_str!("../../../testdata/original-cd/hello-dolly.cfg"),
        ),
        (
            "alpha-zone",
            include_str!("../../../testdata/original-cd/alpha-zone.cfg"),
        ),
        (
            "jolly-roger",
            include_str!("../../../testdata/original-cd/jolly-roger.cfg"),
        ),
        (
            "mafia",
            include_str!("../../../testdata/original-cd/mafia.cfg"),
        ),
        (
            "castle",
            include_str!("../../../testdata/original-cd/castle.cfg"),
        ),
    ];

    /// The 1990s CD-ROM server settings have the same ship movement as the
    /// later SVS file, for the 7 ships they define (no Shark, no Radius key;
    /// a missing Radius means 0, i.e. the default 14 pixels).
    #[test]
    fn original_cd_settings_have_svs_movement() {
        for (name, text) in ORIGINAL_CD {
            let cfg = Cfg::parse(text);
            for kind in &ShipKind::CLASSIC[..7] {
                let got = ShipSettings::from_cfg(&cfg, *kind).unwrap();
                let svs = ShipSettings::svs(*kind);
                let movement = |s: &ShipSettings| {
                    (
                        s.initial_rotation,
                        s.maximum_rotation,
                        s.initial_thrust,
                        s.maximum_thrust,
                        s.initial_speed,
                        s.maximum_speed,
                    )
                };
                assert_eq!(movement(&got), movement(&svs), "{name} {kind:?}");
                assert_eq!(got.radius, 0, "{name} {kind:?}");
            }
            assert!(ShipSettings::from_cfg(&cfg, ShipKind::Shark).is_none());
            assert_eq!(ArenaSettings::from_cfg(&cfg).bounce_factor, 22, "{name}");
        }
    }

    /// The values used throughout the tests, checked against the file.
    #[test]
    fn missing_brick_settings_use_the_servers_defaults() {
        // ASSS bricks.c: BrickSpan def 10, BrickTime def 6000 (owner,
        // 2026-12-08: a missing setting behaves as in SubSpace/Continuum).
        let a = ArenaWeapons::from_cfg(&Cfg::parse("[Brick]\nBrickTime=1000\n"));
        assert_eq!((a.brick_span, a.brick_time), (10, 1000));
        let a = ArenaWeapons::from_cfg(&Cfg::parse(""));
        assert_eq!((a.brick_span, a.brick_time), (10, 6000));
        let a = ArenaWeapons::from_cfg(&Cfg::parse("[Brick]\nBrickSpan=3\n"));
        assert_eq!(a.brick_span, 3);
    }

    #[test]
    fn brick_mode_is_read_and_defaults_to_vie() {
        let mode = |t: &str| ArenaWeapons::from_cfg(&Cfg::parse(t)).brick_mode;
        assert_eq!(mode(""), BrickMode::Vie);
        assert_eq!(mode("[Brick]\nBrickMode=BRICK_CAGE\n"), BrickMode::Cage);
        assert_eq!(mode("[Brick]\nBrickMode=brick_ahead\n"), BrickMode::Ahead);
        assert_eq!(
            mode("[Brick]\nBrickMode=BRICK_LATERAL\n"),
            BrickMode::Lateral
        );
        assert_eq!(mode("[Brick]\nBrickMode=nonsense\n"), BrickMode::Vie);
        let a = ArenaWeapons::from_cfg(&Cfg::parse(""));
        assert!(a.count_bricks_as_walls);
    }

    #[test]
    fn king_of_the_hill_values() {
        let k = |t: &str| KingSettings::from_cfg(&Cfg::parse(t));
        assert_eq!(
            k(""),
            KingSettings {
                death_count: 0,
                expire_time: 18000,
                reward_factor: 1000,
                adjust_time: 1500,
                min_bounty: 0,
                recover_kills: 0,
            },
            "ASSS koth.c"
        );
        let svs = k(SVS_CFG);
        assert_eq!((svs.expire_time, svs.adjust_time), (30000, 3000));
        assert_eq!((svs.min_bounty, svs.recover_kills), (100, 3));
        assert_eq!(k("[King]\nExpireTime=-5\n").expire_time, 0);
    }

    #[test]
    fn missing_flag_reward_uses_the_servers_default() {
        // ASSS scoring/points_flag.c: Flag:FlagReward def 5000.
        let f = ArenaFlags::from_cfg(&Cfg::parse("[Flag]\nFlagMode=0\n"));
        assert_eq!(f.flag_reward, 5000);
        let f = ArenaFlags::from_cfg(&Cfg::parse("[Flag]\nFlagReward=0\n"));
        assert_eq!(f.flag_reward, 0);
    }

    #[test]
    fn svs_values() {
        let w = ShipSettings::svs(ShipKind::Warbird);
        assert_eq!(
            (w.initial_rotation, w.maximum_rotation, w.initial_thrust),
            (210, 300, 16)
        );
        assert_eq!(
            (w.maximum_thrust, w.initial_speed, w.maximum_speed),
            (19, 2010, 3250)
        );
        assert_eq!(
            (w.initial_energy, w.maximum_energy, w.upgrade_energy),
            (1000, 1700, 100)
        );
        assert_eq!((w.initial_recharge, w.maximum_recharge), (400, 1150));
        assert_eq!((w.upgrade_recharge, w.afterburner_energy), (166, 1200));
        assert_eq!(ShipSettings::svs(ShipKind::Spider).initial_recharge, 500);
        assert_eq!(ShipSettings::svs(ShipKind::Shark).maximum_energy, 1750);
        assert_eq!(
            ShipSettings::svs(ShipKind::Nightwasp),
            ShipSettings::svs(ShipKind::Spider)
        );
        let j = ShipSettings::svs(ShipKind::Javelin);
        assert_eq!((j.initial_speed, j.maximum_speed), (2200, 3750));

        let a = ArenaSettings::svs();
        assert_eq!((a.bounce_factor, a.enter_delay), (22, 200));
        assert_eq!((a.engine_shutdown_time, a.warp_radius_limit), (700, 1024));
        assert_eq!((a.radar_mode, a.spawns), (0, [SpawnArea::default(); 4]));
    }

    #[test]
    fn svs_weapon_values() {
        let w = ShipSettings::svs(ShipKind::Warbird).weapons;
        assert_eq!((w.super_time, w.shield_time), (6000, 4000));
        assert!(!w.emp_bomb && !w.double_barrel);
        assert!(ShipSettings::svs(ShipKind::Terrier).weapons.double_barrel);
        assert!(ShipSettings::svs(ShipKind::Weasel).weapons.emp_bomb);
        let a = ArenaSettings::svs().weapons;
        assert_eq!(
            (a.bullet_damage_level, a.bullet_damage_upgrade),
            (200_000, 100_000)
        );
        assert_eq!(
            (a.bomb_damage_level, a.burst_damage_level),
            (750_000, 515_000)
        );
        assert_eq!(a.inactive_shrap_damage, 3_000);
        assert_eq!(
            (a.bullet_alive_time, a.bomb_alive_time, a.mine_alive_time),
            (550, 6000, 12000)
        );
        assert_eq!((a.bomb_explode_delay, a.bomb_explode_pixels), (150, 80));
        assert_eq!(
            (a.repel_speed, a.repel_time, a.repel_distance),
            (5000, 225, 512)
        );
        assert_eq!(
            (a.rocket_thrust, a.rocket_speed, a.shrapnel_speed),
            (25, 5500, 3000)
        );
        assert!(a.shrapnel_random && a.gravity_bombs && !a.exact_damage);
        assert_eq!(
            (a.team_max_mines, a.brick_span, a.multi_prize_count),
            (12, 7, 10)
        );
        // [PrizeWeight] QuickCharge=80 ... MultiPrize=20, in prize order.
        assert_eq!(a.prize_weights[0], 80);
        assert_eq!(a.prize_weights[24], 20);
        assert_eq!(
            (a.prize_factor, a.prize_delay, a.prize_hide_count),
            (1000, 300, 30)
        );
        assert_eq!((a.minimum_virtual, a.upgrade_virtual), (256, 6));
        assert_eq!((a.prize_min_exist, a.prize_max_exist), (4000, 8000));
    }

    #[test]
    fn bit_fields_are_cut_to_their_width() {
        let cfg = Cfg::parse("[Warbird]\nInitialGuns=5\nShrapnelMax=33\nDoubleBarrel=3\n");
        let w = ShipSettings::from_cfg(&cfg, ShipKind::Warbird)
            .unwrap()
            .weapons;
        assert_eq!(
            (w.initial_guns, w.shrapnel_max, w.double_barrel),
            (1, 1, true)
        );
    }

    #[test]
    fn nightwasp_uses_spider_section_unless_it_has_its_own() {
        let cfg = Cfg::parse("[Spider]\nInitialSpeed=111\n");
        let all = ShipSettings::all_from_cfg(&cfg);
        assert_eq!(all[ShipKind::Nightwasp.index()].initial_speed, 111);
        assert_eq!(
            all[ShipKind::Warbird.index()],
            ShipSettings::svs(ShipKind::Warbird)
        );
        let cfg = Cfg::parse("[Spider]\nInitialSpeed=111\n[Nightwasp]\nInitialSpeed=222\n");
        assert_eq!(ShipSettings::all_from_cfg(&cfg)[8].initial_speed, 222);
    }
}
