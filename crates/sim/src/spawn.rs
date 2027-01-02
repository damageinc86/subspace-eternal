//! Where a ship starts (at entry, after death, after a ship change).
//!
//! Follows `nullspace-rs` (`spawn.rs`), cross-checked with `zero`
//! (`PlayerManager::Spawn`):
//!
//! - If any `[Spawn]` team area is set, the ship's team uses area
//!   `frequency % count`; with a radius, up to 100 random tiles within the
//!   square of that radius are tried; otherwise (or if none fits) the
//!   area's centre.
//! - Otherwise, with `RadarMode` 0, up to 100 random tiles near the map
//!   centre are tried; the area grows with the number of players and is
//!   capped by `WarpRadiusLimit`. With `RadarMode` 1-4, teams start in
//!   their own half or quarter.
//! - A tile is used if a ship of this radius fits there (no solid tile
//!   under any part of it). If nothing fits, the map centre (512, 512).
//!
//! The seed is the current tick, as in nullspace-rs. The two references
//! differ in small details here (zero uses the C library's `rand()` and
//! `0x2000` where nullspace-rs has `0x200` for the player-count growth;
//! nullspace-rs leaves out zero's 8-bit cut in modes 1-4, which would put
//! ships off the map). We follow nullspace-rs except for that 8-bit cut.
//! Start positions are random either way, so this does not affect how
//! ships fly.

use crate::map::TileMap;
use crate::rng::VieRng;
use crate::settings::ArenaSettings;

/// Whether a ship of `radius` pixels centred on the top-left corner of tile
/// `(x, y)` touches no solid tile (nullspace-rs `Map::can_fit`).
pub fn can_fit(map: &TileMap, x: u16, y: u16, radius: i64) -> bool {
    let (px, py) = (x as i64 * 16, y as i64 * 16);
    let tiles = |a: i64| (a / 16) as u16 as i64;
    let (left, right) = (tiles(px - radius), tiles(px + radius));
    let (top, bottom) = (tiles(py - radius), tiles(py + radius));
    (top..=bottom).all(|ty| (left..=right).all(|tx| !map.is_solid(tx, ty)))
}

/// Team `frequency`'s `[Spawn]` area as tiles: (centre x, centre y,
/// radius), read as [`spawn_tile`] reads it (0 = the middle, negative counts
/// from the far edge, team `frequency % count` of the areas set). `None`
/// when no area is set.
pub fn spawn_area(arena: &ArenaSettings, frequency: u16) -> Option<(i64, i64, i64)> {
    let areas: Vec<_> = arena.spawns.iter().filter(|a| a.is_set()).collect();
    if areas.is_empty() {
        return None;
    }
    let area = areas[frequency as usize % areas.len()];
    let centre = |c: i16| -> i64 {
        match c {
            0 => 512,
            c if c < 0 => c as i64 + 1024,
            c => c as i64,
        }
    };
    Some((centre(area.x), centre(area.y), area.radius as i64))
}

/// The players [`spawn_tile`] is to reckon with. Its square grows by
/// `0x200` for every eight, as in nullspace-rs; Continuum's (0x43be10), C
/// nullspace's and zero's by `0x2000`.
pub fn crowd(players: u32, original: bool) -> u32 {
    if original {
        players / 8 * 128
    } else {
        players
    }
}

/// The start tile for a ship. The ship is placed on that tile's top-left
/// corner, as in the reference.
pub fn spawn_tile(
    arena: &ArenaSettings,
    map: &TileMap,
    radius: i64,
    frequency: u16,
    player_count: u32,
    seed: i32,
) -> (i64, i64) {
    spawn_tile_about(arena, map, radius, frequency, player_count, seed, None)
}

