//! Prizes on the map ("greens"): where and when they appear, how long they
//! last, and picking them up.
//!
//! Rules from plushmonkey's nullspace (C++, MIT licence; see
//! `THIRD_PARTY_NOTICES.md`), cross-checked against nullspace-rs
//! `prize.rs` `PrizeManager` (no licence: read for the rules only).
//!
//! - Every `PrizeDelay` ticks, `PrizeHideCount` spots are tried in a square
//!   around the map centre, `MinimumVirtual + UpgradeVirtual x players`
//!   tiles wide. Each spot gets a random prize (one in
//!   `PrizeNegativeFactor` is a bad one) lasting `PrizeMinExist` to
//!   `PrizeMaxExist` ticks; it is placed if the tile is empty and there are
//!   fewer than `PrizeFactor x players / 1000` greens.
//! - The random numbers come from a seed the server sends (the same for
//!   everyone, so all players see the same greens); after each round the
//!   seed moves on. Until the server exists the game picks the seed.
//! - A ship touching a green gets its prize and one more bounty.
//! - The server replaces the seed now and then (with its security check);
//!   a new seed also restarts the `PrizeDelay` count, so every client's
//!   greens stay in step. Until Milestone 3, [`SeedSource`] plays that part.

use crate::map::TileMap;
use crate::rng::VieRng;
use crate::settings::ArenaSettings;
use crate::{UNITS_PER_PIXEL, UNITS_PER_TILE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Green {
    /// The tile it was placed on.
    pub x: i64,
    pub y: i64,
    /// Its top-left corner (1/1000 px): the tile's corner for greens placed
    /// by the seed, the dead ship's exact position for death greens. It
    /// covers one tile from there.
    pub px: i64,
    pub py: i64,
    /// Prize id; negative = the bad version.
    pub prize_id: i32,
    pub remaining_ticks: u32,
    /// Elapsed ticks since placement (Sniper animates each bonus independently).
    pub age_ticks: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Greens {
    pub list: Vec<Green>,
    /// Where the greens picked up in the last tick were (`px`, `py`).
    pub picked: Vec<(i64, i64)>,
    /// No greens until a seed is set.
    pub seed: Option<i32>,
    counter: u32,
}

/// A ship that may pick up greens this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Collector {
    pub id: u16,
    pub x: i64,
    pub y: i64,
    /// Ship radius in pixels.
    pub radius: i64,
}

impl Greens {
    /// Start (or restart) the green sequence from `seed`.
    pub fn set_seed(&mut self, seed: i32) {
        self.seed = Some(seed);
        self.counter = 0;
    }

    /// One tick: pickups, expiry, then (every `PrizeDelay` ticks) a spawn
    /// round. Returns the pickups as `(player, prize_id)`.
    pub fn tick(
        &mut self,
        collectors: &[Collector],
        arena: &ArenaSettings,
        map: &TileMap,
        player_count: u32,
    ) -> Vec<(u16, i32)> {
        let mut taken = Vec::new();
        self.picked.clear();
        for c in collectors {
            let r = c.radius * UNITS_PER_PIXEL;
            for g in &mut self.list {
                if g.remaining_ticks == 0 {
                    continue;
                }
                let (gx0, gy0) = (g.px, g.py);
                let (gx1, gy1) = (gx0 + UNITS_PER_TILE, gy0 + UNITS_PER_TILE);
                let hit = c.x + r > gx0 && c.x - r < gx1 && c.y + r > gy0 && c.y - r < gy1;
                if hit {
                    taken.push((c.id, g.prize_id));
                    self.picked.push((g.px, g.py));
                    g.remaining_ticks = 0;
                }
            }
        }
        for g in &mut self.list {
            g.remaining_ticks = g.remaining_ticks.saturating_sub(1);
            g.age_ticks = g.age_ticks.wrapping_add(1);
        }
        self.list.retain(|g| g.remaining_ticks > 0);
        self.spawn(arena, map, player_count);
        taken
    }

    fn spawn(&mut self, arena: &ArenaSettings, map: &TileMap, player_count: u32) {
        let Some(seed) = self.seed else { return };
        let a = &arena.weapons;
        self.counter = self.counter.wrapping_add(1);
        let max = (a.prize_factor.max(0) as u32 * player_count / 1000) as usize;
        let max = if arena.sniper_1996 { max.min(16) } else { max };
        if a.prize_delay <= 0 || self.counter < a.prize_delay as u32 {
            return;
        }
        let extent = (a.minimum_virtual as i64 + a.upgrade_virtual as i64 * player_count as i64)
            .clamp(3, 1024) as u32;
        let mut rng = VieRng::new(seed);
        for _ in 0..a.prize_hide_count {
            let rx = rng.next();
            let ry = rng.next();
            let x = ((rx % (extent - 2)) + 1 + (1024 - extent) / 2) as i64;
            let y = ((ry % (extent - 2)) + 1 + (1024 - extent) / 2) as i64;
            let prize_id = crate::prize::generate_prize_id(arena, &mut rng, true);
            let range = (a.prize_max_exist as i32 - a.prize_min_exist as i32).max(0) as u32;
            let duration = rng.next() % (range + 1) + a.prize_min_exist as u32;
            // Prize 0 (all weights zero) places nothing, as in the reference.
            if prize_id != 0
                && self.list.len() < max
                && map.get(x, y) == 0
                && (!arena.sniper_1996 || !self.list.iter().any(|g| g.x == x && g.y == y))
            {
                self.list.push(Green {
                    x,
                    y,
                    px: x * UNITS_PER_TILE,
                    py: y * UNITS_PER_TILE,
                    prize_id,
                    remaining_ticks: duration,
                    age_ticks: 0,
                });
            }
        }
        self.set_seed(rng.seed);
    }
}

impl Greens {
    /// Sniper's kill-event bonus occupies an empty tile, like ordinary
    /// bonuses. The original client limits both kinds to 16 total.
    pub fn drop_sniper_death_green(
        &mut self,
        x: i64,
        y: i64,
        prize_id: i32,
        arena: &ArenaSettings,
        map: &TileMap,
    ) {
        let (tx, ty) = (x.div_euclid(UNITS_PER_TILE), y.div_euclid(UNITS_PER_TILE));
        if self.list.len() >= 16
            || !(0..1024).contains(&tx)
            || !(0..1024).contains(&ty)
            || map.get(tx, ty) != 0
            || self.list.iter().any(|g| g.x == tx && g.y == ty)
        {
            return;
        }
        self.drop_death_green(tx * UNITS_PER_TILE, ty * UNITS_PER_TILE, prize_id, arena);
    }

    /// A death green: dropped where a ship died, at its exact position,
    /// for `DeathPrizeTime` ticks (C nullspace `SpawnDeathGreen`; the
    /// server picks the prize).
    pub fn drop_death_green(&mut self, x: i64, y: i64, prize_id: i32, arena: &ArenaSettings) {
        let time = arena.weapons.death_prize_time;
        if prize_id <= 0 || time <= 0 {
            return;
        }
        self.list.push(Green {
            x: x.div_euclid(UNITS_PER_TILE),
            y: y.div_euclid(UNITS_PER_TILE),
            px: x,
            py: y,
            prize_id,
            remaining_ticks: time as u32,
            age_ticks: 0,
        });
    }
}

/// Stand-in for the server's green seeds until Milestone 3: a fresh
/// random seed at the start and then every `interval_ticks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedSource {
    rng: VieRng,
    interval_ticks: u32,
    wait_ticks: u32,
}

