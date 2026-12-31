//! The `maps` folder next to the game (owner, 2026-12-09): the player makes
//! subfolders and drops `.lvl` files in them. The game's own maps are
//! listed first as "Built-in".

use std::path::{Path, PathBuf};

/// A map the builder can use.
#[derive(Clone, Debug, PartialEq)]
pub struct MapEntry {
    /// Shown name: the file name without `.lvl`.
    pub name: String,
    /// The file name ("a.lvl").
    pub file: String,
    pub bytes: Vec<u8>,
    /// Why it can't be used.
    pub problem: Option<String>,
}

/// A folder of maps.
#[derive(Clone, Debug, PartialEq)]
pub struct MapFolder {
    pub name: String,
    pub maps: Vec<MapEntry>,
}

/// The `maps` folder next to the game (`base`).
pub fn maps_dir(base: &Path) -> PathBuf {
    base.join("maps")
}

fn entry(name: &str, file: &str, bytes: Vec<u8>) -> MapEntry {
    let problem = sim::map::TileMap::from_lvl(&bytes)
        .err()
        .map(|_| "This map can't be read.".to_owned());
    MapEntry {
        name: name.to_owned(),
        file: file.to_owned(),
        bytes,
        problem,
    }
}

/// "Built-in" (the game's SVS, Trench Wars, King of the Hill and Team versus maps), then the subfolders of
/// `maps\` by name, each with its `.lvl` files by name.
pub fn folders(base: &Path) -> Vec<MapFolder> {
    let builtin = MapFolder {
        name: "Built-in".into(),
        maps: vec![
            entry(
                "svs",
                "svs.lvl",
                include_bytes!("../../../../assets/maps/svs.lvl").to_vec(),
            ),
            entry(
                "trench",
                "trench.lvl",
                include_bytes!("../../../../assets/maps/trench.lvl").to_vec(),
            ),
            entry(
                "killer-wasp",
                "killer-wasp.lvl",
                include_bytes!("../../../../assets/maps/killer-wasp.lvl").to_vec(),
            ),
            entry(
                "king",
                "king.lvl",
                include_bytes!("../../../../assets/maps/king.lvl").to_vec(),
            ),
            entry(
                "versus",
                "versus.lvl",
                include_bytes!("../../../../assets/maps/versus.lvl").to_vec(),
            ),
        ],
    };
    let mut out = vec![builtin];
    let Ok(rd) = std::fs::read_dir(maps_dir(base)) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    for dir in dirs {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lvl"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        let maps = files
            .iter()
            .map(|p| {
                let file = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let stem = p
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match std::fs::read(p) {
                    Ok(b) => entry(&stem, &file, b),
                    Err(e) => MapEntry {
                        name: stem,
                        file,
                        bytes: Vec::new(),
                        problem: Some(format!("This map can't be read ({e}).")),
                    },
                }
            })
            .collect();
        out.push(MapFolder { name, maps });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-maps-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn maps_folder_lists_folders_and_broken_maps() {
        let d = scratch("list");
        let only: Vec<String> = folders(&d).into_iter().map(|f| f.name).collect();
        assert_eq!(only, ["Built-in"]);
        let built: Vec<String> = folders(&d)[0].maps.iter().map(|m| m.name.clone()).collect();
        assert_eq!(built, ["svs", "trench", "killer-wasp", "king", "versus"]);
        let trench = include_bytes!("../../../../assets/maps/trench.lvl");
        std::fs::create_dir_all(d.join("maps/jav")).unwrap();
        std::fs::create_dir_all(d.join("maps/empty")).unwrap();
        std::fs::write(d.join("maps/jav/a.lvl"), trench).unwrap();
        // The game reads any tile records, as Continuum does; a cut-short
        // bitmap header is what it refuses.
        std::fs::write(d.join("maps/jav/B.LVL"), b"BM\xff\xff\xff\x7f").unwrap();
        std::fs::write(d.join("maps/jav/readme.txt"), b"hi").unwrap();
        std::fs::write(d.join("maps/loose.lvl"), trench).unwrap();
        let f = folders(&d);
        let names: Vec<&str> = f.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Built-in", "empty", "jav"]);
        let jav = &f[2];
        let maps: Vec<&str> = jav.maps.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(maps, ["a", "B"]);
        assert_eq!(jav.maps[0].problem, None);
        assert_eq!(jav.maps[0].file, "a.lvl");
        assert_eq!(jav.maps[0].bytes, trench.to_vec());
        assert_eq!(
            jav.maps[1].problem.as_deref(),
            Some("This map can't be read.")
        );
        assert!(f[1].maps.is_empty());
    }
}
