//! Engineering > Game mode editor (owner, 2026-12-09): the game modes,
//! which settings files in `conf\` can run each one (and why the others
//! can't), compatible copies, and a file's flag-game values.
//! Design: `docs/superpowers/specs/2026-12-09-game-mode-editor-design.md`.

pub mod compat;
pub mod draw;
pub mod files;

use crate::bot_editor::EditorKey;
use crate::ship_editor::conf_doc::ConfDoc;
use crate::ship_editor::{info, sets};
use files::ModeEntry;
use std::path::{Path, PathBuf};

/// What the hangar must do after a key or click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
}

/// A settings file the editor checks: a set in `conf\`, or one of the
/// game's own (`file` is `None`; those can only be copied).
#[derive(Clone, Debug)]
pub struct SetRef {
    pub name: String,
    pub file: Option<PathBuf>,
    pub doc: ConfDoc,
}

/// A value of the flag panel.
#[derive(Clone, Debug, PartialEq)]
pub struct FlagRow {
    pub section: String,
    pub key: String,
    pub friendly: String,
    pub value: String,
    pub unit: &'static str,
    /// Not in the file: `value` is what the game uses meanwhile.
    pub missing: bool,
    pub changed: bool,
    /// What the value may be: what the game reads, narrowed by the mode.
    pub limits: (i64, i64),
    /// The mode allows only one value.
    pub fixed: bool,
}

/// Which side has the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Modes,
    Right,
}

/// A line of the right side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    Name,
    /// "[ Delete mode ]" (own modes).
    Delete,
    Details,
    /// A compatible set.
    Set(usize),
    /// "Create new compatible copy?" for an incompatible set.
    Copy(usize),
}

/// What a typed name is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Naming {
    NewMode { source: usize },
    Rename,
    Copy { set: usize },
}

/// The open settings file's flag values.
#[derive(Clone, Debug)]
pub struct Flags {
    pub set: usize,
    pub doc: ConfDoc,
    saved: ConfDoc,
    pub row: usize,
    /// Digits typed into the chosen value so far.
    pub typing: Option<String>,
}

/// What the window shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Main,
    /// "+ New mode": which mode to start from.
    Source {
        pick: usize,
    },
    Name {
        purpose: Naming,
        text: String,
    },
    Details {
        lines: Vec<String>,
        line: usize,
    },
    Delete {
        yes: bool,
    },
    /// The flag panel of a compatible set.
    Flags,
    /// Leaving the flag panel with unsaved changes: Save / Discard / Cancel.
    Unsaved {
        choice: usize,
    },
}

pub struct ModeEditor {
    base: PathBuf,
    conf: PathBuf,
    pub modes: Vec<ModeEntry>,
    pub sets: Vec<SetRef>,
    /// The chosen mode (`modes.len()` = "+ New mode").
    pub mode: usize,
    pub focus: Focus,
    /// The chosen line of the right side.
    pub right: usize,
    pub page: Page,
    pub flags: Option<Flags>,
    pub status: Option<String>,
}

/// The settings files: the game's own, then the sets in `conf`.
fn load_sets(conf: &Path) -> Vec<SetRef> {
    let mut out: Vec<SetRef> = sets::templates()
        .iter()
        .map(|(name, text)| SetRef {
            name: (*name).to_owned(),
            file: None,
            doc: ConfDoc::parse(text),
        })
        .collect();
    for e in sets::list(conf) {
        let Some(file) = e.file else { continue };
        if let Ok(doc) = sets::read(&file) {
            out.push(SetRef {
                name: e.name,
                file: Some(file),
                doc,
            });
        }
    }
    out
}

impl ModeEditor {
    /// `base` is the program folder (modes and crates), `conf` the
    /// settings sets' folder.
    pub fn new(base: &Path, conf: &Path) -> Self {
        crate::freeze_log::event("game mode editor opened");
        ModeEditor {
            base: base.to_owned(),
            conf: conf.to_owned(),
            modes: files::list(base),
            sets: load_sets(conf),
            mode: 0,
            focus: Focus::Modes,
            right: 0,
            page: Page::Main,
            flags: None,
            status: None,
        }
    }

