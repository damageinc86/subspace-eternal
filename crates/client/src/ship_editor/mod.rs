//! Engineering > Ship settings editor: edit a settings set from
//! `conf\<name>\<name>.conf` live, flying the edited ship in a small preview
//! arena (design: `docs/superpowers/specs/2026-12-08-ship-settings-live-arena-design.md`).
//! The panel itself is shared with the arena builder (`settings_panel`).

pub mod arena_map;
pub mod conf_doc;
pub mod info;
pub mod picker;
pub mod sets;
pub mod targets;

use crate::game::Game;
use crate::settings_panel::{Host, Panel};
use conf_doc::ConfDoc;
use sim::settings::ShipKind;
use std::path::PathBuf;
use targets::{TargetMode, Targets};

/// The ship a section is for, if it is a ship section.
fn ship_kind(section: &str) -> Option<ShipKind> {
    ShipKind::ALL
        .into_iter()
        .find(|k| k.section_name().eq_ignore_ascii_case(section))
}

/// An open ship settings editor: the shared panel, the set's file, and the
/// target ships of the preview arena.
pub struct ShipEditor {
    pub panel: Panel,
    pub file: PathBuf,
    pub targets: Targets,
}

impl std::ops::Deref for ShipEditor {
    type Target = Panel;
    fn deref(&self) -> &Panel {
        &self.panel
    }
}

impl std::ops::DerefMut for ShipEditor {
    fn deref_mut(&mut self) -> &mut Panel {
        &mut self.panel
    }
}

impl ShipEditor {
    pub fn open(name: String, file: PathBuf, doc: ConfDoc, game: &mut Game) -> ShipEditor {
        let targets = Targets::spawn(game);
        let panel = Panel::new(name, doc);
        let first_ship = panel
            .sections()
            .iter()
            .position(|s| info::group_of(s) == info::Group::Ships)
            .unwrap_or(0);
        crate::freeze_log::event(format_args!(
            "ship editor opened {} ({})",
            panel.name,
            file.display()
        ));
        let mut ed = ShipEditor {
            panel,
            file,
            targets,
        };
        ed.select_section(game, first_ship);
        ed
    }

    /// The player switched ship (Esc + number, the Ships menu): open that
    /// ship's section so edits go to it (owner, 2026-12-08). A ship the file
    /// has no section for is still flown; the panel stays where it is.
    pub fn select_ship(&mut self, game: &mut Game, kind: ShipKind) {
        match self
            .sections()
            .iter()
            .position(|s| ship_kind(s) == Some(kind))
        {
            Some(index) => self.select_section(game, index),
            None => game.change_ship(kind),
        }
    }

    /// Set `key` of the open section (see [`Host::set_value_in`]).
    #[cfg(test)]
    pub fn set_value(&mut self, game: &mut Game, key: &str, text: &str) -> Result<(), String> {
        let section = self.section_name().to_owned();
        self.set_value_in(game, &section, key, text)
    }

    /// How wide the panel is on a screen `screen_w` pixels wide.
    pub fn panel_width(screen_w: f32) -> f32 {
        Panel::width(screen_w)
    }
}

impl Host for ShipEditor {
    fn panel(&self) -> &Panel {
        &self.panel
    }

    fn panel_mut(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn extra_buttons(&self) -> Vec<(u8, &'static str, bool)> {
        TargetMode::ALL
            .into_iter()
            .enumerate()
            .map(|(i, m)| (i as u8, m.label(), m == self.targets.mode()))
            .collect()
    }

    fn extra_label(&self) -> &'static str {
        "Targets:"
    }

    fn extra_pressed(&mut self, game: &mut Game, id: u8) {
        if let Some(m) = TargetMode::ALL.get(id as usize) {
            self.targets.set_mode(game, *m);
        }
    }

