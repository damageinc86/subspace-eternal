//! Engineering > Ship settings editor's first window, in the hangar: the
//! settings sets in `conf\`, and "New set..." (start from the built-in SVS
//! or Trench Wars settings or a copy of a set, then type a name).

use super::sets::{self, SetEntry};
use crate::bot_editor::EditorKey;
use crate::ui::{fit_text, BitmapFont};
use std::path::{Path, PathBuf};

/// What the hangar must do after a key or click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerResult {
    Open { name: String, file: PathBuf },
    Close,
}

/// A line of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerRow {
    pub text: String,
    pub choosable: bool,
    pub selected: bool,
    /// Shown after the text (why a set can't be opened).
    pub note: Option<String>,
}

/// Which page the window shows.
enum Page {
    /// The sets, then "New set...".
    Sets,
    /// What a new set starts from: the templates, then each set.
    Sources,
    /// Typing the new set's name; `source` indexes [`Picker::sources`].
    Name { source: usize, text: String },
}

pub struct Picker {
    dir: PathBuf,
    sets: Vec<SetEntry>,
    page: Page,
    line: usize,
    /// Rows scrolled past (the mouse wheel, or following the chosen line).
    scroll: usize,
    height: f32,
    problem: Option<String>,
}

const NEW_SET: &str = "New set...";

impl Picker {
    pub fn new(dir: &Path) -> Picker {
        Picker {
            dir: dir.to_path_buf(),
            sets: sets::list(dir),
            page: Page::Sets,
            line: 0,
            scroll: 0,
            height: Self::MIN_HEIGHT,
            problem: None,
        }
    }

    pub fn fit_screen(&mut self, ui_height: f32) {
        let height = (ui_height * 0.85)
            .floor()
            .max(Self::MIN_HEIGHT)
            .min(ui_height);
        if height != self.height {
            let selection_was_visible =
                (self.scroll..self.scroll + self.visible_rows()).contains(&self.line);
            self.height = height;
            self.wheel(0);
            if selection_was_visible {
                self.follow();
            }
        }
    }

    /// Rows that fit in the window.
    fn visible_rows(&self) -> usize {
        ((self.height - 30.0 - Self::ROWS_TOP) / Self::ROW_H) as usize
    }

    /// The first row shown.
    #[cfg(test)]
    pub fn first_visible(&self) -> usize {
        self.scroll
    }

    /// The mouse wheel: scroll `rows` (down when positive), within the list
    /// (owner, 2026-12-09: every list scrolls with the wheel).
    pub fn wheel(&mut self, rows: i32) {
        let max = self.rows().len().saturating_sub(self.visible_rows()) as i64;
        self.scroll = (self.scroll as i64 + rows as i64).clamp(0, max) as usize;
    }

    /// Keep the chosen line in view.
    fn follow(&mut self) {
        let v = self.visible_rows().max(1);
        if self.line < self.scroll {
            self.scroll = self.line;
        } else if self.line >= self.scroll + v {
            self.scroll = self.line + 1 - v;
        }
    }

