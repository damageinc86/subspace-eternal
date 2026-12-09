//! The Game mode editor's window, in the Bot editor's style. One layout
//! ([`ModeEditor::lines`]) feeds both drawing and clicks.

use super::{Focus, ModeEditor, Naming, Outcome, Page, Right};
use crate::bot_editor::EditorKey;
use crate::ui::{self, BitmapFont, TextColour};
use macroquad::prelude::*;

pub const W: f32 = 592.0;
pub const H: f32 = 358.0;
const DIVIDER: f32 = 165.0;
const ROW_H: f32 = 14.0;
/// The right side's left edge.
const RX: f32 = 172.0;
/// Lines of the right side stay between these.
const TOP: f32 = 28.0;
const BOTTOM: f32 = 284.0;
/// Letters that fit on the right side.
const RIGHT_CHARS: usize = 51;

/// What a click on a line does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Mode(usize),
    NewMode,
    Right(Right),
    Source(usize),
    Flag(usize),
    Step(usize, i64),
    /// A button that does what this key does.
    Key(EditorKey),
    /// Delete's Yes (0) / No (1), or Save (0) / Discard (1) / Cancel (2).
    Choice(usize),
}

/// A piece of text in the window (window coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub colour: TextColour,
    pub dim: bool,
    /// Highlighted (the chosen line): the highlight's width.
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

