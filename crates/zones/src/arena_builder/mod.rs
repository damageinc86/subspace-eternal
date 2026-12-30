//! Arena packs: their files, and what an arena is made from. (The arena
//! builder itself, with its window, is in the game's program.)

pub mod manage;
pub mod maps;
pub mod pack;
pub mod zip;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What the arena builder goes into the map with: the mode, the settings
/// and the map (copies), and the pack when one was opened.
#[derive(Clone, Debug)]
pub struct Start {
    /// The arena's hidden number (`pack::ArenaPack::number`).
    pub number: String,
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
    /// The extended graphics' pictures (name `folder/file` → PNG).
    pub extended: BTreeMap<String, Vec<u8>>,
    /// A pack's own extended graphics list (owner, 2026-12-16); None for
    /// a fresh arena, whose graphics come from its mode's lines.
    pub assignments: Option<Vec<(modes::baseduel::GraphicSlot, String)>>,
    /// Crowns switched on beside the mode.
    pub crowns: bool,
}

/// The picture pack's files as they go into an `.arena` (pack.txt first).
pub fn graphics_files(p: &crate::library::PackFiles) -> BTreeMap<String, Vec<u8>> {
    let mut out = p.files.clone();
    out.insert(
        "pack.txt".into(),
        modes::pack::write_pack(&p.pack).into_bytes(),
    );
    out
}

/// What the builder starts with for an opened pack: its own copies.
pub fn start_from_pack(path: &Path) -> Result<Start, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    start_from_bytes(&bytes, Some(path))
}

/// [`start_from_pack`] for a pack's bytes (a pack inside a zone crate:
/// `path` None).
pub fn start_from_bytes(bytes: &[u8], path: Option<&Path>) -> Result<Start, String> {
    let p = pack::read_bytes(bytes)?;
    sim::map::TileMap::from_lvl(&p.map)
        .map_err(|_| format!("The map {} in this .arena can't be read.", p.map_name))?;
    let mode = modes::parse(&p.mode).map_err(|e| {
        format!(
            "The game mode {} in this .arena can't be read: {e}",
            p.mode_name
        )
    })?;
    if let modes::ModeKind::BaseDuel(r) = &mode.kind {
        if !r.fits_map(&p.map_name, &p.map) {
            return Err(format!(
                "This .arena's map doesn't match its Base Duel mode (built for {}).",
                r.map
            ));
        }
    }
    let assignments = Some(p.graphics_in_force());
    let graphics = match p.graphics {
        Some((name, mut files)) => {
            let txt = files
                .remove("pack.txt")
                .ok_or("The pictures in this .arena have no pack.txt.")?;
            let pack = modes::pack::parse_pack(&String::from_utf8_lossy(&txt))
                .map_err(|e| format!("The pictures in this .arena: pack.txt {e}"))?;
            Some((name, crate::library::PackFiles { pack, files }))
        }
        None => None,
    };
    Ok(Start {
        number: p.number,
        mode_name: p.mode_name,
        mode_text: p.mode,
        settings_name: p.settings_name,
        settings_text: p.settings,
        map_name: p.map_name,
        map: p.map,
        pack: path.map(Path::to_owned),
        graphics,
        from: p.from,
        extended: p.extended,
        assignments,
        crowns: p.crowns,
    })
}

/// `file` as a pack names where it came from: below the program folder
/// `base`, so that it holds wherever the game is (and nobody who gets the
/// pack learns where that was).
pub fn told_as(file: &Path, base: &Path) -> String {
    match file.strip_prefix(base) {
        Ok(p) => p.to_string_lossy().replace('\\', "/"),
        Err(_) => file.display().to_string(),
    }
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
