//! Engineering > Arena builder (owner, 2026-12-09): choose a game mode, a
//! compatible settings file and a map, fly the arena live with the mode
//! running, adjust its arena settings, and build an `.arena` pack holding
//! its own copies of the three.
//! Design: `docs/superpowers/specs/2026-12-09-arena-builder-design.md`.

pub mod maps;
pub mod pack;
pub mod zip;

use std::path::PathBuf;

/// What the arena builder goes into the map with: the mode, the settings
/// and the map (copies), and the pack when one was opened.
#[derive(Clone, Debug)]
pub struct Start {
    /// File names as they go into the pack ("vie-turf.mode", "pub.conf",
    /// "jav.lvl") and their contents.
    pub mode_name: String,
    pub mode_text: String,
    pub settings_name: String,
    pub settings_text: String,
    pub map_name: String,
    pub map: Vec<u8>,
    /// The pack these came from, if one was opened.
    pub pack: Option<PathBuf>,
    /// The mode's picture pack, when it came in a pack.
    pub graphics: Option<(String, crate::library::PackFiles)>,
    /// Where the settings, map and mode were copied from.
    pub from: [String; 3],
}

/// Take out the mode's warp spots that aren't open space on `map`, so
/// nobody is warped into a wall (Claude's call); one warning per spot.
pub fn drop_blocked_warps(mode: &mut modes::Mode, map: &sim::map::TileMap) -> Vec<String> {
    let modes::ModeKind::Turf(rules) = &mut mode.kind else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for list in [&mut rules.first_warp, &mut rules.start_warp] {
        list.retain(|&(_, x, y)| {
            let open = !map.is_solid(x, y);
            if !open {
                warnings.push(format!("warp spot {x}, {y} is inside a wall on this map"));
            }
            open
        });
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map: a wall tile at (1, 1), nothing else.
    fn wall_map() -> sim::map::TileMap {
        let v: u32 = 1 | (1 << 12) | (1 << 24);
        sim::map::TileMap::from_lvl(&v.to_le_bytes()).unwrap()
    }

    #[test]
    fn warps_in_walls_are_dropped_with_a_warning() {
        let mut m = modes::parse(
            "kind = turf\nfirst warp 0 = 1 1\nfirst warp 1 = 5 5\nstart warp 0 = 5 6\nstart warp 1 = 1 1\n",
        )
        .unwrap();
        let w = drop_blocked_warps(&mut m, &wall_map());
        assert_eq!(
            w,
            [
                "warp spot 1, 1 is inside a wall on this map",
                "warp spot 1, 1 is inside a wall on this map"
            ]
        );
        let modes::ModeKind::Turf(r) = &m.kind else {
            panic!()
        };
        assert_eq!(r.first_warp, [(1, 5, 5)]);
        assert_eq!(r.start_warp, [(0, 5, 6)]);
        let mut none = modes::Mode::none();
        assert!(drop_blocked_warps(&mut none, &wall_map()).is_empty());
    }
}
