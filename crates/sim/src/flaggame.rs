//! The flag game: carried flags, SVS style (`[Flag]` settings).
//!
//! In the original the server runs the game: it places the flags, hands a
//! touched flag to the toucher, moves flags from a killed flagger to his
//! killer, drops them on the map and decides the winner; the game itself
//! applies the flagger rules (speed, thrust, weapons, damage) and the drop
//! timer. Until Milestone 3 the world plays the server's part here, by the
//! same rules, so a server can take it over later.
//!
//! Rules (C nullspace `Game.cpp` / `ShipController.cpp` for the game side;
//! ASSS `fg_wz.py`, Gigamon `CarryFlags.cs` / `FlagGamePoints.cs` and ASSS
//! `doc/flagstuff.txt` for the server side):
//!
//! - **Start:** `MaxFlags` flags (or a random number from 1 to it with
//!   `RandomFlags`) appear on empty tiles in the same area as greens (the
//!   original's `Prize:MinimumVirtual` "prizes/flags/soccer-balls" area),
//!   5 s after the arena starts or a game ends (ASSS's flag timer).
//! - **Touch:** a ship touching a flag on the map (its box against the
//!   flag's tile) takes it, unless the flag is its own team's, it carries
//!   its limit (`CarryFlags`), or it entered less than
//!   `EnterGameFlaggingDelay` ago. Taking a flag starts the drop timer
//!   (`FlagDropDelay`, 0 = never).
//! - **Drop:** when the drop timer runs out or the flagger enters a safe
//!   zone, his flags land on empty tiles within `FlagTerritoryRadius`
//!   tiles of a point up to `FlagTerritoryRadiusCentroid` tiles from him.
//!   `FlagMode` 0: dropped flags belong to nobody; 1: to his team. Changing
//!   ship drops them, belonging to nobody.
//! - **Death:** the killer takes the flags (a teammate only with
//!   `FriendlyTransfer`) if he can carry them all; otherwise they drop.
//! - **Win:** `FlagMode` 0: one team carries every flag; 1: every flag on
//!   the map belongs to one team for 2 s (ASSS `WinDelay`). Each player in
//!   the arena on that team gets (players in game)^2 x `FlagReward` / 1000
//!   points (`FlagRewardMode` 1: scaled by team size / `Team:MaxPerTeam`).
//!   Then the flags go and a new game starts.
//! - **Reset:** a game nobody wins in `FlagResetDelay` ticks starts again.

use crate::map::TileMap;
use crate::rng::VieRng;
use crate::world::{Event, World};
use crate::UNITS_PER_TILE;

/// Ticks from the end of a game to the next one's flags (ASSS `fg_wz`
/// checks every 5 s).
pub const NEXT_GAME_TICKS: u32 = 500;
/// `FlagMode` 1: how long one team must own every flag (ASSS `WinDelay`
/// default, 2 s).
pub const WIN_DELAY_TICKS: u32 = 200;

/// Where a flag is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagState {
    /// On the map at tile (`x`, `y`), owned by a team or nobody.
    OnMap { x: i64, y: i64, owner: Option<u16> },
    /// Carried by player `player`.
    Carried { player: u16 },
}

#[derive(Clone, Debug)]
pub struct FlagGame {
    pub flags: Vec<FlagState>,
    /// Ticks until the next game's flags appear.
    pub start_wait: u32,
    /// Ticks the current game has run.
    pub game_ticks: u32,
    /// `FlagMode` 1: ticks one team has owned every flag.
    win_hold: u32,
    /// Turf: the map was searched for flag tiles.
    pub static_checked: bool,
    /// Stands in for the server's random numbers.
    rng: VieRng,
}

impl Default for FlagGame {
    fn default() -> Self {
        Self {
            flags: Vec::new(),
            start_wait: NEXT_GAME_TICKS,
            game_ticks: 0,
            win_hold: 0,
            static_checked: false,
            rng: VieRng::new(0x0F1A_6000),
        }
    }
}

impl FlagGame {
    /// Flags carried by `player`.
    pub fn carried_by(&self, player: u16) -> usize {
        self.flags
            .iter()
            .filter(|f| **f == FlagState::Carried { player })
            .count()
    }

    fn random(&mut self, below: u32) -> u32 {
        if below == 0 {
            0
        } else {
            self.rng.next() % below
        }
    }
}

