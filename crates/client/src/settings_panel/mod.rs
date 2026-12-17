//! The settings panel shared by the settings editors (owner, 2026-12-09:
//! Ship settings and the arena builder look and behave the same): the
//! section list with search, the chosen section's values (friendly name,
//! key, slider, number box, unit), settings the file lacks (dimmed), and
//! sections the editor doesn't own (grayed, edited in the other editor).
//! Each editor is a [`Host`]: it owns a [`Panel`] and says what an edit does
//! in the running game.

pub mod panel;

use crate::game::Game;
use crate::ship_editor::conf_doc::ConfDoc;
use crate::ship_editor::info::{self, Owner};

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
    /// A typed arena pack or settings name already exists.
    Overwrite,
    /// Confirm saving changes to the current file.
    ConfirmSave(&'static str),
    /// Confirm writing the edits over the settings file the arena uses
    /// (owner, 2026-12-16).
    ConfirmOverwriteOriginal(&'static str),
}

impl Prompt {
    /// The question of a plain [ Yes ] [ No ] prompt.
    pub fn yes_no_question(self) -> Option<&'static str> {
        match self {
            Prompt::ConfirmSave(q) | Prompt::ConfirmOverwriteOriginal(q) => Some(q),
            _ => None,
        }
    }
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
        /// Edited in the other editor: shown gray with this line, can't be
        /// changed here.
        locked: Option<&'static str>,
    },
}