    pub fn title(&self) -> &'static str {
        match self.page {
            Page::Sets => "-= Engineering: Ship Settings Editor =-",
            Page::Sources => "-= New set: start from =-",
            Page::Name { .. } => "-= New set: name =-",
        }
    }

    /// Starting points for a new set: (label, settings text or the file
    /// to copy).
    fn sources(&self) -> Vec<(String, Source)> {
        let mut out: Vec<(String, Source)> = sets::templates()
            .iter()
            .map(|(label, text)| (label.to_string(), Source::Text(text)))
            .collect();
        for set in &self.sets {
            if let Some(f) = &set.file {
                out.push((format!("Copy of {}", set.name), Source::File(f.clone())));
            }
        }
        out
    }

    pub fn rows(&self) -> Vec<PickerRow> {
        let mut rows: Vec<PickerRow> = match self.page {
            Page::Sets => self
                .sets
                .iter()
                .map(|s| PickerRow {
                    text: s.name.clone(),
                    choosable: s.file.is_some(),
                    selected: false,
                    note: s.problem.clone(),
                })
                .chain(std::iter::once(PickerRow {
                    text: NEW_SET.into(),
                    choosable: true,
                    selected: false,
                    note: None,
                }))
                .collect(),
            Page::Sources => self
                .sources()
                .into_iter()
                .map(|(text, _)| PickerRow {
                    text,
                    choosable: true,
                    selected: false,
                    note: None,
                })
                .collect(),
            Page::Name { .. } => Vec::new(),
        };
        if let Some(r) = rows.get_mut(self.line) {
            r.selected = true;
        }
        rows
    }

    /// The name being typed for a new set, and the last problem with it.
    pub fn name_field(&self) -> Option<(&str, Option<&str>)> {
        match &self.page {
            Page::Name { text, .. } => Some((text, self.problem.as_deref())),
            _ => None,
        }
    }

    pub fn handle(&mut self, key: EditorKey) -> Option<PickerResult> {
        match key {
            EditorKey::Up | EditorKey::Down => {
                let rows = self.rows();
                let mut i = self.line;
                loop {
                    i = match key {
                        EditorKey::Up => i.checked_sub(1)?,
                        _ if i + 1 < rows.len() => i + 1,
                        _ => return None,
                    };
                    if rows[i].choosable {
                        self.line = i;
                        self.follow();
                        return None;
                    }
                }
            }
            EditorKey::Enter => self.choose(),
            EditorKey::Back => {
                self.problem = None;
                match self.page {
                    Page::Sets => return Some(PickerResult::Close),
                    Page::Sources => {
                        self.page = Page::Sets;
                        self.line = self.sets.len();
                    }
                    Page::Name { source, .. } => {
                        self.page = Page::Sources;
                        self.line = source;
                    }
                }
                self.scroll = 0;
                self.follow();
                None
            }
            _ => None,
        }
    }

    /// Enter on the selected line.
    fn choose(&mut self) -> Option<PickerResult> {
        match &self.page {
            Page::Sets => match self.sets.get(self.line) {
                Some(set) => set.file.clone().map(|file| PickerResult::Open {
                    name: set.name.clone(),
                    file,
                }),
                None => {
                    self.page = Page::Sources;
                    self.line = 0;
                    self.scroll = 0;
                    None
                }
            },
            Page::Sources => {
                self.page = Page::Name {
                    source: self.line,
                    text: String::new(),
                };
                None
            }
            Page::Name { source, text } => {
                let (name, source) = (text.clone(), *source);
                match self.create(&name, source) {
                    Ok(file) => {
                        crate::freeze_log::event(format_args!("ship editor new set {name}"));
                        Some(PickerResult::Open { name, file })
                    }
                    Err(e) => {
                        self.problem = Some(e);
                        None
                    }
                }
            }
        }
    }

    fn create(&self, name: &str, source: usize) -> Result<PathBuf, String> {
        let (_, src) = self
            .sources()
            .into_iter()
            .nth(source)
            .ok_or("That starting point is gone.")?;
        let text = match src {
            Source::Text(t) => t.to_owned(),
            Source::File(f) => sets::read(&f)?.text(),
        };
        sets::create(&self.dir, name, &text)
    }

    pub fn type_char(&mut self, c: char) {
        if let Page::Name { text, .. } = &mut self.page {
            if !c.is_control() && text.chars().count() < 40 {
                text.push(c);
                self.problem = None;
            }
        }
    }

    pub fn backspace(&mut self) {
        if let Page::Name { text, .. } = &mut self.page {
            text.pop();
            self.problem = None;
        }
    }

    /// A click on row `row` (as Enter on it).
    pub fn click(&mut self, row: usize) -> Option<PickerResult> {
        if self.rows().get(row).is_some_and(|r| r.choosable) {
            self.line = row;
            return self.choose();
        }
        None
    }

    const MIN_WIDTH: f32 = 420.0;
    const INSET: f32 = 12.0;
    const MIN_HEIGHT: f32 = 300.0;
    const ROWS_TOP: f32 = 30.0;
    const ROW_H: f32 = 14.0;

    fn width(&self, rows: &[PickerRow], ui_width: f32) -> f32 {
        let labels = rows.iter().map(|row| {
            BitmapFont::width(&row.text)
                + row
                    .note
                    .as_ref()
                    .map_or(0.0, |note| BitmapFont::width(note) + 16.0)
        });
        let problem = self.name_field().and_then(|(_, problem)| problem);
        let widest = labels
            .chain(problem.map(BitmapFont::width))
            .fold(BitmapFont::width(self.title()), f32::max);
        (widest + 2.0 * Self::INSET)
            .max(Self::MIN_WIDTH)
            .min(ui_width)
    }

    /// The window's top-left corner on the UI layer.
    fn origin(&self, width: f32) -> (f32, f32) {
        (
            ((crate::view::ui_w() - width) / 2.0).floor(),
            ((crate::view::ui_h() - self.height) / 2.0).floor().max(0.0),
        )
    }

    /// The row under UI-layer point `(x, y)`.
    pub fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        let rows = self.rows();
        let width = self.width(&rows, crate::view::ui_w());
        let (ox, oy) = self.origin(width);
        let (x, y) = (x - ox, y - oy);
        if !(0.0..width).contains(&x) || y < Self::ROWS_TOP {
            return None;
        }
        let i = ((y - Self::ROWS_TOP) / Self::ROW_H) as usize;
        if i >= self.visible_rows() {
            return None;
        }
        let i = i + self.scroll;
        (i < rows.len()).then_some(i)
    }

    pub fn draw(&mut self, font: &BitmapFont) {
        use crate::ui::{self, TextColour};
        use macroquad::prelude::*;
        self.fit_screen(crate::view::ui_h());
        let rows = self.rows();
        let width = self.width(&rows, crate::view::ui_w());
        let (ox, oy) = self.origin(width);
        let text = |s: &str, x: f32, y: f32, c: TextColour| {
            font.draw(fit_text(s, width - x - 6.0), ox + x, oy + y, c);
        };
        draw_rectangle(ox + 3.0, oy + 3.0, width, self.height, BLACK);
        ui::tube_frame(
            Rect::new(ox, oy, width, self.height),
            Color::from_rgba(10, 25, 10, 255),
        );
        let title = self.title();
        text(
            title,
            ((width - BitmapFont::width(title)) / 2.0).floor().max(6.0),
            7.0,
            TextColour::Green,
        );
        let line_c = Color::from_rgba(132, 132, 132, 255);
        draw_rectangle(ox + 3.0, oy + 21.0, width - 6.0, 1.0, line_c);
        let hl = Color::from_rgba(24, 57, 16, 255);
        for (i, r) in rows
            .iter()
            .enumerate()
            .skip(self.scroll)
            .take(self.visible_rows())
        {
            let y = Self::ROWS_TOP + (i - self.scroll) as f32 * Self::ROW_H;
            if r.selected {
                draw_rectangle(ox + 6.0, oy + y - 2.0, width - 12.0, Self::ROW_H, hl);
            }
            let colour = if !r.choosable {
                TextColour::Red
            } else if r.text == NEW_SET {
                TextColour::Yellow
            } else {
                TextColour::White
            };
            let note_width = r
                .note
                .as_ref()
                .map_or(0.0, |note| BitmapFont::width(note) + 16.0);
            let label = fit_text(&r.text, width - 2.0 * Self::INSET - note_width);
            text(label, Self::INSET, y, colour);
            if let Some(note) = &r.note {
                let gap = if label.is_empty() { 0.0 } else { 16.0 };
                text(
                    note,
                    Self::INSET + BitmapFont::width(label) + gap,
                    y,
                    TextColour::Red,
                );
            }
        }
        if let Some((name, problem)) = self.name_field() {
            text(
                "Name of the new set:",
                12.0,
                Self::ROWS_TOP,
                TextColour::White,
            );
            let columns = BitmapFont::columns(width - 2.0 * Self::INSET);
            let mut y = Self::ROWS_TOP + 20.0;
            let cursor = if ui::cursor_on() { "_" } else { "" };
            for row in ui::wrap_text(&format!("{name}{cursor}"), columns) {
                text(&row, Self::INSET, y, TextColour::Yellow);
                y += BitmapFont::H;
            }
            y += BitmapFont::H;
            if let Some(p) = problem {
                for row in ui::wrap_text(p, columns) {
                    if y + BitmapFont::H > self.height - 24.0 {
                        break;
                    }
                    text(&row, Self::INSET, y, TextColour::Red);
                    y += BitmapFont::H;
                }
            }
        }
        let help = match self.page {
            Page::Name { .. } => "Enter: create and open   Esc: back",
            _ => "Enter or click: choose   Esc: back",
        };
        draw_rectangle(ox + 3.0, oy + self.height - 24.0, width - 6.0, 1.0, line_c);
        text(help, 12.0, self.height - 18.0, TextColour::Green);
    }
}