/// The nearest empty tile to (`x`, `y`) (searching outward in squares),
/// not in `taken`.
fn empty_tile_near(map: &TileMap, x: i64, y: i64, taken: &[(i64, i64)]) -> Option<(i64, i64)> {
    let ok = |x: i64, y: i64| {
        (0..1024).contains(&x)
            && (0..1024).contains(&y)
            && map.get(x, y) == 0
            && !taken.contains(&(x, y))
    };
    for r in 0..64i64 {
        for dy in -r..=r {
            for dx in -r..=r {
                if (dx.abs() == r || dy.abs() == r) && ok(x + dx, y + dy) {
                    return Some((x + dx, y + dy));
                }
            }
        }
    }
    None
}

impl World {
    fn flags_on_map(&self) -> Vec<(i64, i64)> {
        self.flag_game
            .flags
            .iter()
            .filter_map(|f| match *f {
                FlagState::OnMap { x, y, .. } => Some((x, y)),
                _ => None,
            })
            .collect()
    }

    /// One tick of the flag game (after movement, firing and greens).
    pub(crate) fn flag_tick(&mut self) {
        let fs = self.arena.flags;
        for p in &mut self.players {
            p.flagging_delay = p.flagging_delay.saturating_sub(1);
        }
        if self.flags_off {
            return;
        }
        if self.role == crate::remote::Role::Member {
            // The host runs the flag game; the drop timer is only shown.
            for p in &mut self.players {
                p.ship.flag_timer = p.ship.flag_timer.saturating_sub(1);
            }
            return;
        }
        self.periodic_reward();
        if fs.flag_mode == 2 {
            self.turf_tick();
            return;
        }
        if fs.max_flags <= 0 {
            return;
        }

        // A new game.
        if self.flag_game.flags.is_empty() {
            if self.flag_game.start_wait > 0 {
                self.flag_game.start_wait -= 1;
                return;
            }
            self.spawn_flags();
            return;
        }
        self.flag_game.game_ticks += 1;
        if fs.flag_reset_delay > 0 && self.flag_game.game_ticks >= fs.flag_reset_delay {
            self.end_flag_game();
            self.events.push(Event::FlagGameReset);
            return;
        }

        // Flaggers: safe zones and the drop timer.
        let owned = fs.flag_mode == 1;
        for i in 0..self.players.len() {
            let sh = &mut self.players[i].ship;
            if sh.flags == 0 {
                continue;
            }
            let mut drop = sh.safe;
            if sh.flag_timer > 0 {
                sh.flag_timer -= 1;
                drop |= sh.flag_timer == 0;
            }
            if drop {
                self.drop_flags(i, owned);
            }
        }

        // Touching flags on the map.
        let limit = fs.carry_limit();
        for k in 0..self.flag_game.flags.len() {
            let FlagState::OnMap { x, y, owner } = self.flag_game.flags[k] else {
                continue;
            };
            let (fx0, fy0) = (x * UNITS_PER_TILE, y * UNITS_PER_TILE);
            let (fx1, fy1) = (fx0 + UNITS_PER_TILE, fy0 + UNITS_PER_TILE);
            let taker = self.players.iter().position(|p| {
                if !p.in_game || p.is_dead() || p.flagging_delay > 0 {
                    return false;
                }
                if owner == Some(p.frequency) || p.ship.flags >= limit {
                    return false;
                }
                // The ship's box, one pixel larger (C nullspace).
                let r = (self.ships[p.kind.index()].radius_pixels() + 1) * 1000;
                let (sx, sy) = (p.ship.x, p.ship.y);
                sx - r < fx1 && sx + r > fx0 && sy - r < fy1 && sy + r > fy0
            });
            if let Some(i) = taker {
                self.flag_game.flags[k] = FlagState::Carried { player: i as u16 };
                let sh = &mut self.players[i].ship;
                sh.flags += 1;
                sh.flag_timer = fs.flag_drop_delay.max(0) as u32;
                self.events.push(Event::FlagTaken {
                    player: i as u16,
                    flag: k as u16,
                });
            }
        }

        // Winning.
        let winner = match fs.flag_mode {
            0 => {
                let mut teams = self.flag_game.flags.iter().map(|f| match *f {
                    FlagState::Carried { player } => Some(self.players[player as usize].frequency),
                    _ => None,
                });
                let first = teams.next().flatten();
                first.filter(|t| teams.all(|o| o == Some(*t)))
            }
            1 => {
                let mut owners = self.flag_game.flags.iter().map(|f| match *f {
                    FlagState::OnMap { owner, .. } => owner,
                    _ => None,
                });
                let first = owners.next().flatten();
                let all = first.filter(|t| owners.all(|o| o == Some(*t)));
                if all.is_some() {
                    self.flag_game.win_hold += 1;
                } else {
                    self.flag_game.win_hold = 0;
                }
                all.filter(|_| self.flag_game.win_hold >= WIN_DELAY_TICKS)
            }
            _ => None,
        };
        if let Some(team) = winner {
            self.win_flag_game(team);
        }
    }

