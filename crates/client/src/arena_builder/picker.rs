//! The arena builder's first window, in the hangar (owner, 2026-12-09):
//! choose a game mode, a settings file that fits it (incompatible ones show
//! why, and can be copied into a compatible one), a map folder and a map;
//! then "Edit the arena settings of this map with this mode and settings
//! file?" Yes goes into the map. "Open/edit existing .arena pack" lists the
//! packs in `arenas\`.

use super::maps::{self, MapFolder};
use super::pack::{self, PackEntry};
use super::Start;
use crate::bot_editor::EditorKey;
use crate::mode_editor::compat;
use crate::mode_editor::files::{self as mode_files, ModeEntry};
use crate::ship_editor::conf_doc::ConfDoc;
use crate::ship_editor::sets;
use crate::ui::{self, BitmapFont, TextColour};
use macroquad::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const W: f32 = 632.0;
pub const H: f32 = 358.0;
const ROW_H: f32 = 14.0;
const TOP: f32 = 28.0;
/// Rows of a column end above this (the buttons follow).
const LIST_BOTTOM: f32 = 256.0;
/// Columns: x and letters that fit.
const COLS: [(f32, usize); 4] = [(8.0, 17), (152.0, 31), (408.0, 12), (512.0, 14)];
const EDIT: &str = "[ Edit the arena settings of this map with this mode and settings file? ]";
const OPEN: &str = "[ Open/edit existing .arena pack ]";

/// What the hangar must do.
#[derive(Clone, Debug)]
pub enum PickerResult {
    Launch(Box<Start>),
    Close,
}

/// A settings file the window offers: a set in `conf\` or a built-in one
/// (`file` is `None`).
#[derive(Clone, Debug)]
pub struct SetRef {
    pub name: String,
    /// Its file name in the pack ("pub.conf", "svs.conf").
    pub file_name: String,
    pub file: Option<PathBuf>,
    pub doc: ConfDoc,
}

/// Which column has the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Modes,
    Sets,
    Folders,
    Maps,
    /// The two buttons at the bottom.
    Buttons,
}

