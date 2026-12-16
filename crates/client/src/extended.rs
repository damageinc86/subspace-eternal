//! Extended graphics that travel with the arena (owner, 2026-12-15): the
//! pictures a game mode's `graphic` lines name, read from the `extended
//! graphics` folder beside the game for a fresh arena, or carried inside
//! an arena pack.

use crate::arena_builder::Start;
use std::collections::BTreeMap;
use std::path::Path;

/// The folder beside the game holding the pictures.
pub const ROOT: &str = "extended graphics";

/// An arena's map as the mode's `graphic ... on` lines name it
/// (`bd/bdeg.lvl`, `Built-in/svs`): where its map was copied from.
pub fn map_key(start: &Start) -> String {
    start.from[1].clone()
}

/// The pictures `mode_text` uses on map `map_key`, from `have`.
pub fn used_pictures(
    mode_text: &str,
    map_key: &str,
    have: &BTreeMap<String, Vec<u8>>,
) -> BTreeMap<String, Vec<u8>> {
    let Ok(mode) = modes::parse(mode_text) else {
        return BTreeMap::new();
    };
    mode.graphics_for(map_key)
        .into_iter()
        .filter_map(|(_, name)| Some((name.clone(), have.get(&name)?.clone())))
        .collect()
}

/// The pictures `mode` uses on map `map_key`, read from `base`'s
/// `extended graphics` folder; a missing one is skipped with a warning.
pub fn pictures_from_disk(
    base: &Path,
    mode: &modes::Mode,
    map_key: &str,
) -> (BTreeMap<String, Vec<u8>>, Vec<String>) {
    let mut pictures = BTreeMap::new();
    let mut warnings = Vec::new();
    for (slot, name) in mode.graphics_for(map_key) {
        let path = base.join(ROOT).join(&name);
        match std::fs::read(&path) {
            Ok(bytes) => {
                pictures.insert(name, bytes);
            }
            Err(e) => warnings.push(format!(
                "{}: {name} can't be read from the extended graphics folder ({e}).",
                slot.label()
            )),
        }
    }
    (pictures, warnings)
}

/// Fill a fresh arena's pictures from `base`'s `extended graphics`
/// folder (missing ones go to the session log).
pub fn fill_from_disk(base: &Path, start: &mut Start) {
    let Ok(mode) = modes::parse(&start.mode_text) else {
        return;
    };
    let (pictures, warnings) = pictures_from_disk(base, &mode, &map_key(start));
    for w in warnings {
        crate::freeze_log::event(format_args!("extended graphics: {w}"));
    }
    start.extended = pictures;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_pictures_are_skipped_with_a_warning() {
        let d = std::env::temp_dir().join(format!("ssr-ext-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [1, 2]).unwrap();
        let mode = modes::parse(
            "kind = turf flags\ngraphic flag-claimed on bd/bdeg.lvl = deva/warp.png\ngraphic flag-taken on bd/bdeg.lvl = deva/gone.png\n",
        )
        .unwrap();
        let (pictures, warnings) = pictures_from_disk(&d, &mode, "bd/bdeg.lvl");
        assert_eq!(pictures.get("deva/warp.png"), Some(&vec![1, 2]));
        assert!(!pictures.contains_key("deva/gone.png"));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("deva/gone.png"), "{warnings:?}");
        std::fs::remove_dir_all(d).unwrap();
    }
}