    /// The chosen mode, unless "+ New mode" is chosen.
    pub fn current(&self) -> Option<&ModeEntry> {
        self.modes.get(self.mode)
    }

    fn kind(&self) -> Option<&modes::ModeKind> {
        self.current().and_then(|m| m.kind.as_ref())
    }

    fn own(&self) -> bool {
        self.current().is_some_and(|m| m.own.is_some())
    }

    /// Sets that can run the chosen mode.
    pub fn compatible(&self) -> Vec<usize> {
        let Some(kind) = self.kind() else {
            return Vec::new();
        };
        (0..self.sets.len())
            .filter(|&i| compat::problems(kind, &self.sets[i].doc).is_empty())
            .collect()
    }

    /// Sets that can't, with the reason.
    pub fn incompatible(&self) -> Vec<(usize, String)> {
        let Some(kind) = self.kind() else {
            return Vec::new();
        };
        (0..self.sets.len())
            .filter_map(|i| {
                compat::summary(&compat::problems(kind, &self.sets[i].doc)).map(|r| (i, r))
            })
            .collect()
    }

    /// The right side's lines.
    pub fn right_rows(&self) -> Vec<Right> {
        if self.current().is_none() {
            return Vec::new();
        }
        let mut out = vec![Right::Name];
        if self.own() {
            out.push(Right::Delete);
        }
        out.push(Right::Details);
        out.extend(self.compatible().into_iter().map(Right::Set));
        out.extend(self.incompatible().into_iter().map(|(i, _)| Right::Copy(i)));
        out
    }

    fn reload_modes(&mut self, key: Option<String>) {
        self.modes = files::list(&self.base);
        if let Some(k) = key {
            if let Some(i) = self.modes.iter().position(|m| m.key == k) {
                self.mode = i;
            }
        }
        self.mode = self.mode.min(self.modes.len().saturating_sub(1));
        self.right = 0;
    }

    pub fn new_mode(&mut self, source: usize, name: &str) -> Result<(), String> {
        let text = self
            .modes
            .get(source)
            .ok_or("Choose a mode to start from.")?
            .text
            .clone();
        files::create(&self.base, &text, name)?;
        self.reload_modes(Some(name.to_lowercase()));
        self.status = Some(format!("Made the mode {name}."));
        Ok(())
    }

    pub fn rename(&mut self, name: &str) -> Result<(), String> {
        let key = self.current().ok_or("Choose a mode.")?.key.clone();
        let crates = files::rename(&self.base, &key, name)?;
        self.reload_modes(Some(name.to_lowercase()));
        self.status = Some(if crates.is_empty() {
            format!("Renamed to {name}.")
        } else {
            format!(
                "Renamed to {name}. Zone crates updated: {}.",
                crates.join(", ")
            )
        });
        Ok(())
    }

    pub fn delete_question(&self) -> String {
        let Some(m) = self.current() else {
            return String::new();
        };
        let crates = files::crates_using(&self.base, &m.key);
        let mut q = format!("Delete mode {}?", m.name);
        if m.builtin {
            q += " The game's own version comes back.";
        } else if !crates.is_empty() {
            q += &format!(
                " These zone crates use it and will stop working: {}.",
                crates.join(", ")
            );
        }
        q
    }

    pub fn delete(&mut self) -> Result<(), String> {
        let m = self.current().ok_or("Choose a mode.")?;
        let (key, name) = (m.key.clone(), m.name.clone());
        files::delete(&self.base, &key)?;
        self.reload_modes(None);
        self.status = Some(format!("Deleted the mode {name}."));
        Ok(())
    }

    pub fn set_details(&mut self, lines: Vec<String>) -> Result<(), String> {
        let key = self.current().ok_or("Choose a mode.")?.key.clone();
        let lines: Vec<String> = lines
            .into_iter()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        files::save_details(&self.base, &key, &lines)?;
        self.reload_modes(Some(key));
        self.status = Some("Description saved.".into());
        Ok(())
    }