/// The panel's state: the file being edited and what is shown.
pub struct Panel {
    pub name: String,
    /// The sections this editor edits; the others are grayed.
    pub owner: Owner,
    /// Sections listed first, under their own heading (the arena builder:
    /// "Game mode - <mode>" for Flag and Periodic).
    pub lead: Option<(String, Vec<&'static str>)>,
    pub doc: ConfDoc,
    saved: ConfDoc,
    /// Arena composition changes are also unsaved, even without value edits.
    pub composition_dirty: bool,
    sections: Vec<String>,
    pub section: usize,
    pub search: String,
    pub typing: Option<Field>,
    pub status: Option<String>,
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

impl Panel {
    pub fn new(name: String, doc: ConfDoc, owner: Owner) -> Panel {
        let sections = with_known_sections(doc.sections());
        Panel {
            name,
            owner,
            lead: None,
            saved: doc.clone(),
            composition_dirty: false,
            sections,
            doc,
            section: 0,
            search: String::new(),
            typing: None,
            status: None,
            prompt: None,
            scroll: 0,
            section_scroll: 0,
            drag: None,
            leave_after_save_as: false,
        }
    }

    /// The file's sections (and the known ones it lacks), in file order.
    pub fn sections(&self) -> &[String] {
        &self.sections
    }

    pub fn section_name(&self) -> &str {
        &self.sections[self.section]
    }

    /// The sections this editor edits, ordered by group and then as in the
    /// file.
    pub fn section_list(&self) -> Vec<SectionRow> {
        let query = self.search.trim().to_lowercase();
        let mut rows: Vec<((usize, info::Group), SectionRow)> = self
            .sections
            .iter()
            .enumerate()
            // Only what this editor edits is listed (owner, 2026-12-09:
            // the other editor's lines would only confuse).
            .filter(|(_, name)| self.locked_note(name).is_none())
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
                let lead = self.lead.as_ref().and_then(|(label, list)| {
                    list.iter()
                        .position(|l| l.eq_ignore_ascii_case(name))
                        .map(|at| (label, at))
                });
                let (heading, order) = match lead {
                    Some((label, at)) => (label.clone(), at),
                    None => (group.label().to_owned(), usize::MAX),
                };
                let label = format!("{heading} - {shown} ({})", keys.len());
                (
                    (order, group),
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
            locked: self.locked_note(section),
        }
    }

    /// Why `section` can't be changed here, if it is the other editor's.
    pub fn locked_note(&self, section: &str) -> Option<&'static str> {
        match (self.owner, info::owner_of(section)) {
            (a, b) if a == b => None,
            (Owner::Ships, _) => Some("- edited in arena builder"),
            (Owner::Arena, _) => Some("- edited in ship settings"),
        }
    }

    /// Open section `index` (clears search and typing); its name.
    pub fn select(&mut self, index: usize) -> Option<String> {
        let name = self.sections.get(index)?.clone();
        self.section = index;
        self.scroll = 0;
        self.typing = None;
        // Choosing a section shows it, not search results.
        self.search.clear();
        self.section_scroll = 0;
        Some(name)
    }

    /// Write typed `text` into `key` of `section`: a whole number, clamped
    /// to what the game can read for the key (narrowed by `limits`), unless
    /// the file holds text there. `Some((old, new))` when it changed.
    pub fn set_value(
        &mut self,
        section: &str,
        key: &str,
        text: &str,
        limits: Option<(i64, i64)>,
    ) -> Result<Option<(String, String)>, String> {
        match self.locked_note(section) {
            Some("- edited in arena builder") => return Err("Edited in the arena builder.".into()),
            Some(_) => return Err("Edited in ship settings.".into()),
            None => {}
        }
        let old = self.doc.get(section, key).unwrap_or("").to_owned();
        let numeric = info::key_info(section, key).is_some_and(|i| !i.text)
            || old.trim().parse::<i64>().is_ok();
        let value = if numeric {
            let n: i64 = text
                .trim()
                .parse()
                .map_err(|_| "Type a whole number.".to_owned())?;
            let (lo, hi) = info::value_limits(section, key);
            let (lo, hi) = limits.unwrap_or((lo as i64, hi as i64));
            n.clamp(lo, hi).to_string()
        } else {
            text.replace(['\r', '\n'], " ")
        };
        if value == old {
            return Ok(None);
        }
        self.doc.set(section, key, &value);
        Ok(Some((old, value)))
    }

    pub fn dirty(&self) -> bool {
        self.composition_dirty || self.doc != self.saved
    }

    /// The file now holds what is shown.
    pub fn mark_saved(&mut self) {
        self.saved = self.doc.clone();
        self.composition_dirty = false;
    }

    /// The values that differ from the file: (section, key).
    pub fn changed_keys(&self) -> Vec<(String, String)> {
        self.sections
            .iter()
            .flat_map(|sec| {
                self.doc
                    .keys(sec)
                    .into_iter()
                    .filter(|(k, v)| self.saved.get(sec, k) != Some(v.as_str()))
                    .map(|(k, _)| (sec.clone(), k))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Back to the file's values (the panel only; see [`Host::revert`]).
    pub fn revert_doc(&mut self) {
        self.doc = self.saved.clone();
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
    pub fn width(screen_w: f32) -> f32 {
        (screen_w * 0.42).clamp(420.0, 760.0)
    }
}

/// An editor that shows a [`Panel`].
pub trait Host {
    fn panel(&self) -> &Panel;
    fn panel_mut(&mut self) -> &mut Panel;
    /// Extra top-strip buttons after `extra_label()`: (id, label, lit).
    fn extra_buttons(&self) -> Vec<(u8, &'static str, bool)>;
    /// The words on the strip's second line, before the extra buttons
    /// ("Targets:", or the arena's game mode).
    fn extra_label(&self) -> String;
    fn extra_pressed(&mut self, game: &mut Game, id: u8);
    fn save_label(&self) -> &'static str;
    fn save_as_label(&self) -> &'static str;
    /// Long arena-specific save label has its own row.
    fn separate_save_as(&self) -> bool {
        false
    }
    fn overwrite_question(&self) -> &'static str {
        "Overwrite existing file?"
    }
    fn confirm_overwrite(&mut self, _name: &str) -> Result<(), String> {
        Err("Overwrite is not supported here.".into())
    }
    /// The label of a button beside Save as that writes the edits over the
    /// settings file in use; `None`: no such button.
    fn overwrite_original_label(&self) -> Option<&'static str> {
        None
    }
    /// The question asked before overwriting that file.
    fn overwrite_original_question(&self) -> &'static str {
        "Overwrite existing file?"
    }
    /// The unsaved-changes question's Save writes over the settings file
    /// in use (and is named so) instead of saving the usual way.
    fn unsaved_save_overwrites(&self) -> bool {
        false
    }
    /// Write the edits over the settings file in use.
    fn overwrite_original(&mut self) -> Result<(), String> {
        Err("Overwrite is not supported here.".into())
    }
    /// Arena name cancellation returns directly to the live editor.
    fn cancel_name_to_editor(&self) -> bool {
        false
    }
    /// The words above the name box when a name is typed (Save as).
    fn name_prompt(&self) -> &'static str {
        "Save as (new set name):"
    }
    /// Narrower limits than the game reads for `key`, if any.
    fn limits(&self, section: &str, key: &str) -> Option<(i64, i64)>;
    /// `key` of `section` just changed from `old` to `new` in the panel's
    /// file: make the running game follow.
    fn changed(&mut self, game: &mut Game, section: &str, key: &str, old: &str, new: &str);
    /// Section `section` was chosen.
    fn section_chosen(&mut self, game: &mut Game, section: &str);
    /// A confirmation question to show before saving to the current file.
    fn save_confirmation(&self) -> Option<&'static str> {
        None
    }
    fn save(&mut self) -> Result<(), String>;
    fn save_as(&mut self, name: &str) -> Result<(), String>;
    /// The player chose Save as: a name box for it is opening.
    fn save_as_started(&mut self) {}
    /// Unsaved edits were dropped: make the running game follow.
    fn reverted(&mut self, game: &mut Game, changed: &[(String, String)]);

    /// Open section `index`.
    fn select_section(&mut self, game: &mut Game, index: usize) {
        if let Some(name) = self.panel_mut().select(index) {
            self.section_chosen(game, &name);
        }
    }

    /// Set `key` of `section` from typed `text`, applied to the game at
    /// once.
    fn set_value_in(
        &mut self,
        game: &mut Game,
        section: &str,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        let limits = self.limits(section, key);
        if let Some((old, new)) = self.panel_mut().set_value(section, key, text, limits)? {
            self.changed(game, section, key, &old, &new);
        }
        Ok(())
    }

    /// Drop unsaved edits: the file's values again, in the game too.
    fn revert(&mut self, game: &mut Game) {
        let changed = self.panel().changed_keys();
        self.panel_mut().revert_doc();
        game.load_settings(&self.panel().doc.text());
        self.reverted(game, &changed);
        let message = if self.panel().composition_dirty {
            "Settings edits undone. The arena composition is still unsaved."
        } else {
            "Changes undone."
        };
        self.panel_mut().status = Some(message.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship_editor::info::{self, Owner};

    const SVS: &str = include_str!("../../../../assets/ships/svs.conf");

    #[test]
    fn each_editor_refuses_the_others_sections() {
        assert_eq!(info::owner_of("Warbird"), Owner::Ships);
        assert_eq!(info::owner_of("Bomb"), Owner::Ships);
        assert_eq!(info::owner_of("Brick"), Owner::Ships);
        for s in [
            "Flag",
            "Periodic",
            "Door",
            "Misc",
            "Prize",
            "PrizeWeight",
            "Spawn",
            "Latency",
            "Unknown",
        ] {
            assert_eq!(info::owner_of(s), Owner::Arena, "{s}");
        }
        let mut p = Panel::new("t".into(), ConfDoc::parse(SVS), Owner::Ships);
        assert_eq!(
            p.set_value("Flag", "FlagReward", "1500", None),
            Err("Edited in the arena builder.".into())
        );
        assert!(p.set_value("Brick", "BrickSpan", "12", None).is_ok());
        // Its rows would carry the note, though it isn't listed any more.
        assert_eq!(p.locked_note("Door"), Some("- edited in arena builder"));
        let mut a = Panel::new("t".into(), ConfDoc::parse(SVS), Owner::Arena);
        assert_eq!(
            a.set_value("Warbird", "MaximumSpeed", "1", None),
            Err("Edited in ship settings.".into())
        );
        assert!(a.set_value("Door", "DoorMode", "3", None).is_ok());
    }

    #[test]
    fn each_editor_lists_only_its_own_sections() {
        let mut ships = Panel::new("t".into(), ConfDoc::parse(SVS), Owner::Ships);
        let labels: Vec<String> = ships.section_list().into_iter().map(|r| r.label).collect();
        assert!(labels.iter().any(|l| l.contains("Warbird")));
        assert!(labels.iter().any(|l| l.contains("Brick")));
        for gone in ["Flag", "Door", "Misc", "Prize", "Spawn", "Latency"] {
            assert!(
                !labels.iter().any(|l| l.contains(&format!(" - {gone} ("))),
                "{gone}"
            );
        }
        ships.search = "FlagReward".into();
        assert!(
            ships.rows().is_empty(),
            "search shows only what can be edited"
        );
        let arena = Panel::new("t".into(), ConfDoc::parse(SVS), Owner::Arena);
        let labels: Vec<String> = arena.section_list().into_iter().map(|r| r.label).collect();
        assert!(labels.iter().any(|l| l.contains("Door")));
        for gone in ["Warbird", "Bomb", "Brick", "Toggle"] {
            assert!(
                !labels.iter().any(|l| l.contains(&format!(" - {gone} ("))),
                "{gone}"
            );
        }
    }

    #[test]
    fn text_values_stay_text() {
        let trench = include_str!("../../../../assets/ships/trench.conf");
        let mut p = Panel::new("t".into(), ConfDoc::parse(trench), Owner::Arena);
        assert!(p.doc.get("Misc", "GreetMessage").is_some());
        p.set_value("Misc", "GreetMessage", "Hello pilots", None)
            .unwrap();
        assert_eq!(p.doc.get("Misc", "GreetMessage"), Some("Hello pilots"));
        assert!(p.dirty());
    }
}