/// Where a new set's text comes from.
enum Source {
    Text(&'static str),
    File(PathBuf),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-picker-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::write(d.join("a").join("a.conf"), "[Warbird]\n").unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        d
    }

    #[test]
    fn long_set_lists_scroll() {
        let d = scratch("scroll");
        for i in 0..80 {
            std::fs::create_dir_all(d.join(format!("s{i:02}"))).unwrap();
            std::fs::write(
                d.join(format!("s{i:02}")).join(format!("s{i:02}.conf")),
                "[Warbird]\n",
            )
            .unwrap();
        }
        let mut p = Picker::new(&d);
        p.fit_screen(720.0);
        let v = p.visible_rows();
        assert_eq!(v, 39);
        let n = p.rows().len();
        assert!(v < n, "more rows than fit");
        assert_eq!(p.first_visible(), 0);
        p.wheel(5);
        assert_eq!(p.first_visible(), 5, "the mouse wheel scrolls");
        p.wheel(-50);
        assert_eq!(p.first_visible(), 0, "stops at the top");
        p.wheel(500);
        assert_eq!(p.first_visible(), n - v, "stops at the end");
        p.fit_screen(1080.0);
        assert_eq!(p.visible_rows(), 61);
        assert_eq!(
            p.first_visible(),
            n - p.visible_rows(),
            "resize clamps the scroll"
        );
        p.fit_screen(720.0);
        p.wheel(-500);
        for _ in 0..50 {
            p.handle(EditorKey::Down);
        }
        assert!(p.first_visible() + v > 50, "the chosen line stays in view");
        p.fit_screen(280.0);
        assert_eq!(p.height, 280.0);
        assert!((p.first_visible()..p.first_visible() + p.visible_rows()).contains(&p.line));
    }

