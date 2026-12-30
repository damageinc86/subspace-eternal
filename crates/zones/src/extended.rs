//! Extended graphics that travel with the arena (owner, 2026-12-15): the
//! pictures a game mode's `graphic` lines name, read from the `extended
//! graphics` folder beside the game for a fresh arena, or carried inside
//! an arena pack.

use crate::arena_builder::Start;
use modes::baseduel::GraphicSlot;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// The folder beside the game holding the pictures.
pub const ROOT: &str = "extended graphics";

/// An arena's map as the mode's `graphic ... on` lines name it
/// (`bd/bdeg.lvl`, `Built-in/svs`): where its map was copied from.
pub fn map_key(start: &Start) -> String {
    start.from[1].clone()
}

/// An arena's graphics: a pack's own list (owner, 2026-12-16; events its
/// mode doesn't have are left out), else the mode's lines for its map.
pub fn graphics_of(mode: &modes::Mode, start: &Start) -> Vec<(GraphicSlot, String)> {
    match &start.assignments {
        Some(list) => {
            let slots = mode.kind.graphic_slots();
            list.iter()
                .filter(|(slot, _)| slots.contains(slot))
                .cloned()
                .collect()
        }
        None => mode.graphics_for(&map_key(start)),
    }
}

/// The pictures `list` uses, from `have`.
pub fn pictures_used(
    list: &[(GraphicSlot, String)],
    have: &BTreeMap<String, Vec<u8>>,
) -> BTreeMap<String, Vec<u8>> {
    list.iter()
        .filter_map(|(_, name)| Some((name.clone(), have.get(name)?.clone())))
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
        // Mode files may come from other computers: only pictures of this
        // folder.
        let read = match crate::lan::files::check_path(&format!("{ROOT}/{name}")) {
            Ok(()) => std::fs::read(base.join(ROOT).join(&name)).map_err(|e| e.to_string()),
            Err(e) => Err(e),
        };
        match read {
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

/// What an arena's extended graphics are, without any textures (tests have
/// no screen): which picture each event uses, the pictures, and the
/// warp-in tiles. `id` changes with every new plan, so the screen knows
/// when to load its textures again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtendedPlan {
    pub id: u64,
    pub graphics: Vec<(GraphicSlot, String)>,
    pub pictures: BTreeMap<String, Vec<u8>>,
    pub warp_in: BTreeSet<(i64, i64)>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl ExtendedPlan {
    /// No graphics (always id 0).
    pub fn none() -> Self {
        Self {
            id: 0,
            graphics: Vec::new(),
            pictures: BTreeMap::new(),
            warp_in: BTreeSet::new(),
        }
    }

    pub fn new(
        graphics: Vec<(GraphicSlot, String)>,
        pictures: BTreeMap<String, Vec<u8>>,
        warp_in: BTreeSet<(i64, i64)>,
    ) -> Self {
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            graphics,
            pictures,
            warp_in,
        }
    }

    /// An arena's plan: `mode`'s graphics for its map, `start`'s pictures,
    /// and a Base Duel mode's warp-in tiles (both teams', every base).
    pub fn for_arena(mode: &modes::Mode, start: &Start) -> Self {
        let graphics = graphics_of(mode, start);
        if graphics.is_empty() {
            return Self::none();
        }
        let warp_in = match &mode.kind {
            modes::ModeKind::BaseDuel(r) => r.bases.iter().flat_map(|b| b.warp).collect(),
            _ => BTreeSet::new(),
        };
        Self::new(graphics, start.extended.clone(), warp_in)
    }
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

    /// A mode from another computer can't fetch what lies elsewhere here.
    #[test]
    fn only_pictures_of_the_folder_are_read() {
        let d = std::env::temp_dir().join(format!("ssr-extended-out-{}", std::process::id()));
        std::fs::create_dir_all(d.join("lan")).unwrap();
        std::fs::create_dir_all(d.join(ROOT).join("a")).unwrap();
        std::fs::write(d.join("lan/server.png"), b"secret").unwrap();
        let slot = GraphicSlot::MatchVictory;
        for bad in [
            "../lan/server.png",
            "a/../../lan/server.png",
            "/etc/hosts.png",
        ] {
            let mut mode = modes::Mode::none();
            mode.extended = vec![modes::ExtendedGraphic {
                slot,
                map: Some("m".into()),
                picture: bad.into(),
            }];
            let (got, warnings) = pictures_from_disk(&d, &mode, "m");
            assert!(got.is_empty() && warnings.len() == 1, "{bad}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn each_plan_has_its_own_id() {
        let a = ExtendedPlan::none();
        let b = ExtendedPlan::new(Vec::new(), BTreeMap::new(), Default::default());
        let c = ExtendedPlan::new(Vec::new(), BTreeMap::new(), Default::default());
        assert_ne!(b.id, c.id);
        assert_ne!(a.id, b.id);
        assert_eq!(a.id, ExtendedPlan::none().id, "no graphics: one id");
    }

    fn start(mode_text: &str, assignments: Option<Vec<(GraphicSlot, String)>>) -> Start {
        Start {
            number: String::new(),
            mode_name: "m.mode".into(),
            mode_text: mode_text.into(),
            settings_name: "s.conf".into(),
            settings_text: String::new(),
            map_name: "k.lvl".into(),
            map: Vec::new(),
            pack: None,
            graphics: None,
            from: ["s".into(), "k".into(), "m".into()],
            extended: BTreeMap::new(),
            assignments,
            crowns: false,
        }
    }

    #[test]
    fn pack_assignments_win_over_the_modes_lines() {
        let text = "kind = carry\ngraphic flag-taken on k = a.png\n";
        let mode = modes::parse(text).unwrap();
        assert_eq!(
            graphics_of(&mode, &start(text, None)),
            vec![(GraphicSlot::FlagTaken, "a.png".to_owned())]
        );
        let own = vec![(GraphicSlot::FlagGameWon, "b.png".to_owned())];
        assert_eq!(graphics_of(&mode, &start(text, Some(own.clone()))), own);
    }

    #[test]
    fn unknown_events_are_not_drawn() {
        let mode = modes::Mode::none();
        let s = start("", Some(vec![(GraphicSlot::WarpIn, "w.png".to_owned())]));
        assert!(graphics_of(&mode, &s).is_empty());
    }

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