/// What the window shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Main,
    /// Naming a compatible copy of set `set`.
    Name {
        set: usize,
        text: String,
    },
    /// "Edit the arena settings...?" Yes / No.
    Confirm {
        yes: bool,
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
    Set(usize),
    Copy(usize),
    Folder(usize),
    Map(usize),
    Edit,
    OpenPack,
    /// Yes (0) / No (1).
    Choice(usize),
    Pack(usize),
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

fn wrap(s: &str, n: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let last = lines.last_mut().expect("one line");
        if !last.is_empty() && last.chars().count() + 1 + word.chars().count() > n {
            lines.push(fit(word, n));
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    lines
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
    /// Chosen mode, settings file, map folder, map.
    pub mode: usize,
    pub set: Option<usize>,
    pub folder: usize,
    pub map: Option<usize>,
    /// The line with the keys in each column (selectable rows only).
    pub cursor: [usize; 5],
    pub page: Page,
    pub status: Option<String>,
}

/// The built-in settings and the sets in `conf`.
fn load_sets(conf: &Path) -> Vec<SetRef> {
    let mut out: Vec<SetRef> = sets::templates()
        .iter()
        .zip(["svs.conf", "trench.conf"])
        .map(|((name, text), file_name)| SetRef {
            name: (*name).to_owned(),
            file_name: file_name.to_owned(),
            file: None,
            doc: ConfDoc::parse(text),
        })
        .collect();
    for e in sets::list(conf) {
        let Some(file) = e.file else { continue };
        if let Ok(doc) = sets::read(&file) {
            out.push(SetRef {
                file_name: format!("{}.conf", e.name),
                name: e.name,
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
        Picker {
            base: base.to_owned(),
            conf: conf.to_owned(),
            modes: mode_files::list(base),
            sets: load_sets(conf),
            folders: maps::folders(base),
            packs: pack::list(base),
            pictures: crate::library::Library::load_from(base).0.packs,
            column: Column::Modes,
            mode: 0,
            set: None,
            folder: 0,
            map: None,
            cursor: [0; 5],
            page: Page::Main,
            status: None,
        }
    }

    fn kind(&self) -> Option<&modes::ModeKind> {
        self.modes.get(self.mode).and_then(|m| m.kind.as_ref())
    }

    /// Sets that fit the chosen mode.
    pub fn compatible(&self) -> Vec<usize> {
        let Some(kind) = self.kind() else {
            return Vec::new();
        };
        (0..self.sets.len())
            .filter(|&i| compat::problems(kind, &self.sets[i].doc).is_empty())
            .collect()
    }

    /// Sets that don't, with the reason.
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

    /// The choosable lines of `column`, as hits.
    fn column_hits(&self, column: Column) -> Vec<Hit> {
        match column {
            Column::Modes => (0..self.modes.len()).map(Hit::Mode).collect(),
            Column::Sets => self
                .set_rows()
                .into_iter()
                .filter_map(|r| match r {
                    SetRow::Set(i) => Some(Hit::Set(i)),
                    SetRow::Copy(i) => Some(Hit::Copy(i)),
                    _ => None,
                })
                .collect(),
            Column::Folders => (0..self.folders.len()).map(Hit::Folder).collect(),
            Column::Maps => (0..self.maps().len()).map(Hit::Map).collect(),
            Column::Buttons => vec![Hit::Edit, Hit::OpenPack],
        }
    }

    fn maps(&self) -> &[maps::MapEntry] {
        self.folders
            .get(self.folder)
            .map_or(&[][..], |f| f.maps.as_slice())
    }

    fn col_index(c: Column) -> usize {
        match c {
            Column::Modes => 0,
            Column::Sets => 1,
            Column::Folders => 2,
            Column::Maps => 3,
            Column::Buttons => 4,
        }
    }

    fn focus(&mut self, c: Column) {
        self.column = c;
        let n = self.column_hits(c).len();
        let i = Self::col_index(c);
        self.cursor[i] = self.cursor[i].min(n.saturating_sub(1));
    }

    /// A mode, a settings file that fits it, and a map are chosen.
    pub fn ready(&self) -> bool {
        self.set.is_some_and(|s| self.compatible().contains(&s))
            && self
                .map
                .and_then(|m| self.maps().get(m))
                .is_some_and(|m| m.problem.is_none())
    }

    /// A compatible copy of set `set` named `name`, made in `conf\`: only
    /// the values that don't fit change (owner, 2026-12-09).
    pub fn copy_compatible(&mut self, set: usize, name: &str) -> Result<(), String> {
        let kind = self.kind().ok_or("This game mode can't be read.")?.clone();
        let source = self.sets.get(set).ok_or("Choose a settings file.")?;
        let (doc, changes) = compat::make_compatible(&kind, &source.doc);
        let source_name = source.name.clone();
        sets::create(&self.conf, name, &doc.text())?;
        crate::freeze_log::event(format_args!(
            "arena builder: compatible copy {name} of {source_name}: {}",
            if changes.is_empty() {
                "no changes".into()
            } else {
                changes.join(", ")
            }
        ));
        self.sets = load_sets(&self.conf);
        self.set = self.sets.iter().position(|s| s.name == name);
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
        let map = folder.maps.get(self.map?)?;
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
        Some(Start {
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
                    .map_or(s.name.clone(), |f| f.display().to_string()),
                format!("{}/{}", folder.name, map.file),
                match &m.own {
                    Some(p) => p.display().to_string(),
                    None => format!("{} (built in)", m.name),
                },
            ],
        })
    }

    /// Choose `hit` (a click, or Enter on it).
    pub fn choose(&mut self, hit: Hit) -> Option<PickerResult> {
        self.status = None;
        match hit {
            Hit::Mode(i) => {
                if let Some(m) = self.modes.get(i) {
                    if let Some(p) = &m.problem {
                        self.status = Some(format!("{} can't be read: {p}", m.name));
                        return None;
                    }
                    self.mode = i;
                    self.cursor[0] = i;
                    if self.set.is_some_and(|s| !self.compatible().contains(&s)) {
                        self.set = None;
                    }
                    crate::freeze_log::event(format_args!("arena builder: mode {}", m.name));
                    self.focus(Column::Sets);
                }
            }
            Hit::Set(i) => {
                if let Some(r) = self.incompatible().into_iter().find(|(s, _)| *s == i) {
                    self.status = Some(format!(
                        "{} doesn't fit this game mode: {}. Make a compatible copy of it.",
                        self.sets[i].name, r.1
                    ));
                } else if i < self.sets.len() {
                    self.set = Some(i);
                    crate::freeze_log::event(format_args!(
                        "arena builder: settings {}",
                        self.sets[i].name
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
                    }
                    self.folder = i;
                    self.cursor[2] = i;
                    self.focus(Column::Maps);
                }
            }
            Hit::Map(i) => {
                if let Some(m) = self.maps().get(i) {
                    if let Some(p) = &m.problem {
                        self.status = Some(format!("{}: {p}", m.name));
                    } else {
                        crate::freeze_log::event(format_args!("arena builder: map {}", m.file));
                        self.map = Some(i);
                        self.cursor[3] = i;
                        self.focus(Column::Buttons);
                    }
                }
            }
            Hit::Edit => {
                if self.ready() {
                    self.page = Page::Confirm { yes: true };
                } else {
                    self.status = Some(
                        "Choose a game mode, a settings file that fits it, and a map first.".into(),
                    );
                }
            }
            Hit::OpenPack => {
                self.packs = pack::list(&self.base);
                if self.packs.is_empty() {
                    self.status = Some("There are no arena packs in the arenas folder yet.".into());
                } else {
                    self.page = Page::Packs { pick: 0 };
                }
            }
            Hit::Choice(c) => match &self.page {
                Page::Confirm { .. } if c == 0 => {
                    if let Some(s) = self.start() {
                        return Some(PickerResult::Launch(Box::new(s)));
                    }
                }
                Page::Confirm { .. } => self.page = Page::Main,
                _ => {}
            },
            Hit::Pack(i) => {
                let e = self.packs.get(i)?;
                if let Some(p) = &e.problem {
                    self.status = Some(format!("{} can't be opened: {p}", e.name));
                    return None;
                }
                match super::start_from_pack(&e.path) {
                    Ok(s) => {
                        crate::freeze_log::event(format_args!(
                            "arena builder: pack {}",
                            e.path.display()
                        ));
                        return Some(PickerResult::Launch(Box::new(s)));
                    }
                    Err(err) => self.status = Some(err),
                }
            }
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
            Page::Confirm { yes } => {
                match key {
                    EditorKey::Left | EditorKey::Right => self.page = Page::Confirm { yes: !yes },
                    EditorKey::Enter => {
                        return self.choose(Hit::Choice(if yes { 0 } else { 1 }));
                    }
                    EditorKey::Back => self.page = Page::Main,
                    _ => {}
                }
                return None;
            }
            Page::Packs { pick } => {
                match key {
                    EditorKey::Up => {
                        self.page = Page::Packs {
                            pick: pick.saturating_sub(1),
                        }
                    }
                    EditorKey::Down => {
                        self.page = Page::Packs {
                            pick: (pick + 1).min(self.packs.len().saturating_sub(1)),
                        }
                    }
                    EditorKey::Enter => return self.choose(Hit::Pack(pick)),
                    EditorKey::Back => self.page = Page::Main,
                    _ => {}
                }
                return None;
            }
        }
        self.status = None;
        let order = [
            Column::Modes,
            Column::Sets,
            Column::Folders,
            Column::Maps,
            Column::Buttons,
        ];
        let at = Self::col_index(self.column);
        let n = self.column_hits(self.column).len();
        match key {
            EditorKey::Up => self.cursor[at] = self.cursor[at].saturating_sub(1),
            EditorKey::Down => self.cursor[at] = (self.cursor[at] + 1).min(n.saturating_sub(1)),
            EditorKey::Tab | EditorKey::Right => self.focus(order[(at + 1) % order.len()]),
            EditorKey::Left => self.focus(order[(at + order.len() - 1) % order.len()]),
            EditorKey::Enter => {
                if let Some(h) = self.column_hits(self.column).get(self.cursor[at]).copied() {
                    return self.choose(h);
                }
            }
            EditorKey::Back => {
                if self.column == Column::Modes {
                    return Some(PickerResult::Close);
                }
                self.focus(order[at - 1]);
            }
            _ => {}
        }
        None
    }

    /// Developer option `SSR_ARENA_BUILDER=<mode key>,<settings>,<folder>/<map>`
    /// (screenshots): what choosing those and Yes would start.
    pub fn dev_start(&mut self, spec: &str) -> Result<Start, String> {
        let parts: Vec<&str> = spec.split(',').map(str::trim).collect();
        let [mode, set, map] = parts[..] else {
            return Err("expected <mode>,<settings>,<folder>/<map>".into());
        };
        let (folder, map) = map.split_once('/').ok_or("expected <folder>/<map>")?;
        let i = self
            .modes
            .iter()
            .position(|m| m.key.eq_ignore_ascii_case(mode))
            .ok_or(format!("no mode {mode}"))?;
        self.choose(Hit::Mode(i));
        let i = self
            .sets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(set))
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
        if let Page::Name { text, .. } = &mut self.page {
            if !c.is_control() && text.chars().count() < 40 {
                text.push(c);
            }
        }
    }

    pub fn backspace(&mut self) {
        if let Page::Name { text, .. } = &mut self.page {
            text.pop();
        }
    }

    pub fn help_line(&self) -> String {
        match &self.page {
            Page::Name { .. } => "Type the new file's name, then Enter. Esc cancels.".into(),
            Page::Confirm { .. } => "Left/Right: Yes or No, then Enter.".into(),
            Page::Packs { .. } => "Up/Down choose, Enter opens the arena. Esc goes back.".into(),
            Page::Main => match self.column {
                Column::Modes => "Choose a game mode: Up/Down, Enter. Esc: back to the hangar.",
                Column::Sets => {
                    "Choose a settings file that fits the mode, or make a compatible copy."
                }
                Column::Folders => "Choose a map folder (add your own in the maps folder).",
                Column::Maps => "Choose a map.",
                Column::Buttons => "Left/Right/Tab: columns and buttons. Enter chooses.",
            }
            .into(),
        }
    }

    /// One column's lines: `items` (text, colour, hit, chosen) from `TOP`.
    fn column_lines(
        &self,
        col: usize,
        title: &str,
        items: Vec<(String, TextColour, Option<Hit>, bool, bool)>,
    ) -> Vec<Line> {
        let (x, n) = COLS[col];
        let w = n as f32 * 8.0 + 4.0;
        let mut out = vec![line(x, TOP, title, TextColour::Crimson)];
        let cursor = (self.page == Page::Main && Self::col_index(self.column) == col)
            .then(|| self.column_hits(self.column).get(self.cursor[col]).copied())
            .flatten();
        let rows: Vec<Line> = items
            .into_iter()
            .enumerate()
            .map(|(i, (text, colour, hit, chosen, dim))| {
                let on = cursor.is_some() && hit == cursor;
                Line {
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
                    ..line(x, TOP + (i + 1) as f32 * ROW_H, fit(&text, n), colour)
                }
            })
            .collect();
        let target = rows
            .iter()
            .position(|l| cursor.is_some() && l.hit == cursor)
            .or_else(|| rows.iter().position(|l| l.highlight.is_some()));
        let visible = ((LIST_BOTTOM - TOP) / ROW_H) as usize - 1;
        let skip = target.map_or(0, |t| (t + 1).saturating_sub(visible));
        out.extend(rows.into_iter().skip(skip).take(visible).map(|mut l| {
            l.y -= skip as f32 * ROW_H;
            l
        }));
        out
    }

    /// Every piece of text in the window and what a click on it does.
    pub fn lines(&self) -> Vec<Line> {
        self.lines_with(false)
    }

    fn lines_with(&self, cursor_on: bool) -> Vec<Line> {
        match &self.page {
            Page::Name { set, text } => {
                let name = self.sets.get(*set).map_or("", |s| s.name.as_str());
                let mut v: Vec<Line> =
                    wrap(&format!("Name of the new compatible copy of {name}:"), 76)
                        .into_iter()
                        .enumerate()
                        .map(|(i, l)| line(8.0, TOP + i as f32 * ROW_H, l, TextColour::Crimson))
                        .collect();
                let cursor = if cursor_on { "_" } else { " " };
                v.push(line(
                    8.0,
                    TOP + 3.0 * ROW_H,
                    format!("{text}{cursor}"),
                    TextColour::Yellow,
                ));
                v.push(Line {
                    hit: Some(Hit::Key(EditorKey::Enter)),
                    ..line(8.0, TOP + 5.0 * ROW_H, "[ Save ]", TextColour::Green)
                });
                v.push(Line {
                    hit: Some(Hit::Key(EditorKey::Back)),
                    ..line(88.0, TOP + 5.0 * ROW_H, "[ Cancel ]", TextColour::Green)
                });
                v
            }
            Page::Confirm { yes } => {
                let (Some(s), Some(m)) = (self.start(), self.modes.get(self.mode)) else {
                    return Vec::new();
                };
                let mut v: Vec<Line> = wrap(
                    &format!(
                        "Edit the arena settings of map {} with game mode {} and settings file {}?",
                        s.from[1],
                        m.name,
                        self.set.map_or("", |i| self.sets[i].name.as_str())
                    ),
                    76,
                )
                .into_iter()
                .enumerate()
                .map(|(i, l)| line(8.0, TOP + i as f32 * ROW_H, l, TextColour::White))
                .collect();
                let y = TOP + (v.len() + 1) as f32 * ROW_H;
                for (i, (label, x)) in [("[ Yes ]", 8.0), ("[ No ]", 80.0)].into_iter().enumerate()
                {
                    let on = (i == 0) == *yes;
                    v.push(Line {
                        highlight: on.then_some(label.len() as f32 * 8.0),
                        hit: Some(Hit::Choice(i)),
                        ..line(
                            x,
                            y,
                            label,
                            if on {
                                TextColour::Yellow
                            } else {
                                TextColour::Green
                            },
                        )
                    });
                }
                v
            }
            Page::Packs { pick } => {
                let items = self
                    .packs
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        let colour = if e.problem.is_some() {
                            TextColour::Red
                        } else {
                            TextColour::Green
                        };
                        (
                            e.name.clone(),
                            colour,
                            Some(Hit::Pack(i)),
                            i == *pick,
                            false,
                        )
                    })
                    .collect();
                let mut v = self.column_lines(0, "Arena packs", items);
                v.retain(|l| l.y >= TOP);
                if let Some(p) = self.packs.get(*pick).and_then(|e| e.problem.as_ref()) {
                    for (i, l) in wrap(p, 52).into_iter().enumerate().take(4) {
                        v.push(line(
                            200.0,
                            TOP + (i + 1) as f32 * ROW_H,
                            l,
                            TextColour::Red,
                        ));
                    }
                }
                v.push(Line {
                    hit: Some(Hit::Key(EditorKey::Back)),
                    ..line(8.0, LIST_BOTTOM + ROW_H, "[ Back ]", TextColour::Green)
                });
                v
            }
            Page::Main => {
                let mut v = Vec::new();
                let modes = self
                    .modes
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let c = if m.problem.is_some() {
                            TextColour::Red
                        } else {
                            TextColour::Green
                        };
                        (m.name.clone(), c, Some(Hit::Mode(i)), i == self.mode, false)
                    })
                    .collect();
                v.extend(self.column_lines(0, "Game modes", modes));
                let inc = self.incompatible();
                let sets = self
                    .set_rows()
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
                    .collect();
                v.extend(self.column_lines(1, "Settings files", sets));
                let folders = self
                    .folders
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        (
                            f.name.clone(),
                            TextColour::Green,
                            Some(Hit::Folder(i)),
                            i == self.folder,
                            false,
                        )
                    })
                    .collect();
                v.extend(self.column_lines(2, "Map folders", folders));
                let maps = self
                    .maps()
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let c = if m.problem.is_some() {
                            TextColour::Red
                        } else {
                            TextColour::Green
                        };
                        (
                            m.name.clone(),
                            c,
                            Some(Hit::Map(i)),
                            self.map == Some(i),
                            false,
                        )
                    })
                    .collect();
                v.extend(self.column_lines(3, "Maps", maps));
                let on = |h: Hit| {
                    self.column == Column::Buttons
                        && self.column_hits(Column::Buttons).get(self.cursor[4]) == Some(&h)
                };
                let ready = self.ready();
                v.push(Line {
                    highlight: on(Hit::Edit).then_some(EDIT.len() as f32 * 8.0),
                    hit: Some(Hit::Edit),
                    dim: !ready,
                    ..line(
                        8.0,
                        LIST_BOTTOM,
                        EDIT,
                        if ready {
                            TextColour::Yellow
                        } else {
                            TextColour::Green
                        },
                    )
                });
                v.push(Line {
                    highlight: on(Hit::OpenPack).then_some(OPEN.len() as f32 * 8.0),
                    hit: Some(Hit::OpenPack),
                    ..line(
                        8.0,
                        LIST_BOTTOM + ROW_H,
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

    fn origin() -> (f32, f32) {
        (
            ((crate::view::ui_w() - W) / 2.0).floor().max(0.0),
            ((crate::view::ui_h() - H) / 2.0).floor().max(0.0),
        )
    }

    /// What is at UI point `(x, y)`.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (ox, oy) = Self::origin();
        self.hit_local(x - ox, y - oy)
    }

    /// Draw the window in the middle of the screen (UI coordinates).
    pub fn draw(&self, font: &BitmapFont) {
        let (ox, oy) = Self::origin();
        let fill =
            |x: f32, y: f32, w: f32, h: f32, c: Color| draw_rectangle(ox + x, oy + y, w, h, c);
        let line_c = Color::from_rgba(132, 132, 132, 255);
        let hl = Color::from_rgba(24, 57, 16, 255);
        fill(3.0, 3.0, W, H, BLACK);
        ui::tube_frame(Rect::new(ox, oy, W, H), Color::from_rgba(10, 25, 10, 255));
        let title = "-= Engineering: Arena Builder =-";
        font.draw(
            title,
            ox + ((W - title.len() as f32 * 8.0) / 2.0).floor(),
            oy + 7.0,
            TextColour::Green,
        );
        fill(3.0, 21.0, W - 6.0, 1.0, line_c);
        fill(3.0, 298.0, W - 6.0, 1.0, line_c);
        let blink = (get_time() * 2.0) as i64 % 2 == 0;
        for l in self.lines_with(blink) {
            if let Some(w) = l.highlight {
                fill(l.x - 2.0, l.y - 1.0, w, ROW_H, hl);
            }
            let alpha = if l.dim { 0.45 } else { 1.0 };
            font.draw_faded(&l.text, ox + l.x, oy + l.y, l.colour, alpha);
        }
        let (bottom, colour) = match &self.status {
            Some(s) => (s.clone(), TextColour::Yellow),
            None => (self.help_line(), TextColour::Green),
        };
        for (i, l) in wrap(&bottom, 77).iter().take(3).enumerate() {
            font.draw(l, ox + 8.0, oy + 305.0 + i as f32 * ROW_H, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot_editor::EditorKey;
    use crate::ship_editor::sets;
    use std::path::PathBuf;

    /// A program folder with `conf\pub` (SVS), `conf\tw` (Trench Wars) and
    /// `maps\jav\a.lvl`.
    fn setup(name: &str) -> (PathBuf, PathBuf, Picker) {
        let d = std::env::temp_dir().join(format!("ssr-abp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let conf = d.join("conf");
        std::fs::create_dir_all(&conf).unwrap();
        let [(_, svs), (_, trench)] = sets::templates();
        sets::create(&conf, "pub", svs).unwrap();
        sets::create(&conf, "tw", trench).unwrap();
        std::fs::create_dir_all(d.join("maps/jav")).unwrap();
        std::fs::write(
            d.join("maps/jav/a.lvl"),
            include_bytes!("../../../../assets/maps/trench.lvl"),
        )
        .unwrap();
        let p = Picker::new(&d, &conf);
        (d, conf, p)
    }

    fn set_names(p: &Picker, list: &[usize]) -> Vec<String> {
        list.iter().map(|&i| p.sets[i].name.clone()).collect()
    }

    fn choose_mode(p: &mut Picker, name: &str) {
        let i = p.modes.iter().position(|m| m.name == name).unwrap();
        p.choose(Hit::Mode(i));
    }

    #[test]
    fn sets_split_by_the_chosen_mode() {
        let (_, _, mut p) = setup("split");
        choose_mode(&mut p, "Standard VIE flag game");
        assert_eq!(set_names(&p, &p.compatible()), ["SVS (built in)", "pub"]);
        let why = "FlagMode is 2, needs 0 (+2 more)".to_owned();
        let inc: Vec<(String, String)> = p
            .incompatible()
            .into_iter()
            .map(|(i, r)| (p.sets[i].name.clone(), r))
            .collect();
        assert_eq!(
            inc,
            [
                ("Trench Wars (built in)".to_owned(), why.clone()),
                ("tw".to_owned(), why)
            ]
        );
    }

    #[test]
    fn choosing_all_four_lights_the_button() {
        let (_, _, mut p) = setup("four");
        assert!(!p.ready());
        choose_mode(&mut p, "VIE turf");
        let tw = p.sets.iter().position(|s| s.name == "tw").unwrap();
        p.choose(Hit::Set(tw));
        let jav = p.folders.iter().position(|f| f.name == "jav").unwrap();
        p.choose(Hit::Folder(jav));
        assert!(!p.ready());
        p.choose(Hit::Map(0));
        assert!(p.ready());
        assert!(p
            .lines()
            .iter()
            .any(|l| l.text.contains("Edit the arena settings of this map")
                && l.colour == TextColour::Yellow));
        assert!(p.choose(Hit::Edit).is_none(), "asks Yes / No first");
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Choice(0)) else {
            panic!("Yes launches")
        };
        assert_eq!(s.mode_name, "vie-turf.mode");
        assert_eq!(s.settings_name, "tw.conf");
        assert!(s.settings_text.contains("FlagMode=2"));
        assert_eq!(s.map_name, "a.lvl");
        assert_eq!(
            s.map,
            include_bytes!("../../../../assets/maps/trench.lvl").to_vec()
        );
        assert!(s.pack.is_none());
        assert_eq!(s.from[1], "jav/a.lvl");
    }

    #[test]
    fn trench_turf_brings_its_pictures() {
        let (_, _, mut p) = setup("pics");
        choose_mode(&mut p, "Trench Wars turf");
        let tw = p.sets.iter().position(|s| s.name == "tw").unwrap();
        p.choose(Hit::Set(tw));
        p.choose(Hit::Folder(0));
        p.choose(Hit::Map(1));
        p.choose(Hit::Edit);
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Choice(0)) else {
            panic!()
        };
        assert_eq!(s.graphics.as_ref().map(|g| g.0.as_str()), Some("trench"));
        assert_eq!(s.map_name, "trench.lvl");
    }

    #[test]
    fn incompatible_files_cannot_be_chosen() {
        let (_, _, mut p) = setup("incompatible");
        choose_mode(&mut p, "Standard VIE flag game");
        let tw = p.sets.iter().position(|s| s.name == "tw").unwrap();
        p.choose(Hit::Set(tw));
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
        choose_mode(&mut p, "Standard VIE flag game");
        let tw = p.sets.iter().position(|s| s.name == "tw").unwrap();
        p.choose(Hit::Copy(tw));
        assert!(matches!(p.page, Page::Name { .. }));
        for c in "tw vie".chars() {
            p.type_char(c);
        }
        p.handle(EditorKey::Enter);
        assert_eq!(
            p.status.as_deref(),
            Some("Made tw vie: FlagMode 2 -> 0, MaxFlags 0 -> 1, CarryFlags 0 -> 1.")
        );
        let chosen = p.set.map(|i| p.sets[i].name.clone());
        assert_eq!(chosen.as_deref(), Some("tw vie"));
        assert!(set_names(&p, &p.compatible()).contains(&"tw vie".to_owned()));
        let tw = p.sets.iter().position(|s| s.name == "tw").unwrap();
        assert_eq!(
            p.copy_compatible(tw, "pub"),
            Err("A set with that name already exists.".into())
        );
        assert!(p.copy_compatible(tw, "").is_err());
        assert_eq!(sets::list(&conf).len(), 3);
    }

    #[test]
    fn opening_a_pack_launches_with_its_copies() {
        let (d, _, _) = setup("open");
        let pack = super::super::pack::ArenaPack {
            name: "A".into(),
            settings_name: "x.conf".into(),
            settings: "[Flag]\nFlagMode=2\nCarryFlags=0\n[Periodic]\nRewardDelay=100\n".into(),
            map_name: "m.lvl".into(),
            map: include_bytes!("../../../../assets/maps/trench.lvl").to_vec(),
            mode_name: "vie-turf.mode".into(),
            mode: include_str!("../../../../assets/modes/vie-turf.mode").into(),
            graphics: None,
            from: Default::default(),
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
        let Some(PickerResult::Launch(s)) = p.choose(Hit::Pack(0)) else {
            panic!()
        };
        assert_eq!(s.pack.as_deref(), Some(path.as_path()));
        assert_eq!(s.settings_name, "x.conf");
    }

    #[test]
    fn keys_walk_the_columns() {
        let (_, _, mut p) = setup("keys");
        p.handle(EditorKey::Down); // Standard VIE flag game
        p.handle(EditorKey::Enter);
        assert_eq!(p.modes[p.mode].name, "Standard VIE flag game");
        assert_eq!(p.column, Column::Sets);
        p.handle(EditorKey::Enter); // first compatible: SVS (built in)
        assert_eq!(
            p.set.map(|i| p.sets[i].name.clone()).as_deref(),
            Some("SVS (built in)")
        );
        assert_eq!(p.column, Column::Folders);
        p.handle(EditorKey::Enter); // Built-in
        p.handle(EditorKey::Enter); // svs
        assert!(p.ready());
        assert!(p.handle(EditorKey::Back).is_none());
        assert!(p.handle(EditorKey::Back).is_none());
    }

    #[test]
    fn dev_start_picks_by_names() {
        let (_, _, mut p) = setup("dev");
        let s = p.dev_start("vie-turf,tw,jav/a").unwrap();
        assert_eq!(
            (
                s.mode_name.as_str(),
                s.settings_name.as_str(),
                s.map_name.as_str()
            ),
            ("vie-turf.mode", "tw.conf", "a.lvl")
        );
        assert!(p.dev_start("vie-flags,tw,jav/a").is_err(), "tw doesn't fit");
        assert!(p.dev_start("nonsense").is_err());
    }

    #[test]
    fn every_line_fits_the_window() {
        let (_, _, mut p) = setup("fit");
        for i in 0..p.modes.len() {
            p.choose(Hit::Mode(i));
            for l in p.lines() {
                assert!(l.x + l.text.chars().count() as f32 * 8.0 <= W, "{l:?}");
                assert!(l.y >= 26.0 && l.y + 14.0 <= 300.0, "{l:?}");
            }
        }
    }
}