    /// A copy of set `set` that can run the chosen mode, named `name`.
    pub fn copy_compatible(&mut self, set: usize, name: &str) -> Result<(), String> {
        let kind = self.kind().ok_or("This mode can't be read.")?.clone();
        let source = self.sets.get(set).ok_or("Choose a settings file.")?;
        let (doc, changes) = compat::make_compatible(&kind, &source.doc);
        let source_name = source.name.clone();
        sets::create(&self.conf, name, &doc.text())?;
        crate::freeze_log::event(format_args!(
            "compatible copy {name} of {source_name}: {}",
            if changes.is_empty() {
                "no changes".into()
            } else {
                changes.join(", ")
            }
        ));
        self.sets = load_sets(&self.conf);
        if let Some(i) = self.sets.iter().position(|s| s.name == name) {
            if let Some(r) = self.right_rows().iter().position(|r| *r == Right::Set(i)) {
                self.right = r;
                self.focus = Focus::Right;
            }
        }
        self.status = Some(if changes.is_empty() {
            format!("Made {name}.")
        } else {
            format!("Made {name}: {}.", changes.join(", "))
        });
        Ok(())
    }

    #[cfg(test)]
    pub fn flags_open(&self) -> bool {
        self.flags.is_some()
    }

    /// Open set `set`'s flag values.
    pub fn open_flags(&mut self, set: usize) -> Result<(), String> {
        let s = self.sets.get(set).ok_or("Choose a settings file.")?;
        if s.file.is_none() {
            return Err("Built-in settings can't be changed. Make a copy to edit.".into());
        }
        self.flags = Some(Flags {
            set,
            doc: s.doc.clone(),
            saved: s.doc.clone(),
            row: 0,
            typing: None,
        });
        self.page = Page::Flags;
        Ok(())
    }

