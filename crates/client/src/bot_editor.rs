//! The Workshop's Bot Editor (hangar > Workshop > Bot editor): the library
//! of bot sets. Sets aren't tied to any zone or arena; Zone Admin loads
//! them into an arena in game.
//!
//! Keys: Tab switches between the set list and the set's bots; Up/Down
//! choose; on a bot, Enter moves to the next column and Left/Right change
//! it (on the name, type to change it); Del removes a bot; Ctrl+S saves;
//! Esc goes back to the hangar.

use crate::ui::{self, BitmapFont, TextColour};
use bots::behaviours::Behaviour;
use bots::set::{file_name, BotSet, BotSpec, Freq, MAX_NAME, SHIPS};
use bots::skill::Skill;
use macroquad::prelude::*;

/// A key for the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Tab,
    Delete,
    Save,
    Back,
}

/// What the game must do after a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorResult {
    None,
    /// Save these sets (every changed one) to the `bots` folder, then call
    /// `saved` with the ones that were saved.
    Save(Vec<usize>),
    /// Back to the hangar.
    Close,
}

/// A row of the right side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Name,
    Bot(usize),
    Buttons,
}

const BUTTONS: [&str; 3] = ["Add bot", "Copy", "Remove"];
/// Bot columns: Name, Ship, Freq, Skill, Behaviour.
const COLUMNS: usize = 5;
const MAX_SET_NAME: usize = 30;
/// The window's width, and where the sets list ends.
const W: f32 = 592.0;
const H: f32 = 358.0;
const DIVIDER: f32 = 165.0;
const ROW_H: f32 = 14.0;
const COLS: [f32; 5] = [172.0, 276.0, 364.0, 404.0, 460.0];
const SET_Y: f32 = 42.0;
const NAME_Y: f32 = 28.0;
const BOT_Y: f32 = 63.0;
const BUTTON_Y: f32 = 280.0;
const FOOTER_Y: f32 = 336.0;
const FOOTER: [(&str, EditorKey, f32); 2] = [
    ("[ Save ]", EditorKey::Save, 8.0),
    ("[ Back ]", EditorKey::Back, 520.0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Set(usize),
    Name,
    Bot(usize, usize),
    Button(usize),
    Key(EditorKey),
}

fn button_positions() -> impl Iterator<Item = (usize, &'static str, f32, f32)> {
    let mut x = COLS[0];
    BUTTONS.iter().enumerate().map(move |(i, &label)| {
        let w = (label.len() as f32 + 4.0) * 8.0;
        let at = x;
        x += w + 8.0;
        (i, label, at, w)
    })
}
/// Lines of the sets list and of the bots list that fit.
const SET_LINES: usize = 18;
const BOT_LINES: usize = 14;

/// The editor's state.
#[derive(Clone, Debug)]
pub struct BotEditor {
    pub sets: Vec<BotSet>,
    /// Chosen entry of the left list (`sets.len()` = "+ New set").
    pub set: usize,
    /// Working on the chosen set's bots (right side) rather than the list.
    pub in_bots: bool,
    pub row: usize,
    pub column: usize,
    /// Changed since last saved, per set.
    changed_sets: Vec<bool>,
    /// Each set's name when it was last loaded or saved (`None` for a new
    /// set): a renamed set's old file is removed when it is saved.
    original: Vec<Option<String>>,
    last_bot: Option<usize>,
    warned: bool,
    status: Option<String>,
    /// Digits are being typed into a frequency (the first one typed
    /// replaces the number).
    typing: bool,
    /// Lines scrolled past in the sets list and the bots list (the mouse
    /// wheel, or following the chosen line).
    pub set_scroll: usize,
    pub bot_scroll: usize,
}

fn cycle<T: Copy + PartialEq>(all: &[T], now: T, up: bool) -> T {
    let i = all.iter().position(|x| *x == now).unwrap_or(0);
    let n = all.len();
    all[if up { (i + 1) % n } else { (i + n - 1) % n }]
}

/// The first free "<Ship> n" name in a set.
fn ship_name(set: &BotSet, ship: sim::settings::ShipKind) -> String {
    (1..)
        .map(|k| format!("{} {k}", ship.section_name()))
        .find(|n| !set.bots.iter().any(|b| b.name.eq_ignore_ascii_case(n)))
        .expect("a free name")
}

impl BotEditor {
    pub fn new(library: Vec<BotSet>) -> Self {
        Self {
            sets: library.clone(),
            set: 0,
            in_bots: false,
            row: 0,
            column: 0,
            changed_sets: vec![false; library.len()],
            original: library.iter().map(|s| Some(s.name.clone())).collect(),
            last_bot: None,
            warned: false,
            typing: false,
            status: None,
            set_scroll: 0,
            bot_scroll: 0,
        }
    }

    /// The mouse wheel over the sets list (`left`) or the bots list:
    /// scroll `rows` (down when positive), within the list (owner,
    /// 2026-12-09: every list scrolls with the wheel).
    pub fn wheel(&mut self, left: bool, rows: i32) {
        let (scroll, total, lines) = if left {
            (&mut self.set_scroll, self.sets.len() + 1, SET_LINES)
        } else {
            let n = self.sets.get(self.set).map_or(0, |s| s.bots.len());
            (&mut self.bot_scroll, n, BOT_LINES)
        };
        let max = total.saturating_sub(lines) as i64;
        *scroll = (*scroll as i64 + rows as i64).clamp(0, max) as usize;
    }

    /// The mouse wheel at UI-layer x `x`: the list on that side scrolls.
    pub fn wheel_at(&mut self, x: f32, rows: i32) {
        self.wheel(x - Self::origin().0 < DIVIDER, rows);
    }

    fn origin() -> (f32, f32) {
        (
            ((crate::view::ui_w() - W) / 2.0).floor(),
            ((crate::view::ui_h() - H) / 2.0).floor().max(0.0),
        )
    }

    fn first_bot(&self, set: &BotSet) -> usize {
        self.bot_scroll
            .min(set.bots.len().saturating_sub(BOT_LINES))
    }

    fn hit_local(&self, x: f32, y: f32) -> Option<Hit> {
        let on_row = |at: f32| (at - 1.0..at - 1.0 + ROW_H).contains(&y);
        for (label, key, bx) in FOOTER {
            if on_row(FOOTER_Y) && (bx..bx + label.len() as f32 * 8.0).contains(&x) {
                return Some(Hit::Key(key));
            }
        }
        if (8.0..DIVIDER - 3.0).contains(&x) {
            for i in (0..=self.sets.len()).skip(self.set_scroll).take(SET_LINES) {
                if on_row(SET_Y + (i - self.set_scroll) as f32 * ROW_H) {
                    return Some(Hit::Set(i));
                }
            }
        }
        let set = self.sets.get(self.set)?;
        if !(DIVIDER + 3.0..W - 6.0).contains(&x) {
            return None;
        }
        if on_row(NAME_Y) {
            return Some(Hit::Name);
        }
        for (i, _, bx, bw) in button_positions() {
            if on_row(BUTTON_Y) && (bx..bx + bw).contains(&x) {
                return Some(Hit::Button(i));
            }
        }
        let first = self.first_bot(set);
        for i in (first..set.bots.len()).take(BOT_LINES) {
            if on_row(BOT_Y + (i - first) as f32 * ROW_H) {
                let column = COLS.iter().rposition(|&cx| x >= cx).unwrap_or(0);
                return Some(Hit::Bot(i, column));
            }
        }
        None
    }

    /// Like Zone Admin: click a cell to select it, again to cycle it.
    /// Right click cycles backwards.
    pub fn click(&mut self, x: f32, y: f32, reverse: bool) -> EditorResult {
        let (ox, oy) = Self::origin();
        self.click_local(x - ox, y - oy, reverse)
    }

    fn click_local(&mut self, x: f32, y: f32, reverse: bool) -> EditorResult {
        let Some(hit) = self.hit_local(x, y) else {
            return EditorResult::None;
        };
        self.status = None;
        self.typing = false;
        match hit {
            Hit::Key(key) if !reverse => return self.handle(key),
            Hit::Set(i) if !reverse => {
                if self.set != i {
                    self.bot_scroll = 0;
                    self.last_bot = None;
                }
                self.set = i;
                self.in_bots = false;
                return self.handle(EditorKey::Enter);
            }
            Hit::Name => {
                self.in_bots = true;
                self.row = 0;
                self.column = 0;
            }
            Hit::Bot(i, c) => {
                let again = self.in_bots && self.current() == Row::Bot(i) && self.column == c;
                self.in_bots = true;
                self.row = i + 1;
                self.column = c;
                self.last_bot = Some(i);
                if c != 0 && (again || reverse) {
                    return self.handle(if reverse {
                        EditorKey::Left
                    } else {
                        EditorKey::Right
                    });
                }
            }
            Hit::Button(c) if !reverse => {
                self.in_bots = true;
                self.row = self.rows().len() - 1;
                self.column = c;
                let before = self.sets[self.set].bots.len();
                let result = self.handle(EditorKey::Enter);
                if self.sets[self.set].bots.len() > before {
                    self.row = before + 1;
                    self.column = 1;
                    self.last_bot = Some(before);
                    self.follow();
                }
                return result;
            }
            _ => {}
        }
        self.follow();
        EditorResult::None
    }

    /// Keep the chosen set and bot in view.
    fn follow(&mut self) {
        if self.set < self.set_scroll {
            self.set_scroll = self.set;
        } else if self.set >= self.set_scroll + SET_LINES {
            self.set_scroll = self.set + 1 - SET_LINES;
        }
        if let (true, Row::Bot(i)) = (self.in_bots, self.current()) {
            if i < self.bot_scroll {
                self.bot_scroll = i;
            } else if i >= self.bot_scroll + BOT_LINES {
                self.bot_scroll = i + 1 - BOT_LINES;
            }
        }
    }

    /// Rows of the chosen set's side.
    pub fn rows(&self) -> Vec<Row> {
        let n = self.sets.get(self.set).map_or(0, |s| s.bots.len());
        std::iter::once(Row::Name)
            .chain((0..n).map(Row::Bot))
            .chain([Row::Buttons])
            .collect()
    }

    fn current(&self) -> Row {
        let r = self.rows();
        r[self.row.min(r.len() - 1)]
    }

    fn changed(&mut self) {
        if let Some(c) = self.changed_sets.get_mut(self.set) {
            *c = true;
        }
        self.warned = false;
    }

    /// Whether any set has unsaved changes.
    pub fn dirty(&self) -> bool {
        self.changed_sets.iter().any(|c| *c)
    }

    /// These sets were saved.
    pub fn saved(&mut self, which: &[usize]) {
        for &i in which {
            if i < self.sets.len() {
                self.changed_sets[i] = false;
                self.original[i] = Some(self.sets[i].name.clone());
            }
        }
        self.warned = false;
        self.status = Some("Saved to the bots folder.".into());
    }

    /// The file a renamed set was saved under before (to remove it when
    /// the set is saved under its new name).
    pub fn old_file(&self, i: usize) -> Option<String> {
        let old = file_name(self.original.get(i)?.as_ref()?);
        (old != file_name(&self.sets[i].name)).then_some(old)
    }

    /// Problems found in the bot files, shown on the help line.
    pub fn show_problems(&mut self, problems: &[String]) {
        if let Some(first) = problems.first() {
            let n = problems.len();
            let s = if n == 1 { "" } else { "s" };
            self.status = Some(format!("{n} problem{s} in bot files: {first}"));
        }
    }

    /// Why set `i` can't be saved yet, if it can't.
    fn save_problem(&self, i: usize) -> Option<String> {
        let set = &self.sets[i];
        let file = file_name(&set.name);
        if file == ".txt" {
            return Some("Give the set a name with letters or numbers before saving.".into());
        }
        if set.bots.iter().any(|b| b.name.trim().is_empty()) {
            return Some("Every bot needs a name before saving.".into());
        }
        if let Some(other) = self
            .sets
            .iter()
            .enumerate()
            .find(|(j, o)| *j != i && file_name(&o.name) == file)
        {
            return Some(format!(
                "Another set ({}) saves to the same file name; choose another name.",
                other.1.name
            ));
        }
        None
    }

    /// Show a message on the help line (until the next key).
    pub fn set_status(&mut self, m: String) {
        self.status = Some(m);
    }

    pub fn handle(&mut self, key: EditorKey) -> EditorResult {
        let before = self.set;
        let r = self.handle_key(key);
        if self.set != before {
            self.bot_scroll = 0;
            self.last_bot = None;
        }
        self.follow();
        r
    }

    fn handle_key(&mut self, key: EditorKey) -> EditorResult {
        self.status = None;
        self.typing = false;
        match key {
            EditorKey::Back => {
                if self.dirty() && !self.warned {
                    self.warned = true;
                    self.status = Some("Unsaved changes: Ctrl+S saves, Esc again leaves.".into());
                    return EditorResult::None;
                }
                return EditorResult::Close;
            }
            EditorKey::Save => {
                let which: Vec<usize> = (0..self.sets.len())
                    .filter(|&i| self.changed_sets[i])
                    .collect();
                if which.is_empty() {
                    self.status = Some("No changes to save.".into());
                    return EditorResult::None;
                }
                if let Some((i, why)) = which
                    .iter()
                    .find_map(|&i| self.save_problem(i).map(|w| (i, w)))
                {
                    self.set = i;
                    self.status = Some(why);
                    return EditorResult::None;
                }
                return EditorResult::Save(which);
            }
            EditorKey::Tab => {
                self.in_bots = !self.in_bots && self.set < self.sets.len();
                self.row = 0;
                self.column = 0;
                return EditorResult::None;
            }
            _ => {}
        }
        if !self.in_bots {
            match key {
                EditorKey::Up => self.set = self.set.saturating_sub(1),
                EditorKey::Down => self.set = (self.set + 1).min(self.sets.len()),
                EditorKey::Enter | EditorKey::Right => {
                    if self.set == self.sets.len() {
                        let name = (1..)
                            .map(|k| format!("New set {k}"))
                            .find(|n| !self.sets.iter().any(|s| s.name.eq_ignore_ascii_case(n)))
                            .expect("a free name");
                        let mut set = BotSet {
                            name,
                            bots: Vec::new(),
                        };
                        set.bots.push(BotSpec {
                            name: ship_name(&set, SHIPS[0]),
                            ship: SHIPS[0],
                            freq: Freq::Auto,
                            skill: Skill::Normal,
                            behaviour: Behaviour::PubFighter,
                        });
                        self.sets.push(set);
                        self.changed_sets.push(false);
                        self.original.push(None);
                        self.set = self.sets.len() - 1;
                        self.changed();
                    }
                    self.in_bots = true;
                    self.row = 0;
                    self.column = 0;
                }
                _ => {}
            }
            return EditorResult::None;
        }
        let count = self.rows().len();
        match key {
            EditorKey::Up | EditorKey::Down => {
                self.row = if key == EditorKey::Up {
                    self.row.saturating_sub(1)
                } else {
                    (self.row + 1).min(count - 1)
                };
                if !matches!(self.current(), Row::Bot(_)) {
                    self.column = 0;
                }
                return EditorResult::None;
            }
            _ => {}
        }
        let up = key == EditorKey::Right;
        let side = matches!(key, EditorKey::Left | EditorKey::Right);
        let set = self.set;
        match (self.current(), key) {
            (Row::Bot(i), _) if side => {
                self.last_bot = Some(i);
                let b = &mut self.sets[set].bots[i];
                match self.column {
                    0 => return EditorResult::None,
                    1 => b.set_ship(cycle(&SHIPS, b.ship, up)),
                    2 => b.freq = b.freq.step(up),
                    3 => b.skill = cycle(&Skill::ALL, b.skill, up),
                    _ => b.set_behaviour(cycle(&Behaviour::ALL, b.behaviour, up)),
                }
                self.changed();
            }
            (Row::Bot(i), EditorKey::Enter) => {
                self.last_bot = Some(i);
                self.column = (self.column + 1) % COLUMNS;
            }
            (Row::Bot(i), EditorKey::Delete) => {
                self.remove(i);
            }
            (Row::Buttons, _) if side => {
                self.column = if up {
                    (self.column + 1).min(BUTTONS.len() - 1)
                } else {
                    self.column.saturating_sub(1)
                };
            }
            (Row::Buttons, EditorKey::Enter) => self.press(),
            _ => {}
        }
        EditorResult::None
    }

    fn remove(&mut self, i: usize) {
        let set = &mut self.sets[self.set];
        if i < set.bots.len() {
            let b = set.bots.remove(i);
            self.status = Some(format!("{} removed.", b.name));
            self.last_bot = None;
            self.row = self.row.min(self.rows().len() - 1);
            self.changed();
        }
    }

    fn press(&mut self) {
        let set = self.set;
        match self.column {
            0 => {
                let s = &mut self.sets[set];
                let spec = BotSpec {
                    name: ship_name(s, SHIPS[0]),
                    ship: SHIPS[0],
                    freq: Freq::Auto,
                    skill: Skill::Normal,
                    behaviour: Behaviour::PubFighter,
                };
                self.status = Some(format!("{} added.", spec.name));
                s.bots.push(spec);
                self.changed();
            }
            1 => match self.last_bot.filter(|&i| i < self.sets[set].bots.len()) {
                Some(i) => {
                    let s = &mut self.sets[set];
                    let mut copy = s.bots[i].clone();
                    copy.name = ship_name(s, copy.ship);
                    self.status = Some(format!("Copied as {}.", copy.name));
                    s.bots.push(copy);
                    self.changed();
                }
                None => self.status = Some("First select a bot's row, then Copy.".into()),
            },
            _ => match self.last_bot {
                Some(i) => self.remove(i),
                None => self.status = Some("First select a bot's row, then Remove.".into()),
            },
        }
    }

    /// A typed letter: changes the set's name or the chosen bot's name.
    pub fn type_char(&mut self, c: char) {
        if !self.in_bots || c.is_control() || c == ',' || c == '=' {
            return;
        }
        let set = self.set;
        // On a bot's Freq: digits type the frequency (0-9999).
        if let (Row::Bot(i), 2, Some(d)) = (self.current(), self.column, c.to_digit(10)) {
            let b = &mut self.sets[set].bots[i];
            let from = if self.typing { b.freq } else { Freq::Auto };
            b.freq = from.type_digit(d as u8);
            self.typing = true;
            self.changed();
            return;
        }
        match self.current() {
            Row::Name if self.sets[set].name.chars().count() < MAX_SET_NAME => {
                self.sets[set].name.push(c)
            }
            Row::Bot(i)
                if self.column == 0 && self.sets[set].bots[i].name.chars().count() < MAX_NAME =>
            {
                self.sets[set].bots[i].name.push(c)
            }
            _ => return,
        }
        self.changed();
    }

    pub fn backspace(&mut self) {
        if !self.in_bots {
            return;
        }
        let set = self.set;
        match self.current() {
            Row::Name => {
                self.sets[set].name.pop();
            }
            Row::Bot(i) if self.column == 0 => {
                self.sets[set].bots[i].name.pop();
            }
            Row::Bot(i) if self.column == 2 => {
                let b = &mut self.sets[set].bots[i];
                b.freq = b.freq.erase();
                self.typing = true;
            }
            _ => return,
        }
        self.changed();
    }

    /// The help line: a message, or what the chosen bot's behaviour does.
    pub fn help_line(&self) -> String {
        if let Some(s) = &self.status {
            return s.clone();
        }
        if !self.in_bots {
            return if self.set == self.sets.len() {
                "Click + New set or press Enter to make a set.".into()
            } else {
                "Click a set to edit it. Saved sets are available in Zone Admin in any arena."
                    .into()
            };
        }
        match self.current() {
            Row::Bot(i) => self.sets[self.set].bots[i].behaviour.help().to_string(),
            Row::Name => "Type to rename the set; Backspace erases.".into(),
            Row::Buttons if self.column > 0 => {
                match self.last_bot.and_then(|i| self.sets[self.set].bots.get(i)) {
                    Some(b) => format!(
                        "{} works on {} (the bot you last worked on).",
                        BUTTONS[self.column], b.name
                    ),
                    None => format!(
                        "{}: first select a bot's row, then click this button.",
                        BUTTONS[self.column]
                    ),
                }
            }
            Row::Buttons => "Click Add bot, Copy or Remove. Del on a bot removes it.".into(),
        }
    }

    /// Draw the editor in the middle of the screen (UI coordinates).
    pub fn draw(&self, font: &BitmapFont) {
        let (ox, oy) = Self::origin();
        let text = |s: &str, x: f32, y: f32, c: TextColour| font.draw(s, ox + x, oy + y, c);
        let fill =
            |x: f32, y: f32, w: f32, h: f32, c: Color| draw_rectangle(ox + x, oy + y, w, h, c);
        let line_c = Color::from_rgba(132, 132, 132, 255);
        let hl = Color::from_rgba(24, 57, 16, 255);
        fill(3.0, 3.0, W, H, BLACK);
        ui::tube_frame(Rect::new(ox, oy, W, H), Color::from_rgba(10, 25, 10, 255));
        let title = "-= Engineering: Bot Editor =-";
        text(
            title,
            ((W - title.len() as f32 * 8.0) / 2.0).floor(),
            7.0,
            TextColour::Green,
        );
        fill(3.0, 21.0, W - 6.0, 1.0, line_c);
        fill(DIVIDER, 24.0, 1.0, 298.0 - 26.0, line_c);
        fill(3.0, 298.0, W - 6.0, 1.0, line_c);

        // Left: the library.
        text("Saved bot sets", 10.0, 28.0, TextColour::Crimson);
        for i in (0..=self.sets.len()).skip(self.set_scroll).take(SET_LINES) {
            let y = SET_Y + (i - self.set_scroll) as f32 * ROW_H;
            let chosen = i == self.set;
            if chosen {
                fill(8.0, y - 1.0, DIVIDER - 11.0, ROW_H, hl);
            }
            let label = match self.sets.get(i) {
                Some(s) => fit(&s.name, 18),
                None => "+ New set".into(),
            };
            let c = match (chosen, self.in_bots, i == self.sets.len()) {
                (true, false, _) => TextColour::Yellow,
                (true, true, _) => TextColour::White,
                (_, _, true) => TextColour::Green,
                _ => TextColour::Green,
            };
            text(&label, 10.0, y, c);
        }

        // Right: the chosen set.
        if let Some(set) = self.sets.get(self.set) {
            let selected = self.in_bots.then(|| self.current());
            let mut y = NAME_Y;
            let row_bg = |r: Row, y: f32| {
                if selected == Some(r) {
                    fill(DIVIDER + 3.0, y - 1.0, W - DIVIDER - 9.0, ROW_H, hl);
                }
            };
            row_bg(Row::Name, y);
            text("Set", COLS[0], y, TextColour::Crimson);
            let cursor = if selected == Some(Row::Name) && (get_time() * 2.0) as i64 % 2 == 0 {
                "_"
            } else {
                ""
            };
            text(
                &format!("{}{cursor}", set.name),
                210.0,
                y,
                TextColour::Yellow,
            );
            y += ROW_H * 1.5;
            for (h, x) in ["Bot", "Ship", "Freq", "Skill", "Behaviour"]
                .iter()
                .zip(COLS)
            {
                text(h, x, y, TextColour::Crimson);
            }
            y = BOT_Y;
            // Up to BOT_LINES bot lines, scrolled by the wheel or to keep
            // the chosen one in view.
            let first = self.first_bot(set);
            for (i, b) in set.bots.iter().enumerate().skip(first).take(BOT_LINES) {
                row_bg(Row::Bot(i), y);
                let is_sel = selected == Some(Row::Bot(i));
                let cursor = if is_sel && self.column == 0 && (get_time() * 2.0) as i64 % 2 == 0 {
                    "_"
                } else {
                    ""
                };
                let fields = [
                    format!("{}{cursor}", b.name),
                    b.ship.section_name().to_string(),
                    b.freq.text(),
                    b.skill.name().to_string(),
                    b.behaviour.shown_name(b.ship).to_string(),
                ];
                for (c, f) in fields.iter().enumerate() {
                    let colour = if is_sel && c == self.column {
                        TextColour::Yellow
                    } else {
                        TextColour::Green
                    };
                    text(f, COLS[c], y, colour);
                }
                y += ROW_H;
            }
            let by = BUTTON_Y;
            row_bg(Row::Buttons, by);
            for (c, label, bx, _) in button_positions() {
                let on = selected == Some(Row::Buttons) && self.column == c;
                text(
                    &format!("[ {label} ]"),
                    bx,
                    by,
                    if on {
                        TextColour::Yellow
                    } else {
                        TextColour::Green
                    },
                );
            }
        }

        for (i, l) in wrap(&self.help_line(), 71).iter().take(2).enumerate() {
            text(l, 8.0, 305.0 + i as f32 * ROW_H, TextColour::Green);
        }
        for (label, key, x) in FOOTER {
            text(
                label,
                x,
                FOOTER_Y,
                if key == EditorKey::Save && self.dirty() {
                    TextColour::Yellow
                } else {
                    TextColour::Green
                },
            );
        }
        let footer = "Click again: cycle | Right click: reverse | Ctrl+S";
        text(
            footer,
            ((W - footer.len() as f32 * 8.0) / 2.0).floor(),
            FOOTER_Y,
            TextColour::White,
        );
    }
}

/// Split text into lines of at most `n` letters, at spaces.
fn wrap(s: &str, n: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let last = lines.last_mut().expect("one line");
        if !last.is_empty() && last.len() + 1 + word.len() > n {
            lines.push(word.to_string());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    lines
}

fn fit(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 3).collect::<String>() + "..."
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bots::set::builtin_sets;
    use sim::settings::ShipKind;

    fn editor() -> BotEditor {
        BotEditor::new(builtin_sets())
    }

    /// Choose list entry `i` and go to the set's bots.
    fn open_set(e: &mut BotEditor, i: usize) {
        e.set = i;
        e.handle(EditorKey::Enter);
        assert!(e.in_bots);
    }

    #[test]
    fn long_lists_scroll_with_the_wheel() {
        let base = builtin_sets();
        let mut many = Vec::new();
        for i in 0..30 {
            let mut s = base[0].clone();
            s.name = format!("Set {i:02}");
            many.push(s);
        }
        let mut e = BotEditor::new(many);
        e.wheel(true, 5);
        assert_eq!(e.set_scroll, 5, "the sets list scrolls");
        e.wheel(true, -50);
        assert_eq!(e.set_scroll, 0);
        e.wheel(true, 500);
        assert_eq!(e.set_scroll, 31 - SET_LINES, "stops at + New set");
        e.wheel(true, -500);
        for _ in 0..25 {
            e.handle(EditorKey::Down);
        }
        assert!(
            e.set_scroll + SET_LINES > 25,
            "the chosen set stays in view"
        );
        // A set with many bots: the bot list scrolls too.
        let mut big = base[0].clone();
        while big.bots.len() < 40 {
            let b = big.bots[0].clone();
            big.bots.push(b);
        }
        let mut e = BotEditor::new(vec![big]);
        open_set(&mut e, 0);
        e.wheel(false, 7);
        assert_eq!(e.bot_scroll, 7);
        e.wheel(false, 500);
        assert_eq!(e.bot_scroll, 40 - BOT_LINES);
    }

    #[test]
    fn mouse_edits_and_saves_roster_for_zone_admin() {
        let mut e = BotEditor::new(Vec::new());
        e.click_local(10.0, SET_Y, false);
        assert_eq!(e.sets.len(), 1);
        e.click_local(220.0, NAME_Y, false);
        for _ in 0..20 {
            e.backspace();
        }
        for c in "Sniper roster".chars() {
            e.type_char(c);
        }
        let ship_x = COLS[1] + 2.0;
        e.click_local(ship_x, BOT_Y, false);
        e.click_local(ship_x, BOT_Y, false);
        assert_eq!(e.sets[0].bots[0].ship, ShipKind::Javelin);
        e.click_local(ship_x, BOT_Y, true);
        assert_eq!(e.sets[0].bots[0].ship, ShipKind::Warbird);
        let freq_x = COLS[2] + 2.0;
        e.click_local(freq_x, BOT_Y, false);
        e.click_local(freq_x, BOT_Y, false);
        assert_eq!(e.sets[0].bots[0].freq, Freq::Fixed(0));
        e.type_char('7');
        assert_eq!(e.sets[0].bots[0].freq, Freq::Fixed(7));
        let buttons: Vec<_> = button_positions().collect();
        e.click_local(buttons[0].2 + 2.0, BUTTON_Y, false);
        assert_eq!(e.sets[0].bots.len(), 2);
        assert_eq!(e.current(), Row::Bot(1));
        e.click_local(ship_x, BOT_Y + ROW_H, false);
        e.click_local(ship_x, BOT_Y + ROW_H, false);
        assert_eq!(e.sets[0].bots[1].ship, ShipKind::Spider);
        e.click_local(buttons[1].2 + 2.0, BUTTON_Y, false);
        assert_eq!(e.sets[0].bots.len(), 3);
        e.click_local(buttons[2].2 + 2.0, BUTTON_Y, false);
        assert_eq!(e.sets[0].bots.len(), 2);
        assert_eq!(
            e.click_local(10.0, FOOTER_Y, false),
            EditorResult::Save(vec![0])
        );
        let dir = std::env::temp_dir().join(format!("ssr-mouse-roster-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::bot_files::save_set_in(&dir, &e.sets[0]).unwrap();
        let (library, problems) = crate::bot_files::library_in(&dir);
        assert!(problems.is_empty());
        let roster = library.iter().find(|s| s.name == "Sniper roster").unwrap();
        assert_eq!(roster, &e.sets[0]);
        let mut lineup = bots::lineup::Lineup::default();
        assert_eq!(
            crate::zone_admin::load_into(&mut lineup, roster, crate::zone_admin::Page::Bots, true),
            2
        );
        assert_eq!(lineup.bots[0].spec.freq, Freq::Fixed(7));
        assert_eq!(lineup.bots[1].spec.ship, ShipKind::Spider);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mouse_hits_scrolled_bot_and_set_rows() {
        let mut set = builtin_sets()[0].clone();
        while set.bots.len() < 30 {
            set.bots.push(set.bots[0].clone());
        }
        let mut e = BotEditor::new(vec![set; 25]);
        e.wheel(true, 7);
        e.click_local(10.0, SET_Y, false);
        assert_eq!(e.set, 7);
        e.wheel(false, 5);
        e.click_local(COLS[1] + 2.0, BOT_Y, false);
        assert_eq!(e.current(), Row::Bot(5));
        let old = e.sets[7].bots[5].ship;
        e.click_local(COLS[1] + 2.0, BOT_Y, false);
        assert_ne!(e.sets[7].bots[5].ship, old);
        assert!(!e.changed_sets[0]);
        assert!(e.changed_sets[7]);
    }

    #[test]
    fn new_set_has_one_bot() {
        let mut e = editor();
        e.set = e.sets.len(); // "+ New set"
        e.handle(EditorKey::Enter);
        // The four built-in sets, then the new one.
        assert_eq!(e.sets.len(), 5);
        assert_eq!(e.sets[4].name, "New set 1");
        assert_eq!(e.sets[4].bots.len(), 1);
        let b = &e.sets[4].bots[0];
        assert_eq!(
            (b.ship, b.skill, b.behaviour),
            (ShipKind::Warbird, Skill::Normal, Behaviour::PubFighter)
        );
        assert!(e.dirty() && e.in_bots);
    }

    #[test]
    fn add_copy_remove() {
        let mut e = editor();
        open_set(&mut e, 1); // 1v1 duelist
        e.row = e.rows().len() - 1; // buttons
        e.column = 0;
        e.handle(EditorKey::Enter); // Add bot
        assert_eq!(e.sets[1].bots.len(), 2);
        assert_eq!(e.sets[1].bots[1].name, "Warbird 1");
        e.row = 2; // second bot
        e.handle(EditorKey::Enter); // working on it
        e.row = e.rows().len() - 1;
        e.column = 1;
        e.handle(EditorKey::Enter); // Copy
        assert_eq!(e.sets[1].bots.len(), 3);
        assert_eq!(e.sets[1].bots[2].name, "Warbird 2");
        e.row = 1;
        e.handle(EditorKey::Delete);
        assert_eq!(e.sets[1].bots.len(), 2);
        assert_eq!(e.sets[1].bots[0].name, "Warbird 1");
    }

    #[test]
    fn editing_cycles_values() {
        let mut e = editor();
        open_set(&mut e, 0);
        e.row = 1; // Raptor
        e.column = 1; // Ship
        e.handle(EditorKey::Right);
        assert_eq!(e.sets[0].bots[0].ship, ShipKind::Javelin);
        e.handle(EditorKey::Enter); // to Freq
        e.handle(EditorKey::Left);
        e.handle(EditorKey::Left);
        assert_eq!(e.sets[0].bots[0].freq, Freq::Auto);
        e.handle(EditorKey::Enter); // Skill
        e.handle(EditorKey::Left);
        assert_eq!(e.sets[0].bots[0].skill, Skill::Normal);
        e.handle(EditorKey::Enter); // Behaviour
        e.handle(EditorKey::Left);
        assert_eq!(
            e.sets[0].bots[0].behaviour,
            Behaviour::ZeroTurret,
            "wraps to the last"
        );
        e.handle(EditorKey::Enter);
        assert_eq!(e.column, 0, "back to the name");
    }

    #[test]
    fn freq_types_and_steps_past_9() {
        let mut e = editor();
        open_set(&mut e, 0);
        e.row = 1;
        e.column = 2; // Freq
        for c in "8025".chars() {
            e.type_char(c);
        }
        assert_eq!(e.sets[0].bots[0].freq, Freq::Fixed(8025));
        e.backspace();
        assert_eq!(e.sets[0].bots[0].freq, Freq::Fixed(802));
        e.handle(EditorKey::Right);
        assert_eq!(e.sets[0].bots[0].freq, Freq::Fixed(803));
        e.type_char('5');
        assert_eq!(e.sets[0].bots[0].freq, Freq::Fixed(5), "a new number");
        for _ in 0..6 {
            e.handle(EditorKey::Right);
        }
        assert_eq!(e.sets[0].bots[0].freq, Freq::Fixed(11), "past 9");
    }

    #[test]
    fn typing_a_name_max_12() {
        let mut e = editor();
        open_set(&mut e, 0);
        e.row = 1;
        e.column = 0;
        for _ in 0..6 {
            e.backspace();
        }
        assert_eq!(e.sets[0].bots[0].name, "");
        for c in "Supercalifragilistic".chars() {
            e.type_char(c);
        }
        assert_eq!(e.sets[0].bots[0].name, "Supercalifra");
        // Typing on another column does nothing.
        e.column = 1;
        e.type_char('x');
        assert_eq!(e.sets[0].bots[0].name, "Supercalifra");
        // The set's name row takes typing too.
        e.row = 0;
        e.backspace();
        assert_eq!(e.sets[0].name, "SVS pub (8");
    }

    #[test]
    fn save_returns_index_and_clears_dirty() {
        let mut e = editor();
        open_set(&mut e, 2);
        e.row = 1;
        e.column = 3;
        e.handle(EditorKey::Right);
        assert!(e.dirty());
        assert_eq!(e.handle(EditorKey::Save), EditorResult::Save(vec![2]));
        e.saved(&[2]);
        assert!(!e.dirty());
    }

    #[test]
    fn edits_to_two_sets_are_both_saved() {
        let mut e = editor();
        open_set(&mut e, 0);
        e.row = 1;
        e.column = 3;
        e.handle(EditorKey::Right); // set 0 changed
        e.handle(EditorKey::Tab);
        e.handle(EditorKey::Down);
        e.handle(EditorKey::Enter); // set 1
        e.row = 1;
        e.column = 3;
        e.handle(EditorKey::Right); // set 1 changed
        assert_eq!(e.handle(EditorKey::Save), EditorResult::Save(vec![0, 1]));
        e.saved(&[1]);
        assert!(e.dirty(), "set 0 is still unsaved");
        assert_eq!(
            e.handle(EditorKey::Back),
            EditorResult::None,
            "warns before losing it"
        );
    }

    #[test]
    fn copy_takes_the_bot_worked_on() {
        let mut e = editor();
        open_set(&mut e, 0);
        e.row = 1;
        e.column = 3;
        e.handle(EditorKey::Right); // working on Raptor
        while e.rows()[e.row] != Row::Buttons {
            e.handle(EditorKey::Down);
        }
        e.handle(EditorKey::Right); // Copy
        e.handle(EditorKey::Enter);
        assert_eq!(e.sets[0].bots.last().unwrap().ship, e.sets[0].bots[0].ship);
        assert_eq!(e.sets[0].bots.len(), 9);
        assert_eq!(e.sets[0].bots[8].skill, e.sets[0].bots[0].skill);
    }

    #[test]
    fn unusable_names_are_not_saved() {
        let mut e = editor();
        open_set(&mut e, 1);
        e.row = 0;
        for _ in 0..20 {
            e.backspace();
        }
        e.type_char('!');
        assert_eq!(e.handle(EditorKey::Save), EditorResult::None);
        assert_eq!(
            e.help_line(),
            "Give the set a name with letters or numbers before saving."
        );
        e.type_char('A');
        e.row = 1;
        e.column = 0;
        for _ in 0..12 {
            e.backspace();
        }
        assert_eq!(e.handle(EditorKey::Save), EditorResult::None);
        assert_eq!(e.help_line(), "Every bot needs a name before saving.");
    }

    #[test]
    fn same_file_as_another_set_is_refused() {
        let mut e = editor();
        open_set(&mut e, 1);
        e.row = 0;
        for _ in 0..20 {
            e.backspace();
        }
        for c in "SVS pub 8".chars() {
            e.type_char(c);
        }
        assert_eq!(e.handle(EditorKey::Save), EditorResult::None);
        assert_eq!(
            e.help_line(),
            "Another set (SVS pub (8)) saves to the same file name; choose another name."
        );
    }

    #[test]
    fn renamed_set_remembers_its_old_file() {
        let mut e = editor();
        open_set(&mut e, 1);
        e.row = 0;
        e.type_char('X');
        assert_eq!(e.old_file(1), Some("1v1-duelist.txt".to_string()));
        e.saved(&[1]);
        assert_eq!(e.old_file(1), None);
    }

    #[test]
    fn problems_show_when_opened() {
        let mut e = editor();
        e.show_problems(&[
            "a.txt: Line 1: x".into(),
            "b.txt: has no Name= line, skipped".into(),
        ]);
        assert_eq!(e.help_line(), "2 problems in bot files: a.txt: Line 1: x");
    }

    #[test]
    fn esc_with_unsaved_warns_once() {
        let mut e = editor();
        assert_eq!(e.handle(EditorKey::Back), EditorResult::Close);
        let mut e = editor();
        open_set(&mut e, 0);
        e.row = 1;
        e.column = 2;
        e.handle(EditorKey::Right);
        assert_eq!(e.handle(EditorKey::Back), EditorResult::None);
        assert_eq!(
            e.help_line(),
            "Unsaved changes: Ctrl+S saves, Esc again leaves."
        );
        assert_eq!(e.handle(EditorKey::Back), EditorResult::Close);
    }

    #[test]
    fn tab_switches_list_and_bots() {
        let mut e = editor();
        e.handle(EditorKey::Down);
        assert_eq!(e.set, 1);
        e.handle(EditorKey::Tab);
        assert!(e.in_bots);
        e.handle(EditorKey::Tab);
        assert!(!e.in_bots);
    }

    #[test]
    fn help_shows_behaviour() {
        let mut e = editor();
        open_set(&mut e, 2);
        e.row = 1;
        assert_eq!(e.help_line(), Behaviour::Turret.help());
    }
}