impl SeedSource {
    /// How often the seed changes: once a minute, as ASSS does
    /// (`core/security.c`: `send_timer` every 6000 centiseconds makes new
    /// green and door seeds; the first change is 25 s after the server
    /// starts, and players entering get the current seed).
    pub const INTERVAL_TICKS: u32 = 6000;

    /// `start` should be unpredictable (the clock); 0 is moved to 1.
    pub fn new(start: i32, interval_ticks: u32) -> Self {
        Self {
            rng: VieRng::new(if start == 0 { 1 } else { start }),
            interval_ticks: interval_ticks.max(1),
            wait_ticks: 0,
        }
    }

    /// One tick; returns a new seed when it is time for one (the first tick
    /// at once). Never 0, which the original treats as "no greens".
    pub fn tick(&mut self) -> Option<i32> {
        if self.wait_ticks > 0 {
            self.wait_ticks -= 1;
            return None;
        }
        self.wait_ticks = self.interval_ticks - 1;
        loop {
            let seed = self.rng.next() as i32;
            if seed != 0 {
                return Some(seed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svs_one_player_gets_one_green_near_the_centre() {
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        let mut g = Greens::default();
        // No seed, no greens.
        for _ in 0..1000 {
            g.tick(&[], &arena, &map, 1);
        }
        assert!(g.list.is_empty());
        g.set_seed(1234);
        // The first round comes after PrizeDelay (300) ticks.
        for _ in 0..299 {
            g.tick(&[], &arena, &map, 1);
        }
        assert!(g.list.is_empty());
        g.tick(&[], &arena, &map, 1);
        // PrizeFactor 1000: one green per player.
        assert_eq!(g.list.len(), 1);
        let green = g.list[0];
        // Square of 256 + 6 = 262 tiles around the centre.
        let lo = (1024 - 262) / 2;
        assert!((lo..lo + 262).contains(&green.x) && (lo..lo + 262).contains(&green.y));
        assert!((3999..=8000).contains(&green.remaining_ticks));
        assert!(green.prize_id != 0);
    }

    #[test]
    fn sniper_preset_generates_prizes_in_solo_play() {
        let cfg = crate::cfg::Cfg::parse(include_str!("../../../assets/ships/sniper.conf"));
        let arena = ArenaSettings::from_cfg(&cfg);
        let map = TileMap::empty();
        let mut g = Greens::default();
        g.set_seed(1234);
        for _ in 0..100 {
            g.tick(&[], &arena, &map, 1);
        }
        assert_eq!(g.list.len(), 1);
        let green = g.list[0];
        assert!((381..643).contains(&green.x));
        assert!((381..643).contains(&green.y));
    }

    #[test]
    fn more_players_more_greens_and_they_expire() {
        let mut arena = ArenaSettings::svs();
        arena.weapons.prize_min_exist = 500;
        arena.weapons.prize_max_exist = 500;
        let map = TileMap::empty();
        let mut g = Greens::default();
        g.set_seed(99);
        for _ in 0..300 * 10 {
            g.tick(&[], &arena, &map, 20);
            assert!(g.list.len() <= 20);
        }
        assert!(g.list.len() > 1);
        // Stop spawning; all expire within their lifetime.
        arena.weapons.prize_delay = 0;
        for _ in 0..500 {
            g.tick(&[], &arena, &map, 20);
        }
        assert!(g.list.is_empty());
    }

    #[test]
    fn greens_only_on_empty_tiles() {
        let arena = ArenaSettings::svs();
        let mut map = TileMap::empty();
        for y in 0..1024 {
            for x in 0..1024 {
                map.set(x, y, 1);
            }
        }
        let mut g = Greens::default();
        g.set_seed(5);
        for _ in 0..3000 {
            g.tick(&[], &arena, &map, 30);
        }
        assert!(g.list.is_empty());
    }

    #[test]
    fn touching_a_green_takes_it() {
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        let mut g = Greens::default();
        g.list.push(Green {
            x: 500,
            y: 500,
            px: 500 * UNITS_PER_TILE,
            py: 500 * UNITS_PER_TILE,
            prize_id: 8,
            remaining_ticks: 100,
            age_ticks: 0,
        });
        // A ship (radius 14) whose edge is just short of the tile: nothing.
        let far = Collector {
            id: 0,
            x: (500 * 16 - 14) * 1000,
            y: 500 * 16 * 1000,
            radius: 14,
        };
        assert!(g.tick(&[far], &arena, &map, 1).is_empty());
        let near = Collector {
            x: far.x + 1,
            ..far
        };
        assert_eq!(g.tick(&[near], &arena, &map, 1), vec![(0, 8)]);
        assert!(g.list.is_empty());
    }

    #[test]
    fn same_seed_same_greens() {
        let arena = ArenaSettings::svs();
        let map = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
        let run = || {
            let mut g = Greens::default();
            g.set_seed(42);
            for _ in 0..3000 {
                g.tick(&[], &arena, &map, 10);
            }
            g.list
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn seed_source_gives_new_seeds_once_a_minute() {
        let mut src = SeedSource::new(12345, SeedSource::INTERVAL_TICKS);
        let first = src.tick().expect("a seed at once");
        let mut seeds = vec![first];
        for t in 1..=3 * 6000 {
            if let Some(s) = src.tick() {
                assert_eq!(t % 6000, 0, "only every 6000 ticks");
                seeds.push(s);
            }
        }
        assert_eq!(seeds.len(), 4);
        assert!(seeds.iter().all(|&s| s != 0));
        seeds.dedup();
        assert_eq!(seeds.len(), 4, "each seed differs");
        // Same start, same seeds (deterministic for tests).
        let mut again = SeedSource::new(12345, 6000);
        assert_eq!(again.tick(), Some(first));
    }

    #[test]
    fn a_new_seed_restarts_the_prize_delay() {
        let arena = ArenaSettings::svs();
        let map = TileMap::empty();
        let mut g = Greens::default();
        g.set_seed(1234);
        for _ in 0..299 {
            g.tick(&[], &arena, &map, 1);
        }
        // New seed one tick before the round: the count starts again.
        g.set_seed(777);
        g.tick(&[], &arena, &map, 1);
        assert!(g.list.is_empty());
        for _ in 0..298 {
            g.tick(&[], &arena, &map, 1);
        }
        assert!(g.list.is_empty());
        g.tick(&[], &arena, &map, 1);
        assert_eq!(g.list.len(), 1);
    }

    #[test]
    fn no_weights_no_greens() {
        let mut arena = ArenaSettings::svs();
        arena.weapons.prize_weights.iter_mut().for_each(|w| *w = 0);
        let map = TileMap::empty();
        let mut g = Greens::default();
        g.set_seed(3);
        for _ in 0..3000 {
            g.tick(&[], &arena, &map, 30);
        }
        assert!(g.list.is_empty());
    }

    #[test]
    fn greens_spread_over_the_svs_map_with_changing_seeds() {
        // Ten minutes alone in SVS with the local seed source: greens keep
        // coming, in many different places, all on open tiles.
        let arena = ArenaSettings::svs();
        let map = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
        let mut g = Greens::default();
        let mut src = SeedSource::new(2026, SeedSource::INTERVAL_TICKS);
        let mut spots = std::collections::BTreeSet::new();
        for _ in 0..60_000 {
            if let Some(s) = src.tick() {
                g.set_seed(s);
            }
            // Pick each green up at once, like a player hunting them.
            let taken: Vec<Collector> = g
                .list
                .iter()
                .map(|x| Collector {
                    id: 0,
                    x: x.x * UNITS_PER_TILE + UNITS_PER_TILE / 2,
                    y: x.y * UNITS_PER_TILE + UNITS_PER_TILE / 2,
                    radius: 1,
                })
                .collect();
            for x in &g.list {
                assert_eq!(map.get(x.x, x.y), 0);
                spots.insert((x.x, x.y));
            }
            g.tick(&taken, &arena, &map, 1);
        }
        assert!(spots.len() > 100, "only {} spots", spots.len());
    }
}