    /// Every `[Flag]` and `[Periodic]` value of the open file (and the
    /// known ones it lacks), in the settings table's order.
    pub fn flag_rows(&self) -> Vec<FlagRow> {
        let (Some(f), Some(kind)) = (&self.flags, self.kind()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for section in compat::SECTIONS {
            let mut keys: Vec<(String, String, bool)> = f
                .doc
                .keys(section)
                .into_iter()
                .map(|(k, v)| (k, v, false))
                .collect();
            for key in info::table_keys(section) {
                if !keys.iter().any(|(k, _, _)| k.eq_ignore_ascii_case(key)) {
                    keys.push((
                        key.to_owned(),
                        info::default_value(section, key).into(),
                        true,
                    ));
                }
            }
            keys.sort_by_key(|(k, _, _)| info::table_order(section, k).unwrap_or(usize::MAX));
            for (key, value, missing) in keys {
                let ki = info::key_info(section, &key);
                let limits = compat::limits(kind, section, &key);
                out.push(FlagRow {
                    section: section.to_owned(),
                    friendly: ki.map_or(key.clone(), |i| i.friendly.to_owned()),
                    unit: ki.map_or("", |i| i.unit),
                    changed: !missing && f.saved.get(section, &key) != Some(value.as_str()),
                    fixed: limits.0 == limits.1,
                    key,
                    value: value.trim().to_owned(),
                    missing,
                    limits,
                });
            }
        }
        out
    }

    /// Set a flag value from typed `text`, held inside the mode's limits.
    pub fn set_flag(&mut self, section: &str, key: &str, text: &str) -> Result<(), String> {
        let kind = self.kind().ok_or("This mode can't be read.")?.clone();
        let f = self.flags.as_mut().ok_or("No settings file is open.")?;
        let n: i64 = text
            .trim()
            .parse()
            .map_err(|_| "Type a whole number.".to_owned())?;
        let (lo, hi) = compat::limits(&kind, section, key);
        let value = n.clamp(lo, hi).to_string();
        if f.doc.get(section, key) != Some(value.as_str()) {
            f.doc.set(section, key, &value);
        }
        Ok(())
    }

    pub fn flags_dirty(&self) -> bool {
        self.flags.as_ref().is_some_and(|f| f.doc != f.saved)
    }

    pub fn save_flags(&mut self) -> Result<(), String> {
        let f = self.flags.as_mut().ok_or("No settings file is open.")?;
        let set = &mut self.sets[f.set];
        let file = set
            .file
            .clone()
            .ok_or("Built-in settings can't be changed.")?;
        sets::save(&file, &f.doc)?;
        let changed: Vec<String> = compat::SECTIONS
            .iter()
            .flat_map(|s| f.doc.keys(s).into_iter().map(move |(k, v)| (*s, k, v)))
            .filter(|(s, k, v)| f.saved.get(s, k) != Some(v.as_str()))
            .map(|(_, k, v)| format!("{k}={v}"))
            .collect();
        crate::freeze_log::event(format_args!(
            "game mode editor saved {}: {}",
            file.display(),
            changed.join(" ")
        ));
        f.saved = f.doc.clone();
        set.doc = f.doc.clone();
        self.status = Some("Saved.".into());
        Ok(())
    }

    pub fn revert_flags(&mut self) {
        if let Some(f) = &mut self.flags {
            f.doc = f.saved.clone();
            f.typing = None;
        }
    }

    fn close_flags(&mut self) {
        self.flags = None;
        self.page = Page::Main;
    }

    fn report(&mut self, r: Result<(), String>) -> bool {
        match r {
            Ok(()) => true,
            Err(e) => {
                self.status = Some(e);
                false
            }
        }
    }

    /// One key.
    pub fn handle(&mut self, key: EditorKey) -> Outcome {
        // A message lasts until the next key.
        self.status = None;
        match self.page.clone() {
            Page::Main => return self.main_key(key),
            Page::Source { pick } => match key {
                EditorKey::Up => {
                    self.page = Page::Source {
                        pick: pick.saturating_sub(1),
                    }
                }
                EditorKey::Down => {
                    self.page = Page::Source {
                        pick: (pick + 1).min(self.modes.len().saturating_sub(1)),
                    }
                }
                EditorKey::Enter => {
                    self.page = Page::Name {
                        purpose: Naming::NewMode { source: pick },
                        text: String::new(),
                    }
                }
                EditorKey::Back => self.page = Page::Main,
                _ => {}
            },
            Page::Name { purpose, text } => match key {
                EditorKey::Enter => {
                    let r = match purpose {
                        Naming::NewMode { source } => self.new_mode(source, &text),
                        Naming::Rename => self.rename(&text),
                        Naming::Copy { set } => self.copy_compatible(set, &text),
                    };
                    if self.report(r) {
                        self.page = Page::Main;
                    }
                }
                EditorKey::Back => self.page = Page::Main,
                _ => {}
            },
            Page::Details { mut lines, line } => match key {
                EditorKey::Up => {
                    self.page = Page::Details {
                        line: line.saturating_sub(1),
                        lines,
                    }
                }
                EditorKey::Down => {
                    let line = (line + 1).min(lines.len().saturating_sub(1));
                    self.page = Page::Details { lines, line };
                }
                EditorKey::Enter => {
                    lines.insert(line + 1, String::new());
                    self.page = Page::Details {
                        lines,
                        line: line + 1,
                    };
                }
                EditorKey::Save => {
                    let r = self.set_details(lines);
                    if self.report(r) {
                        self.page = Page::Main;
                    }
                }
                EditorKey::Back => self.page = Page::Main,
                _ => {}
            },
            Page::Delete { yes } => match key {
                EditorKey::Left | EditorKey::Right => self.page = Page::Delete { yes: !yes },
                EditorKey::Enter => {
                    if yes {
                        let r = self.delete();
                        self.report(r);
                    }
                    self.page = Page::Main;
                }
                EditorKey::Back => self.page = Page::Main,
                _ => {}
            },
            Page::Flags => self.flags_key(key),
            Page::Unsaved { choice } => match key {
                EditorKey::Left | EditorKey::Up => {
                    self.page = Page::Unsaved {
                        choice: (choice + 2) % 3,
                    }
                }
                EditorKey::Right | EditorKey::Down | EditorKey::Tab => {
                    self.page = Page::Unsaved {
                        choice: (choice + 1) % 3,
                    }
                }
                EditorKey::Enter => match choice {
                    0 => {
                        let r = self.save_flags();
                        if self.report(r) {
                            self.close_flags();
                        }
                    }
                    1 => {
                        self.revert_flags();
                        self.close_flags();
                    }
                    _ => self.page = Page::Flags,
                },
                EditorKey::Back => self.page = Page::Flags,
                _ => {}
            },
        }
        Outcome::Stay
    }

    fn main_key(&mut self, key: EditorKey) -> Outcome {
        match (self.focus, key) {
            (_, EditorKey::Tab) => {
                self.focus = match self.focus {
                    Focus::Modes if self.current().is_some() => Focus::Right,
                    _ => Focus::Modes,
                };
                self.right = 0;
            }
            (Focus::Modes, EditorKey::Up) => {
                self.mode = self.mode.saturating_sub(1);
                self.right = 0;
            }
            (Focus::Modes, EditorKey::Down) => {
                self.mode = (self.mode + 1).min(self.modes.len());
                self.right = 0;
            }
            (Focus::Modes, EditorKey::Enter) => {
                if self.current().is_none() {
                    self.page = Page::Source { pick: 0 };
                } else {
                    self.focus = Focus::Right;
                    self.right = 0;
                }
            }
            (Focus::Modes, EditorKey::Delete) => {
                if self.own() {
                    self.page = Page::Delete { yes: false };
                } else if self.current().is_some() {
                    self.status = Some("Built-in modes can't be deleted.".into());
                }
            }
            (Focus::Modes, EditorKey::Back) => return Outcome::Close,
            (Focus::Right, EditorKey::Up) => self.right = self.right.saturating_sub(1),
            (Focus::Right, EditorKey::Down) => {
                self.right = (self.right + 1).min(self.right_rows().len().saturating_sub(1));
            }
            (Focus::Right, EditorKey::Enter) => {
                if let Some(r) = self.right_rows().get(self.right).copied() {
                    self.activate(r);
                }
            }
            (Focus::Right, EditorKey::Back) => self.focus = Focus::Modes,
            _ => {}
        }
        Outcome::Stay
    }

    /// Enter (or a click) on a line of the right side.
    pub fn activate(&mut self, r: Right) {
        match r {
            Right::Name if self.own() => {
                self.page = Page::Name {
                    purpose: Naming::Rename,
                    text: self.current().map(|m| m.name.clone()).unwrap_or_default(),
                }
            }
            Right::Details if self.own() => {
                let mut lines = self
                    .current()
                    .map(|m| details_of(&m.text))
                    .unwrap_or_default();
                if lines.is_empty() {
                    lines.push(String::new());
                }
                let line = lines.len() - 1;
                self.page = Page::Details { lines, line };
            }
            Right::Delete if self.own() => self.page = Page::Delete { yes: false },
            Right::Name | Right::Details | Right::Delete => {
                self.status =
                    Some("Built-in modes can't be changed. Make a new mode from it instead.".into())
            }
            Right::Set(i) if self.sets[i].file.is_none() => {
                self.page = Page::Name {
                    purpose: Naming::Copy { set: i },
                    text: String::new(),
                }
            }
            Right::Set(i) => {
                let r = self.open_flags(i);
                self.report(r);
            }
            Right::Copy(i) => {
                self.page = Page::Name {
                    purpose: Naming::Copy { set: i },
                    text: String::new(),
                }
            }
        }
    }

    fn flags_key(&mut self, key: EditorKey) {
        let rows = self.flag_rows();
        let Some(f) = self.flags.as_mut() else {
            self.page = Page::Main;
            return;
        };
        let n = rows.len();
        match key {
            EditorKey::Up => {
                f.row = f.row.saturating_sub(1);
                f.typing = None;
            }
            EditorKey::Down => {
                f.row = (f.row + 1).min(n.saturating_sub(1));
                f.typing = None;
            }
            EditorKey::Left | EditorKey::Right => {
                if let Some(r) = rows.get(f.row) {
                    let v = compat::number(&r.value).unwrap_or(0);
                    let step = if key == EditorKey::Left { -1 } else { 1 };
                    let (s, k) = (r.section.clone(), r.key.clone());
                    let res = self.set_flag(&s, &k, &(v + step).to_string());
                    self.report(res);
                }
            }
            EditorKey::Enter => {
                if let (Some(t), Some(r)) = (f.typing.take(), rows.get(f.row)) {
                    let (s, k) = (r.section.clone(), r.key.clone());
                    let res = self.set_flag(&s, &k, &t);
                    self.report(res);
                } else if rows.get(f.row).is_some_and(|r| !r.fixed) {
                    f.typing = Some(String::new());
                }
            }
            EditorKey::Save => {
                let r = self.save_flags();
                self.report(r);
            }
            // Esc while typing only stops typing.
            EditorKey::Back if f.typing.take().is_some() => {}
            EditorKey::Back if self.flags_dirty() => self.page = Page::Unsaved { choice: 0 },
            EditorKey::Back => self.close_flags(),
            _ => {}
        }
    }

    /// A typed character (names, descriptions, numbers).
    pub fn type_char(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        match &mut self.page {
            Page::Name { text, .. } if text.chars().count() < 40 => text.push(c),
            Page::Details { lines, line } => {
                if let Some(l) = lines.get_mut(*line) {
                    if l.chars().count() < 200 {
                        l.push(c);
                    }
                }
            }
            Page::Flags => {
                let fixed = self
                    .flags
                    .as_ref()
                    .and_then(|f| self.flag_rows().get(f.row).map(|r| r.fixed))
                    .unwrap_or(true);
                if let Some(f) = &mut self.flags {
                    if (c.is_ascii_digit() || c == '-') && !fixed {
                        let t = f.typing.get_or_insert_with(String::new);
                        if t.len() < 11 {
                            t.push(c);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn backspace(&mut self) {
        match &mut self.page {
            Page::Name { text, .. } => {
                text.pop();
            }
            Page::Details { lines, line } => {
                let empty = lines.get(*line).is_some_and(|l| l.is_empty());
                if empty && lines.len() > 1 {
                    lines.remove(*line);
                    *line = line.saturating_sub(1);
                } else if let Some(l) = lines.get_mut(*line) {
                    l.pop();
                }
            }
            Page::Flags => {
                if let Some(t) = self.flags.as_mut().and_then(|f| f.typing.as_mut()) {
                    t.pop();
                }
            }
            _ => {}
        }
    }

    /// The keys line at the bottom of the window.
    pub fn help_line(&self) -> String {
        match &self.page {
            Page::Main if self.focus == Focus::Modes => {
                "Up/Down choose  Enter/Tab open  Del delete your mode  Esc back to the hangar"
                    .into()
            }
            Page::Main => "Up/Down choose  Enter use  Tab/Esc back to the modes".into(),
            Page::Source { .. } => {
                "Choose the mode to start from: Up/Down, Enter. Esc cancels.".into()
            }
            Page::Name { .. } => "Type the name, then Enter. Esc cancels.".into(),
            Page::Details { .. } => {
                "Type the description. Enter: new line. Ctrl+S saves, Esc cancels.".into()
            }
            Page::Delete { .. } => "Left/Right: Yes or No, then Enter.".into(),
            Page::Flags => {
                "Up/Down choose  Left/Right step  type a number + Enter  Ctrl+S save  Esc back"
                    .into()
            }
            Page::Unsaved { .. } => {
                "Unsaved changes: Save / Discard / Cancel (Left/Right, Enter).".into()
            }
        }
    }
}

/// A mode file's description lines.
fn details_of(text: &str) -> Vec<String> {
    match modes::parse(text) {
        Ok(m) => m.details,
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot_editor::EditorKey;
    use crate::ship_editor::sets;
    use std::path::PathBuf;

    /// A program folder and a `conf` folder with `pub` (SVS) and `tw`
    /// (Trench Wars) sets.
    fn setup(name: &str) -> (PathBuf, PathBuf, ModeEditor) {
        let d = std::env::temp_dir().join(format!("ssr-mode-ed-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let conf = d.join("conf");
        std::fs::create_dir_all(&conf).unwrap();
        let [(_, svs), (_, trench)] = sets::templates();
        sets::create(&conf, "pub", svs).unwrap();
        sets::create(&conf, "tw", trench).unwrap();
        let ed = ModeEditor::new(&d, &conf);
        (d, conf, ed)
    }

    fn names(ed: &ModeEditor, list: &[usize]) -> Vec<String> {
        list.iter().map(|&i| ed.sets[i].name.clone()).collect()
    }

    fn choose(ed: &mut ModeEditor, name: &str) {
        ed.mode = ed.modes.iter().position(|m| m.name == name).unwrap();
    }

    fn set(ed: &ModeEditor, name: &str) -> usize {
        ed.sets.iter().position(|s| s.name == name).unwrap()
    }

    #[test]
    fn lists_compatible_and_incompatible() {
        let (_, _, mut ed) = setup("lists");
        choose(&mut ed, "Standard VIE flag game");
        assert_eq!(names(&ed, &ed.compatible()), ["SVS (built in)", "pub"]);
        let inc = ed.incompatible();
        let inc: Vec<(String, String)> = inc
            .iter()
            .map(|(i, r)| (ed.sets[*i].name.clone(), r.clone()))
            .collect();
        let why = "FlagMode is 2, needs 0 (+2 more)".to_owned();
        assert_eq!(
            inc,
            [
                ("Trench Wars (built in)".to_owned(), why.clone()),
                ("tw".to_owned(), why)
            ]
        );
        choose(&mut ed, "Free play");
        assert_eq!(ed.compatible().len(), 4);
        assert!(ed.incompatible().is_empty());
    }

    #[test]
    fn compatible_copy_appears_and_is_chosen() {
        let (_, conf, mut ed) = setup("copy");
        choose(&mut ed, "Standard VIE flag game");
        let tw = set(&ed, "tw");
        ed.copy_compatible(tw, "tw vie").unwrap();
        let text = std::fs::read_to_string(conf.join("tw vie").join("tw vie.conf")).unwrap();
        assert!(text.contains("FlagMode=0"));
        assert!(names(&ed, &ed.compatible()).contains(&"tw vie".to_owned()));
        assert_eq!(
            ed.copy_compatible(tw, "pub"),
            Err("A set with that name already exists.".into())
        );
        assert!(ed.copy_compatible(tw, "").is_err());
        assert_eq!(sets::list(&conf).len(), 3, "nothing else was written");
        // A built-in set can be copied too.
        let svs = set(&ed, "SVS (built in)");
        ed.copy_compatible(svs, "my svs").unwrap();
        assert!(conf.join("my svs").join("my svs.conf").is_file());
    }

    #[test]
    fn new_rename_delete_mode() {
        let (base, _, mut ed) = setup("modes");
        let source = ed.modes.iter().position(|m| m.name == "VIE turf").unwrap();
        ed.new_mode(source, "My VIE turf").unwrap();
        assert_eq!(ed.modes[ed.mode].name, "My VIE turf");
        assert_eq!(ed.modes[ed.mode].kind, Some(modes::ModeKind::TurfFlags));
        assert!(ed.new_mode(source, "My VIE turf").is_err(), "taken");
        ed.rename("Mine").unwrap();
        assert_eq!(ed.modes[ed.mode].name, "Mine");
        assert!(ed.delete_question().starts_with("Delete mode Mine?"));
        std::fs::create_dir_all(base.join("crates")).unwrap();
        std::fs::write(base.join("crates/z.crate"), "name = Z\nmode = mine\n").unwrap();
        assert!(
            ed.delete_question().contains("z"),
            "{}",
            ed.delete_question()
        );
        ed.delete().unwrap();
        assert!(ed.modes.iter().all(|m| m.name != "Mine"));
        assert!(ed.mode < ed.modes.len());
        choose(&mut ed, "Warzone");
        assert!(ed.rename("War").is_err() && ed.delete().is_err());
        assert!(ed.set_details(vec!["x".into()]).is_err());
        assert_eq!(ed.modes[ed.mode].name, "Warzone");
    }

    #[test]
    fn flag_panel_respects_mode_limits() {
        let (_, conf, mut ed) = setup("flags");
        choose(&mut ed, "Standard VIE flag game");
        let p = set(&ed, "pub");
        assert_eq!(
            ed.open_flags(set(&ed, "SVS (built in)")),
            Err("Built-in settings can't be changed. Make a copy to edit.".into())
        );
        ed.open_flags(p).unwrap();
        let rows = ed.flag_rows();
        let row = |k: &str| rows.iter().find(|r| r.key == k).unwrap().clone();
        assert!(row("FlagMode").fixed && row("FlagMode").limits == (0, 0));
        assert!(rows.iter().any(|r| r.section == "Periodic"));
        assert_eq!(row("MaxFlags").limits.0, 1);
        ed.set_flag("Flag", "MaxFlags", "0").unwrap();
        ed.set_flag("Flag", "FlagMode", "2").unwrap();
        assert_eq!(
            ed.set_flag("Flag", "MaxFlags", "lots"),
            Err("Type a whole number.".into())
        );
        let rows = ed.flag_rows();
        assert_eq!(
            rows.iter().find(|r| r.key == "MaxFlags").unwrap().value,
            "1"
        );
        assert_eq!(
            rows.iter().find(|r| r.key == "FlagMode").unwrap().value,
            "0"
        );
        assert!(ed.flags_dirty());
        let before = std::fs::read_to_string(conf.join("pub/pub.conf")).unwrap();
        ed.save_flags().unwrap();
        let after = std::fs::read_to_string(conf.join("pub/pub.conf")).unwrap();
        assert_eq!(after, before.replace("MaxFlags=16", "MaxFlags=1"));
        assert!(!ed.flags_dirty());
    }

    #[test]
    fn leaving_with_unsaved_flags_asks() {
        let (_, _, mut ed) = setup("leave");
        choose(&mut ed, "Standard VIE flag game");
        ed.open_flags(set(&ed, "pub")).unwrap();
        ed.set_flag("Flag", "FlagReward", "1500").unwrap();
        assert_eq!(ed.handle(EditorKey::Back), Outcome::Stay);
        assert!(
            ed.help_line().contains("Save / Discard / Cancel"),
            "{}",
            ed.help_line()
        );
        ed.handle(EditorKey::Right); // Save -> Discard
        assert_eq!(ed.handle(EditorKey::Enter), Outcome::Stay);
        assert!(!ed.flags_open());
        assert_eq!(ed.handle(EditorKey::Back), Outcome::Close);
    }

    #[test]
    fn keys_make_a_new_mode() {
        let (_, _, mut ed) = setup("keys");
        ed.handle(EditorKey::Up); // from Free play: wraps? stays at the top
        for _ in 0..20 {
            ed.handle(EditorKey::Down);
        }
        ed.handle(EditorKey::Enter); // "+ New mode": choose a source
        ed.handle(EditorKey::Enter); // the first source: Free play
        ed.handle(EditorKey::Enter); // empty name: refused
        assert_eq!(ed.status.as_deref(), Some("Type a name for the mode."));
        for c in "Quiet".chars() {
            ed.type_char(c);
        }
        ed.handle(EditorKey::Enter);
        assert_eq!(ed.modes[ed.mode].name, "Quiet");
    }
}