    /// Turf (`FlagMode` 2, ASSS `fg_turf`): one static flag on each flag
    /// tile of the map, never carried; touching one makes it your team's.
    fn turf_tick(&mut self) {
        if self.flag_game.flags.is_empty() {
            if self.flag_game.static_checked {
                return;
            }
            self.flag_game.static_checked = true;
            for y in 0..1024 {
                for x in 0..1024 {
                    if self.map.get(x, y) == 170 {
                        self.flag_game
                            .flags
                            .push(FlagState::OnMap { x, y, owner: None });
                    }
                }
            }
            return;
        }
        for k in 0..self.flag_game.flags.len() {
            let FlagState::OnMap { x, y, owner } = self.flag_game.flags[k] else {
                continue;
            };
            let (fx0, fy0) = (x * UNITS_PER_TILE, y * UNITS_PER_TILE);
            let (fx1, fy1) = (fx0 + UNITS_PER_TILE, fy0 + UNITS_PER_TILE);
            let toucher = self.players.iter().position(|p| {
                if !p.in_game || p.is_dead() || p.flagging_delay > 0 || p.left {
                    return false;
                }
                if owner == Some(p.frequency) {
                    return false;
                }
                // The ship's box, one pixel larger (C nullspace).
                let r = (self.ships[p.kind.index()].radius_pixels() + 1) * 1000;
                let (sx, sy) = (p.ship.x, p.ship.y);
                sx - r < fx1 && sx + r > fx0 && sy - r < fy1 && sy + r > fy0
            });
            if let Some(i) = toucher {
                let team = self.players[i].frequency;
                self.flag_game.flags[k] = FlagState::OnMap {
                    x,
                    y,
                    owner: Some(team),
                };
                self.events.push(Event::FlagClaimed {
                    flag: k,
                    player: i as u16,
                    team,
                });
            }
        }
    }

    /// Flags team `team` owns on the map or carries (ASSS
    /// `CountFreqFlags`).
    pub(crate) fn flags_of_team(&self, team: u16) -> usize {
        let his = |f: &&FlagState| match **f {
            FlagState::OnMap { owner, .. } => owner == Some(team),
            FlagState::Carried { player } => {
                (self.players.get(player as usize)).is_some_and(|p| p.frequency == team)
            }
        };
        self.flag_game.flags.iter().filter(his).count()
    }

    /// `[Periodic]` rewards (ASSS `periodic.c` / `points_periodic.c`).
    fn periodic_reward(&mut self) {
        let a = self.arena;
        if a.reward_delay <= 0 || !self.tick.is_multiple_of(a.reward_delay as u32) {
            return;
        }
        let playing = |p: &crate::player::Player| p.in_game && !p.left && !p.spectating;
        let total = self.players.iter().filter(|p| playing(p)).count() as i64;
        if total < a.reward_min_players as i64 {
            return;
        }
        let mut teams: Vec<u16> = self
            .players
            .iter()
            .filter(|p| playing(p))
            .map(|p| p.frequency)
            .collect();
        teams.sort_unstable();
        teams.dedup();
        for team in teams {
            let owned = self.flags_of_team(team) as i64;
            let per = a.reward_points as i64;
            let points = if per > 0 {
                owned * per
            } else {
                owned * -per * total
            };
            if points == 0 {
                continue;
            }
            for p in &mut self.players {
                if playing(p) && p.frequency == team && (!p.ship.safe || a.reward_include_safe) {
                    p.points += points;
                }
            }
            self.events.push(Event::PeriodicReward { team, points });
        }
    }

