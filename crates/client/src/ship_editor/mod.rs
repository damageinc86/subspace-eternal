//! Engineering > Ship/arena settings editor: edit a settings set from
//! `conf\<name>\<name>.conf` live, flying the edited ship in a small preview
//! arena (design: `docs/superpowers/specs/2026-12-08-ship-settings-live-arena-design.md`).

pub mod arena_map;
pub mod conf_doc;
pub mod info;
pub mod panel;
pub mod picker;
pub mod sets;
pub mod targets;

use crate::game::Game;
use conf_doc::ConfDoc;
use sim::settings::ShipKind;
use std::path::PathBuf;
use targets::Targets;

/// The file's sections, then the table's other sections it lacks, so their
/// settings can be added (owner, 2026-12-08). Ship sections are the
/// file's choice and are not added.
fn with_known_sections(mut sections: Vec<String>) -> Vec<String> {
    for s in info::table_sections() {
        if !sections.iter().any(|x| x.eq_ignore_ascii_case(s)) {
            sections.push(s.to_owned());
        }
    }
    sections
}

/// The ship a section is for, if it is a ship section.
fn ship_kind(section: &str) -> Option<ShipKind> {
    ShipKind::ALL
        .into_iter()
        .find(|k| k.section_name().eq_ignore_ascii_case(section))
}

/// What is being typed into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    Search,
    /// A value box: which value, and the text typed so far.
    Value(ValueId, String),
    /// Save as: the new set's name so far.
    SaveAs(String),
}

/// A value of the file: (section, key).
pub type ValueId = (String, String);

/// A question the editor is asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// Leaving with unsaved changes: Save / Discard / Cancel.
    Unsaved,
}

/// A line of the section list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionRow {
    /// e.g. "Ships - Warbird (84)".
    pub label: String,
    /// Index into the file's sections.
    pub index: usize,
    /// False when a search is typed and nothing in the section matches.
    pub matches: bool,
}

/// A line of the chosen section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Heading(String),
    Value {
        /// The section the value is in (search shows several).
        section: String,
        key: String,
        friendly: String,
        value: String,
        unit: &'static str,
        slider: Option<(i32, i32)>,
        changed: bool,
        /// Not in the file: `value` is what the game uses meanwhile.
        missing: bool,
        /// The file's value, shown on hover when changed.
        saved: Option<String>,
        /// Edited elsewhere: shown gray with this line, can't be changed.
        locked: Option<&'static str>,
    },
}

/// An open ship settings editor.
pub struct ShipEditor {
    pub name: String,
    pub file: PathBuf,
    pub doc: ConfDoc,
    saved: ConfDoc,
    sections: Vec<String>,
    pub section: usize,
    pub search: String,
    pub typing: Option<Field>,
    pub status: Option<String>,
    pub targets: Targets,
    pub prompt: Option<Prompt>,
    /// Rows scrolled past in the value list.
    pub scroll: usize,
    /// Rows scrolled past in the section list.
    pub section_scroll: usize,
    /// The value whose slider is being dragged.
    pub drag: Option<ValueId>,
    /// Save as was chosen on leaving: once saved, leave.
    pub leave_after_save_as: bool,
}

impl ShipEditor {
    pub fn open(name: String, file: PathBuf, doc: ConfDoc, game: &mut Game) -> ShipEditor {
        let targets = Targets::spawn(game);
        let sections = with_known_sections(doc.sections());
        let first_ship = sections
            .iter()
            .position(|s| info::group_of(s) == info::Group::Ships)
            .unwrap_or(0);
        crate::freeze_log::event(format_args!(
            "ship editor opened {name} ({})",
            file.display()
        ));
        let mut ed = ShipEditor {
            name,
            file,
            saved: doc.clone(),
            sections,
            doc,
            section: 0,
            search: String::new(),
            typing: None,
            status: None,
            targets,
            prompt: None,
            scroll: 0,
            section_scroll: 0,
            drag: None,
            leave_after_save_as: false,
        };
        ed.select_section(game, first_ship);
        ed
    }

    pub fn section_name(&self) -> &str {
        &self.sections[self.section]
    }