/// At most `n` letters of `s`.
fn fit(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Split text into lines of at most `n` letters, at spaces.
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

/// Buttons in a row from `x`: (label, hit) -> lines.
fn buttons(x: f32, y: f32, list: &[(&str, Hit)], chosen: Option<usize>) -> Vec<Line> {
    let mut out = Vec::new();
    let mut bx = x;
    for (i, (label, hit)) in list.iter().enumerate() {
        let text = format!("[ {label} ]");
        let w = text.chars().count() as f32 * 8.0;
        let on = chosen == Some(i);
        out.push(Line {
            highlight: on.then_some(w),
            hit: Some(*hit),
            ..line(
                bx,
                y,
                text,
                if on {
                    TextColour::Yellow
                } else {
                    TextColour::Green
                },
            )
        });
        bx += w + 16.0;
    }
    out
}

/// Keep the chosen line in view: shift `lines` up so the line with
/// `chosen_y` ends above `BOTTOM`, then drop those outside the area.
fn scroll(lines: Vec<Line>, chosen_y: Option<f32>, bottom: f32) -> Vec<Line> {
    let shift = chosen_y.map_or(0.0, |y| (y + ROW_H - bottom).max(0.0));
    let shift = (shift / ROW_H).ceil() * ROW_H;
    lines
        .into_iter()
        .map(|mut l| {
            l.y -= shift;
            l
        })
        .filter(|l| l.y >= TOP && l.y + ROW_H <= bottom + 1.0)
        .collect()
}

impl ModeEditor {
    /// Every piece of text in the window, where it goes and what a click
    /// on it does.
    pub fn lines(&self) -> Vec<Line> {
        self.lines_with(false)
    }

    /// [`Self::lines`], with the typing cursor shown or not (it blinks).
    fn lines_with(&self, cursor_on: bool) -> Vec<Line> {
        let mut out = vec![line(10.0, TOP, "Game modes", TextColour::Crimson)];
        // Left: the modes, then "+ New mode".
        let mut left = Vec::new();
        for i in 0..=self.modes.len() {
            let y = 42.0 + i as f32 * ROW_H;
            let chosen = i == self.mode;
            let (text, colour, hit) = match self.modes.get(i) {
                Some(m) if m.kind.is_none() => (fit(&m.name, 18), TextColour::Red, Hit::Mode(i)),
                Some(m) => (fit(&m.name, 18), TextColour::Green, Hit::Mode(i)),
                None => ("+ New mode".to_owned(), TextColour::Green, Hit::NewMode),
            };
            let colour = match (chosen, self.focus) {
                (true, Focus::Modes) => TextColour::Yellow,
                (true, Focus::Right) => TextColour::White,
                _ => colour,
            };
            left.push(Line {
                highlight: chosen.then_some(DIVIDER - 11.0),
                hit: Some(hit),
                ..line(10.0, y, text, colour)
            });
        }
        let chosen_y = left.iter().find(|l| l.highlight.is_some()).map(|l| l.y);
        out.extend(scroll(left, chosen_y, BOTTOM + ROW_H));

        let right = match &self.page {
            Page::Main => self.main_lines(),
            Page::Source { pick } => {
                let mut v = vec![line(
                    RX,
                    TOP,
                    "Start the new mode from:",
                    TextColour::Crimson,
                )];
                for (i, m) in self.modes.iter().enumerate() {
                    v.push(Line {
                        highlight: (i == *pick).then_some(W - RX - 9.0),
                        hit: Some(Hit::Source(i)),
                        ..line(
                            RX,
                            TOP + (i + 1) as f32 * ROW_H,
                            fit(&m.name, RIGHT_CHARS),
                            if i == *pick {
                                TextColour::Yellow
                            } else {
                                TextColour::Green
                            },
                        )
                    });
                }
                let y = TOP + (*pick + 1) as f32 * ROW_H;
                scroll(v, Some(y), BOTTOM)
            }
            Page::Name { purpose, text } => {
                let title = match purpose {
                    Naming::NewMode { .. } => "Name of the new mode:",
                    Naming::Rename => "New name for this mode:",
                    Naming::Copy { .. } => "Name of the new settings file:",
                };
                let cursor = if cursor_on { "_" } else { " " };
                let mut v = vec![
                    line(RX, TOP, title, TextColour::Crimson),
                    line(
                        RX,
                        TOP + 2.0 * ROW_H,
                        format!("{text}{cursor}"),
                        TextColour::Yellow,
                    ),
                ];
                v.extend(buttons(
                    RX,
                    TOP + 4.0 * ROW_H,
                    &[
                        ("Save", Hit::Key(EditorKey::Enter)),
                        ("Cancel", Hit::Key(EditorKey::Back)),
                    ],
                    None,
                ));
                v
            }
            Page::Details { lines, line: at } => {
                let mut v = vec![line(RX, TOP, "Description:", TextColour::Crimson)];
                for (i, l) in lines.iter().enumerate() {
                    let tail: String = {
                        let n = l.chars().count();
                        l.chars().skip(n.saturating_sub(RIGHT_CHARS - 1)).collect()
                    };
                    let shown = if i == *at {
                        format!("{tail}_")
                    } else {
                        fit(l, RIGHT_CHARS)
                    };
                    v.push(Line {
                        highlight: (i == *at).then_some(W - RX - 9.0),
                        ..line(
                            RX,
                            TOP + (i + 1) as f32 * ROW_H,
                            shown,
                            if i == *at {
                                TextColour::Yellow
                            } else {
                                TextColour::Green
                            },
                        )
                    });
                }
                let mut v = scroll(v, Some(TOP + (*at + 1) as f32 * ROW_H), BOTTOM - ROW_H);
                v.extend(buttons(
                    RX,
                    BOTTOM,
                    &[
                        ("Save", Hit::Key(EditorKey::Save)),
                        ("Cancel", Hit::Key(EditorKey::Back)),
                    ],
                    None,
                ));
                v
            }
            Page::Delete { yes } => {
                let mut v: Vec<Line> = wrap(&self.delete_question(), RIGHT_CHARS)
                    .into_iter()
                    .enumerate()
                    .map(|(i, l)| line(RX, TOP + i as f32 * ROW_H, l, TextColour::White))
                    .collect();
                let y = TOP + (v.len() + 1) as f32 * ROW_H;
                v.extend(buttons(
                    RX,
                    y,
                    &[("Yes", Hit::Choice(0)), ("No", Hit::Choice(1))],
                    Some(if *yes { 0 } else { 1 }),
                ));
                v
            }
            Page::Flags => self.flag_lines(None),
            Page::Unsaved { choice } => self.flag_lines(Some(*choice)),
        };
        out.extend(right);
        out
    }

    fn main_lines(&self) -> Vec<Line> {
        let Some(m) = self.current() else {
            return wrap(
                "Make a new game mode: press Enter, choose the mode to start from, then type its name.",
                RIGHT_CHARS,
            )
            .into_iter()
            .enumerate()
            .map(|(i, l)| line(RX, TOP + i as f32 * ROW_H, l, TextColour::Green))
            .collect();
        };
        let rows = self.right_rows();
        let chosen = (self.focus == Focus::Right)
            .then(|| rows.get(self.right).copied())
            .flatten();
        let mut v = Vec::new();
        let mut y = TOP;
        let mut chosen_y = None;
        let push_row = |v: &mut Vec<Line>, r: Right, l: Line, chosen_y: &mut Option<f32>| {
            let on = chosen == Some(r);
            if on {
                *chosen_y = Some(l.y);
            }
            v.push(Line {
                highlight: on.then_some(W - RX - 9.0),
                hit: Some(Hit::Right(r)),
                colour: if on { TextColour::Yellow } else { l.colour },
                ..l
            });
        };
        let whose = if m.own.is_some() {
            "(yours)"
        } else {
            "(built in)"
        };
        push_row(
            &mut v,
            Right::Name,
            line(
                RX,
                y,
                fit(&format!("{}  {whose}", m.name), RIGHT_CHARS),
                TextColour::White,
            ),
            &mut chosen_y,
        );
        y += ROW_H;
        if m.own.is_some() {
            push_row(
                &mut v,
                Right::Delete,
                line(RX, y, "  [ Delete mode ]", TextColour::Green),
                &mut chosen_y,
            );
            y += ROW_H;
        }
        match (&m.kind, &m.problem) {
            (Some(k), _) => v.push(line(
                RX,
                y,
                format!("Type: {}", k.label()),
                TextColour::Green,
            )),
            (None, Some(p)) => v.push(line(
                RX,
                y,
                fit(&format!("Can't be read: {p}"), RIGHT_CHARS),
                TextColour::Red,
            )),
            _ => {}
        }
        y += ROW_H;
        let details = super::details_of(&m.text).join(" ");
        let mut text = wrap(&details, RIGHT_CHARS);
        if text.len() > 4 {
            text.truncate(4);
            if let Some(last) = text.last_mut() {
                *last = format!("{}...", fit(last, RIGHT_CHARS - 3));
            }
        }
        if details.is_empty() {
            text = vec!["(no description)".into()];
        }
        for (i, t) in text.into_iter().enumerate() {
            let l = line(RX, y, t, TextColour::Green);
            if i == 0 {
                push_row(&mut v, Right::Details, l, &mut chosen_y);
            } else {
                v.push(l);
            }
            y += ROW_H;
        }
        if m.kind.is_none() {
            return v;
        }
        y += ROW_H / 2.0;
        v.push(line(
            RX,
            y,
            "Compatible settings files",
            TextColour::Crimson,
        ));
        y += ROW_H;
        let compatible = self.compatible();
        if compatible.is_empty() {
            v.push(line(RX, y, "  (none yet)", TextColour::Green));
            y += ROW_H;
        }
        for i in compatible {
            let s = &self.sets[i];
            let text = if s.file.is_none() {
                format!("  {}  [Create a copy to edit?]", s.name)
            } else {
                format!("  {}", s.name)
            };
            push_row(
                &mut v,
                Right::Set(i),
                line(RX, y, fit(&text, RIGHT_CHARS), TextColour::Green),
                &mut chosen_y,
            );
            y += ROW_H;
        }
        let incompatible = self.incompatible();
        if !incompatible.is_empty() {
            y += ROW_H / 2.0;
            v.push(line(
                RX,
                y,
                "Incompatible settings files",
                TextColour::Crimson,
            ));
            y += ROW_H;
        }
        for (i, reason) in incompatible {
            let mut first = line(
                RX,
                y,
                fit(&format!("  {}  {reason}", self.sets[i].name), RIGHT_CHARS),
                TextColour::Green,
            );
            first.dim = true;
            v.push(first);
            y += ROW_H;
            push_row(
                &mut v,
                Right::Copy(i),
                line(
                    RX,
                    y,
                    "    [Create new compatible copy?]",
                    TextColour::Green,
                ),
                &mut chosen_y,
            );
            y += ROW_H;
        }
        scroll(v, chosen_y, BOTTOM + ROW_H)
    }

    /// The flag panel (and, with `unsaved`, its Save / Discard / Cancel).
    fn flag_lines(&self, unsaved: Option<usize>) -> Vec<Line> {
        let Some(f) = &self.flags else {
            return Vec::new();
        };
        let name = self.sets.get(f.set).map_or("", |s| s.name.as_str());
        let head = vec![line(
            RX,
            TOP,
            fit(&format!("Flag game settings: {name}"), RIGHT_CHARS),
            TextColour::Crimson,
        )];
        const VALUE_X: f32 = 440.0;
        const MINUS_X: f32 = 548.0;
        let mut rows = Vec::new();
        let mut chosen_y = None;
        let mut section = String::new();
        let mut y = TOP + ROW_H;
        for (i, r) in self.flag_rows().into_iter().enumerate() {
            if r.section != section {
                section = r.section.clone();
                rows.push(line(RX, y, format!("[{section}]"), TextColour::Crimson));
                y += ROW_H;
            }
            let on = i == f.row;
            if on {
                chosen_y = Some(y);
            }
            let colour = if on {
                TextColour::Yellow
            } else if r.changed {
                TextColour::White
            } else {
                TextColour::Green
            };
            let dim = (r.missing || r.fixed) && !on;
            rows.push(Line {
                highlight: on.then_some(W - RX - 9.0),
                hit: Some(Hit::Flag(i)),
                dim,
                ..line(RX, y, fit(&r.friendly, 32), colour)
            });
            let value = match (&f.typing, on) {
                (Some(t), true) => format!("{t}_"),
                _ => r.value.clone(),
            };
            let note = if r.fixed { " (mode)" } else { "" };
            rows.push(Line {
                dim,
                hit: Some(Hit::Flag(i)),
                ..line(VALUE_X, y, fit(&format!("{value}{note}"), 13), colour)
            });
            if !r.fixed {
                rows.push(Line {
                    hit: Some(Hit::Step(i, -1)),
                    ..line(MINUS_X, y, "-", TextColour::Green)
                });
                rows.push(Line {
                    hit: Some(Hit::Step(i, 1)),
                    ..line(MINUS_X + 16.0, y, "+", TextColour::Green)
                });
            }
            y += ROW_H;
        }
        let mut v = head;
        v.extend(scroll(rows, chosen_y, BOTTOM - ROW_H));
        match unsaved {
            None => v.extend(buttons(
                RX,
                BOTTOM,
                &[
                    ("Save", Hit::Key(EditorKey::Save)),
                    ("Back", Hit::Key(EditorKey::Back)),
                ],
                None,
            )),
            Some(c) => {
                v.push(line(
                    RX,
                    BOTTOM - ROW_H,
                    "Unsaved changes:",
                    TextColour::White,
                ));
                v.extend(buttons(
                    RX,
                    BOTTOM,
                    &[
                        ("Save", Hit::Choice(0)),
                        ("Discard", Hit::Choice(1)),
                        ("Cancel", Hit::Choice(2)),
                    ],
                    Some(c),
                ));
            }
        }
        v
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

    /// The window's top-left corner on the UI layer.
    fn origin() -> (f32, f32) {
        (
            ((crate::view::ui_w() - W) / 2.0).floor(),
            ((crate::view::ui_h() - H) / 2.0).floor().max(0.0),
        )
    }

    /// What is at UI point `(x, y)`.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (ox, oy) = Self::origin();
        self.hit_local(x - ox, y - oy)
    }

    /// A click on `hit`.
    pub fn click(&mut self, hit: Hit) -> Outcome {
        self.status = None;
        match hit {
            Hit::Mode(i) => {
                if matches!(
                    self.page,
                    Page::Main | Page::Source { .. } | Page::Name { .. } | Page::Delete { .. }
                ) {
                    self.page = Page::Main;
                    self.mode = i;
                    self.focus = Focus::Modes;
                    self.right = 0;
                }
            }
            Hit::NewMode => {
                if self.page == Page::Main {
                    self.mode = self.modes.len();
                    self.page = Page::Source { pick: 0 };
                }
            }
            Hit::Right(r) => {
                if let Some(i) = self.right_rows().iter().position(|x| *x == r) {
                    self.focus = Focus::Right;
                    self.right = i;
                    self.activate(r);
                }
            }
            Hit::Source(i) => {
                self.page = Page::Name {
                    purpose: Naming::NewMode { source: i },
                    text: String::new(),
                }
            }
            Hit::Flag(i) => {
                let fixed = self.flag_rows().get(i).is_some_and(|r| r.fixed);
                if let Some(f) = &mut self.flags {
                    f.row = i;
                    f.typing = (!fixed).then(String::new);
                }
            }
            Hit::Step(i, d) => {
                if let Some(f) = &mut self.flags {
                    f.row = i;
                    f.typing = None;
                }
                return self.handle(if d < 0 {
                    EditorKey::Left
                } else {
                    EditorKey::Right
                });
            }
            Hit::Key(k) => return self.handle(k),
            Hit::Choice(c) => {
                match &mut self.page {
                    Page::Delete { yes } => *yes = c == 0,
                    Page::Unsaved { choice } => *choice = c,
                    _ => return Outcome::Stay,
                }
                return self.handle(EditorKey::Enter);
            }
        }
        Outcome::Stay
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
        let title = "-= Engineering: Game Mode Editor =-";
        font.draw(
            title,
            ox + ((W - title.len() as f32 * 8.0) / 2.0).floor(),
            oy + 7.0,
            TextColour::Green,
        );
        fill(3.0, 21.0, W - 6.0, 1.0, line_c);
        fill(DIVIDER, 24.0, 1.0, 298.0 - 26.0, line_c);
        fill(3.0, 298.0, W - 6.0, 1.0, line_c);
        let blink = (get_time() * 2.0) as i64 % 2 == 0;
        for l in self.lines_with(blink) {
            if let Some(w) = l.highlight {
                fill(l.x - 2.0, l.y - 1.0, w, ROW_H, hl);
            }
            let alpha = if l.dim { 0.45 } else { 1.0 };
            font.draw_faded(&l.text, ox + l.x, oy + l.y, l.colour, alpha);
        }
        let bottom = self.status.clone().unwrap_or_else(|| self.help_line());
        let colour = if self.status.is_some() {
            TextColour::Yellow
        } else {
            TextColour::Green
        };
        for (i, l) in wrap(&bottom, 71).iter().take(3).enumerate() {
            font.draw(l, ox + 8.0, oy + 305.0 + i as f32 * ROW_H, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship_editor::sets;

    fn editor(name: &str) -> ModeEditor {
        let d = std::env::temp_dir().join(format!("ssr-mode-draw-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let conf = d.join("conf");
        std::fs::create_dir_all(&conf).unwrap();
        let [(_, svs), (_, trench)] = sets::templates();
        sets::create(&conf, "pub", svs).unwrap();
        sets::create(&conf, "tw", trench).unwrap();
        ModeEditor::new(&d, &conf)
    }

    #[test]
    fn clicks_find_modes_and_copy_buttons() {
        let mut ed = editor("hits");
        // The second mode in the list.
        assert_eq!(ed.hit_local(20.0, 42.0 + ROW_H + 3.0), Some(Hit::Mode(1)));
        ed.click(Hit::Mode(1));
        assert_eq!(ed.modes[ed.mode].name, "Standard VIE flag game");
        let copy = ed
            .lines()
            .into_iter()
            .find(|l| l.text.contains("Create new compatible copy"))
            .unwrap();
        let hit = ed.hit_local(copy.x + 40.0, copy.y + 3.0).unwrap();
        assert!(matches!(hit, Hit::Right(Right::Copy(_))));
        ed.click(hit);
        assert!(matches!(
            ed.page,
            Page::Name {
                purpose: Naming::Copy { .. },
                ..
            }
        ));
        for c in "tw vie".chars() {
            ed.type_char(c);
        }
        let save = ed
            .lines()
            .into_iter()
            .find(|l| l.text == "[ Save ]")
            .unwrap();
        ed.click(ed.hit_local(save.x + 4.0, save.y + 3.0).unwrap());
        assert!(ed.sets.iter().any(|s| s.name == "tw vie"));
        assert_eq!(ed.page, Page::Main);
    }

    #[test]
    fn own_modes_have_a_delete_button() {
        let mut ed = editor("delete-button");
        assert!(
            ed.lines().iter().all(|l| !l.text.contains("Delete mode")),
            "built in"
        );
        ed.new_mode(0, "Mine").unwrap();
        let b = ed
            .lines()
            .into_iter()
            .find(|l| l.text.contains("Delete mode"))
            .unwrap();
        ed.click(ed.hit_local(b.x + 4.0, b.y + 3.0).unwrap());
        assert!(matches!(ed.page, Page::Delete { .. }));
    }

    #[test]
    fn every_line_fits_the_window() {
        let mut ed = editor("fit");
        for i in 0..ed.modes.len() {
            ed.click(Hit::Mode(i));
            for l in ed.lines() {
                assert!(l.x + l.text.chars().count() as f32 * 8.0 <= W, "{l:?}");
                assert!(l.y >= TOP && l.y + ROW_H <= 300.0, "{l:?}");
            }
        }
        ed.click(Hit::Mode(1));
        let pub_set = ed.sets.iter().position(|s| s.name == "pub").unwrap();
        ed.open_flags(pub_set).unwrap();
        for _ in 0..60 {
            ed.handle(EditorKey::Down);
            for l in ed.lines() {
                assert!(l.x + l.text.chars().count() as f32 * 8.0 <= W, "{l:?}");
                assert!(l.y >= TOP && l.y + ROW_H <= 300.0, "{l:?}");
            }
            assert!(
                ed.lines()
                    .iter()
                    .any(|l| l.highlight.is_some()
                        && l.hit.is_some_and(|h| matches!(h, Hit::Flag(_)))),
                "the chosen value stays in view"
            );
        }
    }
}
