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
    if map.has_native_collision() {
        // Conservative tile-level fit keeps spawn search inexpensive and
        // avoids placing a ship inside a partially occupied tile.
        let (left, right) = ((px - radius).div_euclid(16), (px + radius).div_euclid(16));
        let (top, bottom) = ((py - radius).div_euclid(16), (py + radius).div_euclid(16));
        return (top..=bottom).all(|ty| (left..=right).all(|tx| !map.is_solid(tx, ty)));
    }
    let tiles = |a: i64| (a / 16) as u16 as i64;
    let (left, right) = (tiles(px - radius), tiles(px + radius));
    let (top, bottom) = (tiles(py - radius), tiles(py + radius));
    (top..=bottom).all(|ty| (left..=right).all(|tx| !map.is_solid(tx, ty)))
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
    // Native markers take precedence over the legacy configured spawn
    // areas, but only for matching frequencies and clear ship footprints.
    // Stable marker ID order and the existing seeded RNG make selection
    // deterministic. A missing or obstructed marker falls back normally.
    if !map.native_spawns().is_empty() {
        let matching: Vec<_> = map
            .native_spawns()
            .iter()
            .filter(|s| s.frequency == Some(frequency) && can_fit(map, s.x, s.y, radius))
            .collect();
        let eligible = if matching.is_empty() {
            map.native_spawns()
                .iter()
                .filter(|s| s.frequency.is_none() && can_fit(map, s.x, s.y, radius))
                .collect()
        } else {
            matching
        };
        if !eligible.is_empty() {
            let mut rng = VieRng::new(seed);
            let marker = eligible[rng.next() as usize % eligible.len()];
            return (i64::from(marker.x), i64::from(marker.y));
        }
    }
    if map.edge() != crate::map::MAP_TILES || map.has_native_collision() {
        return native_spawn(arena, map, radius, frequency, player_count, seed);
    }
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
                    let mut offset = VieRng::new(VieRng::xorshift(rng.seed as u32) as i32);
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

/// Deterministic local-coordinate spawn search for opt-in native arenas.
/// Keep the legacy random sequence and fallback completely separate.
fn native_spawn(
    arena: &ArenaSettings,
    map: &TileMap,
    radius: i64,
    frequency: u16,
    player_count: u32,
    seed: i32,
) -> (i64, i64) {
    let edge = map.edge();
    let centre = edge / 2;
    let mut rng = VieRng::new(seed);
    let areas: Vec<_> = arena.spawns.iter().filter(|a| a.is_set()).collect();
    let (cx, cy, rx, ry) = if !areas.is_empty() {
        let area = areas[frequency as usize % areas.len()];
        let coord = |v: i16| {
            match v {
                0 => centre,
                v if v < 0 => edge + i64::from(v),
                v => i64::from(v),
            }
            .clamp(0, edge - 1)
        };
        let r = i64::from(area.radius).clamp(0, edge - 1);
        (coord(area.x), coord(area.y), r, r)
    } else {
        let quarter = edge / 4;
        let eighth = edge / 8;
        match arena.radar_mode {
            1 | 3 => (
                eighth + i64::from(frequency & 1) * 3 * quarter,
                3 * eighth,
                eighth - 1,
                eighth - 1,
            ),
            2 | 4 => (
                eighth + i64::from(frequency & 1) * 3 * quarter,
                eighth + i64::from((frequency / 2) & 1) * 3 * quarter,
                eighth - 1,
                eighth - 1,
            ),
            _ => {
                let span = ((i64::from(player_count / 8) * 512 + 1024) / 96 + 256) * edge / 1024;
                let limit = if arena.warp_radius_limit < 0 {
                    edge
                } else {
                    i64::from(arena.warp_radius_limit).max(3)
                };
                let r = (span.min(limit).clamp(3, edge) / 2).max(1);
                (centre, centre, r, r)
            }
        }
    };
    let fits = |x: i64, y: i64| {
        (0..edge).contains(&x) && (0..edge).contains(&y) && can_fit(map, x as u16, y as u16, radius)
    };
    for _ in 0..100 {
        let x = cx + i64::from(rng.next()) % (2 * rx + 1) - rx;
        let y = cy + i64::from(rng.next()) % (2 * ry + 1) - ry;
        if fits(x, y) {
            return (x, y);
        }
    }
    // Exhaustive deterministic fallback, nearest square ring first.
    // No out-of-bounds fallback on a 512-square arena.
    for r in 0..edge {
        for d in -r..=r {
            for (x, y) in [
                (cx + d, cy - r),
                (cx + d, cy + r),
                (cx - r, cy + d),
                (cx + r, cy + d),
            ] {
                if fits(x, y) {
                    return (x, y);
                }
            }
        }
    }
    // The arena loader must reject maps with no fitting spawn before play.
    (centre, centre)
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_markers_prefer_team_then_neutral_and_skip_blocked_points() {
        use crate::map::NativeSpawn;
        let mut map = TileMap::empty();
        map.set_native_edge(512).unwrap();
        map.set_native_spawns(vec![
            NativeSpawn {
                id: 3,
                x: 100,
                y: 100,
                frequency: Some(2),
            },
            NativeSpawn {
                id: 1,
                x: 200,
                y: 200,
                frequency: None,
            },
            NativeSpawn {
                id: 2,
                x: 300,
                y: 300,
                frequency: Some(2),
            },
        ])
        .unwrap();
        map.set(100, 100, 1);
        let settings = ArenaSettings::default();
        assert_eq!(spawn_tile(&settings, &map, 14, 2, 1, 42), (300, 300));
        assert_eq!(spawn_tile(&settings, &map, 14, 7, 1, 42), (200, 200));
        map.set(300, 300, 1);
        assert_eq!(spawn_tile(&settings, &map, 14, 2, 1, 42), (200, 200));
        assert_eq!(map.native_spawns()[0].id, 1);
    }

    use super::*;
    use crate::settings::SpawnArea;

    fn svs_map() -> TileMap {
        TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap()
    }

    #[test]
    fn native_small_arena_spawns_use_local_coordinates() {
        let mut map = TileMap::empty();
        map.set_native_edge(512).unwrap();
        let mut arena = ArenaSettings::svs();
        for mode in [0, 1, 2, 3, 4] {
            arena.radar_mode = mode;
            for frequency in 0..4 {
                for seed in 0..20 {
                    let (x, y) = spawn_tile(&arena, &map, 14, frequency, 1, seed);
                    assert!((0..512).contains(&x) && (0..512).contains(&y));
                    assert!(can_fit(&map, x as u16, y as u16, 14));
                    assert_eq!((x, y), spawn_tile(&arena, &map, 14, frequency, 1, seed));
                }
            }
        }
        arena.spawns[0] = SpawnArea {
            x: -100,
            y: 0,
            radius: 0,
        };
        assert_eq!(spawn_tile(&arena, &map, 14, 0, 1, 3), (412, 256));
        map.set(412, 256, 1);
        let (x, y) = spawn_tile(&arena, &map, 14, 0, 1, 3);
        assert_ne!((x, y), (412, 256));
        assert!(can_fit(&map, x as u16, y as u16, 14));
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