    /// The sections, ordered by group and then as in the file.
    pub fn section_list(&self) -> Vec<SectionRow> {
        let query = self.search.trim().to_lowercase();
        let mut rows: Vec<(info::Group, SectionRow)> = self
            .sections
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let group = info::group_of(name);
                let keys = self.doc.keys(name);
                let matches = query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || self.keys_with_missing(name).iter().any(|(k, _, _)| {
                        k.to_lowercase().contains(&query)
                            || info::key_info(name, k)
                                .is_some_and(|i| i.friendly.to_lowercase().contains(&query))
                    });
                let shown = if name.is_empty() {
                    "(top of file)"
                } else {
                    name
                };
                let label = format!("{} - {shown} ({})", group.label(), keys.len());
                (
                    group,
                    SectionRow {
                        label,
                        index,
                        matches,
                    },
                )
            })
            .collect();
        rows.sort_by_key(|(g, r)| (*g, r.index));
        rows.into_iter().map(|(_, r)| r).collect()
    }

    /// The right column: with a search typed, every matching value of
    /// every section under its section's name (owner, 2026-12-08); else the
    /// chosen section's values under their headings (ship sections by the
    /// table's headings, others under the section's name; keys the table
    /// doesn't know last, under "Other").
    pub fn rows(&self) -> Vec<Row> {
        let query = self.search.trim().to_lowercase();
        if !query.is_empty() {
            return self.search_rows(&query);
        }
        let section = self.section_name().to_owned();
        let ship = info::group_of(&section) == info::Group::Ships;
        let heading_of = |key: &str| -> &'static str {
            match info::key_info(&section, key) {
                Some(i) if ship => i.heading,
                Some(_) => "",
                None => "Other",
            }
        };
        let order: Vec<&str> = if ship {
            info::SHIP_HEADINGS.to_vec()
        } else {
            vec!["", "Other"]
        };
        let mut keys = self.keys_with_missing(&section);
        if ship {
            // The table's order (the owner's screenshot: Top Speed first);
            // unknown keys keep the file's order after them.
            keys.sort_by_key(|(k, _, _)| info::table_order(&section, k).unwrap_or(usize::MAX));
        }
        let mut rows = Vec::new();
        for heading in order {
            let mut first = true;
            for (key, value, missing) in keys.iter().filter(|(k, _, _)| heading_of(k) == heading) {
                if first {
                    let title = if heading.is_empty() {
                        section.clone()
                    } else {
                        heading.to_owned()
                    };
                    rows.push(Row::Heading(title));
                    first = false;
                }
                rows.push(self.value_row(&section, key, value, *missing));
            }
        }
        rows
    }

    /// The file's keys of `section`, then the table's keys it lacks with
    /// the value the game uses (owner, 2026-12-08): (key, value, missing).
    fn keys_with_missing(&self, section: &str) -> Vec<(String, String, bool)> {
        let mut keys: Vec<(String, String, bool)> = self
            .doc
            .keys(section)
            .into_iter()
            .map(|(k, v)| (k, v, false))
            .collect();
        for key in info::table_keys(section) {
            if !keys.iter().any(|(k, _, _)| k.eq_ignore_ascii_case(key)) {
                let value = info::default_value(section, key).to_owned();
                keys.push((key.to_owned(), value, true));
            }
        }
        keys
    }

    /// Every value whose key, friendly name or section matches `query`,
    /// section by section in the list's order.
    fn search_rows(&self, query: &str) -> Vec<Row> {
        let mut rows = Vec::new();
        for entry in self.section_list() {
            let section = &self.sections[entry.index];
            let whole = section.to_lowercase().contains(query);
            let mut keys = self.keys_with_missing(section);
            keys.sort_by_key(|(k, _, _)| info::table_order(section, k).unwrap_or(usize::MAX));
            let mut first = true;
            for (key, value, missing) in keys {
                let friendly = info::key_info(section, &key).map(|i| i.friendly.to_lowercase());
                let hit = whole
                    || key.to_lowercase().contains(query)
                    || friendly.is_some_and(|f| f.contains(query));
                if !hit {
                    continue;
                }
                if first {
                    // The list's label without the count: "Ships - Warbird".
                    let label = entry
                        .label
                        .rsplit_once(" (")
                        .map_or(entry.label.as_str(), |(l, _)| l);
                    rows.push(Row::Heading(label.to_owned()));
                    first = false;
                }
                rows.push(self.value_row(section, &key, &value, missing));
            }
        }
        rows
    }

    fn value_row(&self, section: &str, key: &str, value: &str, missing: bool) -> Row {
        let info = info::key_info(section, key);
        let saved = self.saved.get(section, key);
        let changed = !missing && saved != Some(value);
        Row::Value {
            section: section.to_owned(),
            key: key.to_owned(),
            friendly: info.map_or(key.to_owned(), |i| i.friendly.to_owned()),
            value: value.to_owned(),
            unit: info.map_or("", |i| i.unit),
            slider: info.filter(|i| !i.text).map(|i| (i.min, i.max)),
            changed,
            missing,
            saved: changed.then(|| saved.unwrap_or("").to_owned()),
            locked: info::locked_note(section),
        }
    }

    /// Open section `index`; a ship section makes the user that ship.
    pub fn select_section(&mut self, game: &mut Game, index: usize) {
        if index >= self.sections.len() {
            return;
        }
        self.section = index;
        self.scroll = 0;
        self.typing = None;
        // Choosing a section shows it, not search results.
        self.search.clear();
        self.section_scroll = 0;
        if let Some(kind) = ship_kind(&self.sections[index]) {
            if game.player().kind != kind {
                game.change_ship(kind);
            }
        }
    }

    /// The player switched ship (Esc + number, the Ships menu): open that
    /// ship's section so edits go to it (owner, 2026-12-08). A ship the file
    /// has no section for is still flown; the panel stays where it is.
    pub fn select_ship(&mut self, game: &mut Game, kind: ShipKind) {
        match self
            .sections
            .iter()
            .position(|s| ship_kind(s) == Some(kind))
        {
            Some(index) => self.select_section(game, index),
            None => game.change_ship(kind),
        }
    }

    /// Set `key` of the open section (see [`Self::set_value_in`]).
    #[cfg(test)]
    pub fn set_value(&mut self, game: &mut Game, key: &str, text: &str) -> Result<(), String> {
        let section = self.section_name().to_owned();
        self.set_value_in(game, &section, key, text)
    }

    /// Set `key` of `section` (a search result can be in any section) from
    /// typed `text`: a whole number, clamped to what the game can read for
    /// the key, unless the file holds text there. Applied to the running
    /// arena at once.
    pub fn set_value_in(
        &mut self,
        game: &mut Game,
        section: &str,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        if info::locked_note(section).is_some() {
            return Err("Edited in the game mode editor.".into());
        }
        let section = section.to_owned();
        let old = self.doc.get(&section, key).unwrap_or("").to_owned();
        let numeric = info::key_info(&section, key).is_some_and(|i| !i.text)
            || old.trim().parse::<i64>().is_ok();
        let value = if numeric {
            let n: i64 = text
                .trim()
                .parse()
                .map_err(|_| "Type a whole number.".to_owned())?;
            let (lo, hi) = info::value_limits(&section, key);
            n.clamp(lo as i64, hi as i64).to_string()
        } else {
            text.replace(['\r', '\n'], " ")
        };
        if value == old {
            return Ok(());
        }
        self.doc.set(&section, key, &value);
        game.set_setting(&section, key, &value);
        // Starting values (items, energy...) only apply when a ship enters:
        // give ships of this kind the changed one now (owner, 2026-12-08:
        // Thors set here couldn't be fired), keeping what they picked up.
        // And what a prize unlocks comes with that prize (owner, 2026-12-08).
        match ship_kind(&section) {
            Some(kind) => {
                game.apply_start_value(kind, key);
                game.grant_for_setting(kind, key);
            }
            None => game.grant_for_arena_setting(&section, key),
        }
        crate::freeze_log::event(format_args!(
            "ship editor edit {section} {key} {old} -> {value}"
        ));
        Ok(())
    }

    pub fn dirty(&self) -> bool {
        self.doc != self.saved
    }

    /// Write the file; on failure the edits stay unsaved and `status` says
    /// why.
    pub fn save(&mut self) -> Result<(), String> {
        match sets::save(&self.file, &self.doc) {
            Ok(()) => {
                self.saved = self.doc.clone();
                self.status = Some("Saved.".into());
                crate::freeze_log::event(format_args!("ship editor saved {}", self.file.display()));
                Ok(())
            }
            Err(e) => {
                crate::freeze_log::event(format_args!("ERROR {e}"));
                self.status = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Save as a new set `name` next to this one; the editor then edits
    /// the new set.
    pub fn save_as(&mut self, name: &str) -> Result<(), String> {
        let dir = self
            .file
            .parent()
            .and_then(|p| p.parent())
            .map_or_else(sets::conf_dir, PathBuf::from);
        match sets::create(&dir, name, &self.doc.text()) {
            Ok(file) => {
                crate::freeze_log::event(format_args!("ship editor saved as {}", file.display()));
                self.name = name.to_owned();
                self.file = file;
                self.saved = self.doc.clone();
                self.status = Some(format!("Saved as {name}."));
                Ok(())
            }
            Err(e) => {
                self.status = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Drop unsaved edits: the file's values again, in the arena too.
    pub fn revert(&mut self, game: &mut Game) {
        // The keys that differ, to undo their starting values too.
        let changed: Vec<(String, String)> = self
            .sections
            .iter()
            .flat_map(|sec| {
                self.doc
                    .keys(sec)
                    .into_iter()
                    .filter(|(k, v)| self.saved.get(sec, k) != Some(v.as_str()))
                    .map(|(k, _)| (sec.clone(), k))
                    .collect::<Vec<_>>()
            })
            .collect();
        self.doc = self.saved.clone();
        game.load_settings(&self.doc.text());
        for (section, key) in changed {
            if let Some(kind) = ship_kind(&section) {
                game.apply_start_value(kind, &key);
            }
        }
        self.status = Some("Changes undone.".into());
        crate::freeze_log::event("ship editor reverted");
    }

    /// Whether the editor may close now; with unsaved edits it asks first.
    pub fn request_leave(&mut self) -> bool {
        if self.dirty() {
            self.prompt = Some(Prompt::Unsaved);
            false
        } else {
            true
        }
    }

    /// How wide the panel is on a screen `screen_w` pixels wide.
    pub fn panel_width(screen_w: f32) -> f32 {
        (screen_w * 0.42).clamp(420.0, 760.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn flag_and_periodic_are_edited_elsewhere() {
        assert_eq!(
            info::locked_note("flag"),
            Some("- edited in game mode editor")
        );
        assert_eq!(
            info::locked_note("Periodic"),
            Some("- edited in game mode editor")
        );
        assert_eq!(info::locked_note("Brick"), None);
        let (mut game, mut ed) = open("locked");
        let flag = ed.sections.iter().position(|s| s == "Flag").unwrap();
        ed.select_section(&mut game, flag);
        let rows = ed.rows();
        assert!(rows.iter().any(|r| matches!(r, Row::Value { .. })));
        for r in &rows {
            if let Row::Value { locked, .. } = r {
                assert_eq!(*locked, Some("- edited in game mode editor"));
            }
        }
        let before = ed.doc.clone();
        assert_eq!(
            ed.set_value_in(&mut game, "Flag", "FlagReward", "1500"),
            Err("Edited in the game mode editor.".into())
        );
        assert_eq!(ed.doc, before);
        ed.search = "FlagReward".into();
        assert!(matches!(
            value_row(&ed.rows(), "FlagReward"),
            Row::Value {
                locked: Some(_),
                ..
            }
        ));
        let brick = ed.sections.iter().position(|s| s == "Brick").unwrap();
        ed.select_section(&mut game, brick);
        assert!(ed.rows().iter().all(|r| !matches!(
            r,
            Row::Value {
                locked: Some(_),
                ..
            }
        )));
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
        let bomb = ed.sections.iter().position(|s| s == "Bomb").unwrap();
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
            .sections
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
        let wb = ed.sections.iter().position(|s| s == "Warbird").unwrap();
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
        let misc = ed.sections.iter().position(|s| s == "Misc").unwrap();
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
        let jav = ed.sections.iter().position(|s| s == "Javelin").unwrap();
        ed.select_section(&mut g, jav);
        assert_eq!(ed.section_name(), "Javelin");
        for _ in 0..20 {
            g.run_tick(sim::ship::Input::NONE);
        }
        assert_eq!(g.player().kind, ShipKind::Javelin);
        // A non-ship section keeps the ship.
        let bomb = ed.sections.iter().position(|s| s == "Bomb").unwrap();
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
        let bomb = ed.sections.iter().position(|s| s == "Bomb").unwrap();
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
