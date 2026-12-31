//! The arena builder's first window, in the hangar (owner, 2026-12-09):
//! choose a game mode, a folder of settings files and a file that fits the
//! mode (incompatible ones show why, and can be copied into a compatible
//! one), a map folder and a map; the inline arena-specific settings question
//! has Yes / No choices. Yes goes into the map. "Open/edit
//! existing .arena pack" lists the packs in `arenas\`. The window grows with
//! the screen, and the mouse wheel scrolls any column (owner: every list in
//! every menu scrolls with the wheel).

use super::maps::{self, MapFolder};
use super::pack::{self, PackEntry};
use super::Start;
use crate::bot_editor::EditorKey;
use crate::mode_editor::compat;
use crate::mode_editor::files::{self as mode_files, ModeEntry};
use crate::ship_editor::conf_doc::ConfDoc;
use crate::ship_editor::sets;
use crate::ui::{self, wrap_text, BitmapFont, TextColour};
use macroquad::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ROW_H: f32 = 14.0;
const TOP: f32 = 28.0;
/// Said when a locked column is clicked.
const LOCKED_NOTE: &str =
    "These are locked in with this game mode: it was built with this settings file and map.";
/// Said for a Base Duel mode saved before modes kept their settings file.
const RESAVE_NOTE: &str = "This mode was saved before modes kept their settings file: overwrite it in the Game mode builder to lock its settings file in.";
const EDIT_WAIT: &str = "Choose a game mode, compatible settings file, and map.";
const OPEN: &str = "[ Open/edit existing .arena pack ]";
/// The columns' shares of the window's width.
const SHARES: [f32; 5] = [0.25, 0.18, 0.28, 0.18, 0.11];
const COLUMN_TITLES: [(&str, &str); 5] = [
    ("Game modes", "Modes"),
    ("Settings folders", "Set folders"),
    ("Settings files", "Set files"),
    ("Map folders", "Map folders"),
    ("Maps", "Maps"),
];
const BUILT_IN: &str = "Built-in";
const PACK_ROWS: usize = 3;
const PREVIEW_HEADING_GAP: f32 = 10.0;
const CURRENT: &str = "[current]";

/// What the hangar must do.
#[derive(Clone, Debug)]
pub enum PickerResult {
    Launch(Box<Start>),
    Close,
    /// Arena files and embedded zone references changed on disk.
    LibraryChanged,
}

/// A settings file the window offers: a `.conf` in a folder of `conf\`, or
/// one of the game's own (folder "Built-in", `file` is `None`).
#[derive(Clone, Debug)]
pub struct SetRef {
    /// Shown name: the file name without `.conf`.
    pub name: String,
    pub folder: String,
    /// Its file name in the pack ("pub.conf", "svs.conf").
    pub file_name: String,
    pub file: Option<PathBuf>,
    pub doc: ConfDoc,
}

/// Which column has the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Modes,
    SetFolders,
    Sets,
    Folders,
    Maps,
    /// The inline Yes / No choices and the open-pack button.
    Buttons,
}

const ORDER: [Column; 6] = [
    Column::Modes,
    Column::SetFolders,
    Column::Sets,
    Column::Folders,
    Column::Maps,
    Column::Buttons,
];

/// What the window shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Main,
    /// Naming a compatible copy of set `set`.
    Name {
        set: usize,
        text: String,
    },
    /// The packs in `arenas\`.
    Packs {
        pick: usize,
    },
}

/// What a click (or Enter) on a line does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Mode(usize),
    SetFolder(usize),
    Set(usize),
    Copy(usize),
    Folder(usize),
    Map(usize),
    OpenPack,
    /// Yes (0) / No (1).
    Choice(usize),
    Pack(usize),
    Current(usize),
    RenamePack,
    RemovePack,
    ConfirmRemove(bool),
    Key(EditorKey),
}

/// A piece of text in the window (window coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub colour: TextColour,
    pub dim: bool,
    pub highlight: Option<f32>,
    pub hit: Option<Hit>,
}

fn line(x: f32, y: f32, text: impl Into<String>, colour: TextColour) -> Line {
    Line {
        x,
        y,
        text: text.into(),
        colour,
        dim: false,
        highlight: None,
        hit: None,
    }
}