    /// Place a new game's flags.
    fn spawn_flags(&mut self) {
        let fs = self.arena.flags;
        let a = self.arena.weapons;
        let count = if fs.random_flags {
            1 + self.flag_game.random(fs.max_flags as u32)
        } else {
            fs.max_flags as u32
        };
        let players = self.players.iter().filter(|p| p.in_game).count().max(1) as i64;
        let extent = (a.minimum_virtual as i64 + a.upgrade_virtual as i64 * players).clamp(3, 1024);
        let mut placed: Vec<(i64, i64)> = Vec::new();
        for _ in 0..count {
            let mut spot = None;
            for _ in 0..30 {
                let x = self.flag_game.random((extent - 2) as u32) as i64 + 1 + (1024 - extent) / 2;
                let y = self.flag_game.random((extent - 2) as u32) as i64 + 1 + (1024 - extent) / 2;
                if self.map.get(x, y) == 0 && !placed.contains(&(x, y)) {
                    spot = Some((x, y));
                    break;
                }
            }
            let spot = spot.or_else(|| empty_tile_near(&self.map, 512, 512, &placed));
            if let Some((x, y)) = spot {
                placed.push((x, y));
                self.flag_game
                    .flags
                    .push(FlagState::OnMap { x, y, owner: None });
            }
        }
        self.flag_game.game_ticks = 0;
        self.flag_game.win_hold = 0;
        self.events.push(Event::FlagsAppeared {
            count: self.flag_game.flags.len() as u16,
        });
    }

    /// Player `i` drops every flag he carries near himself, owned by his
    /// team or nobody.
    pub(crate) fn drop_flags(&mut self, i: usize, owned: bool) {
        if self.role == crate::remote::Role::Member {
            return;
        }
        let fs = self.arena.flags;
        let p = &self.players[i];
        let (px, py) = (p.ship.x / UNITS_PER_TILE, p.ship.y / UNITS_PER_TILE);
        let owner = owned.then_some(p.frequency);
        let id = i as u16;
        let count = self.flag_game.carried_by(id);
        let centroid = fs.flag_territory_radius_centroid.max(0) as i64;
        let radius = fs.flag_territory_radius.max(0) as i64;
        let offset = |g: &mut FlagGame, r: i64| {
            if r == 0 {
                0
            } else {
                g.random(2 * r as u32 + 1) as i64 - r
            }
        };
        let cx = px + offset(&mut self.flag_game, centroid);
        let cy = py + offset(&mut self.flag_game, centroid);
        let mut taken = self.flags_on_map();
        for k in 0..self.flag_game.flags.len() {
            if self.flag_game.flags[k] != (FlagState::Carried { player: id }) {
                continue;
            }
            let x = cx + offset(&mut self.flag_game, radius);
            let y = cy + offset(&mut self.flag_game, radius);
            let (x, y) = empty_tile_near(&self.map, x, y, &taken).unwrap_or((px, py));
            taken.push((x, y));
            self.flag_game.flags[k] = FlagState::OnMap { x, y, owner };
        }
        let sh = &mut self.players[i].ship;
        sh.flags = 0;
        sh.flag_timer = 0;
        if count > 0 {
            self.events.push(Event::FlagsDropped {
                player: id,
                count: count as u16,
            });
        }
    }

    /// Player `i` (killed by `killer`) loses his flags: to the killer if he
    /// may take them all, otherwise onto the map.
    pub(crate) fn flags_on_death(&mut self, i: usize, killer: u16) {
        let fs = self.arena.flags;
        let count = self.flag_game.carried_by(i as u16) as u16;
        if count == 0 {
            return;
        }
        let k = killer as usize;
        let takes = k != i
            && self.players.get(k).is_some_and(|kp| {
                kp.in_game
                    && !kp.is_dead()
                    && (kp.frequency != self.players[i].frequency || fs.friendly_transfer)
                    && kp.ship.flags as u32 + count as u32 <= fs.carry_limit() as u32
            });
        if !takes {
            self.drop_flags(i, fs.flag_mode == 1);
            return;
        }
        for f in &mut self.flag_game.flags {
            if *f == (FlagState::Carried { player: i as u16 }) {
                *f = FlagState::Carried { player: killer };
            }
        }
        self.players[i].ship.flags = 0;
        self.players[i].ship.flag_timer = 0;
        let ks = &mut self.players[k].ship;
        ks.flags += count;
        ks.flag_timer = fs.flag_drop_delay.max(0) as u32;
        self.events.push(Event::FlagsTransferred {
            from: i as u16,
            to: killer,
            count,
        });
    }

    fn win_flag_game(&mut self, team: u16) {
        let fs = self.arena.flags;
        let in_game = self.players.iter().filter(|p| p.in_game).count() as i64;
        let members = self
            .players
            .iter()
            .filter(|p| !p.left && p.frequency == team)
            .count() as i64;
        let mut points = in_game * in_game * fs.flag_reward as i64 / 1000;
        if fs.flag_reward_mode == 1 {
            let max = if fs.max_per_team > 0 {
                fs.max_per_team as i64
            } else {
                members.max(1)
            };
            points = points * members / max;
        }
        for p in self.players.iter_mut().filter(|p| p.frequency == team) {
            p.points += points;
        }
        self.end_flag_game();
        self.events.push(Event::FlagGameWon {
            frequency: team,
            points,
        });
    }

