//! Engineering > Game mode editor (owner, 2026-12-09): the game modes,
//! which settings files in `conf\` can run each one (and why the others
//! can't), compatible copies, and a file's flag-game values.
//! Design: `docs/superpowers/specs/2026-12-09-game-mode-editor-design.md`.

pub mod draw;

pub use zones::mode_editor::{compat, files};

use crate::bot_editor::EditorKey;
use files::ModeEntry;
use std::path::{Path, PathBuf};

/// What the hangar must do after a key or click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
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
}

/// What a typed name is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Naming {
    NewMode { source: usize },
    Rename,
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
}

pub struct ModeEditor {
    base: PathBuf,
    pub modes: Vec<ModeEntry>,
    /// The chosen mode (`modes.len()` = "+ New mode").
    pub mode: usize,
    pub focus: Focus,
    /// The chosen line of the right side.
    pub right: usize,
    pub page: Page,
    pub status: Option<String>,
}

impl ModeEditor {
    /// `base` is the program folder (modes and crates).
    pub fn new(base: &Path) -> Self {
        crate::freeze_log::event("game mode editor opened");
        ModeEditor {
            base: base.to_owned(),
            modes: files::list(base),
            mode: 0,
            focus: Focus::Modes,
            right: 0,
            page: Page::Main,
            status: None,
        }
    }

    /// The chosen mode, unless "+ New mode" is chosen.
    pub fn current(&self) -> Option<&ModeEntry> {
        self.modes.get(self.mode)
    }

    fn own(&self) -> bool {
        self.current().is_some_and(|m| m.own.is_some())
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
        let [(_, svs), (_, trench), ..] = sets::templates();
        sets::create(&conf, "pub", svs).unwrap();
        sets::create(&conf, "tw", trench).unwrap();
        let ed = ModeEditor::new(&d);
        (d, conf, ed)
    }

    fn choose(ed: &mut ModeEditor, name: &str) {
        ed.mode = ed.modes.iter().position(|m| m.name == name).unwrap();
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
    fn right_side_is_about_the_mode_only() {
        let (_, _, mut ed) = setup("modes-only");
        choose(&mut ed, "Standard VIE flag game");
        assert_eq!(ed.right_rows(), [Right::Name, Right::Details]);
        ed.new_mode(1, "Mine").unwrap();
        assert_eq!(
            ed.right_rows(),
            [Right::Name, Right::Delete, Right::Details]
        );
        assert!(ed
            .lines()
            .iter()
            .all(|l| !l.text.contains("settings files") && !l.text.contains("copy")));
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