fn fit(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// A row of the settings-files column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetRow {
    Heading(&'static str),
    Set(usize),
    /// The reason under an incompatible set.
    Reason(usize),
    Copy(usize),
}

/// A column's row: text, colour, what a click does, chosen, dimmed.
type Item = (String, TextColour, Option<Hit>, bool, bool);

#[derive(Clone, Debug, PartialEq)]
enum PackPrompt {
    Rename(String),
    Remove,
}

struct PackDraft {
    picker: Picker,
    // Index of the saved mode, settings folder, settings file, map folder,
    // and map in its unfiltered folder.
    current: [usize; 5],
}

pub struct Picker {
    base: PathBuf,
    conf: PathBuf,
    pub modes: Vec<ModeEntry>,
    pub sets: Vec<SetRef>,
    pub folders: Vec<MapFolder>,
    pub packs: Vec<PackEntry>,
    /// Picture packs by name (for modes that show pictures).
    pictures: BTreeMap<String, crate::library::PackFiles>,
    pub column: Column,
    /// Chosen mode, settings folder, settings file, map folder, map.
    pub mode: usize,
    pub set_folder: usize,
    pub set: Option<usize>,
    pub folder: usize,
    pub map: Option<usize>,
    /// A Base Duel mode's own settings file (index in `sets`): the one it
    /// was built with, or an opened pack's own; locked in.
    pinned_set: Option<usize>,
    /// The line with the keys in each column (choosable rows only).
    pub cursor: [usize; 6],
    /// Rows scrolled past in each column (and the packs list).
    pub scroll: [usize; 6],
    pub page: Page,
    /// The original pack and a separate editable creation picker.
    preview: Option<Start>,
    draft: Option<Box<PackDraft>>,
    pack_prompt: Option<PackPrompt>,
    pack_list_focus: bool,
    pub status: Option<String>,
    /// The window's size (it grows with the screen).
    size: (f32, f32),
}

/// The built-in settings, then every `.conf` of every folder in `conf`.
pub(crate) fn load_sets(conf: &Path) -> Vec<SetRef> {
    let mut out: Vec<SetRef> = sets::templates()
        .iter()
        .zip([
            ("SVS", "svs.conf"),
            ("Trench Wars", "trench.conf"),
            ("Killer Wasp", "killer-wasp.conf"),
            ("Team versus", "versus.conf"),
        ])
        .map(|((_, text), (name, file_name))| SetRef {
            name: name.to_owned(),
            folder: BUILT_IN.to_owned(),
            file_name: file_name.to_owned(),
            file: None,
            doc: ConfDoc::parse(text),
        })
        .collect();
    for e in sets::list(conf) {
        let dir = conf.join(&e.name);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .map(|f| f.path())
                    .filter(|p| {
                        p.is_file()
                            && p.extension()
                                .is_some_and(|x| x.eq_ignore_ascii_case("conf"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        for file in files {
            let Ok(doc) = sets::read(&file) else { continue };
            let file_name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = file
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(SetRef {
                name,
                folder: e.name.clone(),
                file_name,
                file: Some(file),
                doc,
            });
        }
    }
    out
}

impl Picker {
    /// `base`: the program folder (modes, maps, arenas); `conf`: the sets.
    pub fn new(base: &Path, conf: &Path) -> Picker {
        crate::freeze_log::event("arena builder: first window opened");
        let mut p = Picker {
            base: base.to_owned(),
            conf: conf.to_owned(),
            modes: mode_files::list(base),
            sets: load_sets(conf),
            folders: maps::folders(base),
            packs: pack::list(base),
            pictures: crate::library::Library::load_from(base).0.packs,
            column: Column::Modes,
            mode: 0,
            set_folder: 0,
            set: None,
            folder: 0,
            map: None,
            pinned_set: None,
            cursor: [0; 6],
            scroll: [0; 6],
            page: Page::Main,
            preview: None,
            draft: None,
            pack_prompt: None,
            pack_list_focus: true,
            status: None,
            size: (0.0, 0.0),
        };
        p.fit_screen(1280.0, 720.0);
        p
    }

    /// Size the window for a UI layer `w` x `h`: nearly all of it (owner,
    /// 2026-12-09: much larger, the lists get long).
    pub fn fit_screen(&mut self, w: f32, h: f32) {
        // 75 % of the space each way (owner, 2026-12-09: the full-screen
        // window covered too much), never below 600 x 340.
        let fit = |space: f32, least: f32, all: f32| (space * 0.75).floor().max(least).min(all);
        let size = (fit(w - 16.0, 600.0, w), fit(h - 40.0, 340.0, h));
        if self.size != size {
            self.size = size;
            if self.page == Page::Main {
                self.follow(self.column);
            }
            self.follow_preview();
        }
    }

    #[cfg(test)]
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// Where the column lists end (the buttons follow).
    fn list_bottom(&self) -> f32 {
        if matches!(self.page, Page::Packs { .. }) {
            self.size.1 - 60.0 - (self.pack_question_rows().len().max(1) + 1) as f32 * ROW_H
        } else {
            self.size.1 - 60.0 - (self.question_rows().len() + 2) as f32 * ROW_H
        }
    }

    /// The selected names are shown in the question, without another page.
    fn question_rows(&self) -> Vec<String> {
        let question = if self.ready() {
            let set = &self.sets[self.set.expect("ready settings")];
            let map = self.maps()[self.map.expect("ready map")];
            format!(
                "[ Edit the arena-specific portion of {} settings file with {} game mode, in the {} map? ]",
                set.file_name, self.modes[self.mode].name, map.file
            )
        } else {
            EDIT_WAIT.to_owned()
        };
        wrap_text(&question, self.wide().max(1))
    }

    /// Rows a column shows below its title.
    fn visible_rows(&self) -> usize {
        (((self.list_bottom() - TOP) / ROW_H) as usize)
            .saturating_sub(1)
            .max(1)
    }

    /// Column `col`'s x and the letters that fit in it.
    fn col_geometry(&self, col: usize) -> (f32, usize) {
        let inner = self.size.0 - 16.0;
        let mut widths = SHARES.map(|share| share * inner);
        // Keep room for the saved-map marker on smaller windows.
        let maps_extra = (80.0_f32.min(widths[3]) - widths[4]).max(0.0);
        widths[2] -= maps_extra;
        widths[4] += maps_extra;
        let x = 8.0 + widths[..col].iter().sum::<f32>();
        let w = widths[col];
        (x.floor(), ((w - 8.0) / 8.0).max(4.0) as usize)
    }

    /// A column's left edge.
    #[cfg(test)]
    pub fn column_x(&self, c: Column) -> f32 {
        self.col_geometry(Self::col_index(c).min(4)).0
    }

    /// Letters that fit across the window.
    fn wide(&self) -> usize {
        ((self.size.0 - 16.0) / 8.0) as usize
    }

    fn kind(&self) -> Option<&modes::ModeKind> {
        self.modes.get(self.mode).and_then(|m| m.kind.as_ref())
    }

    /// The settings folders: "Built-in", then the folders of `conf\`.
    pub fn set_folders(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in &self.sets {
            if !out.contains(&s.folder) {
                out.push(s.folder.clone());
            }
        }
        out
    }

    fn in_folder(&self) -> Vec<usize> {
        let folders = self.set_folders();
        let Some(f) = folders.get(self.set_folder) else {
            return Vec::new();
        };
        (0..self.sets.len())
            .filter(|&i| self.sets[i].folder == *f)
            .collect()
    }

    /// Files of the open folder that fit the chosen mode.
    pub fn compatible(&self) -> Vec<usize> {
        let Some(kind) = self.kind() else {
            return Vec::new();
        };
        self.in_folder()
            .into_iter()
            .filter(|&i| compat::problems(kind, &self.sets[i].doc).is_empty())
            .collect()
    }

    /// Files of the open folder that don't, with the reason.
    pub fn incompatible(&self) -> Vec<(usize, String)> {
        let Some(kind) = self.kind() else {
            return Vec::new();
        };
        self.in_folder()
            .into_iter()
            .filter_map(|i| {
                compat::summary(&compat::problems(kind, &self.sets[i].doc)).map(|r| (i, r))
            })
            .collect()
    }

    /// Why set `i` doesn't fit the chosen mode.
    fn misfit(&self, i: usize) -> Option<String> {
        let kind = self.kind()?;
        compat::summary(&compat::problems(kind, &self.sets.get(i)?.doc))
    }

    fn set_rows(&self) -> Vec<SetRow> {
        let mut out = vec![SetRow::Heading("Compatible")];
        out.extend(self.compatible().into_iter().map(SetRow::Set));
        let inc = self.incompatible();
        if !inc.is_empty() {
            out.push(SetRow::Heading("Incompatible"));
        }
        for (i, _) in inc {
            out.extend([SetRow::Set(i), SetRow::Reason(i), SetRow::Copy(i)]);
        }
        out
    }

    /// The open folder's maps; for a Base Duel mode only the map it was
    /// built for (owner, 2026-12-10).
    fn maps(&self) -> Vec<&maps::MapEntry> {
        let all = self
            .folders
            .get(self.folder)
            .map_or(&[][..], |f| f.maps.as_slice());
        match self.built_for() {
            Some(r) => all
                .iter()
                .filter(|m| r.fits_map(&m.file, &m.bytes))
                .collect(),
            None => all.iter().collect(),
        }
    }

    /// What the chosen mode was built for (Base Duel, Killer Wasp).
    fn built_for(&self) -> Option<modes::Built> {
        self.kind()?.built_for()
    }

    /// A Base Duel mode's settings file is locked in: it was recorded with
    /// the mode and is the one chosen (owner, 2026-12-15).
    fn settings_locked(&self) -> bool {
        self.built_for().is_some() && self.pinned_set.is_some() && self.set == self.pinned_set
    }

    /// A Base Duel mode's map (and so its maps folder) is locked in.
    fn map_locked(&self) -> bool {
        self.built_for().is_some() && self.map.is_some()
    }

    /// Whether the chosen game mode locks any columns (a Base Duel mode
    /// brings its own settings file and map; the arena builder only
    /// finishes the arena pack).
    pub fn locked(&self) -> bool {
        self.settings_locked() || self.map_locked()
    }

    /// Choose and show a Base Duel mode's own settings file, maps folder
    /// and map.
    fn lock_in(&mut self) {
        self.pinned_set = None;
        let Some(r) = self.built_for() else {
            return;
        };
        if r.settings_file.is_none() {
            // Saved before modes kept their settings file.
            self.status = Some(RESAVE_NOTE.into());
        }
        if let (Some(folder), Some(file)) = (&r.settings_folder, &r.settings_file) {
            let found = self
                .sets
                .iter()
                .position(|s| s.folder == *folder && s.file_name.eq_ignore_ascii_case(file));
            match found {
                Some(i) => {
                    if let Some(f) = self.set_folders().iter().position(|n| n == folder) {
                        self.set_folder = f;
                        self.cursor[1] = f;
                        self.follow(Column::SetFolders);
                    }
                    self.set = Some(i);
                    self.pinned_set = Some(i);
                    if let Some(c) = self
                        .column_hits(Column::Sets)
                        .iter()
                        .position(|h| *h == Hit::Set(i))
                    {
                        self.cursor[2] = c;
                    }
                    self.follow(Column::Sets);
                }
                None => {
                    self.status = Some(format!(
                    "This mode's settings file {folder}/{file} isn't there any more: choose one."
                ))
                }
            }
        }
        let fits = |f: &MapFolder| f.maps.iter().any(|m| r.fits_map(&m.file, &m.bytes));
        let folder = r
            .map_folder
            .as_ref()
            .and_then(|n| self.folders.iter().position(|f| f.name == *n && fits(f)))
            .or_else(|| self.folders.iter().position(fits));
        if let Some(f) = folder {
            self.folder = f;
            self.cursor[3] = f;
            self.follow(Column::Folders);
            self.map = Some(0);
            self.cursor[4] = 0;
            self.follow(Column::Maps);
        }
        crate::freeze_log::event(format_args!(
            "arena builder: Base Duel locks settings {} and map {}",
            self.settings_locked(),
            self.map_locked()
        ));
    }

    /// For a Base Duel mode whose map isn't in the open folder: where it is.
    fn base_duel_map_note(&self) -> Option<String> {
        let r = self.built_for()?;
        if !self.maps().is_empty() {
            return None;
        }
        let anywhere = self
            .folders
            .iter()
            .any(|f| f.maps.iter().any(|m| r.fits_map(&m.file, &m.bytes)));
        Some(if anywhere {
            format!(
                "This mode was built for {}; it's in another maps folder.",
                r.map
            )
        } else {
            format!(
                "This mode was built for {}; put that map in a maps folder.",
                r.map
            )
        })
    }

    fn col_index(c: Column) -> usize {
        ORDER.iter().position(|x| *x == c).unwrap_or(0)
    }

    /// Column `col`'s rows.
    fn items(&self, col: Column) -> Vec<Item> {
        let red_or = |bad: bool| {
            if bad {
                TextColour::Red
            } else {
                TextColour::Green
            }
        };
        match col {
            Column::Modes => self
                .modes
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    let c = red_or(m.problem.is_some());
                    (m.name.clone(), c, Some(Hit::Mode(i)), i == self.mode, false)
                })
                .collect(),
            Column::SetFolders => self
                .set_folders()
                .into_iter()
                .enumerate()
                .map(|(i, f)| {
                    let c = TextColour::Green;
                    (f, c, Some(Hit::SetFolder(i)), i == self.set_folder, false)
                })
                .collect(),
            Column::Sets => {
                let inc = self.incompatible();
                self.set_rows()
                    .into_iter()
                    .map(|r| match r {
                        SetRow::Heading(h) => (h.to_owned(), TextColour::Pink, None, false, false),
                        SetRow::Set(i) => (
                            format!("  {}", self.sets[i].name),
                            TextColour::Green,
                            Some(Hit::Set(i)),
                            self.set == Some(i),
                            inc.iter().any(|(s, _)| *s == i),
                        ),
                        SetRow::Reason(i) => (
                            format!(
                                "    {}",
                                inc.iter()
                                    .find(|(s, _)| *s == i)
                                    .map_or("", |r| r.1.as_str())
                            ),
                            TextColour::White,
                            None,
                            false,
                            true,
                        ),
                        SetRow::Copy(i) => (
                            "  [Create new compatible copy?]".to_owned(),
                            TextColour::Green,
                            Some(Hit::Copy(i)),
                            false,
                            false,
                        ),
                    })
                    .collect()
            }
            Column::Folders => self
                .folders
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let c = TextColour::Green;
                    (
                        f.name.clone(),
                        c,
                        Some(Hit::Folder(i)),
                        i == self.folder,
                        false,
                    )
                })
                .collect(),
            Column::Maps => self
                .maps()
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    let c = red_or(m.problem.is_some());
                    (
                        m.name.clone(),
                        c,
                        Some(Hit::Map(i)),
                        self.map == Some(i),
                        false,
                    )
                })
                .collect(),
            Column::Buttons => Vec::new(),
        }
    }

    /// The choosable lines of `column`, as hits.
    fn column_hits(&self, column: Column) -> Vec<Hit> {
        match column {
            Column::Buttons if self.ready() => vec![Hit::Choice(0), Hit::Choice(1), Hit::OpenPack],
            Column::Buttons => vec![Hit::OpenPack],
            c => self.items(c).into_iter().filter_map(|it| it.2).collect(),
        }
    }

    /// Keep the key's line of `c` in view.
    fn follow(&mut self, c: Column) {
        if c == Column::Buttons {
            return;
        }
        let at = Self::col_index(c);
        let Some(h) = self.column_hits(c).get(self.cursor[at]).copied() else {
            return;
        };
        let rows = self.column_rows(c);
        let selected = |item: &Item| item.2 == Some(h);
        let Some(first) = rows.iter().position(selected) else {
            return;
        };
        let last = rows.iter().rposition(selected).unwrap_or(first);
        let earliest = (last + 1).saturating_sub(self.visible_rows()).min(first);
        self.scroll[at] = self.scroll[at].clamp(earliest, first);
    }

    fn focus(&mut self, c: Column) {
        self.column = c;
        let n = self.column_hits(c).len();
        let i = Self::col_index(c);
        self.cursor[i] = self.cursor[i].min(n.saturating_sub(1));
        self.follow(c);
    }

    /// A mode, a settings file that fits it, and a map are chosen.
    pub fn ready(&self) -> bool {
        self.set.is_some_and(|s| self.misfit(s).is_none())
            && self
                .map
                .is_some_and(|m| self.maps().get(m).is_some_and(|m| m.problem.is_none()))
    }

    /// Copy the settings while changing only the values that don't fit.
    pub fn copy_compatible(&mut self, set: usize, name: &str) -> Result<(), String> {
        let kind = self.kind().ok_or("This game mode can't be read.")?.clone();
        let source = self.sets.get(set).ok_or("Choose a settings file.")?;
        let (doc, changes) = compat::make_compatible(&kind, &source.doc);
        let source_name = source.name.clone();
        let path = match source.file.as_deref().and_then(Path::parent) {
            Some(folder) => sets::create_file(folder, name, &doc.text())?,
            // Built-in and embedded settings may have no source file on disk.
            None => sets::create(&self.conf, name, &doc.text())?,
        };
        crate::freeze_log::event(format_args!(
            "arena builder: compatible copy {name} of {source_name}: {}",
            if changes.is_empty() {
                "no changes".into()
            } else {
                changes.join(", ")
            }
        ));
        let sets = load_sets(&self.conf);
        let selected = sets
            .iter()
            .position(|s| s.file.as_ref() == Some(&path))
            .ok_or_else(|| format!("Created {}, but couldn't reload it.", path.display()))?;
        self.sets = sets;
        self.set = Some(selected);
        if let Some(f) = self
            .set_folders()
            .iter()
            .position(|f| f == &self.sets[selected].folder)
        {
            self.set_folder = f;
            let folders = Self::col_index(Column::SetFolders);
            let files = Self::col_index(Column::Sets);
            self.cursor[folders] = f;
            self.cursor[files] = self
                .column_hits(Column::Sets)
                .iter()
                .position(|hit| *hit == Hit::Set(selected))
                .unwrap_or(0);
            self.follow(Column::SetFolders);
            self.follow(Column::Sets);
        }
        self.status = Some(if changes.is_empty() {
            format!("Made {name}.")
        } else {
            format!("Made {name}: {}.", changes.join(", "))
        });
        self.focus(Column::Folders);
        Ok(())
    }

    /// What going in starts with.
    fn start(&self) -> Option<Start> {
        let m = self.modes.get(self.mode)?;
        let s = self.sets.get(self.set?)?;
        let folder = self.folders.get(self.folder)?;
        let maps = self.maps();
        let map = *maps.get(self.map?)?;
        let graphics = modes::parse(&m.text).ok().and_then(|md| {
            let g = md.graphics?;
            self.pictures.get(&g).map(|p| (g, p.clone()))
        });
        let mode_name = match &m.own {
            Some(p) => p.file_name().map_or(format!("{}.mode", m.key), |n| {
                n.to_string_lossy().into_owned()
            }),
            None => format!("{}.mode", m.key),
        };
        let mut start = Start {
            number: String::new(),
            assignments: None,
            crowns: false,
            mode_name,
            mode_text: m.text.clone(),
            settings_name: s.file_name.clone(),
            settings_text: s.doc.text(),
            map_name: map.file.clone(),
            map: map.bytes.clone(),
            pack: None,
            graphics,
            from: [
                s.file
                    .as_ref()
                    .map_or(format!("{} (built in)", s.name), |f| {
                        super::told_as(f, &self.base)
                    }),
                format!("{}/{}", folder.name, map.file),
                match &m.own {
                    Some(p) => super::told_as(p, &self.base),
                    None => format!("{} (built in)", m.name),
                },
            ],
            extended: Default::default(),
        };
        crate::extended::fill_from_disk(&self.base, &mut start);
        Some(start)
    }

    /// Source metadata was written on Windows or Unix. Do not rely on the
    /// local OS's path separator to recover the recorded folder.
    fn source_folder(source: &str) -> String {
        if source.ends_with(" (built in)") {
            BUILT_IN.into()
        } else {
            source
                .rsplit(['/', '\\'])
                .nth(1)
                .filter(|s| !s.is_empty())
                .unwrap_or("Pack copy")
                .to_owned()
        }
    }

    fn select_pack(&mut self, pick: usize) {
        self.page = Page::Packs { pick };
        self.preview = None;
        self.draft = None;
        self.pack_prompt = None;
        self.pack_list_focus = true;
        self.status = None;
        if pick < self.scroll[5] {
            self.scroll[5] = pick;
        } else if pick >= self.scroll[5] + PACK_ROWS {
            self.scroll[5] = pick + 1 - PACK_ROWS;
        }
        let Some(e) = self.packs.get(pick) else {
            return;
        };
        let p = match super::start_from_pack(&e.path) {
            Ok(p) => p,
            Err(why) => {
                self.status = Some(format!("{} can't be opened: {why}", e.name));
                return;
            }
        };
        // Use an independent creation picker so leaving this screen does
        // not modify the unfinished new-arena selection in the main menu.
        let mut d = Picker::new(&self.base, &self.conf);
        d.size = self.size;
        let mode_key = Path::new(&p.mode_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&p.mode_name);
        let mode = modes::parse(&p.mode_text).expect("validated pack mode");
        let mi = d
            .modes
            .iter()
            .position(|m| m.key.eq_ignore_ascii_case(mode_key) && m.text == p.mode_text)
            .unwrap_or_else(|| {
                let i = d.modes.len();
                d.modes.push(ModeEntry {
                    key: mode_key.to_owned(),
                    name: mode.name.clone(),
                    text: p.mode_text.clone(),
                    kind: Some(mode.kind.clone()),
                    problem: None,
                    own: None,
                    builtin: false,
                });
                i
            });
        let sf = Self::source_folder(&p.from[0]);
        let doc = ConfDoc::parse(&p.settings_text);
        let si = d
            .sets
            .iter()
            .position(|s| {
                s.folder.eq_ignore_ascii_case(&sf)
                    && s.file_name.eq_ignore_ascii_case(&p.settings_name)
                    && s.doc.text() == doc.text()
            })
            .unwrap_or_else(|| {
                let i = d.sets.len();
                d.sets.push(SetRef {
                    name: Path::new(&p.settings_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&p.settings_name)
                        .to_owned(),
                    folder: sf.clone(),
                    file_name: p.settings_name.clone(),
                    file: None,
                    doc,
                });
                i
            });
        let sfi = d
            .set_folders()
            .iter()
            .position(|f| f == &d.sets[si].folder)
            .expect("settings folder");
        let mf = Self::source_folder(&p.from[1]);
        let mfi = d
            .folders
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(&mf))
            .unwrap_or_else(|| {
                let i = d.folders.len();
                d.folders.push(MapFolder {
                    name: mf,
                    maps: Vec::new(),
                });
                i
            });
        let maps = &mut d.folders[mfi].maps;
        let mai = maps
            .iter()
            .position(|m| m.file.eq_ignore_ascii_case(&p.map_name) && m.bytes == p.map)
            .unwrap_or_else(|| {
                let i = maps.len();
                maps.push(maps::MapEntry {
                    name: Path::new(&p.map_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&p.map_name)
                        .to_owned(),
                    file: p.map_name.clone(),
                    bytes: p.map.clone(),
                    problem: None,
                });
                i
            });
        // An opened pack is edited, not rebuilt: its own game mode is the
        // only one listed (owner, 2026-12-15).
        let own = d.modes.swap_remove(mi);
        d.modes = vec![own];
        let mi = 0;
        d.mode = mi;
        d.set_folder = sfi;
        d.set = Some(si);
        // A Base Duel pack keeps its own settings file and map (owner,
        // 2026-12-15).
        d.pinned_set = d.built_for().is_some().then_some(si);
        d.folder = mfi;
        d.map = d
            .maps()
            .iter()
            .position(|m| std::ptr::eq(*m, &d.folders[mfi].maps[mai]));
        d.column = Column::Buttons;
        d.cursor[5] = 0;
        self.preview = Some(p);
        self.draft = Some(Box::new(PackDraft {
            picker: d,
            current: [mi, sfi, si, mfi, mai],
        }));
        self.follow_preview();
    }

    fn pack_ready(&self) -> bool {
        let Some(d) = &self.draft else {
            return false;
        };
        let p = &d.picker;
        if p.ready() {
            return true;
        }
        // Existing incompatible packs can be opened to repair their arena
        // settings, but don't allow new incompatible combinations.
        p.mode == d.current[0]
            && p.set == Some(d.current[2])
            && p.folder == d.current[3]
            && p.map.is_some_and(|i| {
                p.maps()
                    .get(i)
                    .is_some_and(|m| std::ptr::eq(*m, &p.folders[d.current[3]].maps[d.current[4]]))
            })
    }

    fn pack_question_rows(&self) -> Vec<String> {
        let question = if self.pack_ready() {
            let d = self.draft.as_ref().expect("ready pack");
            let p = &d.picker;
            let set = &p.sets[p.set.expect("ready settings")];
            let map = p.maps()[p.map.expect("ready map")];
            format!(
                "[ Edit the arena-specific portion of {} settings file with {} game mode, in the {} map? ]",
                set.file_name, p.modes[p.mode].name, map.file
            )
        } else {
            EDIT_WAIT.to_owned()
        };
        wrap_text(&question, self.wide().saturating_sub(10).max(1))
    }

    fn pack_items(&self, col: usize) -> Vec<Item> {
        let Some(d) = &self.draft else {
            return Vec::new();
        };
        let p = &d.picker;
        let current = d.current;
        let mut items = p.items(ORDER[col]);
        let saved_hit = match col {
            0 => Some(Hit::Mode(current[0])),
            1 => Some(Hit::SetFolder(current[1])),
            2 => Some(Hit::Set(current[2])),
            3 => Some(Hit::Folder(current[3])),
            4 if p.folder == current[3] => p
                .maps()
                .iter()
                .position(|m| std::ptr::eq(*m, &p.folders[current[3]].maps[current[4]]))
                .map(Hit::Map),
            _ => None,
        };
        // Keep the saved selection visible even when browsing another folder.
        if !items
            .iter()
            .any(|it| saved_hit.is_some() && it.2 == saved_hit)
        {
            let name = match col {
                0 => p.modes[current[0]].name.clone(),
                1 => p.set_folders()[current[1]].clone(),
                2 => p.sets[current[2]].name.clone(),
                3 => p.folders[current[3]].name.clone(),
                4 => p.folders[current[3]].maps[current[4]].name.clone(),
                _ => String::new(),
            };
            items.insert(
                0,
                (
                    name,
                    TextColour::Yellow,
                    Some(Hit::Current(col)),
                    false,
                    false,
                ),
            );
        }
        let mark_current = matches!(ORDER[col], Column::SetFolders | Column::Sets | Column::Maps);
        for item in &mut items {
            let saved =
                (saved_hit.is_some() && item.2 == saved_hit) || item.2 == Some(Hit::Current(col));
            if saved && mark_current {
                item.0 = format!("{} {CURRENT}", item.0.trim());
            }
            if saved {
                item.1 = TextColour::Yellow;
                item.4 = false;
            }
        }
        items
    }

    fn display_rows(&self, col: usize, items: Vec<Item>) -> Vec<Item> {
        let (_, n) = self.col_geometry(col);
        let mut out = Vec::new();
        for (text, colour, hit, selected, dim) in items {
            if text.chars().count() <= n {
                out.push((text, colour, hit, selected, dim));
            } else if matches!(ORDER[col], Column::Sets | Column::Maps) || text.ends_with(CURRENT) {
                let trimmed = text.trim_start_matches(' ');
                let indent = (text.len() - trimmed.len()).min(n - 1);
                let prefix = " ".repeat(indent);
                out.extend(
                    wrap_text(trimmed, n - indent)
                        .into_iter()
                        .map(|line| (format!("{prefix}{line}"), colour, hit, selected, dim)),
                );
            } else {
                out.push((fit(&text, n), colour, hit, selected, dim));
            }
        }
        out
    }

    fn column_rows(&self, column: Column) -> Vec<Item> {
        self.display_rows(Self::col_index(column), self.items(column))
    }

    fn pack_rows(&self, col: usize) -> Vec<Item> {
        self.display_rows(col, self.pack_items(col))
    }

    fn preview_top(&self) -> f32 {
        let pack_list_bottom = TOP + (PACK_ROWS + 1) as f32 * ROW_H;
        (self.size.1 * 0.31).floor().max(pack_list_bottom) + PREVIEW_HEADING_GAP
    }

    fn preview_visible(&self) -> usize {
        (((self.list_bottom() - self.preview_top()) / ROW_H).max(0.0) as usize)
            .saturating_sub(1)
            .max(1)
    }

    fn follow_preview(&mut self) {
        if self.draft.is_none() || !matches!(self.page, Page::Packs { .. }) {
            return;
        }
        let v = self.preview_visible();
        let mut scroll = [0; 5];
        let d = self.draft.as_ref().expect("draft");
        for (col, slot) in scroll.iter_mut().enumerate() {
            let rows = self.pack_rows(col);
            let cursor = if !self.pack_list_focus && d.picker.column == ORDER[col] {
                d.picker
                    .column_hits(ORDER[col])
                    .get(d.picker.cursor[col])
                    .copied()
            } else {
                None
            };
            let chosen = |r: &Item| if cursor.is_some() { r.2 == cursor } else { r.3 };
            if let Some(first) = rows.iter().position(chosen) {
                let last = rows.iter().rposition(chosen).unwrap_or(first);
                *slot = last.saturating_add(1).saturating_sub(v).min(first);
            }
        }
        if let Some(d) = &mut self.draft {
            d.picker.size = self.size;
            d.picker.scroll[..5].copy_from_slice(&scroll);
        }
    }

    fn edited_start(&self) -> Option<Start> {
        let d = self.draft.as_ref()?;
        let original = self.preview.as_ref()?;
        let p = &d.picker;
        let mut start = p.start()?;
        start.pack = original.pack.clone();
        start.number = original.number.clone();
        // The pack's own graphics go with it (owner, 2026-12-16); events a
        // newly chosen mode lacks aren't drawn.
        start.assignments = original.assignments.clone();
        if p.mode == d.current[0] {
            start.mode_name = original.mode_name.clone();
            start.mode_text = original.mode_text.clone();
            start.graphics = original.graphics.clone();
            start.from[2] = original.from[2].clone();
        }
        if p.set == Some(d.current[2]) {
            start.settings_name = original.settings_name.clone();
            start.settings_text = original.settings_text.clone();
            start.from[0] = original.from[0].clone();
        }
        if p.folder == d.current[3]
            && p.map.is_some_and(|i| {
                p.maps()
                    .get(i)
                    .is_some_and(|m| std::ptr::eq(*m, &p.folders[d.current[3]].maps[d.current[4]]))
            })
        {
            start.map_name = original.map_name.clone();
            start.map = original.map.clone();
            start.from[1] = original.from[1].clone();
        }
        // The pack's own pictures win; this PC's folder only fills gaps
        // (a played pack uses its own copies).
        start.extended.extend(original.extended.clone());
        Some(start)
    }

    fn select_current(&mut self, col: usize) {
        let Some(d) = &mut self.draft else { return };
        let p = &mut d.picker;
        let c = d.current;
        match col {
            0 => {
                p.choose(Hit::Mode(c[0]));
            }
            1 => {
                if p.set_folder != c[1] && !p.locked() {
                    p.set = None;
                }
                p.choose(Hit::SetFolder(c[1]));
            }
            2 => {
                if p.set_folder != c[1] && !p.locked() {
                    p.set = None;
                }
                p.choose(Hit::SetFolder(c[1]));
                p.choose(Hit::Set(c[2]));
            }
            3 => {
                p.choose(Hit::Folder(c[3]));
            }
            4 => {
                p.choose(Hit::Folder(c[3]));
                if let Some(i) = p
                    .maps()
                    .iter()
                    .position(|m| std::ptr::eq(*m, &p.folders[c[3]].maps[c[4]]))
                {
                    p.choose(Hit::Map(i));
                }
            }
            _ => {}
        }
    }

    fn rename_selected(&mut self, pick: usize, name: &str) -> Option<PickerResult> {
        let e = self.packs.get(pick)?;
        match super::manage::rename(&self.base, &e.path, name) {
            Ok(()) => {
                self.packs = pack::list(&self.base);
                let i = self
                    .packs
                    .iter()
                    .position(|e| e.name.eq_ignore_ascii_case(name))
                    .unwrap_or(0);
                self.select_pack(i);
                self.status = Some(format!("Renamed arena pack to {name}."));
                Some(PickerResult::LibraryChanged)
            }
            Err(e) => {
                self.status = Some(e);
                None
            }
        }
    }

    fn remove_selected(&mut self, pick: usize) -> Option<PickerResult> {
        let e = self.packs.get(pick)?;
        match super::manage::remove(&self.base, &e.path) {
            Ok(()) => {
                self.packs = pack::list(&self.base);
                self.select_pack(pick.min(self.packs.len().saturating_sub(1)));
                self.status = Some("Arena pack removed from storage and all zone crates.".into());
                Some(PickerResult::LibraryChanged)
            }
            Err(e) => {
                self.status = Some(e);
                self.pack_prompt = None;
                None
            }
        }
    }

    /// Choose `hit` (a click, or Enter on it).
    pub fn choose(&mut self, hit: Hit) -> Option<PickerResult> {
        if let Page::Packs { pick } = self.page {
            if self.pack_prompt.is_some() {
                return match hit {
                    Hit::ConfirmRemove(true) if self.pack_prompt == Some(PackPrompt::Remove) => {
                        self.remove_selected(pick)
                    }
                    Hit::ConfirmRemove(false) => {
                        self.pack_prompt = None;
                        None
                    }
                    Hit::Key(k) => self.handle(k),
                    _ => None,
                };
            }
            match hit {
                Hit::Pack(i) => self.select_pack(i),
                Hit::RenamePack => {
                    if let Some(e) = self.packs.get(pick) {
                        self.pack_prompt = Some(PackPrompt::Rename(e.name.clone()));
                    }
                }
                Hit::RemovePack => self.pack_prompt = Some(PackPrompt::Remove),
                Hit::Choice(0) => {
                    if self.pack_ready() {
                        return self
                            .edited_start()
                            .map(|s| PickerResult::Launch(Box::new(s)));
                    }
                }
                Hit::Choice(1) => {
                    if let Some(d) = &mut self.draft {
                        d.picker.focus(Column::Maps);
                        self.pack_list_focus = false;
                    }
                }
                Hit::Key(k) => return self.handle(k),
                Hit::Current(col) => {
                    self.select_current(col);
                    self.pack_list_focus = false;
                    self.follow_preview();
                }
                Hit::Mode(_)
                | Hit::SetFolder(_)
                | Hit::Set(_)
                | Hit::Copy(_)
                | Hit::Folder(_)
                | Hit::Map(_) => {
                    if let Some(d) = &mut self.draft {
                        // Match creation workflow, but changing the settings
                        // folder must not leave a hidden prior file selected.
                        if let Hit::SetFolder(i) = hit {
                            if i != d.picker.set_folder && !d.picker.locked() {
                                d.picker.set = None;
                            }
                        }
                        d.picker.choose(hit);
                        self.status = d.picker.status.clone();
                        self.pack_list_focus = false;
                        self.follow_preview();
                    }
                }
                _ => {}
            }
            return None;
        }
        self.status = None;
        // A Base Duel mode's own settings file and map can't be changed
        // here (owner, 2026-12-15).
        let locked = match hit {
            Hit::SetFolder(_) | Hit::Set(_) | Hit::Copy(_) => self.settings_locked(),
            Hit::Folder(_) | Hit::Map(_) => self.map_locked(),
            _ => false,
        };
        if locked {
            self.status = Some(LOCKED_NOTE.into());
            return None;
        }
        match hit {
            Hit::Mode(i) => {
                if let Some(m) = self.modes.get(i) {
                    if let Some(p) = &m.problem {
                        self.status = Some(format!("{} can't be read: {p}", m.name));
                        return None;
                    }
                    let name = m.name.clone();
                    if self.mode != i {
                        // The map list may change with the mode.
                        self.map = None;
                    }
                    self.mode = i;
                    self.cursor[0] = i;
                    if self.set.is_some_and(|s| self.misfit(s).is_some()) {
                        self.set = None;
                    }
                    crate::freeze_log::event(format_args!("arena builder: mode {name}"));
                    self.lock_in();
                    if self.locked() && self.ready() {
                        self.focus(Column::Buttons);
                    } else {
                        self.focus(Column::SetFolders);
                    }
                }
            }
            Hit::SetFolder(i) => {
                if i < self.set_folders().len() {
                    self.set_folder = i;
                    self.cursor[1] = i;
                    self.scroll[2] = 0;
                    self.cursor[2] = 0;
                    self.focus(Column::Sets);
                }
            }
            Hit::Set(i) => {
                if let Some(r) = self.misfit(i) {
                    self.status = Some(format!(
                        "{} doesn't fit this game mode: {r}. Make a compatible copy of it.",
                        self.sets[i].name
                    ));
                } else if i < self.sets.len() {
                    self.set = Some(i);
                    crate::freeze_log::event(format_args!(
                        "arena builder: settings {}/{}",
                        self.sets[i].folder, self.sets[i].name
                    ));
                    self.focus(Column::Folders);
                }
            }
            Hit::Copy(i) => {
                self.page = Page::Name {
                    set: i,
                    text: String::new(),
                }
            }
            Hit::Folder(i) => {
                if i < self.folders.len() {
                    if self.folder != i {
                        self.map = None;
                        self.scroll[4] = 0;
                        self.cursor[4] = 0;
                    }
                    self.folder = i;
                    self.cursor[3] = i;
                    self.focus(Column::Maps);
                    self.status = self.base_duel_map_note();
                }
            }
            Hit::Map(i) => {
                if let Some(m) = self.maps().get(i) {
                    if let Some(p) = &m.problem {
                        self.status = Some(format!("{}: {p}", m.name));
                    } else {
                        crate::freeze_log::event(format_args!("arena builder: map {}", m.file));
                        self.map = Some(i);
                        self.cursor[4] = i;
                        self.cursor[5] = 0;
                        self.focus(Column::Buttons);
                    }
                }
            }
            Hit::OpenPack => {
                self.packs = pack::list(&self.base);
                if self.packs.is_empty() {
                    self.status = Some("There are no arena packs in the arenas folder yet.".into());
                } else {
                    self.scroll[5] = 0;
                    self.select_pack(0);
                }
            }
            Hit::Choice(0) if self.page == Page::Main && self.ready() => {
                if let Some(s) = self.start() {
                    return Some(PickerResult::Launch(Box::new(s)));
                }
            }
            Hit::Choice(1) if self.page == Page::Main => self.focus(Column::Maps),
            Hit::Choice(_) => {}
            Hit::Pack(_)
            | Hit::Current(_)
            | Hit::RenamePack
            | Hit::RemovePack
            | Hit::ConfirmRemove(_) => {}
            Hit::Key(k) => return self.handle(k),
        }
        None
    }

    /// One key.
    pub fn handle(&mut self, key: EditorKey) -> Option<PickerResult> {
        match self.page.clone() {
            Page::Main => {}
            Page::Name { set, text } => {
                match key {
                    EditorKey::Enter => {
                        self.status = None;
                        match self.copy_compatible(set, &text) {
                            Ok(()) => self.page = Page::Main,
                            Err(e) => self.status = Some(e),
                        }
                    }
                    EditorKey::Back => self.page = Page::Main,
                    _ => {}
                }
                return None;
            }
            Page::Packs { pick } => {
                if let Some(prompt) = self.pack_prompt.clone() {
                    return match (prompt, key) {
                        (_, EditorKey::Back) | (PackPrompt::Remove, EditorKey::Enter) => {
                            self.pack_prompt = None;
                            None
                        }
                        (PackPrompt::Rename(name), EditorKey::Enter) => {
                            self.rename_selected(pick, &name)
                        }
                        _ => None,
                    };
                }
                if let Some(d) = &mut self.draft {
                    if matches!(d.picker.page, Page::Name { .. }) {
                        let saved = d.picker.sets[d.current[2]].clone();
                        d.picker.handle(key);
                        if d.picker.page == Page::Main {
                            // Compatible-copy creation reloads the master settings.
                            let i = d
                                .picker
                                .sets
                                .iter()
                                .position(|s| {
                                    s.folder == saved.folder
                                        && s.file_name == saved.file_name
                                        && s.doc.text() == saved.doc.text()
                                })
                                .unwrap_or_else(|| {
                                    let i = d.picker.sets.len();
                                    d.picker.sets.push(saved);
                                    i
                                });
                            d.current[2] = i;
                            d.current[1] = d
                                .picker
                                .set_folders()
                                .iter()
                                .position(|f| f == &d.picker.sets[i].folder)
                                .unwrap_or(0);
                            self.status = d.picker.status.clone();
                            self.follow_preview();
                        }
                        return None;
                    }
                }
                if key == EditorKey::Back {
                    self.preview = None;
                    self.draft = None;
                    self.page = Page::Main;
                    self.status = None;
                    return None;
                }
                if self.pack_list_focus {
                    match key {
                        EditorKey::Up => self.select_pack(pick.saturating_sub(1)),
                        EditorKey::Down => {
                            self.select_pack((pick + 1).min(self.packs.len().saturating_sub(1)))
                        }
                        EditorKey::Tab | EditorKey::Right => {
                            self.pack_list_focus = false;
                            if let Some(d) = &mut self.draft {
                                d.picker.focus(Column::Modes);
                            }
                        }
                        EditorKey::Enter => return self.choose(Hit::Choice(0)),
                        _ => {}
                    }
                } else if let Some(d) = &mut self.draft {
                    if d.picker.column == Column::Buttons && key == EditorKey::Enter {
                        let yes = d.picker.cursor[5] == 0;
                        return self.choose(Hit::Choice(usize::from(!yes)));
                    }
                    if d.picker.column == Column::Buttons
                        && matches!(key, EditorKey::Left | EditorKey::Right)
                    {
                        d.picker.cursor[5] = 1 - d.picker.cursor[5].min(1);
                    } else {
                        let previous_folder = d.picker.set_folder;
                        d.picker.handle(key);
                        if d.picker.set_folder != previous_folder {
                            d.picker.set = None;
                        }
                    }
                    self.status = d.picker.status.clone();
                    self.follow_preview();
                }
                return None;
            }
        }
        self.status = None;
        let at = Self::col_index(self.column);
        let n = self.column_hits(self.column).len();
        match key {
            EditorKey::Up => {
                self.cursor[at] = self.cursor[at].saturating_sub(1);
                self.follow(self.column);
            }
            EditorKey::Down => {
                self.cursor[at] = (self.cursor[at] + 1).min(n.saturating_sub(1));
                self.follow(self.column);
            }
            EditorKey::Left | EditorKey::Right
                if self.column == Column::Buttons && self.ready() =>
            {
                self.cursor[at] = if key == EditorKey::Right {
                    (self.cursor[at] + 1) % n
                } else {
                    (self.cursor[at] + n - 1) % n
                };
            }
            EditorKey::Tab | EditorKey::Right => self.focus(ORDER[(at + 1) % ORDER.len()]),
            EditorKey::Left => self.focus(ORDER[(at + ORDER.len() - 1) % ORDER.len()]),
            EditorKey::Enter => {
                if let Some(h) = self.column_hits(self.column).get(self.cursor[at]).copied() {
                    return self.choose(h);
                }
            }
            EditorKey::Back => {
                if self.column == Column::Modes {
                    return Some(PickerResult::Close);
                }
                self.focus(ORDER[at - 1]);
            }
            _ => {}
        }
        None
    }

    /// The mouse wheel at window point `(x, y)`: scroll the list under it
    /// by `rows` (down when positive).
    pub fn wheel_local(&mut self, x: f32, y: f32, rows: i32) {
        let v = self.visible_rows();
        let (slot, total) = match &self.page {
            Page::Packs { .. } => {
                if self.pack_prompt.is_some() {
                    return;
                }
                if y < self.preview_top() {
                    let max = self.packs.len().saturating_sub(PACK_ROWS) as i64;
                    self.scroll[5] = (self.scroll[5] as i64 + rows as i64).clamp(0, max) as usize;
                } else if let Some(col) = (0..5).rev().find(|&c| x >= self.col_geometry(c).0) {
                    let max =
                        self.pack_rows(col)
                            .len()
                            .saturating_sub(self.preview_visible()) as i64;
                    if let Some(d) = &mut self.draft {
                        d.picker.scroll[col] =
                            (d.picker.scroll[col] as i64 + rows as i64).clamp(0, max) as usize;
                    }
                }
                return;
            }
            Page::Main => {
                let Some(col) = (0..5).rev().find(|&c| x >= self.col_geometry(c).0) else {
                    return;
                };
                (col, self.column_rows(ORDER[col]).len())
            }
            _ => return,
        };
        let max = total.saturating_sub(v) as i64;
        self.scroll[slot] = (self.scroll[slot] as i64 + rows as i64).clamp(0, max) as usize;
    }

    /// The mouse wheel at UI point `(x, y)`.
    pub fn wheel(&mut self, x: f32, y: f32, rows: i32) {
        let (ox, oy) = self.origin();
        self.wheel_local(x - ox, y - oy, rows);
    }

    /// Developer option `SSR_ARENA_BUILDER=<mode key>,<folder>/<settings>,<folder>/<map>`
    /// (screenshots): what choosing those and Yes would start.
    pub fn dev_start(&mut self, spec: &str) -> Result<Start, String> {
        let parts: Vec<&str> = spec.split(',').map(str::trim).collect();
        let [mode, set, map] = parts[..] else {
            return Err("expected <mode>,<folder>/<settings>,<folder>/<map>".into());
        };
        let (set_folder, set) = set.split_once('/').ok_or("expected <folder>/<settings>")?;
        let (folder, map) = map.split_once('/').ok_or("expected <folder>/<map>")?;
        let i = self
            .modes
            .iter()
            .position(|m| m.key.eq_ignore_ascii_case(mode))
            .ok_or(format!("no mode {mode}"))?;
        self.choose(Hit::Mode(i));
        let i = self
            .set_folders()
            .iter()
            .position(|f| f.eq_ignore_ascii_case(set_folder))
            .ok_or(format!("no settings folder {set_folder}"))?;
        self.choose(Hit::SetFolder(i));
        let i = self
            .sets
            .iter()
            .position(|s| {
                s.folder.eq_ignore_ascii_case(set_folder) && s.name.eq_ignore_ascii_case(set)
            })
            .ok_or(format!("no settings {set}"))?;
        self.choose(Hit::Set(i));
        let i = self
            .folders
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(folder))
            .ok_or(format!("no map folder {folder}"))?;
        self.choose(Hit::Folder(i));
        let i = self
            .maps()
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(map))
            .ok_or(format!("no map {map}"))?;
        self.choose(Hit::Map(i));
        if !self.ready() {
            return Err(self.status.clone().unwrap_or_else(|| "not ready".into()));
        }
        self.start().ok_or_else(|| "not ready".into())
    }

    pub fn type_char(&mut self, c: char) {
        if let Some(PackPrompt::Rename(name)) = &mut self.pack_prompt {
            if !c.is_control() && name.chars().count() < 40 {
                name.push(c);
            }
            return;
        }
        if let Some(d) = &mut self.draft {
            d.picker.type_char(c);
            return;
        }
        if let Page::Name { text, .. } = &mut self.page {
            if !c.is_control() && text.chars().count() < 40 {
                text.push(c);
            }
        }
    }

    pub fn backspace(&mut self) {
        if let Some(PackPrompt::Rename(name)) = &mut self.pack_prompt {
            name.pop();
            return;
        }
        if let Some(d) = &mut self.draft {
            d.picker.backspace();
            return;
        }
        if let Page::Name { text, .. } = &mut self.page {
            text.pop();
        }
    }

    pub fn help_line(&self) -> String {
        match &self.page {
            Page::Name { .. } => "Type the new file's name, then Enter. Esc cancels.".into(),
            Page::Packs { .. } => {
                "[current] marks the saved settings folder, settings file, and map. Choose replacements or keep the current items. Yes opens the arena. Save the pack to keep changes.".into()
            }
            Page::Main => match self.column {
                Column::Modes => {
                    "Choose a game mode: Up/Down, Enter. The mouse wheel scrolls any list. Esc: back to the hangar."
                }
                Column::SetFolders => "Choose a folder of settings files (the folders in conf).",
                Column::Sets => {
                    "Choose a settings file that fits the mode, or make a compatible copy."
                }
                Column::Folders => "Choose a map folder (add your own in the maps folder).",
                Column::Maps => "Choose a map.",
                Column::Buttons => "Click Yes to edit, or No to change your selections. Enter chooses.",
            }
            .into(),
        }
    }

    fn column_title(col: usize, width: usize) -> String {
        let (full, short) = COLUMN_TITLES[col];
        fit(if full.len() <= width { full } else { short }, width)
    }

    /// Column `col`'s title and rows, scrolled.
    fn column_lines(&self, col: usize, scroll: usize) -> Vec<Line> {
        let (x, n) = self.col_geometry(col);
        let rows = self.column_rows(ORDER[col]);
        let w = n as f32 * 8.0 + 4.0;
        let mut out = vec![line(
            x,
            TOP,
            Self::column_title(col, n),
            TextColour::Crimson,
        )];
        let cursor = (self.page == Page::Main && Self::col_index(self.column) == col)
            .then(|| self.column_hits(self.column).get(self.cursor[col]).copied())
            .flatten();
        let v = self.visible_rows();
        let skip = scroll.min(rows.len().saturating_sub(v));
        for (i, (text, colour, hit, chosen, dim)) in rows.into_iter().enumerate().skip(skip).take(v)
        {
            let on = cursor.is_some() && hit == cursor;
            out.push(Line {
                highlight: (on || chosen).then_some(w),
                hit,
                dim,
                colour: if on {
                    TextColour::Yellow
                } else if chosen {
                    TextColour::White
                } else {
                    colour
                },
                ..line(x, TOP + (i - skip + 1) as f32 * ROW_H, text, colour)
            });
        }
        out
    }

    /// Every piece of text in the window and what a click on it does.
    pub fn lines(&self) -> Vec<Line> {
        self.lines_with(false)
    }

    fn lines_with(&self, cursor_on: bool) -> Vec<Line> {
        if let Some(prompt) = &self.pack_prompt {
            let mut v = Vec::new();
            match prompt {
                PackPrompt::Rename(name) => {
                    v.push(line(8.0, TOP, "Rename arena pack:", TextColour::Crimson));
                    v.push(line(
                        8.0,
                        TOP + 2.0 * ROW_H,
                        format!("{name}{}", if cursor_on { "_" } else { "" }),
                        TextColour::Yellow,
                    ));
                    for (x, label, key) in [
                        (8.0, "[ Save ]", EditorKey::Enter),
                        (88.0, "[ Cancel ]", EditorKey::Back),
                    ] {
                        v.push(Line {
                            hit: Some(Hit::Key(key)),
                            ..line(x, TOP + 4.0 * ROW_H, label, TextColour::Green)
                        });
                    }
                }
                PackPrompt::Remove => {
                    let question = "Do you really want to delete this arena pack and remove it from all Zone crates that currently use it?";
                    let rows = wrap_text(question, self.wide());
                    for (i, row) in rows.iter().enumerate() {
                        v.push(line(8.0, TOP + i as f32 * ROW_H, row, TextColour::White));
                    }
                    for (x, label, yes) in [(8.0, "[ Yes ]", true), (88.0, "[ No ]", false)] {
                        v.push(Line {
                            hit: Some(Hit::ConfirmRemove(yes)),
                            ..line(
                                x,
                                TOP + (rows.len() + 1) as f32 * ROW_H,
                                label,
                                if yes {
                                    TextColour::Red
                                } else {
                                    TextColour::Yellow
                                },
                            )
                        });
                    }
                }
            }
            return v;
        }
        if let Some(d) = &self.draft {
            if matches!(d.picker.page, Page::Name { .. }) {
                return d.picker.lines_with(cursor_on);
            }
        }
        let wide = self.wide();
        let bottom = self.list_bottom();
        match &self.page {
            Page::Name { set, text } => {
                let name = self.sets.get(*set).map_or("", |s| s.name.as_str());
                let mut v: Vec<Line> =
                    wrap_text(&format!("Name of the new compatible copy of {name}:"), wide)
                        .into_iter()
                        .enumerate()
                        .map(|(i, l)| line(8.0, TOP + i as f32 * ROW_H, l, TextColour::Crimson))
                        .collect();
                let input_y = TOP + (v.len() + 1).max(3) as f32 * ROW_H;
                let buttons_y = input_y + 2.0 * ROW_H;
                let cursor = if cursor_on { "_" } else { " " };
                v.push(line(
                    8.0,
                    input_y,
                    format!("{text}{cursor}"),
                    TextColour::Yellow,
                ));
                v.push(Line {
                    hit: Some(Hit::Key(EditorKey::Enter)),
                    ..line(8.0, buttons_y, "[ Save ]", TextColour::Green)
                });
                v.push(Line {
                    hit: Some(Hit::Key(EditorKey::Back)),
                    ..line(88.0, buttons_y, "[ Cancel ]", TextColour::Green)
                });
                v
            }
            Page::Packs { pick } => {
                let mut v = vec![line(
                    8.0,
                    TOP,
                    "Arena packs (select to edit)",
                    TextColour::Crimson,
                )];
                let skip = self.scroll[5].min(self.packs.len().saturating_sub(PACK_ROWS));
                for (i, e) in self.packs.iter().enumerate().skip(skip).take(PACK_ROWS) {
                    let selected = i == *pick;
                    v.push(Line {
                        hit: Some(Hit::Pack(i)),
                        highlight: selected.then_some(
                            e.name.chars().count().min(wide.saturating_sub(24)) as f32 * 8.0,
                        ),
                        ..line(
                            8.0,
                            TOP + (i - skip + 1) as f32 * ROW_H,
                            fit(&e.name, wide.saturating_sub(24)),
                            if selected {
                                TextColour::Yellow
                            } else if e.problem.is_some() {
                                TextColour::Red
                            } else {
                                TextColour::Green
                            },
                        )
                    });
                    if selected {
                        let x = 8.0
                            + (e.name.chars().count().min(wide.saturating_sub(24)) + 2) as f32
                                * 8.0;
                        let y = TOP + (i - skip + 1) as f32 * ROW_H;
                        v.push(Line {
                            hit: Some(Hit::RenamePack),
                            ..line(x, y, "[ Rename ]", TextColour::Green)
                        });
                        v.push(Line {
                            hit: Some(Hit::RemovePack),
                            ..line(x + 88.0, y, "[ Remove ]", TextColour::Red)
                        });
                    }
                }
                if let Some(d) = &self.draft {
                    let preview_top = self.preview_top();
                    let visible = self.preview_visible();
                    for (col, &column) in ORDER.iter().take(SHARES.len()).enumerate() {
                        let (x, n) = self.col_geometry(col);
                        v.push(line(
                            x,
                            preview_top,
                            Self::column_title(col, n),
                            TextColour::Crimson,
                        ));
                        let cursor = if !self.pack_list_focus && d.picker.column == column {
                            d.picker
                                .column_hits(column)
                                .get(d.picker.cursor[col])
                                .copied()
                        } else {
                            None
                        };
                        let rows = self.pack_rows(col);
                        let skip = d.picker.scroll[col].min(rows.len().saturating_sub(visible));
                        for (i, (text, colour, hit, chosen, dim)) in
                            rows.into_iter().enumerate().skip(skip).take(visible)
                        {
                            v.push(Line {
                                highlight: (chosen || cursor.is_some_and(|h| Some(h) == hit))
                                    .then_some(n as f32 * 8.0 + 4.0),
                                hit,
                                dim,
                                ..line(
                                    x,
                                    preview_top + (i - skip + 1) as f32 * ROW_H,
                                    text,
                                    if cursor.is_some_and(|h| Some(h) == hit) {
                                        TextColour::Yellow
                                    } else if chosen && colour != TextColour::Yellow {
                                        TextColour::White
                                    } else {
                                        colour
                                    },
                                )
                            });
                        }
                    }
                }
                v.push(Line {
                    hit: Some(Hit::Key(EditorKey::Back)),
                    ..line(8.0, bottom, "[ Back ]", TextColour::Green)
                });
                if let Some(d) = &self.draft {
                    let qx = 88.0;
                    let question_width = wide.saturating_sub(10).max(1);
                    let question = self.pack_question_rows();
                    for (i, q) in question.iter().enumerate() {
                        v.push(line(qx, bottom + i as f32 * ROW_H, q, TextColour::White));
                    }
                    let last = question.last().map_or(0, |q| q.chars().count());
                    let (x, y) = if last + 18 <= question_width {
                        (
                            qx + (last + 2) as f32 * 8.0,
                            bottom + (question.len() - 1) as f32 * ROW_H,
                        )
                    } else {
                        (qx, bottom + question.len() as f32 * ROW_H)
                    };
                    for (i, label) in ["[ Yes ]", "[ No ]"].into_iter().enumerate() {
                        let selected = d.picker.cursor[5] == i;
                        v.push(Line {
                            hit: self.pack_ready().then_some(Hit::Choice(i)),
                            highlight: (selected && self.pack_ready())
                                .then_some(label.len() as f32 * 8.0),
                            ..line(
                                x + i as f32 * 72.0,
                                y,
                                label,
                                if selected {
                                    TextColour::Yellow
                                } else {
                                    TextColour::Green
                                },
                            )
                        });
                    }
                }
                v
            }
            Page::Main => {
                let mut v = Vec::new();
                for col in 0..SHARES.len() {
                    v.extend(self.column_lines(col, self.scroll[col]));
                }
                let on = |h: Hit| {
                    self.column == Column::Buttons
                        && self.column_hits(Column::Buttons).get(self.cursor[5]) == Some(&h)
                };
                let ready = self.ready();
                let question = self.question_rows();
                for (i, label) in question.iter().enumerate() {
                    v.push(line(
                        8.0,
                        bottom + i as f32 * ROW_H,
                        label,
                        TextColour::White,
                    ));
                }
                let mut choices_y = bottom + question.len() as f32 * ROW_H;
                let mut choices_x = 8.0;
                if ready {
                    let last_len = question.last().map_or(0, |s| s.chars().count());
                    if last_len + 18 <= wide {
                        choices_x += (last_len + 2) as f32 * 8.0;
                        choices_y -= ROW_H;
                    }
                    for (i, (label, x)) in [("[ Yes ]", choices_x), ("[ No ]", choices_x + 72.0)]
                        .into_iter()
                        .enumerate()
                    {
                        let hit = Hit::Choice(i);
                        let selected = on(hit);
                        v.push(Line {
                            highlight: selected.then_some(label.len() as f32 * 8.0),
                            hit: Some(hit),
                            ..line(
                                x,
                                choices_y,
                                label,
                                if selected {
                                    TextColour::Yellow
                                } else {
                                    TextColour::Green
                                },
                            )
                        });
                    }
                }
                v.push(Line {
                    highlight: on(Hit::OpenPack).then_some(OPEN.len() as f32 * 8.0),
                    hit: Some(Hit::OpenPack),
                    ..line(
                        8.0,
                        choices_y + ROW_H,
                        OPEN,
                        if on(Hit::OpenPack) {
                            TextColour::Yellow
                        } else {
                            TextColour::Green
                        },
                    )
                });
                v
            }
        }
    }

    /// What is at window point `(x, y)`.
    pub fn hit_local(&self, x: f32, y: f32) -> Option<Hit> {
        self.lines().into_iter().find_map(|l| {
            let w = l
                .highlight
                .unwrap_or(l.text.chars().count() as f32 * 8.0)
                .max(8.0);
            let inside = (l.x..l.x + w).contains(&x) && (l.y - 1.0..l.y + ROW_H - 1.0).contains(&y);
            inside.then_some(l.hit).flatten()
        })
    }

    fn origin(&self) -> (f32, f32) {
        (
            ((crate::view::ui_w() - self.size.0) / 2.0).floor().max(0.0),
            ((crate::view::ui_h() - self.size.1) / 2.0).floor().max(0.0),
        )
    }

    /// What is at UI point `(x, y)`.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (ox, oy) = self.origin();
        self.hit_local(x - ox, y - oy)
    }

    /// Draw the window in the middle of the screen (UI coordinates), sized
    /// for the screen.
    pub fn draw(&mut self, font: &BitmapFont) {
        self.fit_screen(crate::view::ui_w(), crate::view::ui_h());
        let (w, h) = self.size;
        let (ox, oy) = self.origin();
        let fill =
            |x: f32, y: f32, fw: f32, fh: f32, c: Color| draw_rectangle(ox + x, oy + y, fw, fh, c);
        let line_c = Color::from_rgba(132, 132, 132, 255);
        let hl = Color::from_rgba(24, 57, 16, 255);
        fill(3.0, 3.0, w, h, BLACK);
        ui::tube_frame(Rect::new(ox, oy, w, h), Color::from_rgba(10, 25, 10, 255));
        let title = "-= Engineering: Arena Builder =-";
        font.draw(
            title,
            ox + ((w - title.len() as f32 * 8.0) / 2.0).floor(),
            oy + 7.0,
            TextColour::Green,
        );
        fill(3.0, 21.0, w - 6.0, 1.0, line_c);
        fill(3.0, h - 60.0, w - 6.0, 1.0, line_c);
        let divider_top = match &self.page {
            Page::Main => Some(22.0),
            Page::Packs { .. }
                if self.pack_prompt.is_none()
                    && self
                        .draft
                        .as_ref()
                        .is_some_and(|d| d.picker.page == Page::Main) =>
            {
                let rule_y = self.preview_top() - PREVIEW_HEADING_GAP;
                fill(3.0, rule_y, w - 6.0, 1.0, line_c);
                Some(rule_y + 1.0)
            }
            _ => None,
        };
        if let Some(top) = divider_top {
            let height = self.list_bottom() - top - 1.0;
            if height > 0.0 {
                for col in 1..SHARES.len() {
                    let (x, _) = self.col_geometry(col);
                    fill(x - 5.0, top, 1.0, height, line_c);
                }
            }
        }
        let blink = crate::ui::cursor_on();
        for l in self.lines_with(blink) {
            if let Some(hw) = l.highlight {
                fill(l.x - 2.0, l.y - 1.0, hw, ROW_H, hl);
            }
            let alpha = if l.dim { 0.45 } else { 1.0 };
            font.draw_faded(&l.text, ox + l.x, oy + l.y, l.colour, alpha);
        }
        let (bottom, colour) = match &self.status {
            Some(s) => (s.clone(), TextColour::Yellow),
            None => (self.help_line(), TextColour::Green),
        };
        for (i, l) in wrap_text(&bottom, self.wide()).iter().take(3).enumerate() {
            font.draw(l, ox + 8.0, oy + h - 53.0 + i as f32 * ROW_H, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot_editor::EditorKey;
    use crate::ship_editor::sets;
    use std::path::PathBuf;

    /// A program folder: `conf\pub\pub.conf` (SVS), `conf\tw\tw.conf`
    /// (Trench Wars) and `conf\tw\tw-vie.conf` (SVS), `maps\jav\a.lvl`.
    fn setup(name: &str) -> (PathBuf, PathBuf, Picker) {
        let d = std::env::temp_dir().join(format!("ssr-abp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let conf = d.join("conf");
        std::fs::create_dir_all(&conf).unwrap();
        let [(_, svs), (_, trench), ..] = sets::templates();
        sets::create(&conf, "pub", svs).unwrap();
        sets::create(&conf, "tw", trench).unwrap();
        std::fs::write(conf.join("tw").join("tw-vie.conf"), svs).unwrap();
        std::fs::create_dir_all(d.join("maps/jav")).unwrap();
        std::fs::write(
            d.join("maps/jav/a.lvl"),
            include_bytes!("../../../../assets/maps/trench.lvl"),
        )
        .unwrap();
        let p = Picker::new(&d, &conf);
        (d, conf, p)
    }

    fn names(p: &Picker, list: &[usize]) -> Vec<String> {
        list.iter().map(|&i| p.sets[i].name.clone()).collect()
    }

    fn choose_mode(p: &mut Picker, name: &str) {
        let i = p.modes.iter().position(|m| m.name == name).unwrap();
        p.choose(Hit::Mode(i));
    }

    fn open_folder(p: &mut Picker, folder: &str) {
        let i = p.set_folders().iter().position(|f| f == folder).unwrap();
        p.choose(Hit::SetFolder(i));
    }

    fn set(p: &Picker, folder: &str, name: &str) -> usize {
        p.sets
            .iter()
            .position(|s| s.folder == folder && s.name == name)
            .unwrap()
    }

    #[test]
    fn every_conf_in_a_folder_is_listed() {
        let (_, _, mut p) = setup("folders");
        assert_eq!(p.set_folders(), ["Built-in", "pub", "tw"]);
        open_folder(&mut p, "tw");
        let mut all = names(&p, &p.compatible());
        all.extend(
            p.incompatible()
                .into_iter()
                .map(|(i, _)| p.sets[i].name.clone()),
        );
        all.sort();
        assert_eq!(all, ["tw", "tw-vie"]);
    }

    #[test]
    fn killer_wasp_brings_its_map_and_settings_into_a_pack() {
        let (d, conf, _) = setup("wasp");
        let map = include_bytes!("../../../../assets/maps/killer-wasp.lvl");
        let rules = modes::wasp::rules::WaspRules {
            map: "killer-wasp.lvl".into(),
            map_size: map.len() as u64,
            map_check: modes::baseduel::crc32(map),
            map_folder: Some(BUILT_IN.into()),
            settings_folder: Some(BUILT_IN.into()),
            settings_file: Some("killer-wasp.conf".into()),
            ..Default::default()
        };
        let text = modes::wasp::rules::mode_text("Wasps", &rules);
        crate::mode_editor::files::create(&d, &text, "Wasps").unwrap();
        let mut p = Picker::new(&d, &conf);
        choose_mode(&mut p, "Wasps");
        assert!(p.locked() && p.ready(), "{:?}", p.status);
        assert_eq!(p.maps()[p.map.unwrap()].file, "killer-wasp.lvl");
        assert_eq!(p.sets[p.set.unwrap()].file_name, "killer-wasp.conf");
    }

    #[test]
    fn sets_split_by_the_chosen_mode() {
        let (_, _, mut p) = setup("split");
        choose_mode(&mut p, "Standard VIE flag game");
        open_folder(&mut p, "Built-in");
        assert_eq!(names(&p, &p.compatible()), ["SVS"]);
        let inc: Vec<(String, String)> = p
            .incompatible()
            .into_iter()
            .map(|(i, r)| (p.sets[i].name.clone(), r))
            .collect();
        assert_eq!(
            inc,
            [
                (
                    "Trench Wars".to_owned(),
                    "FlagMode is 2, needs 0 (+2 more)".to_owned()
                ),
                (
                    "Killer Wasp".to_owned(),
                    "MaxFlags is 0, needs 1 or more (+1 more)".to_owned()
                ),
                (
                    "Team versus".to_owned(),
                    "MaxFlags is 0, needs 1 or more".to_owned()
                )
            ]
        );
        open_folder(&mut p, "tw");
        assert_eq!(names(&p, &p.compatible()), ["tw-vie"]);
    }

    #[test]
    fn choosing_everything_lights_the_button() {
        let (_, _, mut p) = setup("all");
        assert!(!p.ready());
        choose_mode(&mut p, "VIE turf");
        open_folder(&mut p, "tw");
        p.choose(Hit::Set(set(&p, "tw", "tw")));
        let jav = p.folders.iter().position(|f| f.name == "jav").unwrap();
        p.choose(Hit::Folder(jav));
        assert!(!p.ready());
        p.choose(Hit::Map(0));
        assert!(p.ready());
        assert_eq!(p.page, Page::Main);
        let lines = p.lines();
        let question = p.question_rows().join(" ");
        assert!(question.contains("Edit the arena-specific portion of tw.conf settings file"));
        assert!(question.contains("VIE turf game mode, in the a.lvl map?"));
        let yes = lines
            .iter()
            .find(|l| l.hit == Some(Hit::Choice(0)))
            .unwrap();
        assert_eq!(yes.colour, TextColour::Yellow);
        assert_eq!(p.hit_local(yes.x + 2.0, yes.y + 2.0), Some(Hit::Choice(0)));
        assert!(p.choose(Hit::Choice(1)).is_none());
        assert_eq!(p.page, Page::Main);
        assert!(p.ready());
        p.choose(Hit::Map(0));
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Choice(0)) else {
            panic!("Yes launches")
        };
        assert_eq!(s.mode_name, "vie-turf.mode");
        assert_eq!(s.settings_name, "tw.conf");
        assert!(s.settings_text.contains("FlagMode=2"));
        assert_eq!(s.map_name, "a.lvl");
        assert!(s.pack.is_none());
        assert_eq!(s.from[1], "jav/a.lvl");
    }

    #[test]
    fn trench_turf_brings_its_pictures() {
        let (_, _, mut p) = setup("pics");
        choose_mode(&mut p, "Trench Wars turf");
        open_folder(&mut p, "Built-in");
        p.choose(Hit::Set(set(&p, "Built-in", "Trench Wars")));
        p.choose(Hit::Folder(0));
        p.choose(Hit::Map(1));
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Choice(0)) else {
            panic!()
        };
        assert_eq!(s.graphics.as_ref().map(|g| g.0.as_str()), Some("trench"));
        assert_eq!(
            (s.settings_name.as_str(), s.map_name.as_str()),
            ("trench.conf", "trench.lvl")
        );
    }

    /// A Base Duel mode built for `bdeg.lvl` in `library/modes`, and that
    /// map plus another in `maps/bd`.
    fn base_duel_setup(name: &str) -> (PathBuf, Picker) {
        let (d, conf, _) = setup(&format!("bd-{name}"));
        let bdeg = include_bytes!("../../../../testdata/bdeg/bdeg.lvl");
        let scan = modes::bdscan::scan(&sim::map::TileMap::from_lvl(bdeg).unwrap());
        let rules = modes::baseduel::BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: bdeg.len() as u64,
            map_check: modes::baseduel::crc32(bdeg),
            bases: scan.bases.clone(),
            ..Default::default()
        };
        // A second mode saved with its settings file and maps folder
        // locked in (owner, 2026-12-15).
        let locked = modes::baseduel::BaseDuelRules {
            map_folder: Some("bd".into()),
            settings_folder: Some("tw".into()),
            settings_file: Some("tw-vie.conf".into()),
            ..rules.clone()
        };
        std::fs::create_dir_all(d.join("library/modes")).unwrap();
        std::fs::write(
            d.join("library/modes/bd locked.mode"),
            modes::baseduel::mode_text("BD locked", &locked),
        )
        .unwrap();
        std::fs::write(
            d.join("library/modes/bd.mode"),
            modes::baseduel::mode_text("BD", &rules),
        )
        .unwrap();
        std::fs::create_dir_all(d.join("maps/bd")).unwrap();
        std::fs::write(d.join("maps/bd/bdeg.lvl"), bdeg).unwrap();
        std::fs::write(
            d.join("maps/bd/other.lvl"),
            include_bytes!("../../../../assets/maps/trench.lvl"),
        )
        .unwrap();
        let p = Picker::new(&d, &conf);
        (d, p)
    }

    #[test]
    fn base_duel_mode_offers_only_its_map() {
        let (_d, mut p) = base_duel_setup("t1");
        choose_mode(&mut p, "BD");
        open_folder(&mut p, "tw");
        assert!(p.incompatible().is_empty(), "any settings file fits");
        // Its maps folder opens by itself, showing only its own map, and
        // stays (owner, 2026-12-15).
        assert_eq!(p.folders[p.folder].name, "bd");
        let shown: Vec<String> = p.maps().iter().map(|m| m.name.clone()).collect();
        assert_eq!(shown, ["bdeg"]);
        let jav = p.folders.iter().position(|f| f.name == "jav").unwrap();
        p.choose(Hit::Folder(jav));
        assert_eq!(p.folders[p.folder].name, "bd");
        assert_eq!(p.status.as_deref(), Some(LOCKED_NOTE));
    }

    #[test]
    fn base_duel_mode_shows_and_locks_its_settings_file_and_map() {
        let (_d, mut p) = base_duel_setup("t2");
        choose_mode(&mut p, "BD locked");
        // Everything is chosen at once, on show.
        assert_eq!(p.set_folders()[p.set_folder], "tw");
        let s = p.set.expect("the settings file is chosen");
        assert_eq!(
            (p.sets[s].folder.as_str(), p.sets[s].file_name.as_str()),
            ("tw", "tw-vie.conf")
        );
        assert_eq!(p.folders[p.folder].name, "bd");
        assert_eq!(p.maps()[p.map.expect("the map is chosen")].file, "bdeg.lvl");
        assert!(p.locked());
        assert!(p.ready(), "only the arena pack is left to finish");
        // None of the four can be changed.
        open_folder(&mut p, "pub");
        let other = set(&p, "pub", "pub");
        p.choose(Hit::Set(other));
        let jav = p.folders.iter().position(|f| f.name == "jav").unwrap();
        p.choose(Hit::Folder(jav));
        p.choose(Hit::Map(0));
        assert_eq!(p.set_folders()[p.set_folder], "tw");
        assert_eq!(p.set, Some(s));
        assert_eq!(p.folders[p.folder].name, "bd");
        assert_eq!(p.maps()[p.map.unwrap()].file, "bdeg.lvl");
        assert!(
            p.status.as_deref().unwrap().contains("locked"),
            "{:?}",
            p.status
        );
        // Another mode unlocks them.
        choose_mode(&mut p, "Standard VIE flag game");
        assert!(!p.locked());
        open_folder(&mut p, "pub");
        assert_eq!(p.set_folders()[p.set_folder], "pub");
    }

    #[test]
    fn an_older_base_duel_mode_locks_the_map_it_was_built_for() {
        // Saved before settings were recorded: its map is still found and
        // locked; the settings file stays the player's choice.
        let (_d, mut p) = base_duel_setup("t3");
        choose_mode(&mut p, "BD");
        assert_eq!(p.folders[p.folder].name, "bd");
        assert_eq!(p.maps()[p.map.unwrap()].file, "bdeg.lvl");
        assert!(p.set.is_none());
        open_folder(&mut p, "pub");
        assert_eq!(p.set_folders()[p.set_folder], "pub");
    }

    #[test]
    fn an_older_base_duel_mode_says_to_resave_it() {
        let (_d, mut p) = base_duel_setup("t4");
        choose_mode(&mut p, "BD");
        assert_eq!(p.status.as_deref(), Some(RESAVE_NOTE));
        choose_mode(&mut p, "BD locked");
        assert_ne!(p.status.as_deref(), Some(RESAVE_NOTE));
    }

    #[test]
    fn an_opened_base_duel_pack_keeps_its_own_settings_and_map() {
        let (d, mut p) = base_duel_setup("t5");
        // A pack made with the older mode (no settings recorded) and tw-vie.
        choose_mode(&mut p, "BD");
        open_folder(&mut p, "tw");
        let s = set(&p, "tw", "tw-vie");
        p.choose(Hit::Set(s));
        let start = p.start().unwrap();
        pack::write(
            &pack::path_for(&d, "Duel"),
            &pack::ArenaPack {
                number: String::new(),
                assignments: None,
                crowns: false,
                name: "Duel".into(),
                settings_name: start.settings_name.clone(),
                settings: start.settings_text.clone(),
                map_name: start.map_name.clone(),
                map: start.map.clone(),
                mode_name: start.mode_name.clone(),
                mode: start.mode_text.clone(),
                graphics: None,
                from: start.from.clone(),
                extended: Default::default(),
            },
        )
        .unwrap();
        p.choose(Hit::OpenPack);
        let pub_folder = {
            let dp = &p.draft.as_ref().unwrap().picker;
            assert!(dp.locked());
            dp.set_folders().iter().position(|f| f == "pub").unwrap()
        };
        p.choose(Hit::SetFolder(pub_folder));
        let jav = p
            .draft
            .as_ref()
            .unwrap()
            .picker
            .folders
            .iter()
            .position(|f| f.name == "jav")
            .unwrap();
        p.choose(Hit::Folder(jav));
        let dp = &p.draft.as_ref().unwrap().picker;
        assert_eq!(dp.set_folders()[dp.set_folder], "tw");
        assert_eq!(dp.set, Some(s), "the settings file is still chosen");
        assert_eq!(dp.folders[dp.folder].name, "bd");
        assert_eq!(p.status.as_deref(), Some(LOCKED_NOTE));
    }

    #[test]
    fn an_opened_pack_keeps_its_own_pictures() {
        // A pack made on another PC: its pictures are only in the pack.
        let (d, _, mut p) = setup("own-pictures");
        let original = p.dev_start("vie-turf,tw/tw,jav/a").unwrap();
        let mode = modes::set_extended(
            &original.mode_text,
            Some("jav/a.lvl"),
            &[(modes::baseduel::GraphicSlot::WarpIn, "deva/warp.png".into())],
        );
        pack::write(
            &pack::path_for(&d, "Mine"),
            &pack::ArenaPack {
                number: String::new(),
                assignments: None,
                crowns: false,
                name: "Mine".into(),
                settings_name: original.settings_name.clone(),
                settings: original.settings_text.clone(),
                map_name: original.map_name.clone(),
                map: original.map.clone(),
                mode_name: original.mode_name.clone(),
                mode,
                graphics: None,
                from: original.from.clone(),
                extended: [("deva/warp.png".to_owned(), vec![9, 9, 9])].into(),
            },
        )
        .unwrap();
        // This PC has a different picture of that name: the pack's wins.
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [1]).unwrap();
        p.choose(Hit::OpenPack);
        let start = p.edited_start().unwrap();
        assert_eq!(start.extended["deva/warp.png"], [9, 9, 9]);
        // And with no folder at all.
        std::fs::remove_dir_all(d.join("extended graphics")).unwrap();
        let start = p.edited_start().unwrap();
        assert_eq!(start.extended["deva/warp.png"], [9, 9, 9]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn an_opened_pack_lists_only_its_own_mode() {
        // Owner, 2026-12-15: an opened pack is edited, not rebuilt.
        let (d, _, mut p) = setup("only-own-mode");
        let original = p.dev_start("vie-turf,tw/tw,jav/a").unwrap();
        pack::write(
            &pack::path_for(&d, "Mine"),
            &pack::ArenaPack {
                number: String::new(),
                assignments: None,
                crowns: false,
                name: "Mine".into(),
                settings_name: original.settings_name.clone(),
                settings: original.settings_text.clone(),
                map_name: original.map_name.clone(),
                map: original.map.clone(),
                mode_name: original.mode_name.clone(),
                mode: original.mode_text.clone(),
                graphics: None,
                from: original.from.clone(),
                extended: Default::default(),
            },
        )
        .unwrap();
        assert!(p.modes.len() > 1);
        p.choose(Hit::OpenPack);
        let draft = &p.draft.as_ref().unwrap().picker;
        let names: Vec<&str> = draft.modes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(
            names,
            [modes::parse(&original.mode_text).unwrap().name.as_str()]
        );
        assert_eq!(draft.mode, 0);
        // The settings and map columns still work.
        assert!(p.pack_ready());
        let built = p
            .draft
            .as_ref()
            .unwrap()
            .picker
            .folders
            .iter()
            .position(|f| f.name == BUILT_IN)
            .unwrap();
        p.choose(Hit::Folder(built));
        p.choose(Hit::Map(1));
        let draft = &p.draft.as_ref().unwrap().picker;
        assert_eq!(draft.folders[draft.folder].name, BUILT_IN);
    }

    #[test]
    fn incompatible_files_cannot_be_chosen() {
        let (_, _, mut p) = setup("incompatible");
        choose_mode(&mut p, "Standard VIE flag game");
        open_folder(&mut p, "tw");
        p.choose(Hit::Set(set(&p, "tw", "tw")));
        assert_eq!(p.set, None);
        assert!(p
            .status
            .as_deref()
            .unwrap()
            .contains("FlagMode is 2, needs 0"));
    }

    #[test]
    fn compatible_copy_from_the_first_window() {
        let (_, conf, mut p) = setup("copy");
        let original = conf.join("tw/tw.conf");
        let original_bytes = std::fs::read(&original).unwrap();
        choose_mode(&mut p, "Standard VIE flag game");
        open_folder(&mut p, "tw");
        let copy = Hit::Copy(set(&p, "tw", "tw"));
        p.fit_screen(1920.0, 1080.0);
        assert!(p
            .lines()
            .iter()
            .any(|l| l.hit == Some(copy) && l.text.trim() == "[Create new compatible copy?]"));
        p.fit_screen(640.0, 480.0);
        let lines = p.lines();
        let copy_rows: Vec<_> = lines.iter().filter(|l| l.hit == Some(copy)).collect();
        assert!(copy_rows.len() > 1);
        assert_eq!(
            copy_rows
                .iter()
                .map(|l| l.text.trim())
                .collect::<Vec<_>>()
                .join(" "),
            "[Create new compatible copy?]"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.dim && l.hit.is_none())
                .map(|l| l.text.trim())
                .collect::<Vec<_>>()
                .join(" "),
            "FlagMode is 2, needs 0 (+2 more)"
        );
        let last = copy_rows.last().unwrap();
        let hit = p.hit_local(last.x + 4.0, last.y + 4.0).unwrap();
        assert_eq!(hit, copy);
        p.choose(hit);
        assert!(matches!(p.page, Page::Name { .. }));
        for c in "tw vie".chars() {
            p.type_char(c);
        }
        p.handle(EditorKey::Enter);
        assert_eq!(
            p.status.as_deref(),
            Some("Made tw vie: FlagMode 2 -> 0, MaxFlags 0 -> 1, CarryFlags 0 -> 1.")
        );
        let chosen = p
            .set
            .map(|i| (p.sets[i].folder.clone(), p.sets[i].name.clone()));
        assert_eq!(chosen, Some(("tw".to_owned(), "tw vie".to_owned())));
        assert_eq!(
            p.set_folders()[p.set_folder],
            "tw",
            "the source folder is still open"
        );
        let path = conf.join("tw/tw vie.conf");
        assert_eq!(p.sets[p.set.unwrap()].file.as_ref(), Some(&path));
        assert_eq!(
            sets::read(&path).unwrap().get("Flag", "FlagMode"),
            Some("0")
        );
        assert_eq!(std::fs::read(&original).unwrap(), original_bytes);
        assert!(!conf.join("tw vie").exists());
        let tw = set(&p, "tw", "tw");
        let existing = conf.join("tw/tw-vie.conf");
        let before = std::fs::read(&existing).unwrap();
        assert_eq!(
            p.copy_compatible(tw, "TW-VIE"),
            Err("A settings file with that name already exists in this folder.".into())
        );
        assert_eq!(std::fs::read(&existing).unwrap(), before);
        assert!(p.copy_compatible(tw, "").is_err());
        p.copy_compatible(tw, "pub").unwrap();
        assert!(conf.join("tw/pub.conf").is_file());
        assert_eq!(sets::list(&conf).len(), 2);
    }

    #[test]
    fn compatible_copy_of_built_in_settings_creates_a_local_set() {
        let (_, conf, mut p) = setup("copy-built-in");
        choose_mode(&mut p, "Standard VIE flag game");
        let source = set(&p, "Built-in", "Trench Wars");
        p.copy_compatible(source, "Local VIE").unwrap();
        assert_eq!(p.set_folders()[p.set_folder], "Local VIE");
        let path = conf.join("Local VIE/Local VIE.conf");
        assert_eq!(p.sets[p.set.unwrap()].file.as_ref(), Some(&path));
        assert_eq!(
            sets::read(&path).unwrap().get("Flag", "FlagMode"),
            Some("0")
        );
    }

    #[test]
    fn opening_a_pack_keeps_its_own_graphics() {
        // Review finding: Open/edit existing .arena pack must carry the
        // pack's graphics.txt, or Save pack wipes them (owner,
        // 2026-12-16: the pack keeps its graphics).
        use modes::baseduel::GraphicSlot;
        let (d, _, _) = setup("open-graphics");
        let own = vec![(GraphicSlot::FlagClaimed, "red/t.png".to_owned())];
        let mut extended = BTreeMap::new();
        extended.insert("red/t.png".to_owned(), vec![4]);
        let pack = super::super::pack::ArenaPack {
            number: String::new(),
            assignments: Some(own.clone()),
            crowns: false,
            name: "A".into(),
            settings_name: "x.conf".into(),
            settings: "[Flag]\nFlagMode=2\nCarryFlags=0\n[Periodic]\nRewardDelay=100\n".into(),
            map_name: "m.lvl".into(),
            map: include_bytes!("../../../../assets/maps/trench.lvl").to_vec(),
            mode_name: "vie-turf.mode".into(),
            mode: include_str!("../../../../assets/modes/vie-turf.mode").into(),
            graphics: None,
            from: Default::default(),
            extended,
        };
        let path = super::super::pack::path_for(&d, "A");
        super::super::pack::write(&path, &pack).unwrap();
        let mut p = Picker::new(&d, &d.join("conf"));
        p.choose(Hit::OpenPack);
        p.choose(Hit::Pack(0));
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Choice(0)) else {
            panic!("Yes opens the saved pack")
        };
        assert_eq!(s.assignments, Some(own.clone()));
        assert_eq!(s.extended.get("red/t.png"), Some(&vec![4]));
        let (mut g, _) = crate::game::Game::arena(&s, sim::settings::ShipKind::Warbird).unwrap();
        assert_eq!(g.extended.graphics, own, "drawn while editing");
        let mut b = super::super::ArenaBuilder::open(*s, Vec::new(), &d);
        crate::settings_panel::Host::set_value_in(&mut b, &mut g, "Periodic", "RewardDelay", "200")
            .unwrap();
        crate::settings_panel::Host::save(&mut b).unwrap();
        let saved = super::super::pack::read(&path).unwrap();
        assert_eq!(saved.assignments, Some(own), "Save pack keeps them");
        assert_eq!(saved.extended.get("red/t.png"), Some(&vec![4]));
    }

    #[test]
    fn opening_a_pack_launches_with_its_copies() {
        let (d, _, _) = setup("open");
        let pack = super::super::pack::ArenaPack {
            number: String::new(),
            assignments: None,
            crowns: false,
            name: "A".into(),
            settings_name: "x.conf".into(),
            settings: "[Flag]\nFlagMode=2\nCarryFlags=0\n[Periodic]\nRewardDelay=100\n".into(),
            map_name: "m.lvl".into(),
            map: include_bytes!("../../../../assets/maps/trench.lvl").to_vec(),
            mode_name: "vie-turf.mode".into(),
            mode: include_str!("../../../../assets/modes/vie-turf.mode").into(),
            graphics: None,
            from: Default::default(),
            extended: Default::default(),
        };
        let path = super::super::pack::path_for(&d, "A");
        super::super::pack::write(&path, &pack).unwrap();
        std::fs::create_dir_all(d.join("arenas/bad")).unwrap();
        std::fs::write(d.join("arenas/bad/bad.arena"), b"junk").unwrap();
        let mut p = Picker::new(&d, &d.join("conf"));
        assert!(p.choose(Hit::OpenPack).is_none());
        assert!(matches!(p.page, Page::Packs { .. }));
        assert_eq!(p.packs[1].name, "bad", "sorted by name");
        assert!(p.choose(Hit::Pack(1)).is_none(), "bad can't be opened");
        assert!(p.status.is_some());
        assert!(p.choose(Hit::Pack(0)).is_none());
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Choice(0)) else {
            panic!("Yes opens the saved pack")
        };
        assert_eq!(s.pack.as_deref(), Some(path.as_path()));
        assert_eq!(s.settings_name, "x.conf");
    }

    #[test]
    fn pack_preview_marks_saved_components_and_launches_replacements() {
        let (d, _, mut p) = setup("preview-edit");
        let original = p.dev_start("vie-turf,tw/tw,jav/a").unwrap();
        let path = pack::path_for(&d, "Preview");
        pack::write(
            &path,
            &pack::ArenaPack {
                number: String::new(),
                assignments: None,
                crowns: false,
                name: "Preview".into(),
                settings_name: original.settings_name.clone(),
                settings: original.settings_text.clone(),
                map_name: original.map_name.clone(),
                map: original.map.clone(),
                mode_name: original.mode_name.clone(),
                mode: original.mode_text.clone(),
                graphics: None,
                from: original.from.clone(),
                extended: Default::default(),
            },
        )
        .unwrap();
        p.choose(Hit::OpenPack);
        for (col, marked) in [false, true, true, false, true].into_iter().enumerate() {
            assert_eq!(
                p.pack_items(col).iter().any(|r| r.0.ends_with(CURRENT)),
                marked
            );
        }
        let unchanged = p.edited_start().unwrap();
        assert_eq!(unchanged.settings_text, original.settings_text);
        assert_eq!(unchanged.map, original.map);
        assert_eq!(unchanged.mode_text, original.mode_text);
        let built = p
            .draft
            .as_ref()
            .unwrap()
            .picker
            .folders
            .iter()
            .position(|f| f.name == BUILT_IN)
            .unwrap();
        p.choose(Hit::Folder(built));
        p.choose(Hit::Map(1));
        assert!(p.pack_question_rows().join(" ").contains("trench.lvl"));
        assert!(p.pack_items(4).iter().any(|r| r.0.contains(CURRENT)));
        let before = std::fs::read(&path).unwrap();
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Choice(0)) else {
            panic!("Yes opens edited pack")
        };
        assert_eq!(s.pack.as_deref(), Some(path.as_path()));
        assert_eq!(s.map_name, "trench.lvl");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        for (w, h) in [(640.0, 480.0), (1280.0, 720.0), (1920.0, 1080.0)] {
            p.fit_screen(w, h);
            let (ww, wh) = p.size();
            let lines = p.lines();
            for l in &lines {
                assert!(l.x + l.text.chars().count() as f32 * 8.0 <= ww, "{l:?}");
                assert!(l.y + ROW_H <= wh - 58.0, "{l:?}");
            }
            let mode = lines
                .iter()
                .find(|l| matches!(l.hit, Some(Hit::Mode(_))))
                .unwrap();
            let pack_list_bottom = TOP + (PACK_ROWS + 1) as f32 * ROW_H;
            assert!(mode.y >= pack_list_bottom + 2.0 * ROW_H);
            assert_eq!(p.hit_local(mode.x + 2.0, mode.y + 2.0), mode.hit);
            let rename = lines
                .iter()
                .find(|l| l.hit == Some(Hit::RenamePack))
                .unwrap();
            assert_eq!(
                p.hit_local(rename.x + 2.0, rename.y + 2.0),
                Some(Hit::RenamePack)
            );
        }
        p.choose(Hit::RemovePack);
        assert!(p
            .lines()
            .iter()
            .any(|l| l.hit == Some(Hit::ConfirmRemove(true))));
        p.choose(Hit::ConfirmRemove(false));
        assert!(path.exists());
        p.handle(EditorKey::Back);
        assert_eq!(p.page, Page::Main);
    }

    #[test]
    fn keys_walk_the_columns() {
        let (_, _, mut p) = setup("keys");
        p.handle(EditorKey::Down); // Standard VIE flag game
        p.handle(EditorKey::Enter);
        assert_eq!(p.modes[p.mode].name, "Standard VIE flag game");
        assert_eq!(p.column, Column::SetFolders);
        p.handle(EditorKey::Enter); // Built-in
        assert_eq!(p.column, Column::Sets);
        p.handle(EditorKey::Enter); // first compatible: SVS
        assert_eq!(
            p.set.map(|i| p.sets[i].name.clone()).as_deref(),
            Some("SVS")
        );
        assert_eq!(p.column, Column::Folders);
        p.handle(EditorKey::Enter); // Built-in maps
        p.handle(EditorKey::Enter); // svs
        assert!(p.ready());
        assert!(p.handle(EditorKey::Back).is_none());
        assert!(p.handle(EditorKey::Back).is_none());
    }

    #[test]
    fn dev_start_picks_by_names() {
        let (_, _, mut p) = setup("dev");
        let s = p.dev_start("vie-turf,tw/tw,jav/a").unwrap();
        assert_eq!(
            (
                s.mode_name.as_str(),
                s.settings_name.as_str(),
                s.map_name.as_str()
            ),
            ("vie-turf.mode", "tw.conf", "a.lvl")
        );
        assert!(
            p.dev_start("vie-flags,tw/tw,jav/a").is_err(),
            "tw doesn't fit"
        );
        assert!(p.dev_start("nonsense").is_err());
    }

    #[test]
    fn the_window_grows_with_the_screen() {
        let (_, conf, _) = setup("grow");
        let [(_, svs), ..] = sets::templates();
        for i in 0..40 {
            std::fs::write(conf.join("pub").join(format!("extra{i:02}.conf")), svs).unwrap();
        }
        let mut p = Picker::new(conf.parent().unwrap(), &conf);
        open_folder(&mut p, "pub");
        p.fit_screen(640.0, 480.0);
        let small = p.size();
        let shown_small = p
            .lines()
            .iter()
            .filter(|l| matches!(l.hit, Some(Hit::Set(_))))
            .count();
        p.fit_screen(1920.0, 1080.0);
        let big = p.size();
        assert!(small.0 <= 640.0 && small.1 <= 480.0, "{small:?}");
        // 25 % smaller each way than the screen-filling size (owner,
        // 2026-12-09): 1904 x 1040 -> 1428 x 780.
        assert_eq!(big, (1428.0, 780.0));
        let shown_big = p
            .lines()
            .iter()
            .filter(|l| matches!(l.hit, Some(Hit::Set(_))))
            .count();
        assert!(shown_big > shown_small * 2, "{shown_small} -> {shown_big}");
        assert!(
            shown_big >= 41,
            "every file fits on a big screen: {shown_big}"
        );
    }

    #[test]
    fn the_mouse_wheel_scrolls_a_long_column() {
        let (_, conf, _) = setup("wheel");
        let [(_, svs), ..] = sets::templates();
        for i in 0..40 {
            std::fs::write(conf.join("pub").join(format!("extra{i:02}.conf")), svs).unwrap();
        }
        let mut p = Picker::new(conf.parent().unwrap(), &conf);
        p.fit_screen(640.0, 480.0);
        open_folder(&mut p, "pub");
        let first = |p: &Picker| {
            p.lines()
                .into_iter()
                .find_map(|l| match l.hit {
                    Some(Hit::Set(i)) => Some(p.sets[i].name.clone()),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(first(&p), "extra00");
        let x = p.column_x(Column::Sets) + 10.0;
        p.wheel_local(x, 100.0, 5);
        assert_eq!(
            first(&p),
            "extra04",
            "five rows: the heading and four files"
        );
        p.wheel_local(x, 100.0, -50);
        assert_eq!(first(&p), "extra00", "stops at the top");
        p.wheel_local(x, 100.0, 500);
        let last = p
            .lines()
            .into_iter()
            .rev()
            .find_map(|l| match l.hit {
                Some(Hit::Set(i)) => Some(p.sets[i].name.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(last, "pub", "stops at the end");
        // The other columns don't move.
        assert!(p.lines().iter().any(|l| l.hit == Some(Hit::Mode(0))));
    }

    #[test]
    fn every_line_fits_the_window() {
        let (_, _, mut p) = setup("fit");
        for (w, h) in [(640.0, 480.0), (1280.0, 720.0), (1920.0, 1080.0)] {
            p.fit_screen(w, h);
            let (ww, wh) = p.size();
            for f in 0..p.set_folders().len() {
                p.choose(Hit::SetFolder(f));
                for i in 0..p.modes.len() {
                    p.choose(Hit::Mode(i));
                    for l in p.lines() {
                        assert!(l.x + l.text.chars().count() as f32 * 8.0 <= ww, "{l:?}");
                        assert!(l.y >= 26.0 && l.y + 14.0 <= wh - 58.0, "{l:?}");
                    }
                }
            }
        }
    }
}