    /// Take every flag away; the next game starts in [`NEXT_GAME_TICKS`].
    fn end_flag_game(&mut self) {
        self.flag_game.flags.clear();
        self.flag_game.start_wait = NEXT_GAME_TICKS;
        self.flag_game.game_ticks = 0;
        self.flag_game.win_hold = 0;
        for p in &mut self.players {
            p.ship.flags = 0;
            p.ship.flag_timer = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{TileMap, TILE_SAFE};
    use crate::settings::{ArenaSettings, ShipKind};
    use crate::ship::Input;
    use crate::UNITS_PER_PIXEL;

    /// An empty map, `n` warbirds on teams `teams[i]`, at rest at
    /// tile (100 + 10 i, 100), allowed to touch flags at once.
    fn world(teams: &[u16]) -> World {
        let mut w = World::new(TileMap::empty());
        for &t in teams {
            w.add_player(ShipKind::Warbird, t);
        }
        w.step(&[]);
        for (i, p) in w.players.iter_mut().enumerate() {
            p.flagging_delay = 0;
            p.ship.x = (100 + 10 * i as i64) * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
            p.ship.y = 100 * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
            p.ship.vx = 0;
            p.ship.vy = 0;
        }
        w
    }

    /// Flags on the map at tiles far from everyone.
    fn place(w: &mut World, n: usize) {
        w.flag_game.flags = (0..n as i64)
            .map(|k| FlagState::OnMap {
                x: 600 + 2 * k,
                y: 600,
                owner: None,
            })
            .collect();
        w.flag_game.start_wait = 0;
    }

    /// Put player `i` on flag `k`'s tile.
    fn touch(w: &mut World, i: usize, k: usize) {
        let FlagState::OnMap { x, y, .. } = w.flag_game.flags[k] else {
            panic!("flag {k} not on the map");
        };
        w.players[i].ship.x = x * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
        w.players[i].ship.y = y * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
    }

    const TRENCH_CFG: &str = include_str!("../../../assets/ships/trench.conf");

    /// The Trench Wars map and settings, players on teams `teams`, allowed
    /// to touch flags, parked away from the flags.
    fn trench(teams: &[u16]) -> World {
        let map = TileMap::from_lvl(include_bytes!("../../../assets/maps/trench.lvl")).unwrap();
        let mut w = World::new(map);
        w.apply_cfg(&crate::cfg::Cfg::parse(TRENCH_CFG));
        for &t in teams {
            w.add_player(ShipKind::Spider, t);
        }
        w.step(&[]);
        for p in &mut w.players {
            p.flagging_delay = 0;
        }
        w
    }

    /// Park player `i` on flag `k` (static flags).
    fn stand_on(w: &mut World, i: usize, k: usize) {
        let FlagState::OnMap { x, y, .. } = w.flag_game.flags[k] else {
            panic!("flag {k} not on the map");
        };
        let s = &mut w.players[i].ship;
        s.x = x * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
        s.y = y * UNITS_PER_TILE + 8 * UNITS_PER_PIXEL;
        s.vx = 0;
        s.vy = 0;
    }

    fn claims(w: &World) -> Vec<(usize, u16, u16)> {
        w.events
            .iter()
            .filter_map(|e| match *e {
                Event::FlagClaimed { flag, player, team } => Some((flag, player, team)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn trench_map_has_three_static_flags() {
        let w = trench(&[0]);
        let at: Vec<(i64, i64)> = w
            .flag_game
            .flags
            .iter()
            .map(|f| match *f {
                FlagState::OnMap { x, y, owner: None } => (x, y),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(at, [(510, 269), (512, 269), (514, 269)]);
    }

    #[test]
    fn touch_changes_owner_and_reports() {
        let mut w = trench(&[0, 1]);
        stand_on(&mut w, 1, 1);
        w.step(&[]);
        assert_eq!(claims(&w), [(1, 1, 1)]);
        assert!(matches!(
            w.flag_game.flags[1],
            FlagState::OnMap { owner: Some(1), .. }
        ));
    }

    #[test]
    fn own_team_touch_reports_nothing_new() {
        let mut w = trench(&[0]);
        stand_on(&mut w, 0, 0);
        w.step(&[]);
        assert_eq!(claims(&w).len(), 1);
        for _ in 0..50 {
            w.step(&[]);
            assert!(claims(&w).is_empty());
        }
    }

    #[test]
    fn static_flags_never_carried_or_dropped() {
        let mut w = trench(&[0]);
        stand_on(&mut w, 0, 2);
        for _ in 0..100 {
            w.step(&[]);
        }
        assert_eq!(w.players[0].ship.flags, 0);
        assert_eq!(w.flag_game.flags.len(), 3);
        assert!(w
            .flag_game
            .flags
            .iter()
            .all(|f| matches!(f, FlagState::OnMap { .. })));
        w.kill(0, 0);
        assert!(matches!(
            w.flag_game.flags[2],
            FlagState::OnMap {
                owner: Some(0),
                x: 514,
                ..
            }
        ));
    }

    #[test]
    fn periodic_turf_reward() {
        // Trench Wars: RewardDelay 15000, RewardPoints 200 per flag owned.
        let mut w = trench(&[0, 1]);
        stand_on(&mut w, 0, 0);
        w.step(&[]);
        stand_on(&mut w, 0, 1);
        w.step(&[]);
        let (p0, p1) = (w.players[0].points, w.players[1].points);
        let mut rewarded = false;
        for _ in 0..15000 {
            w.step(&[]);
            rewarded |= w.events.contains(&Event::PeriodicReward {
                team: 0,
                points: 400,
            });
        }
        assert!(rewarded);
        assert_eq!(w.players[0].points, p0 + 400, "2 flags x 200");
        assert_eq!(w.players[1].points, p1, "team 1 owns none");
    }

    #[test]
    fn svs_flag_settings() {
        let f = ArenaSettings::svs().flags;
        assert_eq!((f.max_flags, f.random_flags, f.flag_mode), (16, false, 0));
        assert_eq!((f.carry_flags, f.carry_limit()), (1, u16::MAX));
        assert_eq!((f.flag_drop_delay, f.enter_game_flagging_delay), (0, 12000));
        assert_eq!((f.flag_reward, f.flag_reward_mode), (1000, 0));
        assert_eq!(f.flag_territory_radius, 8);
        assert_eq!(f.flag_reset_delay, 1_440_000);
        assert!(f.friendly_transfer && f.flagger_on_radar);
        assert_eq!(f.flagger_kill_multiplier, 2);
        assert_eq!(
            (f.flagger_fire_cost_percent, f.flagger_damage_percent),
            (1000, 1000)
        );
    }

    #[test]
    fn sixteen_flags_appear_after_five_seconds_on_open_tiles() {
        let map = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
        let mut w = World::new(map);
        w.add_player(ShipKind::Warbird, 0);
        for _ in 0..NEXT_GAME_TICKS {
            w.step(&[]);
            assert!(w.flag_game.flags.is_empty());
        }
        w.step(&[]);
        assert!(w.events.contains(&Event::FlagsAppeared { count: 16 }));
        let spots = w.flags_on_map();
        assert_eq!(spots.len(), 16);
        let a = w.arena.weapons;
        let extent = (a.minimum_virtual + a.upgrade_virtual) as i64;
        for &(x, y) in &spots {
            assert_eq!(w.map.get(x, y), 0, "flag on a wall at {x},{y}");
            assert!((x - 512).abs() <= extent / 2 && (y - 512).abs() <= extent / 2);
        }
        let mut distinct = spots.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 16);
    }

    #[test]
    fn touching_a_flag_takes_it_unless_too_soon_or_own_team() {
        let mut w = world(&[0, 1]);
        place(&mut w, 2);
        // Too soon after entering.
        w.players[0].flagging_delay = 5;
        touch(&mut w, 0, 0);
        w.step(&[]);
        assert!(matches!(w.flag_game.flags[0], FlagState::OnMap { .. }));
        let mut taken_at = None;
        for t in 0..5 {
            w.step(&[]);
            if w.events.contains(&Event::FlagTaken { player: 0, flag: 0 }) {
                taken_at = Some(t);
            }
        }
        // Taken on the fifth tick (the delay counts down to 0 within it).
        assert_eq!(taken_at, Some(3));
        assert_eq!(w.flag_game.flags[0], FlagState::Carried { player: 0 });
        assert_eq!(w.players[0].ship.flags, 1);
        // A flag of your own team stays.
        w.flag_game.flags[1] = FlagState::OnMap {
            x: 602,
            y: 600,
            owner: Some(1),
        };
        touch(&mut w, 1, 1);
        w.step(&[]);
        assert!(matches!(w.flag_game.flags[1], FlagState::OnMap { .. }));
    }

    #[test]
    fn carry_limit() {
        let mut w = world(&[0]);
        w.arena.flags.carry_flags = 2; // one at a time
        place(&mut w, 2);
        touch(&mut w, 0, 0);
        w.step(&[]);
        touch(&mut w, 0, 1);
        w.step(&[]);
        assert_eq!(w.players[0].ship.flags, 1);
        assert!(matches!(w.flag_game.flags[1], FlagState::OnMap { .. }));
    }

    #[test]
    fn the_killer_takes_the_flags() {
        let mut w = world(&[0, 1]);
        place(&mut w, 3);
        for k in 0..2 {
            touch(&mut w, 0, k);
            w.step(&[]);
        }
        assert_eq!(w.players[0].ship.flags, 2);
        w.kill(0, 1);
        assert_eq!(w.players[0].ship.flags, 0);
        assert_eq!(w.players[1].ship.flags, 2);
        assert_eq!(w.flag_game.carried_by(1), 2);
        assert!(w.events.contains(&Event::FlagsTransferred {
            from: 0,
            to: 1,
            count: 2
        }));
    }

    #[test]
    fn flags_drop_when_the_killer_cant_take_them() {
        // A teammate without FriendlyTransfer.
        let mut w = world(&[0, 0]);
        w.arena.flags.friendly_transfer = false;
        place(&mut w, 2); // (one stays on the map, or carrying it would win)
        touch(&mut w, 0, 0);
        w.step(&[]);
        w.kill(0, 1);
        assert_eq!(w.players[1].ship.flags, 0);
        assert!(matches!(
            w.flag_game.flags[0],
            FlagState::OnMap { owner: None, .. }
        ));
        // A killer already at his limit.
        let mut w = world(&[0, 1]);
        w.arena.flags.carry_flags = 2;
        place(&mut w, 2);
        touch(&mut w, 0, 0);
        w.step(&[]);
        touch(&mut w, 1, 1);
        w.step(&[]);
        w.kill(0, 1);
        assert_eq!(w.players[1].ship.flags, 1);
        assert!(matches!(w.flag_game.flags[0], FlagState::OnMap { .. }));
    }

    #[test]
    fn dropped_flags_scatter_within_the_territory_radius() {
        let mut w = world(&[0]);
        place(&mut w, 16);
        for k in 0..16 {
            touch(&mut w, 0, k);
            w.step(&[]);
        }
        // (Carrying all 16 alone wins: take the win check out of the way.)
        assert_eq!(w.players[0].points, 1);
        place(&mut w, 7); // (one stays on the map, or carrying them would win)
        for k in 0..6 {
            touch(&mut w, 0, k);
            w.step(&[]);
        }
        let (px, py) = (
            w.players[0].ship.x / UNITS_PER_TILE,
            w.players[0].ship.y / UNITS_PER_TILE,
        );
        w.drop_flags(0, false);
        let spots: Vec<(i64, i64)> = w.flag_game.flags[..6]
            .iter()
            .map(|f| match *f {
                FlagState::OnMap { x, y, .. } => (x, y),
                _ => panic!("not dropped"),
            })
            .collect();
        assert_eq!(spots.len(), 6);
        for &(x, y) in &spots {
            assert!((x - px).abs() <= 8 && (y - py).abs() <= 8, "{x},{y}");
        }
        let mut d = spots.clone();
        d.sort();
        d.dedup();
        assert_eq!(d.len(), 6);
        assert!(w
            .flag_game
            .flags
            .iter()
            .all(|f| matches!(f, FlagState::OnMap { owner: None, .. })));
        assert_eq!(w.players[0].ship.flags, 0);
    }

    #[test]
    fn safe_zones_and_the_drop_timer_drop_flags() {
        let mut w = world(&[0]);
        w.arena.flags.flag_drop_delay = 100;
        place(&mut w, 2);
        touch(&mut w, 0, 0);
        w.step(&[]);
        assert_eq!(w.players[0].ship.flag_timer, 100);
        w.players[0].ship.x += 10 * UNITS_PER_TILE;
        for _ in 0..99 {
            w.step(&[]);
        }
        assert_eq!(w.players[0].ship.flags, 1);
        w.step(&[]);
        assert_eq!(w.players[0].ship.flags, 0);
        assert!(w.events.contains(&Event::FlagsDropped {
            player: 0,
            count: 1
        }));
        // Safe zone.
        let mut w = world(&[0]);
        place(&mut w, 2);
        touch(&mut w, 0, 0);
        w.step(&[]);
        let (x, y) = (
            w.players[0].ship.x / UNITS_PER_TILE,
            w.players[0].ship.y / UNITS_PER_TILE,
        );
        w.map.set(x + 5, y, TILE_SAFE);
        w.players[0].ship.x += 5 * UNITS_PER_TILE;
        w.step(&[]);
        w.step(&[]);
        assert_eq!(w.players[0].ship.flags, 0);
    }

    #[test]
    fn carrying_every_flag_wins_svs_style() {
        let mut w = world(&[0, 1, 1]);
        place(&mut w, 3);
        for k in 0..3 {
            touch(&mut w, 0, k);
            w.step(&[]);
        }
        // 3 players in game: 3^2 x 1000 / 1000 = 9 points for each of
        // team 0's members.
        assert!(w.events.contains(&Event::FlagGameWon {
            frequency: 0,
            points: 9
        }));
        assert_eq!(w.players[0].points, 9);
        assert_eq!(w.players[1].points, 0);
        assert!(w.flag_game.flags.is_empty());
        assert_eq!(w.players[0].ship.flags, 0);
        // A new game 5 s later.
        for _ in 0..NEXT_GAME_TICKS {
            w.step(&[]);
        }
        w.step(&[]);
        assert_eq!(w.flag_game.flags.len(), 16);
    }

    #[test]
    fn owning_every_dropped_flag_wins_in_flag_mode_1() {
        let mut w = world(&[0, 1]);
        w.arena.flags.flag_mode = 1;
        w.flag_game.flags = vec![
            FlagState::OnMap {
                x: 600,
                y: 600,
                owner: Some(1),
            },
            FlagState::OnMap {
                x: 602,
                y: 600,
                owner: Some(1),
            },
        ];
        w.flag_game.start_wait = 0;
        for _ in 0..WIN_DELAY_TICKS - 1 {
            w.step(&[]);
            assert!(!w.flag_game.flags.is_empty());
        }
        w.step(&[]);
        assert!(w
            .events
            .iter()
            .any(|e| matches!(e, Event::FlagGameWon { frequency: 1, .. })));
    }

    #[test]
    fn an_unwon_game_resets() {
        let mut w = world(&[0]);
        w.arena.flags.flag_reset_delay = 50;
        place(&mut w, 2);
        for _ in 0..49 {
            w.step(&[]);
        }
        assert_eq!(w.flag_game.flags.len(), 2);
        w.step(&[]);
        assert!(w.events.contains(&Event::FlagGameReset));
        assert!(w.flag_game.flags.is_empty());
    }

    #[test]
    fn changing_ship_drops_flags() {
        let mut w = world(&[0]);
        place(&mut w, 2);
        touch(&mut w, 0, 0);
        w.step(&[]);
        w.change_ship(0, ShipKind::Javelin);
        assert_eq!(w.players[0].ship.flags, 0);
        assert!(matches!(
            w.flag_game.flags[0],
            FlagState::OnMap { owner: None, .. }
        ));
    }

    #[test]
    fn flaggers_follow_the_flagger_settings() {
        // Speed: a flagger's top speed changes by FlaggerSpeedAdjustment.
        let mut w = world(&[0]);
        w.arena.flags.flagger_speed_adjustment = -1000;
        w.players[0].ship.flags = 1;
        let top = w.players[0].ship.speed as i64 - 1000;
        let fwd = Input {
            forward: true,
            ..Input::NONE
        };
        for _ in 0..500 {
            w.step(&[fwd]);
        }
        let sh = w.players[0].ship;
        assert!(sh.vx * sh.vx + sh.vy * sh.vy <= top * top);
        assert!(sh.vx * sh.vx + sh.vy * sh.vy >= (top - 50) * (top - 50));
        // Damage: FlaggerDamagePercent.
        let mut w = world(&[0, 1]);
        w.arena.flags.flagger_damage_percent = 500;
        w.arena.weapons.exact_damage = true;
        w.players[0].ship.flags = 1;
        w.players[0].ship.recharge = 0;
        let before = w.players[0].ship.energy;
        let shot = |w: &mut World| {
            let p = &w.players[0].ship;
            w.weapons.spawn(
                1,
                1,
                &w.ships[0],
                &w.arena,
                p.x,
                p.y - 3 * UNITS_PER_TILE,
                0,
                0,
                20, // facing down, at the flagger
                crate::weapon::WeaponKind::Bullet(crate::weapon::BulletWeapon {
                    level: 0,
                    multi: false,
                    link: None,
                }),
            );
        };
        shot(&mut w);
        for _ in 0..60 {
            w.step(&[]);
        }
        let taken = before - w.players[0].ship.energy;
        assert_eq!(taken as i32, w.arena.weapons.bullet_damage_level / 2);
    }
}