    fn save_label(&self) -> &'static str {
        "Save"
    }

    fn save_as_label(&self) -> &'static str {
        "Save as"
    }

    fn limits(&self, _section: &str, _key: &str) -> Option<(i64, i64)> {
        None
    }

    fn changed(&mut self, game: &mut Game, section: &str, key: &str, old: &str, new: &str) {
        game.set_setting(section, key, new);
        // Starting values (items, energy...) only apply when a ship enters:
        // give ships of this kind the changed one now (owner, 2026-12-08:
        // Thors set here couldn't be fired), keeping what they picked up.
        // And what a prize unlocks comes with that prize (owner, 2026-12-08).
        match ship_kind(section) {
            Some(kind) => {
                game.apply_start_value(kind, key);
                game.grant_for_setting(kind, key);
            }
            None => game.grant_for_arena_setting(section, key),
        }
        crate::freeze_log::event(format_args!(
            "ship editor edit {section} {key} {old} -> {new}"
        ));
    }

    /// A ship section makes the user that ship.
    fn section_chosen(&mut self, game: &mut Game, section: &str) {
        if let Some(kind) = ship_kind(section) {
            if game.player().kind != kind {
                game.change_ship(kind);
            }
        }
    }

    /// Write the file; on failure the edits stay unsaved and `status` says
    /// why.
    fn save(&mut self) -> Result<(), String> {
        match sets::save(&self.file, &self.panel.doc) {
            Ok(()) => {
                self.panel.mark_saved();
                self.panel.status = Some("Saved.".into());
                crate::freeze_log::event(format_args!("ship editor saved {}", self.file.display()));
                Ok(())
            }
            Err(e) => {
                crate::freeze_log::event(format_args!("ERROR {e}"));
                self.panel.status = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Save as a new set `name` next to this one; the editor then edits
    /// the new set.
    fn save_as(&mut self, name: &str) -> Result<(), String> {
        let dir = self
            .file
            .parent()
            .and_then(|p| p.parent())
            .map_or_else(sets::conf_dir, PathBuf::from);
        match sets::create(&dir, name, &self.panel.doc.text()) {
            Ok(file) => {
                crate::freeze_log::event(format_args!("ship editor saved as {}", file.display()));
                self.panel.name = name.to_owned();
                self.file = file;
                self.panel.mark_saved();
                self.panel.status = Some(format!("Saved as {name}."));
                Ok(())
            }
            Err(e) => {
                self.panel.status = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Starting values of reverted ship keys are taken back too.
    fn reverted(&mut self, game: &mut Game, changed: &[(String, String)]) {
        for (section, key) in changed {
            if let Some(kind) = ship_kind(section) {
                game.apply_start_value(kind, key);
            }
        }
        crate::freeze_log::event("ship editor reverted");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_panel::{Host, Prompt, Row};
    use sim::settings::ShipKind;

    const SVS: &str = include_str!("../../../../assets/ships/svs.conf");

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-editor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn open(name: &str) -> (Game, ShipEditor) {
        open_text(name, SVS)
    }

    fn open_text(name: &str, text: &str) -> (Game, ShipEditor) {
        let dir = scratch(name);
        let file = sets::create(&dir, "t", text).unwrap();
        let doc = sets::read(&file).unwrap();
        let mut game = Game::preview(text, ShipKind::Warbird);
        let ed = ShipEditor::open("t".into(), file, doc, &mut game);
        (game, ed)
    }

    fn value_row<'a>(rows: &'a [Row], key: &str) -> &'a Row {
        rows.iter()
            .find(|r| matches!(r, Row::Value { key: k, .. } if k == key))
            .unwrap()
    }

    fn top_speed(g: &Game) -> u16 {
        g.world.ships[ShipKind::Warbird.index()].maximum_speed
    }

    #[test]
    fn flag_settings_are_edited_here_until_the_arena_builder() {
        let (mut game, mut ed) = open("flag-edit");
        ed.set_value_in(&mut game, "Flag", "FlagReward", "1500")
            .unwrap();
        assert_eq!(ed.doc.get("Flag", "FlagReward"), Some("1500"));
    }

    #[test]
    fn opens_on_the_first_ship() {
        let (_, ed) = open("first");
        assert_eq!(ed.section_name(), "Warbird");
        let rows = ed.rows();
        assert_eq!(rows[0], Row::Heading("Movement".into()));
        match &rows[1] {
            Row::Value {
                key,
                friendly,
                value,
                changed,
                ..
            } => {
                assert_eq!(
                    (key.as_str(), friendly.as_str()),
                    ("MaximumSpeed", "Top Speed")
                );
                assert_eq!(value, "3250");
                assert!(!changed);
            }
            r => panic!("{r:?}"),
        }
        let headings: Vec<_> = rows
            .iter()
            .filter_map(|r| match r {
                Row::Heading(h) => Some(h.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(headings[..3], ["Movement", "Energy", "Guns"]);
        assert_eq!(
            rows.iter()
                .filter(|r| matches!(r, Row::Value { .. }))
                .count(),
            84
        );
    }

    #[test]
    fn section_list_order_and_labels() {
        let (_, ed) = open("list");
        let list = ed.section_list();
        assert_eq!(list.len(), 40);
        assert_eq!(list[0].label, "Ships - Warbird (84)");
        let first_server = list
            .iter()
            .position(|r| r.label.starts_with("Server"))
            .unwrap();
        assert!(list[first_server..]
            .iter()
            .all(|r| r.label.starts_with("Server")));
        assert!(list.iter().any(|r| r.label == "Prizes - PrizeWeight (28)"));
    }

    #[test]
    fn search_filters() {
        let (_, mut ed) = open("search");
        ed.search = "thrust".into();
        let list = ed.section_list();
        let m = |name: &str| {
            list.iter()
                .find(|r| r.label.contains(name))
                .unwrap()
                .matches
        };
        assert!(m("Warbird"));
        assert!(!m("Latency"));
        // Friendly names count too ("Top Speed" is MaximumSpeed).
        ed.search = "top speed".into();
        assert!(
            ed.section_list()
                .iter()
                .find(|r| r.label.contains("Warbird"))
                .unwrap()
                .matches
        );
    }

    #[test]
    fn search_lists_every_match_on_the_right() {
        // Owner, 2026-12-08: search should show every matching setting from
        // every section in the right column, ready to edit.
        let (mut g, mut ed) = open("search-all");
        ed.search = "brick".into();
        let rows = ed.rows();
        let found = |section: &str, key: &str| {
            rows.iter().any(
                |r| matches!(r, Row::Value { section: s, key: k, .. } if s == section && k == key),
            )
        };
        assert!(found("Brick", "BrickSpan"));
        assert!(found("Brick", "BrickTime"));
        assert!(found("Warbird", "BrickMax"));
        assert!(found("Javelin", "InitialBrick"));
        assert!(!found("Warbird", "MaximumSpeed"));
        assert!(rows
            .iter()
            .any(|r| matches!(r, Row::Heading(h) if h == "Abilities - Brick")));
        // Friendly names match too ("Brick Span").
        ed.search = "brick span".into();
        assert!(ed
            .rows()
            .iter()
            .any(|r| matches!(r, Row::Value { key, .. } if key == "BrickSpan")));
        // A found value is edited in its own section, not the open one.
        ed.set_value_in(&mut g, "Brick", "BrickSpan", "9").unwrap();
        assert_eq!(ed.doc.get("Brick", "BrickSpan"), Some("9"));
        assert_eq!(ed.section_name(), "Warbird");
        // Choosing a section clears the search and shows that section.
        let bomb = ed.sections().iter().position(|s| s == "Bomb").unwrap();
        ed.select_section(&mut g, bomb);
        assert!(ed.search.is_empty());
        assert!(matches!(&ed.rows()[0], Row::Heading(h) if h == "Bomb"));
    }

    /// SVS without its [Brick] section and the Warbird's ThorMax line.
    fn svs_without_bricks() -> String {
        let mut out = String::new();
        let mut skip = false;
        for line in SVS.lines() {
            if line.starts_with('[') {
                skip = line.eq_ignore_ascii_case("[Brick]");
            }
            if !skip && !(line.starts_with("ThorMax=") && !out.contains("[Javelin]")) {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }

    fn missing_row(rows: &[Row], key: &str) -> (String, bool, Option<(i32, i32)>) {
        rows.iter()
            .find_map(|r| match r {
                Row::Value {
                    key: k,
                    value,
                    missing,
                    slider,
                    ..
                } if k == key => Some((value.clone(), *missing, *slider)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{key} not listed"))
    }

    #[test]
    fn settings_the_file_lacks_are_listed_until_set() {
        // Owner, 2026-12-08: list settings a file doesn't contain, dimmed,
        // with the value the game uses; editing one adds it to the file.
        let text = svs_without_bricks();
        let (mut g, mut ed) = open_text("missing", &text);
        // A whole missing section is still in the list.
        let brick = ed
            .sections()
            .iter()
            .position(|s| s == "Brick")
            .expect("Brick listed");
        ed.select_section(&mut g, brick);
        let rows = ed.rows();
        assert_eq!(
            missing_row(&rows, "BrickSpan"),
            ("10".into(), true, Some((0, 20)))
        );
        assert_eq!(missing_row(&rows, "BrickTime").0, "6000");
        let (mode, missing, slider) = missing_row(&rows, "BrickMode");
        assert_eq!((mode.as_str(), missing, slider), ("BRICK_VIE", true, None));
        // Editing one puts it in the file and it stops being "missing".
        ed.set_value(&mut g, "BrickSpan", "5").unwrap();
        assert_eq!(ed.doc.get("Brick", "BrickSpan"), Some("5"));
        assert_eq!(
            missing_row(&ed.rows(), "BrickSpan"),
            ("5".into(), false, Some((0, 20)))
        );
        assert_eq!(g.world.arena.weapons.brick_span, 5);
        ed.set_value(&mut g, "BrickMode", "BRICK_CAGE").unwrap();
        assert_eq!(
            g.world.arena.weapons.brick_mode,
            sim::settings::BrickMode::Cage
        );
        // Missing ship keys show too, and search finds missing ones.
        let wb = ed.sections().iter().position(|s| s == "Warbird").unwrap();
        ed.select_section(&mut g, wb);
        assert_eq!(
            missing_row(&ed.rows(), "ThorMax"),
            ("0".into(), true, Some((0, 25)))
        );
        ed.search = "brick mode".into();
        assert!(ed
            .rows()
            .iter()
            .any(|r| matches!(r, Row::Value { key, .. } if key == "BrickMode")));
        // Nothing missing is written on save.
        ed.search.clear();
        ed.save().unwrap();
        let saved = std::fs::read_to_string(&ed.file).unwrap();
        assert!(!saved.contains("ThorMax=0"));
        assert!(saved.contains("BrickSpan=5"));
    }

    #[test]
    fn edit_is_live_and_marked() {
        let (mut g, mut ed) = open("edit");
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        assert_eq!(top_speed(&g), 4000);
        assert!(ed.dirty());
        match value_row(&ed.rows(), "MaximumSpeed") {
            Row::Value {
                value,
                changed,
                saved,
                ..
            } => {
                assert_eq!(value, "4000");
                assert!(changed);
                assert_eq!(saved.as_deref(), Some("3250"));
            }
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn bad_values_are_refused_or_clamped() {
        let (mut g, mut ed) = open("bad");
        assert!(ed.set_value(&mut g, "MaximumSpeed", "abc").is_err());
        assert!(!ed.dirty());
        ed.set_value(&mut g, "MaximumSpeed", "-5").unwrap();
        assert_eq!(ed.doc.get("Warbird", "MaximumSpeed"), Some("0"));
        ed.set_value(&mut g, "MaximumSpeed", " 999999 ").unwrap();
        assert_eq!(ed.doc.get("Warbird", "MaximumSpeed"), Some("65535"));
        ed.set_value(&mut g, "Gravity", "-40000").unwrap();
        assert_eq!(ed.doc.get("Warbird", "Gravity"), Some("-32768"));
    }

    #[test]
    fn text_values_stay_text() {
        let trench = include_str!("../../../../assets/ships/trench.conf");
        let (mut g, mut ed) = open_text("text", trench);
        let misc = ed.sections().iter().position(|s| s == "Misc").unwrap();
        ed.select_section(&mut g, misc);
        assert_eq!(ed.section_name(), "Misc");
        assert!(ed.doc.get("Misc", "GreetMessage").is_some());
        ed.set_value(&mut g, "GreetMessage", "Hello pilots")
            .unwrap();
        assert_eq!(ed.doc.get("Misc", "GreetMessage"), Some("Hello pilots"));
        assert!(ed.dirty());
    }

    #[test]
    fn revert_restores_file_and_game() {
        let (mut g, mut ed) = open("revert");
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        ed.revert(&mut g);
        assert!(!ed.dirty());
        assert_eq!(top_speed(&g), 3250);
    }

    #[test]
    fn save_keeps_everything_else() {
        let (mut g, mut ed) = open("save");
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        ed.save().unwrap();
        assert!(!ed.dirty());
        let text = std::fs::read_to_string(&ed.file).unwrap();
        assert_eq!(
            text,
            SVS.replacen("MaximumSpeed=3250", "MaximumSpeed=4000", 1)
        );
    }

    #[test]
    fn save_failure_keeps_edits() {
        let (mut g, mut ed) = open("savefail");
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        ed.file = ed.file.parent().unwrap().join("gone").join("t.conf");
        assert!(ed.save().is_err());
        assert!(ed.dirty());
        assert!(ed.status.as_deref().unwrap_or("").contains("t.conf"));
    }

    #[test]
    fn save_as_makes_a_new_set() {
        let (mut g, mut ed) = open("saveas");
        let original = ed.file.clone();
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        ed.save_as("Faster").unwrap();
        assert_eq!(ed.name, "Faster");
        assert!(ed
            .file
            .ends_with(std::path::Path::new("Faster").join("Faster.conf")));
        assert!(!ed.dirty());
        assert_eq!(
            std::fs::read_to_string(&original).unwrap(),
            SVS,
            "original kept"
        );
        assert!(ed.save_as("Faster").is_err());
    }

    #[test]
    fn choosing_a_ship_section_changes_your_ship() {
        let (mut g, mut ed) = open("ship");
        let jav = ed.sections().iter().position(|s| s == "Javelin").unwrap();
        ed.select_section(&mut g, jav);
        assert_eq!(ed.section_name(), "Javelin");
        for _ in 0..20 {
            g.run_tick(sim::ship::Input::NONE);
        }
        assert_eq!(g.player().kind, ShipKind::Javelin);
        // A non-ship section keeps the ship.
        let bomb = ed.sections().iter().position(|s| s == "Bomb").unwrap();
        ed.select_section(&mut g, bomb);
        g.run_tick(sim::ship::Input::NONE);
        assert_eq!(g.player().kind, ShipKind::Javelin);
    }

    #[test]
    fn esc_ship_number_opens_that_ships_settings() {
        // Owner, 2026-12-08: Esc + ship number should bring up that ship's
        // section so the sliders change the ship you now fly.
        let (mut g, mut ed) = open("esc");
        ed.select_ship(&mut g, ShipKind::Spider);
        assert_eq!(ed.section_name(), "Spider");
        for _ in 0..20 {
            g.run_tick(sim::ship::Input::NONE);
        }
        assert_eq!(g.player().kind, ShipKind::Spider);
        ed.set_value(&mut g, "InitialThor", "1").unwrap();
        assert_eq!(ed.doc.get("Spider", "InitialThor"), Some("1"));
        assert_eq!(g.player().ship.thors, 1);
    }

    #[test]
    fn editing_a_prize_setting_gives_that_prize() {
        // Owner, 2026-12-08: editing something a prize unlocks should give
        // that prize, so the change can be seen live.
        let (mut g, mut ed) = open("grant");
        settle(&mut g, &mut ed);
        let f = sim::ship::flags::MULTIFIRE;
        assert_eq!(g.player().ship.capability & f, 0);
        ed.set_value(&mut g, "MultiFireDelay", "40").unwrap();
        assert!(g.player().ship.capability & f != 0, "multifire given");
        ed.set_value(&mut g, "ThorMax", "2").unwrap();
        assert_eq!(g.player().ship.thors, 2, "items filled to the max");
        ed.set_value(&mut g, "ShrapnelRate", "3").unwrap();
        assert_eq!(g.player().ship.shrapnel, 8, "shrapnel to ShrapnelMax");
        ed.set_value(&mut g, "StealthEnergy", "10").unwrap();
        assert!(g.player().ship.capability & sim::ship::flags::STEALTH != 0);
        // One upgrade's worth, the same however often a slider sends it.
        for v in ["300", "299", "300", "299", "300"] {
            ed.set_value(&mut g, "UpgradeSpeed", v).unwrap();
        }
        assert_eq!(g.player().ship.speed, 2010 + 300);
        // CloakStatus=0: this ship can never cloak, so nothing is given.
        ed.set_value(&mut g, "CloakEnergy", "10").unwrap();
        assert_eq!(g.player().ship.capability & sim::ship::flags::CLOAK, 0);
        // Arena-wide proximity distance gives you proximity bombs.
        let bomb = ed.sections().iter().position(|s| s == "Bomb").unwrap();
        ed.select_section(&mut g, bomb);
        ed.set_value(&mut g, "ProximityDistance", "4").unwrap();
        assert!(g.player().ship.capability & sim::ship::flags::PROXIMITY != 0);
    }

    fn thors_in_flight(g: &Game) -> usize {
        g.world
            .weapons
            .list
            .iter()
            .filter(|w| w.owner == g.me && matches!(w.kind, sim::weapon::WeaponKind::Thor(_)))
            .count()
    }

    fn press_thor(g: &mut Game) {
        let thor = sim::ship::Input {
            thor: true,
            ..sim::ship::Input::NONE
        };
        g.advance(0.0, sim::ship::Input::NONE, thor);
        for _ in 0..5 {
            g.run_tick(sim::ship::Input::NONE);
        }
    }

    /// Run as the game screen does, so the targets stand on their spots
    /// (not on top of the user's ship).
    fn settle(g: &mut Game, ed: &mut ShipEditor) {
        for _ in 0..200 {
            ed.targets.before_frame(g);
            g.run_tick(sim::ship::Input::NONE);
            ed.targets.after_frame(g);
            g.events.clear();
        }
    }

    #[test]
    fn the_thor_key_fires_when_the_ship_has_thors() {
        // Control: the key reaches the ship in the editor's arena.
        let (mut g, mut ed) = open("thorcontrol");
        settle(&mut g, &mut ed);
        g.player_mut().ship.thors = 2;
        press_thor(&mut g);
        assert_eq!(thors_in_flight(&g), 1);
    }

    #[test]
    fn item_edits_reach_the_ship_you_fly() {
        let (mut g, mut ed) = open("thoredit");
        settle(&mut g, &mut ed);
        ed.set_value(&mut g, "InitialThor", "2").unwrap();
        press_thor(&mut g);
        assert_eq!(thors_in_flight(&g), 1, "InitialThor=2 gives Thors now");
    }

    #[test]
    fn edits_keep_what_you_picked_up() {
        // Owner, 2026-12-08: dragging a multifire slider wiped prizes, so
        // icons flashed and multifire never stayed.
        let (mut g, mut ed) = open("prizes");
        settle(&mut g, &mut ed);
        let multifire = sim::ship::flags::MULTIFIRE;
        g.player_mut().ship.capability |= multifire;
        g.player_mut().ship.repels = 2;
        for v in [40, 50, 60, 70] {
            ed.set_value(&mut g, "MultiFireEnergy", &v.to_string())
                .unwrap();
            g.run_tick(sim::ship::Input::NONE);
            assert!(
                g.player().ship.capability & multifire != 0,
                "multifire kept"
            );
            assert_eq!(g.player().ship.repels, 2, "items kept");
        }
        // A starting value changes just that: more Thors, prizes kept.
        ed.set_value(&mut g, "InitialThor", "2").unwrap();
        assert_eq!(g.player().ship.thors, 2);
        assert_eq!(g.player().ship.repels, 2);
        assert!(g.player().ship.capability & multifire != 0);
    }

    #[test]
    fn revert_takes_back_items_too() {
        let (mut g, mut ed) = open("revertitems");
        settle(&mut g, &mut ed);
        ed.set_value(&mut g, "InitialThor", "2").unwrap();
        assert_eq!(g.player().ship.thors, 2);
        ed.revert(&mut g);
        assert_eq!(g.player().ship.thors, 0);
    }

    #[test]
    fn leaving_with_changes_asks() {
        let (mut g, mut ed) = open("leave");
        assert!(ed.request_leave());
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        assert!(!ed.request_leave());
        assert_eq!(ed.prompt, Some(Prompt::Unsaved));
    }

    #[test]
    fn panel_width_limits() {
        assert_eq!(ShipEditor::panel_width(1000.0), 420.0);
        assert_eq!(ShipEditor::panel_width(1600.0), 672.0);
        assert_eq!(ShipEditor::panel_width(4000.0), 760.0);
    }
}