/// [`spawn_tile`], with the up to 20 tiles by which each ship misses the drawn
/// place from a number of their own: whoever has the same `seed` comes out
/// round the same place (Continuum 0x43be10).
pub fn spawn_tile_about(
    arena: &ArenaSettings,
    map: &TileMap,
    radius: i64,
    frequency: u16,
    player_count: u32,
    seed: i32,
    spread: Option<u32>,
) -> (i64, i64) {
    let mut spread = spread.map(|s| VieRng::new(VieRng::xorshift(s | 1) as i32));
    let mut rng = VieRng::new(seed);
    let areas: Vec<_> = arena.spawns.iter().filter(|a| a.is_set()).collect();

    if areas.is_empty() {
        for _ in 0..100 {
            let (x, y): (u32, u32) = match arena.radar_mode {
                1 | 3 => {
                    let rx = rng.next() as u8 as u32;
                    let ry = rng.next() as u8 as u32;
                    ((frequency as u32 & 1) * 0x300 + rx, ry + 0x100)
                }
                2 | 4 => {
                    let rx = rng.next() as u8 as u32;
                    let ry = rng.next() as u8 as u32;
                    (
                        (frequency as u32 & 1) * 0x300 + rx,
                        ((frequency as u32 / 2) & 1) * 0x300 + ry,
                    )
                }
                _ => {
                    let mut r = ((player_count / 8) * 0x200 + 0x400) / 0x60 + 0x100;
                    // The setting is signed: a negative limit becomes huge
                    // and so has no effect, as in the reference.
                    let limit = arena.warp_radius_limit as i32 as u32;
                    if r > limit {
                        r = limit;
                    }
                    if r < 3 {
                        r = 3;
                    }
                    let rx = rng.next();
                    let ry = rng.next();
                    let mut own = VieRng::new(VieRng::xorshift(rng.seed as u32) as i32);
                    let offset = spread.as_mut().unwrap_or(&mut own);
                    let ox = offset.next() as i32 % 0x14;
                    let oy = offset.next() as i32 % 0x14;
                    let centre = (0x400 - r) / 2;
                    (
                        (rx % (r - 2))
                            .wrapping_sub(9)
                            .wrapping_add(centre.wrapping_add_signed(ox)),
                        (ry % (r - 2))
                            .wrapping_sub(9)
                            .wrapping_add(centre.wrapping_add_signed(oy)),
                    )
                }
            };
            if can_fit(map, x as u16, y as u16, radius) {
                return (x as i64, y as i64);
            }
        }
        (512, 512)
    } else {
        let area = areas[frequency as usize % areas.len()];
        let centre = |c: i16| -> i32 {
            match c {
                0 => 512,
                c if c < 0 => c as i32 + 1024,
                c => c as i32,
            }
        };
        let (cx, cy) = (centre(area.x), centre(area.y));
        if area.radius > 0 {
            let r = area.radius as i32;
            for _ in 0..100 {
                let dx = (rng.next() as i32 % (r * 2 + 1)) - r;
                let dy = (rng.next() as i32 % (r * 2 + 1)) - r;
                let (x, y) = (cx + dx, cy + dy);
                if can_fit(map, x as u16, y as u16, radius) {
                    return (x as i64, y as i64);
                }
            }
        }
        (cx as i64, cy as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SpawnArea;

    fn svs_map() -> TileMap {
        TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap()
    }

    #[test]
    fn spawn_area_reads_like_spawn_tile() {
        let mut arena = ArenaSettings::svs();
        assert_eq!(spawn_area(&arena, 0), None);
        arena.spawns[0] = SpawnArea {
            x: -512,
            y: 509,
            radius: 10,
        };
        assert_eq!(spawn_area(&arena, 0), Some((512, 509, 10)));
        assert_eq!(
            spawn_area(&arena, 1),
            Some((512, 509, 10)),
            "one area for all"
        );
    }

    #[test]
    fn svs_starts_are_near_the_centre_and_clear_of_walls() {
        let map = svs_map();
        let arena = ArenaSettings::svs();
        let mut seen = std::collections::HashSet::new();
        for seed in 0..500 {
            let (x, y) = spawn_tile(&arena, &map, 14, 0, 1, seed);
            // One player: area 266 tiles wide around the centre, +-20 offset.
            assert!(
                (350..=660).contains(&x) && (350..=660).contains(&y),
                "{x},{y}"
            );
            assert!(can_fit(&map, x as u16, y as u16, 14), "{x},{y}");
            seen.insert((x, y));
        }
        assert!(seen.len() > 400, "starts should vary: {}", seen.len());
        // Same tick, same start.
        assert_eq!(
            spawn_tile(&arena, &map, 14, 0, 1, 77),
            spawn_tile(&arena, &map, 14, 0, 1, 77)
        );
    }

    #[test]
    fn more_players_spread_wider_up_to_the_limit() {
        let map = TileMap::empty();
        let mut arena = ArenaSettings::svs();
        let spread = |arena: &ArenaSettings, players| {
            (0..300)
                .map(|s| spawn_tile(arena, &map, 14, 0, players, s).0)
                .fold((i64::MAX, i64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
        };
        let (lo1, hi1) = spread(&arena, 1);
        let (lo2, hi2) = spread(&arena, 400);
        assert!(hi2 - lo2 > hi1 - lo1 + 100);
        arena.warp_radius_limit = 10;
        let (lo, hi) = spread(&arena, 400);
        assert!(hi - lo <= 10 + 40, "{lo}..{hi}");
    }

    #[test]
    fn team_spawn_areas() {
        let map = TileMap::empty();
        let mut arena = ArenaSettings::svs();
        arena.spawns[0] = SpawnArea {
            x: 100,
            y: -100,
            radius: 0,
        };
        arena.spawns[1] = SpawnArea {
            x: 0,
            y: 0,
            radius: 5,
        };
        // Team 0 (and team 2, wrapping round two areas): exact centre;
        // negative counts from the far edge.
        assert_eq!(spawn_tile(&arena, &map, 14, 0, 1, 3), (100, 924));
        assert_eq!(spawn_tile(&arena, &map, 14, 2, 1, 3), (100, 924));
        // Team 1: within 5 tiles of the map centre.
        for seed in 0..200 {
            let (x, y) = spawn_tile(&arena, &map, 14, 1, 1, seed);
            assert!((507..=517).contains(&x) && (507..=517).contains(&y));
        }
    }

    #[test]
    fn radar_mode_halves() {
        let map = TileMap::empty();
        let mut arena = ArenaSettings::svs();
        arena.radar_mode = 1;
        for seed in 0..100 {
            let (x0, y0) = spawn_tile(&arena, &map, 14, 0, 1, seed);
            let (x1, _) = spawn_tile(&arena, &map, 14, 1, 1, seed);
            assert!(x0 < 256 && (768..1024).contains(&x1), "{x0} {x1}");
            assert!((256..512).contains(&y0));
        }
    }

    #[test]
    fn nothing_fits_means_the_centre() {
        let mut map = TileMap::empty();
        for y in 0..1024 {
            for x in 0..1024 {
                map.set(x, y, 1);
            }
        }
        assert_eq!(
            spawn_tile(&ArenaSettings::svs(), &map, 14, 0, 1, 9),
            (512, 512)
        );
    }
}