    fn texts(p: &Picker) -> Vec<String> {
        p.rows().into_iter().map(|r| r.text).collect()
    }

    #[test]
    fn lists_sets_then_new() {
        let d = scratch("list");
        let p = Picker::new(&d);
        assert_eq!(texts(&p), ["a", "b", "New set..."]);
        let rows = p.rows();
        assert!(rows[0].choosable && rows[0].selected);
        assert!(!rows[1].choosable && rows[1].note.is_some());
        assert!(rows[2].choosable);
    }

    #[test]
    fn enter_opens_a_set_and_skips_broken_ones() {
        let d = scratch("open");
        let mut p = Picker::new(&d);
        assert_eq!(
            p.handle(EditorKey::Enter),
            Some(PickerResult::Open {
                name: "a".into(),
                file: d.join("a").join("a.conf")
            })
        );
        // Down goes past the broken set to "New set...".
        let mut p = Picker::new(&d);
        p.handle(EditorKey::Down);
        assert!(p.rows()[2].selected);
        assert_eq!(p.handle(EditorKey::Back), Some(PickerResult::Close));
    }

    #[test]
    fn new_set_from_a_template() {
        let d = scratch("new");
        let mut p = Picker::new(&d);
        assert_eq!(p.click(2), None); // New set...
        assert_eq!(
            texts(&p),
            [
                "SVS (built in)",
                "Trench Wars (built in)",
                "Killer Wasp (built in)",
                "Team versus (built in)",
                "Copy of a"
            ]
        );
        assert_eq!(p.handle(EditorKey::Enter), None); // SVS
        assert_eq!(p.name_field(), Some(("", None)));
        for c in "a".chars() {
            p.type_char(c);
        }
        assert_eq!(p.handle(EditorKey::Enter), None, "a exists");
        assert!(p.name_field().unwrap().1.is_some());
        p.backspace();
        for c in "My Set".chars() {
            p.type_char(c);
        }
        let file = d.join("My Set").join("My Set.conf");
        assert_eq!(
            p.handle(EditorKey::Enter),
            Some(PickerResult::Open {
                name: "My Set".into(),
                file: file.clone()
            })
        );
        assert!(std::fs::read_to_string(file).unwrap().contains("[Warbird]"));
    }

    #[test]
    fn copy_of_a_set_and_back_steps() {
        let d = scratch("copy");
        let mut p = Picker::new(&d);
        p.click(2);
        p.click(4); // Copy of a
        for c in "c".chars() {
            p.type_char(c);
        }
        assert!(matches!(
            p.handle(EditorKey::Enter),
            Some(PickerResult::Open { .. })
        ));
        assert_eq!(
            std::fs::read_to_string(d.join("c").join("c.conf")).unwrap(),
            "[Warbird]\n"
        );
        // Esc steps back: name -> sources -> list -> close.
        let mut p = Picker::new(&d);
        let new = texts(&p).iter().position(|t| t == "New set...").unwrap();
        assert_eq!(new, 3, "a, b, c, New set...");
        p.click(new);
        p.handle(EditorKey::Enter);
        assert_eq!(p.handle(EditorKey::Back), None);
        assert_eq!(p.handle(EditorKey::Back), None);
        assert!(p.rows()[new].selected, "back on New set...");
        assert_eq!(p.handle(EditorKey::Back), Some(PickerResult::Close));
    }

    #[test]
    fn empty_conf_folder_still_offers_new() {
        let d = std::env::temp_dir().join(format!("ssr-picker-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = Picker::new(&d);
        assert_eq!(texts(&p), ["New set..."]);
    }
}
