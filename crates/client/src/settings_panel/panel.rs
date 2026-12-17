//! The ship settings editor's panel, where the F2 roster normally sits:
//! a top strip (set name, Targets, Revert, Save, Save as, Exit), the
//! section list with a search box on the left, and the chosen section's
//! values on the right (friendly name with the key underneath, slider,
//! number box with - / + and unit). Look: the owner's screenshot in the
//! game's menu theme.
//!
//! Layout and hit-testing are plain functions of the panel's size, so they
//! can be tested without a window.

use super::{Field, Host, Panel, Prompt, Row, ValueId};
use crate::game::Game;

/// What the game must do after the panel's input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    None,
    /// Leave the editor (nothing unsaved, or just saved).
    Exit,
    /// Leave the editor, dropping unsaved edits.
    ExitDiscard,
}

pub const TOP: f32 = 44.0;
pub const SECTIONS_W: f32 = 200.0;
pub const SECTION_ROW_H: f32 = 14.0;
pub const SEARCH_H: f32 = 18.0;
pub const HEADING_H: f32 = 18.0;
pub const VALUE_H: f32 = 28.0;
/// The extra line under a value the file doesn't contain yet.
pub const NOTE_H: f32 = 12.0;
/// Said under a value the file doesn't contain yet (owner, 2026-12-08).
pub const MISSING_NOTE: &str = "(not activated in this config yet)";
/// From the right edge of the values column.
const BOX_W: f32 = 64.0;
const STEP_W: f32 = 14.0;
const NAME_W: f32 = 170.0;

/// The panel's size on the UI layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub w: f32,
    pub h: f32,
}

/// The unsaved-changes question.
const UNSAVED_TEXT: &str = "You have unsaved changes.";

/// The unsaved-changes question's buttons, two to a row (owner,
/// 2026-12-09: bigger, and with Save as).
pub const PROMPT_BUTTONS: [(&str, Hit); 4] = [
    ("Save (S)", Hit::PromptSave),
    ("Save as (A)", Hit::PromptSaveAs),
    ("Discard (D)", Hit::PromptDiscard),
    ("Cancel (Esc)", Hit::PromptCancel),
];

/// The unsaved-changes question's buttons for `host`: Save is "Save
/// (Overwrite existing file)" where it writes over the settings file in use
/// (owner, 2026-12-16).
pub fn unsaved_buttons(host: &dyn Host) -> [(&'static str, Hit); 4] {
    let mut out = PROMPT_BUTTONS.clone();
    if host.unsaved_save_overwrites() {
        out[0].0 = "Save (Overwrite existing file)";
    }
    out
}

/// Something under the mouse.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// One of the host's extra buttons (e.g. a target mode).
    Extra(u8),
    Revert,
    Save,
    SaveAs,
    Exit,
    Search,
    /// A section-list row: the section's index in the file.
    Section(usize),
    /// A value's number box, its -/+ step, or its slider at `fraction`
    /// (0.0 left .. 1.0 right).
    ValueBox(ValueId),
    Step(ValueId, i64),
    Slider(ValueId, f32),
    PromptSave,
    PromptSaveAs,
    PromptDiscard,
    PromptCancel,
    OverwriteYes,
    OverwriteNo,
    ConfirmSaveYes,
    ConfirmSaveNo,
    /// "Overwrite existing file?" beside Save as.
    OverwriteOriginal,
}

const MODE_X: f32 = 8.0;

fn save_confirmation_rows(question: &str, width: f32) -> Vec<String> {
    crate::ui::wrap_text(question, crate::ui::BitmapFont::columns(width - 20.0))
}

/// A button's width for its label.
fn button_w(label: &str) -> f32 {
    label.chars().count() as f32 * 8.0 + 16.0
}

impl Layout {
    fn top(&self, host: &dyn Host) -> f32 {
        TOP + self.save_as_rows(host) as f32 * 18.0
    }

    /// Rows of their own under the top strip for Save as and, if it
    /// doesn't fit beside it, Overwrite existing file.
    fn save_as_rows(&self, host: &dyn Host) -> u32 {
        if !host.separate_save_as() {
            return 0;
        }
        match host.overwrite_original_label() {
            Some(over) if !self.side_by_side(host.save_as_label(), over) => 2,
            _ => 1,
        }
    }

    /// Whether Save as and Overwrite fit on one row.
    fn side_by_side(&self, save_as: &str, over: &str) -> bool {
        button_w(save_as) + 8.0 + button_w(over) <= self.w - 16.0
    }

    /// The top strip's buttons: (hit, x, y, w, label).
    pub fn buttons(&self, host: &dyn Host) -> Vec<(Hit, f32, f32, f32, &'static str)> {
        let mut out = Vec::new();
        let label_w = host.extra_label().chars().count() as f32 * 8.0;
        let mut x = MODE_X + label_w + 8.0;
        for (id, label, _) in host.extra_buttons() {
            let w = button_w(label);
            out.push((Hit::Extra(id), x, 22.0, w, label));
            x += w + 4.0;
        }
        let mut x = self.w - 8.0;
        let list = [
            (Hit::Revert, "Revert"),
            (Hit::Save, host.save_label()),
            (Hit::SaveAs, host.save_as_label()),
            (Hit::Exit, "Exit"),
        ];
        for (hit, label) in list.into_iter().rev() {
            if hit == Hit::SaveAs && host.separate_save_as() {
                let w = button_w(label).min(self.w - 16.0);
                match host.overwrite_original_label() {
                    // Owner, 2026-12-16: to the right of Save as.
                    Some(over) if self.side_by_side(label, over) => {
                        let ow = button_w(over);
                        let x0 = ((self.w - (w + 8.0 + ow)) / 2.0).floor();
                        out.push((hit, x0, 40.0, w, label));
                        out.push((Hit::OverwriteOriginal, x0 + w + 8.0, 40.0, ow, over));
                    }
                    // Too narrow: on the row below.
                    Some(over) => {
                        let ow = button_w(over).min(self.w - 16.0);
                        out.push((hit, ((self.w - w) / 2.0).floor(), 40.0, w, label));
                        out.push((
                            Hit::OverwriteOriginal,
                            ((self.w - ow) / 2.0).floor(),
                            58.0,
                            ow,
                            over,
                        ));
                    }
                    None => out.push((hit, ((self.w - w) / 2.0).floor(), 40.0, w, label)),
                }
                continue;
            }
            let w = button_w(label);
            x -= w;
            out.push((hit, x, 4.0, w, label));
            x -= 4.0;
        }
        out
    }

    /// The values column: x and width.
    pub fn values_x(&self) -> f32 {
        SECTIONS_W + 8.0
    }

    pub fn values_w(&self) -> f32 {
        self.w - self.values_x() - 8.0
    }

    /// The slider track: x and width (between the name and the box).
    pub fn slider(&self) -> (f32, f32) {
        let x = self.values_x() + NAME_W;
        (
            x,
            (self.values_w() - NAME_W - BOX_W - 2.0 * STEP_W - 12.0).max(20.0),
        )
    }

    /// The number box's x.
    pub fn box_x(&self) -> f32 {
        self.values_x() + self.values_w() - BOX_W - 2.0 * STEP_W
    }

    /// Section-list rows that fit.
    pub fn section_rows(&self, top: f32) -> usize {
        ((self.h - top - SEARCH_H - 12.0) / SECTION_ROW_H).max(1.0) as usize
    }

    /// The prompt box: x, y, w, h.
    pub fn prompt(&self) -> (f32, f32, f32, f32) {
        self.prompt_for(UNSAVED_TEXT)
    }

    /// A small window for `text`: wide enough for its buttons' labels
    /// (owner, 2026-12-09) and for the whole sentence on one line (owner,
    /// 2026-12-15), as the panel allows; taller if the sentence must wrap.
    pub fn prompt_for(&self, text: &str) -> (f32, f32, f32, f32) {
        let w = Self::prompt_width(text).min(self.w - 20.0);
        let extra = self.prompt_rows(text).len().saturating_sub(1) as f32 * 14.0;
        let h = 104.0 + extra;
        (
            ((self.w - w) / 2.0).floor(),
            ((self.h - h) / 2.0).floor(),
            w,
            h,
        )
    }

    fn prompt_width(text: &str) -> f32 {
        (text.chars().count() as f32 * 8.0 + 20.0).max(420.0)
    }

    /// `text`'s lines in its window (wrapped only if the panel is narrow).
    pub fn prompt_rows(&self, text: &str) -> Vec<String> {
        let w = Self::prompt_width(text).min(self.w - 20.0);
        crate::ui::wrap_text(text, crate::ui::BitmapFont::columns(w - 20.0))
    }

    /// The unsaved-changes window for `host`: two buttons to a row, or one
    /// to a row when a label is too long for half the window.
    pub fn unsaved_prompt(&self, host: &dyn Host) -> (f32, f32, f32, f32) {
        let (x, _, w, h) = self.prompt();
        if self.unsaved_two_columns(host) {
            return self.prompt();
        }
        let h = h + 2.0 * (24.0 + 8.0);
        (x, ((self.h - h) / 2.0).floor(), w, h)
    }

    fn unsaved_two_columns(&self, host: &dyn Host) -> bool {
        let (_, _, bw, _) = self.prompt_button(0);
        unsaved_buttons(host)
            .iter()
            .all(|(l, _)| l.chars().count() as f32 * 8.0 + 8.0 <= bw)
    }

    /// Button `i` of the unsaved-changes window for `host`.
    pub fn unsaved_button(&self, host: &dyn Host, i: usize) -> (f32, f32, f32, f32) {
        if self.unsaved_two_columns(host) {
            return self.prompt_button(i);
        }
        let (px, py, pw, ph) = self.unsaved_prompt(host);
        let top = py + ph - 10.0 - 4.0 * 24.0 - 3.0 * 8.0;
        (px + 10.0, top + i as f32 * 32.0, pw - 20.0, 24.0)
    }

    /// Button `i` of the window for `text`, two to a row.
    pub fn prompt_button_for(&self, text: &str, i: usize) -> (f32, f32, f32, f32) {
        const MARGIN: f32 = 10.0;
        const GAP: f32 = 8.0;
        const H: f32 = 24.0;
        let (px, py, pw, ph) = self.prompt_for(text);
        let (col, row) = ((i % 2) as f32, (i / 2) as f32);
        let bw = ((pw - 2.0 * MARGIN - GAP) / 2.0).floor();
        let top = py + ph - MARGIN - 2.0 * H - GAP;
        (px + MARGIN + col * (bw + GAP), top + row * (H + GAP), bw, H)
    }

    fn save_confirmation_prompt(&self, question: &str) -> (f32, f32, f32, f32) {
        let w = 520.0_f32.min(self.w - 20.0);
        let h = 62.0 + save_confirmation_rows(question, w).len() as f32 * 14.0;
        (
            ((self.w - w) / 2.0).floor(),
            ((self.h - h) / 2.0).floor(),
            w,
            h,
        )
    }

    fn save_confirmation_button(&self, question: &str, i: usize) -> (f32, f32, f32, f32) {
        let (x, y, w, h) = self.save_confirmation_prompt(question);
        let bw = ((w - 28.0) / 2.0).floor();
        (x + 10.0 + i as f32 * (bw + 8.0), y + h - 34.0, bw, 24.0)
    }

    /// Button `i` of the unsaved-changes question, two to a row:
    /// (x, y, w, h).
    pub fn prompt_button(&self, i: usize) -> (f32, f32, f32, f32) {
        self.prompt_button_for(UNSAVED_TEXT, i)
    }

    /// Value rows from `scroll` with their y, as far as they fit.
    pub fn place_rows(&self, rows: &[Row], scroll: usize, top: f32) -> Vec<(f32, usize)> {
        let mut y = top + 4.0;
        let mut out = Vec::new();
        for (i, r) in rows.iter().enumerate().skip(scroll) {
            let h = match r {
                Row::Heading(_) => HEADING_H,
                Row::Value { missing: true, .. }
                | Row::Value {
                    locked: Some(_), ..
                } => VALUE_H + NOTE_H,
                Row::Value { .. } => VALUE_H,
            };
            if y + h > self.h - 4.0 {
                break;
            }
            out.push((y, i));
            y += h;
        }
        out
    }

    /// What is at `(x, y)` (panel coordinates).
    pub fn hit(&self, host: &dyn Host, x: f32, y: f32) -> Option<Hit> {
        let ed = host.panel();
        if let Some(question) = ed.prompt.and_then(Prompt::yes_no_question) {
            return [Hit::ConfirmSaveYes, Hit::ConfirmSaveNo]
                .into_iter()
                .enumerate()
                .find(|(i, _)| {
                    let (bx, by, bw, bh) = self.save_confirmation_button(question, *i);
                    (bx..bx + bw).contains(&x) && (by..by + bh).contains(&y)
                })
                .map(|(_, hit)| hit);
        }
        if ed.prompt == Some(Prompt::Overwrite) {
            return [Hit::OverwriteYes, Hit::OverwriteNo]
                .into_iter()
                .enumerate()
                .find(|(i, _)| {
                    let (bx, by, bw, bh) =
                        self.prompt_button_for(host.overwrite_question(), *i + 2);
                    (bx..bx + bw).contains(&x) && (by..by + bh).contains(&y)
                })
                .map(|(_, hit)| hit);
        }
        if ed.prompt.is_some() {
            return unsaved_buttons(host)
                .iter()
                .enumerate()
                .find(|(i, _)| {
                    let (bx, by, bw, bh) = self.unsaved_button(host, *i);
                    (bx..bx + bw).contains(&x) && (by..by + bh).contains(&y)
                })
                .map(|(_, (_, hit))| hit.clone());
        }
        if matches!(ed.typing, Some(Field::SaveAs(_))) {
            return None;
        }
        let top = self.top(host);
        for (hit, bx, by, bw, _) in self.buttons(host) {
            if (bx..bx + bw).contains(&x) && (by..by + 14.0).contains(&y) {
                return Some(hit);
            }
        }
        if y < top || x < 0.0 || x > self.w {
            return None;
        }
        if x < SECTIONS_W {
            if y < top + SEARCH_H {
                return Some(Hit::Search);
            }
            let i = ((y - top - SEARCH_H - 4.0) / SECTION_ROW_H).floor();
            if i < 0.0 {
                return None;
            }
            let shown: Vec<_> = ed
                .section_list()
                .into_iter()
                .filter(|r| r.matches)
                .collect();
            return shown
                .get(ed.section_scroll + i as usize)
                .map(|r| Hit::Section(r.index));
        }
        let rows = ed.rows();
        for (ry, i) in self.place_rows(&rows, ed.scroll, top) {
            let Row::Value {
                section,
                key,
                slider,
                locked,
                ..
            } = &rows[i]
            else {
                continue;
            };
            // Edited in the other editor: nothing here takes a click.
            if locked.is_some() {
                if (ry..ry + VALUE_H).contains(&y) {
                    return None;
                }
                continue;
            }
            let id = || (section.clone(), key.clone());
            if !(ry..ry + VALUE_H).contains(&y) {
                continue;
            }
            let bx = self.box_x();
            if (bx..bx + BOX_W).contains(&x) {
                return Some(Hit::ValueBox(id()));
            }
            if (bx + BOX_W..bx + BOX_W + STEP_W).contains(&x) {
                return Some(Hit::Step(id(), -1));
            }
            if (bx + BOX_W + STEP_W..bx + BOX_W + 2.0 * STEP_W).contains(&x) {
                return Some(Hit::Step(id(), 1));
            }
            let (sx, sw) = self.slider();
            if slider.is_some() && (sx - 4.0..sx + sw + 4.0).contains(&x) {
                return Some(Hit::Slider(id(), ((x - sx) / sw).clamp(0.0, 1.0)));
            }
            return None;
        }
        None
    }
}

/// A slider position as a value in `range`.
pub fn slider_value(range: (i32, i32), fraction: f32) -> i64 {
    let (lo, hi) = (range.0 as f64, range.1 as f64);
    (lo + (hi - lo) * fraction.clamp(0.0, 1.0) as f64).round() as i64
}

/// The shown value row for `id`.
fn row_of(ed: &Panel, id: &ValueId) -> Option<Row> {
    ed.rows()
        .into_iter()
        .find(|r| matches!(r, Row::Value { section, key, .. } if *section == id.0 && *key == id.1))
}

/// Act on a click on `hit` (`held`: the button is still down, for slider
/// drags).
pub fn apply(host: &mut dyn Host, game: &mut Game, hit: Hit) -> PanelAction {
    if let Some(Prompt::ConfirmOverwriteOriginal(_)) = host.panel().prompt {
        if matches!(hit, Hit::ConfirmSaveYes | Hit::ConfirmSaveNo) {
            host.panel_mut().prompt = None;
            if hit == Hit::ConfirmSaveYes {
                let _ = host.overwrite_original();
            }
        }
        return PanelAction::None;
    }
    if matches!(host.panel().prompt, Some(Prompt::ConfirmSave(_))) {
        if matches!(hit, Hit::ConfirmSaveYes | Hit::ConfirmSaveNo) {
            let ed = host.panel_mut();
            ed.prompt = None;
            let leaving = std::mem::take(&mut ed.leave_after_save_as);
            if hit == Hit::ConfirmSaveYes && host.save().is_ok() && leaving {
                return PanelAction::Exit;
            }
        }
        return PanelAction::None;
    }
    if host.panel().prompt == Some(Prompt::Overwrite) {
        if hit == Hit::OverwriteNo {
            host.panel_mut().prompt = None;
            host.panel_mut().status = None;
        } else if hit == Hit::OverwriteYes {
            let ed = host.panel_mut();
            ed.prompt = None;
            let leaving = std::mem::take(&mut ed.leave_after_save_as);
            if let Some(Field::SaveAs(name)) = ed.typing.take() {
                let saved = host.confirm_overwrite(&name).is_ok();
                return finish_name_save(host, leaving, saved);
            }
        }
        return PanelAction::None;
    }
    {
        let ed = host.panel_mut();
        ed.status = None;
        if !matches!(hit, Hit::Search | Hit::ValueBox(_) | Hit::SaveAs) {
            ed.typing = None;
        }
    }
    match hit {
        Hit::Extra(id) => host.extra_pressed(game, id),
        Hit::Revert => host.revert(game),
        Hit::PromptSave if host.unsaved_save_overwrites() => {
            host.panel_mut().prompt = None;
            if host.overwrite_original().is_ok() && !host.panel().dirty() {
                return PanelAction::Exit;
            }
        }
        Hit::Save | Hit::PromptSave => {
            let leaving = hit == Hit::PromptSave;
            if let Some(question) = host.save_confirmation() {
                let ed = host.panel_mut();
                ed.prompt = Some(Prompt::ConfirmSave(question));
                ed.leave_after_save_as = leaving;
            } else {
                host.panel_mut().prompt = None;
                if host.save().is_ok() && leaving {
                    return PanelAction::Exit;
                }
            }
        }
        Hit::OverwriteOriginal => {
            let question = host.overwrite_original_question();
            host.panel_mut().prompt = Some(Prompt::ConfirmOverwriteOriginal(question));
        }
        Hit::SaveAs => {
            host.save_as_started();
            host.panel_mut().typing = Some(Field::SaveAs(String::new()));
        }
        Hit::Exit => {
            if host.panel_mut().request_leave() {
                return PanelAction::Exit;
            }
        }
        Hit::Search => host.panel_mut().typing = Some(Field::Search),
        Hit::Section(i) => host.select_section(game, i),
        Hit::ValueBox(id) => {
            // Typing replaces the value (shown dimmed until then).
            if row_of(host.panel(), &id).is_some() {
                host.panel_mut().typing = Some(Field::Value(id, String::new()));
            }
        }
        Hit::Step(id, d) => {
            if let Some(Row::Value { value, .. }) = row_of(host.panel(), &id) {
                if let Some(words) = crate::ship_editor::info::choices(&id.0, &id.1) {
                    // A word setting: the next or previous choice.
                    let at = words
                        .iter()
                        .position(|w| w.eq_ignore_ascii_case(value.trim()))
                        .unwrap_or(0) as i64;
                    let next = (at + d).rem_euclid(words.len() as i64) as usize;
                    let _ = host.set_value_in(game, &id.0, &id.1, words[next]);
                } else if let Ok(n) = value.trim().parse::<i64>() {
                    let _ = host.set_value_in(game, &id.0, &id.1, &(n + d).to_string());
                }
            }
        }
        Hit::Slider(id, f) => {
            if let Some(Row::Value {
                slider: Some(range),
                ..
            }) = row_of(host.panel(), &id)
            {
                let _ = host.set_value_in(game, &id.0, &id.1, &slider_value(range, f).to_string());
                host.panel_mut().drag = Some(id);
            }
        }
        Hit::PromptSaveAs => {
            // Name a new set; Enter saves it and leaves, Esc comes back.
            host.save_as_started();
            let ed = host.panel_mut();
            ed.prompt = None;
            ed.typing = Some(Field::SaveAs(String::new()));
            ed.leave_after_save_as = true;
        }
        Hit::PromptDiscard => {
            host.panel_mut().prompt = None;
            return PanelAction::ExitDiscard;
        }
        Hit::PromptCancel => host.panel_mut().prompt = None,
        Hit::OverwriteYes | Hit::OverwriteNo | Hit::ConfirmSaveYes | Hit::ConfirmSaveNo => {}
    }
    PanelAction::None
}

/// Keys while typing: `typed` characters, Backspace, Enter (commit), Esc
/// (cancel). `Exit` when a Save as chosen on leaving has saved.
pub fn type_keys(
    host: &mut dyn Host,
    game: &mut Game,
    typed: &[char],
    backspaces: u32,
    enter: bool,
    escape: bool,
) -> PanelAction {
    let cancel_to_editor = host.cancel_name_to_editor();
    let ed = host.panel_mut();
    let Some(field) = ed.typing.as_mut() else {
        return PanelAction::None;
    };
    let searching = matches!(field, Field::Search);
    let text = match field {
        Field::Search => &mut ed.search,
        Field::Value(_, t) | Field::SaveAs(t) => t,
    };
    for &c in typed {
        if !c.is_control() && text.chars().count() < 80 {
            text.push(c);
        }
    }
    for _ in 0..backspaces {
        text.pop();
    }
    if searching {
        ed.section_scroll = 0;
        ed.scroll = 0;
    }
    let leaving = std::mem::take(&mut ed.leave_after_save_as);
    if escape {
        ed.typing = None;
        if leaving && !cancel_to_editor {
            // Other editors retain their existing unsaved-changes workflow.
            ed.prompt = Some(Prompt::Unsaved);
        } else {
            ed.prompt = None;
        }
    } else if enter {
        match ed.typing.take() {
            Some(Field::Value(id, t)) if !t.is_empty() => {
                if let Err(e) = host.set_value_in(game, &id.0, &id.1, &t) {
                    host.panel_mut().status = Some(e);
                }
            }
            Some(Field::SaveAs(name)) => {
                let saved = host.save_as(&name).is_ok();
                return finish_name_save(host, leaving, saved);
            }
            _ => {}
        }
    } else {
        ed.leave_after_save_as = leaving;
    }
    PanelAction::None
}

fn finish_name_save(host: &mut dyn Host, leaving: bool, saved: bool) -> PanelAction {
    if host.panel().typing.is_some() {
        // Next name, rejected name, or overwrite confirmation: keep the
        // original leave intent until the complete operation succeeds.
        host.panel_mut().leave_after_save_as = leaving;
    } else if leaving {
        if saved {
            return PanelAction::Exit;
        }
        host.panel_mut().prompt = Some(Prompt::Unsaved);
    }
    PanelAction::None
}

/// Keys while the unsaved-changes prompt is open: S save, A save as,
/// D discard, Esc cancel.
pub fn prompt_keys(
    ed: &mut dyn Host,
    game: &mut Game,
    s: bool,
    a: bool,
    d: bool,
    esc: bool,
) -> PanelAction {
    if ed.panel().prompt != Some(Prompt::Unsaved) {
        return PanelAction::None;
    }
    let hit = if s {
        Hit::PromptSave
    } else if a {
        Hit::PromptSaveAs
    } else if d {
        Hit::PromptDiscard
    } else if esc {
        Hit::PromptCancel
    } else {
        return PanelAction::None;
    };
    apply(ed, game, hit)
}

/// Draw the panel at the UI layer's top-left, `layout` big.
pub fn draw(host: &dyn Host, layout: Layout, font: &crate::ui::BitmapFont, mouse: (f32, f32)) {
    let name_prompt = host.name_prompt();
    let ed = host.panel();
    use crate::ui::{input_tail, BitmapFont, TextColour};
    use macroquad::prelude::*;
    let text = |s: &str, x: f32, y: f32, c: TextColour| font.draw(s, x, y, c);
    let line_c = Color::from_rgba(132, 132, 132, 255);
    let hl = Color::from_rgba(24, 57, 16, 255);
    let field_bg = Color::from_rgba(18, 22, 28, 255);
    let accent = Color::from_rgba(70, 160, 80, 255);
    let (w, h) = (layout.w, layout.h);
    let top = layout.top(host);
    draw_rectangle(0.0, 0.0, w, h, Color::from_rgba(6, 10, 14, 255));
    crate::ui::tube_frame(Rect::new(0.0, 0.0, w, h), Color::from_rgba(0, 0, 0, 0));

    // Top strip.
    let dirty = if ed.dirty() { " *" } else { "" };
    text(&format!("{}{dirty}", ed.name), 8.0, 6.0, TextColour::Yellow);
    text(&host.extra_label(), MODE_X, 24.0, TextColour::Green);
    let lit: Vec<u8> = host
        .extra_buttons()
        .into_iter()
        .filter(|b| b.2)
        .map(|b| b.0)
        .collect();
    for (hit, x, y, bw, label) in layout.buttons(host) {
        let on = matches!(hit, Hit::Extra(id) if lit.contains(&id));
        draw_rectangle(x, y - 2.0, bw, 14.0, if on { hl } else { field_bg });
        draw_rectangle_lines(x, y - 2.0, bw, 14.0, 1.0, line_c);
        let tx = x + ((bw - label.len() as f32 * 8.0) / 2.0).floor();
        text(
            label,
            tx,
            y,
            if on {
                TextColour::Yellow
            } else {
                TextColour::White
            },
        );
    }
    if let Some(s) = &ed.status {
        let x = layout
            .buttons(host)
            .iter()
            .map(|b| b.1 + b.3)
            .fold(0.0, f32::max)
            + 8.0;
        let room = ((w - x - 8.0) / 8.0).max(0.0) as usize;
        if room > 4 && x < w {
            text(
                &s.chars().take(room).collect::<String>(),
                x,
                24.0,
                TextColour::Green,
            );
        }
    }
    draw_rectangle(4.0, top - 4.0, w - 8.0, 1.0, line_c);

    // Sections.
    let blink = crate::ui::cursor_on();
    let searching = ed.typing == Some(Field::Search);
    draw_rectangle(6.0, top, SECTIONS_W - 10.0, SEARCH_H - 4.0, field_bg);
    if ed.search.is_empty() && !searching {
        text("Search...", 10.0, top + 1.0, TextColour::Green);
    } else {
        let room = BitmapFont::columns(SECTIONS_W - 18.0);
        let search = if searching {
            input_tail(&ed.search, room, true, blink)
        } else {
            ed.search.chars().take(room).collect()
        };
        text(&search, 10.0, top + 1.0, TextColour::Yellow);
    }
    let shown: Vec<_> = ed
        .section_list()
        .into_iter()
        .filter(|r| r.matches)
        .collect();
    for (n, r) in shown
        .iter()
        .skip(ed.section_scroll)
        .take(layout.section_rows(top))
        .enumerate()
    {
        let y = top + SEARCH_H + 4.0 + n as f32 * SECTION_ROW_H;
        if r.index == ed.section {
            draw_rectangle(4.0, y - 2.0, SECTIONS_W - 6.0, SECTION_ROW_H, accent);
        }
        let label: String = r
            .label
            .chars()
            .take(((SECTIONS_W - 12.0) / 8.0) as usize)
            .collect();
        let c = if r.index == ed.section {
            TextColour::White
        } else {
            TextColour::Green
        };
        text(&label, 8.0, y, c);
    }
    draw_rectangle(SECTIONS_W, top, 1.0, h - top - 4.0, line_c);

    // Values.
    let rows = ed.rows();
    let (sx, sw) = layout.slider();
    let bx = layout.box_x();
    let vx = layout.values_x();
    let mut hover_saved: Option<(String, f32, f32)> = None;
    for (y, i) in layout.place_rows(&rows, ed.scroll, top) {
        match &rows[i] {
            Row::Heading(t) => {
                text(&t.to_uppercase(), vx, y + 4.0, TextColour::Crimson);
            }
            Row::Value {
                section,
                key,
                friendly,
                value,
                unit,
                slider,
                changed,
                missing,
                saved,
                locked,
            } => {
                // Settings the file lacks are dimmed (owner, 2026-12-08).
                let this = |k: &ValueId| k.0 == *section && k.1 == *key;
                let editing = matches!(&ed.typing, Some(Field::Value(k, _)) if this(k));
                let alpha = if (*missing || locked.is_some()) && !editing {
                    0.45
                } else {
                    1.0
                };
                let text =
                    |s: &str, x: f32, y: f32, c: TextColour| font.draw_faded(s, x, y, c, alpha);
                let name_c = if *changed {
                    TextColour::Yellow
                } else {
                    TextColour::White
                };
                let max = (NAME_W / 8.0) as usize - 1;
                text(
                    &friendly.chars().take(max).collect::<String>(),
                    vx,
                    y + 2.0,
                    name_c,
                );
                text(
                    &key.chars().take(max).collect::<String>(),
                    vx,
                    y + 14.0,
                    TextColour::Green,
                );
                if let Some(note) = locked {
                    // Gray, no slider, box or steps (owner, 2026-12-09).
                    text(value, bx + 4.0, y + 4.0, TextColour::White);
                    let fit = ((w - vx) / 8.0) as usize;
                    let note: String = note.chars().take(fit).collect();
                    text(&note, vx, y + VALUE_H - 2.0, TextColour::White);
                    continue;
                }
                if let (Some((lo, hi)), Ok(n)) = (slider, value.trim().parse::<f32>()) {
                    let f = if hi > lo {
                        ((n - *lo as f32) / (*hi - *lo) as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    draw_rectangle(sx, y + 9.0, sw, 3.0, field_bg);
                    draw_rectangle(sx, y + 9.0, sw * f, 3.0, accent);
                    draw_circle(sx + sw * f, y + 10.5, 4.5, LIGHTGRAY);
                }
                draw_rectangle(bx, y + 2.0, BOX_W, 16.0, field_bg);
                draw_rectangle_lines(
                    bx,
                    y + 2.0,
                    BOX_W,
                    16.0,
                    1.0,
                    if editing { accent } else { line_c },
                );
                let fit = (BOX_W / 8.0) as usize - 1;
                let (shown, colour) = match &ed.typing {
                    Some(Field::Value(k, t)) if this(k) && t.is_empty() => {
                        (input_tail(value, fit, true, blink), TextColour::Green)
                    }
                    Some(Field::Value(k, t)) if this(k) => {
                        (input_tail(t, fit, true, blink), TextColour::Yellow)
                    }
                    _ => (value.chars().take(fit).collect(), name_c),
                };
                text(&shown, bx + 4.0, y + 4.0, colour);
                text("-", bx + BOX_W + 3.0, y + 4.0, TextColour::Green);
                text("+", bx + BOX_W + STEP_W + 3.0, y + 4.0, TextColour::Green);
                let unit: String = unit.chars().take(((w - bx) / 8.0) as usize).collect();
                text(&unit, bx, y + 18.0, TextColour::Green);
                if *missing {
                    let fit = ((w - vx) / 8.0) as usize;
                    let note: String = MISSING_NOTE.chars().take(fit).collect();
                    text(&note, vx, y + VALUE_H - 2.0, TextColour::White);
                }
                if *changed && (y..y + VALUE_H).contains(&mouse.1) && mouse.0 > vx && mouse.0 < w {
                    hover_saved = Some((saved.clone().unwrap_or_default(), mouse.0, y));
                }
            }
        }
    }
    if let Some((s, x, y)) = hover_saved {
        let t = format!("Saved: {s}");
        let tw = t.len() as f32 * 8.0 + 8.0;
        let x = x.min(w - tw - 4.0);
        draw_rectangle(x, y - 16.0, tw, 14.0, BLACK);
        draw_rectangle_lines(x, y - 16.0, tw, 14.0, 1.0, line_c);
        text(&t, x + 4.0, y - 15.0, TextColour::White);
    }

    if let Some(Field::SaveAs(name)) = &ed.typing {
        let (px, py, pw, ph) = layout.prompt_for(name_prompt);
        draw_rectangle(px, py, pw, ph, BLACK);
        crate::ui::tube_frame(Rect::new(px, py, pw, ph), Color::from_rgba(10, 25, 10, 255));
        let rows = layout.prompt_rows(name_prompt);
        for (i, row) in rows.iter().enumerate() {
            text(
                row,
                px + 10.0,
                py + 10.0 + i as f32 * 14.0,
                TextColour::Green,
            );
        }
        let dy = rows.len().saturating_sub(1) as f32 * 14.0;
        text(
            &input_tail(name, BitmapFont::columns(pw - 20.0), true, blink),
            px + 10.0,
            py + 28.0 + dy,
            TextColour::Yellow,
        );
        text(
            "Enter: save   Esc: cancel",
            px + 10.0,
            py + 48.0 + dy,
            TextColour::Green,
        );
        if let Some(status) = &ed.status {
            let shown: String = status.chars().take(((pw - 20.0) / 8.0) as usize).collect();
            text(&shown, px + 10.0, py + 70.0 + dy, TextColour::Yellow);
        }
    }
    if ed.prompt == Some(Prompt::Overwrite) {
        let question = host.overwrite_question();
        let (px, py, pw, ph) = layout.prompt_for(question);
        draw_rectangle(px, py, pw, ph, BLACK);
        crate::ui::tube_frame(Rect::new(px, py, pw, ph), Color::from_rgba(10, 25, 10, 255));
        let rows = layout.prompt_rows(question);
        for (i, row) in rows.iter().enumerate() {
            text(
                row,
                px + 10.0,
                py + 10.0 + i as f32 * 14.0,
                TextColour::Yellow,
            );
        }
        let dy = rows.len().saturating_sub(1) as f32 * 14.0;
        if let Some(Field::SaveAs(name)) = &ed.typing {
            text(name, px + 10.0, py + 28.0 + dy, TextColour::White);
        }
        for (i, label) in ["[ Yes ]", "[ No ]"].into_iter().enumerate() {
            let (bx, by, bw, bh) = layout.prompt_button_for(question, i + 2);
            draw_rectangle_lines(bx, by, bw, bh, 2.0, line_c);
            text(
                label,
                bx + (bw - label.len() as f32 * 8.0) / 2.0,
                by + (bh - 12.0) / 2.0,
                TextColour::White,
            );
        }
    }
    if let Some(question) = ed.prompt.and_then(Prompt::yes_no_question) {
        let (px, py, pw, ph) = layout.save_confirmation_prompt(question);
        draw_rectangle(px, py, pw, ph, BLACK);
        crate::ui::tube_frame(Rect::new(px, py, pw, ph), Color::from_rgba(10, 25, 10, 255));
        for (i, row) in save_confirmation_rows(question, pw).iter().enumerate() {
            text(
                row,
                px + 10.0,
                py + 10.0 + i as f32 * 14.0,
                TextColour::Yellow,
            );
        }
        for (i, label) in ["[ Yes ]", "[ No ]"].into_iter().enumerate() {
            let (bx, by, bw, bh) = layout.save_confirmation_button(question, i);
            draw_rectangle_lines(bx, by, bw, bh, 2.0, line_c);
            text(
                label,
                bx + (bw - label.len() as f32 * 8.0) / 2.0,
                by + (bh - 12.0) / 2.0,
                if i == 1 {
                    TextColour::Yellow
                } else {
                    TextColour::White
                },
            );
        }
    }
    if ed.prompt == Some(Prompt::Unsaved) {
        let (px, py, pw, ph) = layout.unsaved_prompt(host);
        draw_rectangle(px, py, pw, ph, BLACK);
        crate::ui::tube_frame(Rect::new(px, py, pw, ph), Color::from_rgba(10, 25, 10, 255));
        text(UNSAVED_TEXT, px + 10.0, py + 10.0, TextColour::Yellow);
        for (i, (label, _)) in unsaved_buttons(host).iter().enumerate() {
            let (bx, by, bw, bh) = layout.unsaved_button(host, i);
            // 2 px: a 1 px line can vanish when the UI is scaled.
            draw_rectangle_lines(bx, by, bw, bh, 2.0, line_c);
            let tx = (bx + (bw - label.len() as f32 * 8.0) / 2.0).floor();
            text(
                label,
                tx,
                (by + (bh - 12.0) / 2.0).floor(),
                TextColour::White,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_panel::Host;
    use crate::ship_editor::targets::TargetMode;
    use crate::ship_editor::{sets, ShipEditor};

    fn jav(key: &str) -> ValueId {
        ("Javelin".to_owned(), key.to_owned())
    }
    use sim::settings::ShipKind;

    const SVS: &str = include_str!("../../../../assets/ships/svs.conf");

    fn open(name: &str) -> (Game, ShipEditor) {
        let d = std::env::temp_dir().join(format!("ssr-panel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let file = sets::create(&d, "t", SVS).unwrap();
        let doc = sets::read(&file).unwrap();
        let mut g = Game::preview(SVS, ShipKind::Warbird);
        let ed = ShipEditor::open("t".into(), file, doc, &mut g);
        (g, ed)
    }

    const L: Layout = Layout { w: 600.0, h: 640.0 };

    #[test]
    fn buttons_are_found() {
        let (mut g, mut ed) = open("buttons");
        let b = L.buttons(&ed);
        let (_, x, y, w, _) = b.iter().find(|b| b.0 == Hit::Extra(2)).unwrap();
        let hit = L.hit(&ed, x + w / 2.0, *y + 4.0).unwrap();
        assert_eq!(hit, Hit::Extra(2));
        apply(&mut ed, &mut g, hit);
        assert_eq!(ed.targets.mode(), TargetMode::Bots);
        let (_, x, y, _, _) = b.iter().find(|b| b.0 == Hit::Exit).unwrap();
        assert_eq!(L.hit(&ed, x + 2.0, *y + 2.0), Some(Hit::Exit));
        assert!(
            b.iter().all(|b| b.1 >= 0.0 && b.1 + b.3 <= L.w),
            "buttons fit"
        );
    }

    #[test]
    fn ship_save_only_overwrites_the_file_after_confirmation() {
        let (mut g, mut ed) = open("confirm-ship-save");
        let before = std::fs::read(&ed.file).unwrap();
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        let layout = Layout { w: 420.0, h: 480.0 };
        let (_, x, y, _, _) = layout
            .buttons(&ed)
            .into_iter()
            .find(|b| b.0 == Hit::Save)
            .unwrap();
        let save = layout.hit(&ed, x + 2.0, y + 2.0).unwrap();
        apply(&mut ed, &mut g, save.clone());
        let Some(Prompt::ConfirmSave(question)) = ed.prompt else {
            panic!("Save should ask before writing");
        };
        assert_eq!(
            question,
            "This will overwrite the current settings file.  Proceed?"
        );
        assert_eq!(std::fs::read(&ed.file).unwrap(), before);
        assert!(layout.hit(&ed, x + 2.0, y + 2.0).is_none());

        let (bx, by, bw, bh) = layout.save_confirmation_button(question, 1);
        let no = layout.hit(&ed, bx + bw / 2.0, by + bh / 2.0).unwrap();
        assert_eq!(no, Hit::ConfirmSaveNo);
        apply(&mut ed, &mut g, no);
        assert!(ed.prompt.is_none() && ed.dirty());
        assert_eq!(std::fs::read(&ed.file).unwrap(), before);

        apply(&mut ed, &mut g, save);
        let (bx, by, bw, bh) = layout.save_confirmation_button(question, 0);
        let yes = layout.hit(&ed, bx + bw / 2.0, by + bh / 2.0).unwrap();
        assert_eq!(yes, Hit::ConfirmSaveYes);
        assert_eq!(apply(&mut ed, &mut g, yes), PanelAction::None);
        assert!(ed.prompt.is_none() && !ed.dirty());
        assert_eq!(
            sets::read(&ed.file).unwrap().get("Warbird", "MaximumSpeed"),
            Some("4000")
        );
    }

    #[test]
    fn sections_and_values_are_found() {
        let (mut g, mut ed) = open("rows");
        // Second shown section row: Javelin.
        let y = TOP + SEARCH_H + 4.0 + SECTION_ROW_H + 2.0;
        let hit = L.hit(&ed, 20.0, y).unwrap();
        apply(&mut ed, &mut g, hit);
        assert_eq!(ed.section_name(), "Javelin");
        // First value row (after the Movement heading): Top Speed's box.
        let rows = ed.rows();
        let (vy, i) = L.place_rows(&rows, 0, TOP)[1];
        assert!(matches!(&rows[i], Row::Value { key, .. } if key == "MaximumSpeed"));
        let hit = L.hit(&ed, L.box_x() + 4.0, vy + 6.0).unwrap();
        assert_eq!(hit, Hit::ValueBox(jav("MaximumSpeed")));
        apply(&mut ed, &mut g, hit);
        // Type a new value: Backspace everything, then 4000, Enter.
        for _ in 0..10 {
            type_keys(&mut ed, &mut g, &[], 1, false, false);
        }
        type_keys(&mut ed, &mut g, &['4', '0', '0', '0'], 0, true, false);
        assert_eq!(ed.doc.get("Javelin", "MaximumSpeed"), Some("4000"));
        assert_eq!(g.world.ships[ShipKind::Javelin.index()].maximum_speed, 4000);
        // The + step.
        let hit = L
            .hit(&ed, L.box_x() + BOX_W + STEP_W + 4.0, vy + 6.0)
            .unwrap();
        apply(&mut ed, &mut g, hit);
        assert_eq!(ed.doc.get("Javelin", "MaximumSpeed"), Some("4001"));
        let hit = L.hit(&ed, L.box_x() + BOX_W + 4.0, vy + 6.0).unwrap();
        apply(&mut ed, &mut g, hit);
        apply(&mut ed, &mut g, Hit::Step(jav("MaximumSpeed"), -1));
        assert_eq!(ed.doc.get("Javelin", "MaximumSpeed"), Some("3999"));
        // The slider's left end.
        let (sx, _) = L.slider();
        let hit = L.hit(&ed, sx, vy + 10.0).unwrap();
        apply(&mut ed, &mut g, hit);
        assert_eq!(ed.doc.get("Javelin", "MaximumSpeed"), Some("0"));
        assert_eq!(ed.drag, Some(jav("MaximumSpeed")));
    }

    #[test]
    fn exit_with_changes_prompts_then_discards() {
        let (mut g, mut ed) = open("exit");
        ed.set_value(&mut g, "MaximumSpeed", "4000").unwrap();
        assert_eq!(apply(&mut ed, &mut g, Hit::Exit), PanelAction::None);
        assert_eq!(ed.prompt, Some(Prompt::Unsaved));
        assert_eq!(
            prompt_keys(&mut ed, &mut g, false, false, false, true),
            PanelAction::None
        );
        assert_eq!(ed.prompt, None);
        apply(&mut ed, &mut g, Hit::Exit);
        let (bx, by, bw, bh) = L.prompt_button(2);
        let hit = L.hit(&ed, bx + bw / 2.0, by + bh / 2.0).unwrap();
        assert_eq!(hit, Hit::PromptDiscard);
        assert_eq!(apply(&mut ed, &mut g, hit), PanelAction::ExitDiscard);
    }

    #[test]
    fn shared_save_confirmation_fits_panel() {
        let question = crate::arena_builder::SAVE_PACK_QUESTION;
        for w in [420.0, 760.0] {
            let l = Layout { w, h: 480.0 };
            let (x, y, pw, ph) = l.save_confirmation_prompt(question);
            let rows = save_confirmation_rows(question, pw);
            assert_eq!(
                rows.join(" ")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
                question.split_whitespace().collect::<Vec<_>>().join(" ")
            );
            assert!(rows.iter().all(|r| r.len() as f32 * 8.0 <= pw - 20.0));
            for i in 0..2 {
                let (bx, by, bw, bh) = l.save_confirmation_button(question, i);
                assert!(bx >= x && bx + bw <= x + pw && by + bh <= y + ph);
                assert!(by >= y + 10.0 + rows.len() as f32 * 14.0);
            }
        }
    }

    #[test]
    fn small_windows_fit_their_whole_sentence() {
        // Owner, 2026-12-15: "Name of the new settings file (kept in the
        // arena pack):" was cut off; the window is as wide as its sentence.
        let text = "Name of the new settings file (kept in the arena pack):";
        let wide = Layout { w: 760.0, h: 480.0 };
        let (px, _, pw, _) = wide.prompt_for(text);
        assert!(pw >= text.len() as f32 * 8.0 + 20.0, "{pw}");
        assert!(px >= 0.0 && px + pw <= wide.w);
        assert_eq!(wide.prompt_rows(text), vec![text.to_owned()]);
        // A short sentence keeps the usual width (room for its buttons).
        assert_eq!(
            wide.prompt_for("Overwrite existing settings file?").2,
            420.0
        );
        // Too narrow a panel: the sentence wraps, every word shown.
        let narrow = Layout { w: 420.0, h: 480.0 };
        let rows = narrow.prompt_rows(text);
        assert!(rows.len() > 1);
        assert_eq!(rows.join(" "), text);
        let (_, _, pw, ph) = narrow.prompt_for(text);
        assert!(rows.iter().all(|r| r.len() as f32 * 8.0 <= pw - 20.0));
        assert!(ph > wide.prompt_for(text).3, "taller for the extra line");
    }

    #[test]
    fn unsaved_prompt_buttons_fit_their_labels() {
        // Owner, 2026-12-09: the labels spilled out of their buttons.
        let (mut g, mut ed) = open("prompt-fit");
        ed.set_value(&mut g, "MaximumSpeed", "5000").unwrap();
        apply(&mut ed, &mut g, Hit::Exit);
        for layout in [
            Layout { w: 420.0, h: 480.0 },
            L,
            Layout { w: 760.0, h: 900.0 },
        ] {
            let (px, py, pw, ph) = layout.prompt();
            assert!(px >= 0.0 && px + pw <= layout.w, "window inside the panel");
            assert!(pw >= 2.0 * 10.0 + "You have unsaved changes.".len() as f32 * 8.0);
            for (i, (label, want)) in PROMPT_BUTTONS.iter().enumerate() {
                let (bx, by, bw, bh) = layout.prompt_button(i);
                assert!(bx >= px && bx + bw <= px + pw && by + bh <= py + ph);
                assert!(label.len() as f32 * 8.0 + 8.0 <= bw, "{label} fits");
                assert!(bh >= 12.0 + 6.0, "{label} fits in height");
                let hit = layout.hit(&ed, bx + 2.0, by + bh / 2.0);
                assert_eq!(hit.as_ref(), Some(want), "{label}");
            }
        }
    }

    #[test]
    fn unsaved_prompt_save_as_names_a_new_set_then_leaves() {
        // Owner, 2026-12-09: the unsaved-changes window offers Save as.
        let (mut g, mut ed) = open("prompt-save-as");
        ed.set_value(&mut g, "MaximumSpeed", "5000").unwrap();
        apply(&mut ed, &mut g, Hit::Exit);
        // A opens the name box; Esc goes back to the question.
        assert_eq!(
            prompt_keys(&mut ed, &mut g, false, true, false, false),
            PanelAction::None
        );
        assert!(matches!(ed.typing, Some(Field::SaveAs(_))));
        assert_eq!(ed.prompt, None);
        assert_eq!(
            type_keys(&mut ed, &mut g, &[], 0, false, true),
            PanelAction::None
        );
        assert_eq!(ed.prompt, Some(Prompt::Unsaved));
        // The button does the same; a name and Enter saves and leaves.
        assert_eq!(apply(&mut ed, &mut g, Hit::PromptSaveAs), PanelAction::None);
        let typed: Vec<char> = "fast-wb".chars().collect();
        type_keys(&mut ed, &mut g, &typed, 0, false, false);
        assert_eq!(
            type_keys(&mut ed, &mut g, &[], 0, true, false),
            PanelAction::Exit
        );
        assert_eq!(ed.name, "fast-wb");
        assert!(ed.file.exists());
        assert!(!ed.dirty());
    }

    #[test]
    fn typing_replaces_the_value() {
        let (mut g, mut ed) = open("replace");
        apply(
            &mut ed,
            &mut g,
            Hit::ValueBox(("Warbird".to_owned(), "MaximumSpeed".to_owned())),
        );
        type_keys(&mut ed, &mut g, &['4', '0', '0', '0'], 0, true, false);
        assert_eq!(ed.doc.get("Warbird", "MaximumSpeed"), Some("4000"));
        // Enter on an untouched box changes nothing.
        apply(
            &mut ed,
            &mut g,
            Hit::ValueBox(("Warbird".to_owned(), "MaximumSpeed".to_owned())),
        );
        type_keys(&mut ed, &mut g, &[], 0, true, false);
        assert_eq!(ed.doc.get("Warbird", "MaximumSpeed"), Some("4000"));
        assert!(ed.status.is_none(), "{:?}", ed.status);
    }

    #[test]
    fn steps_cycle_brick_modes() {
        let (mut g, mut ed) = open("modes");
        let brick = ed.sections.iter().position(|s| s == "Brick").unwrap();
        ed.select_section(&mut g, brick);
        let id = ("Brick".to_owned(), "BrickMode".to_owned());
        apply(&mut ed, &mut g, Hit::Step(id.clone(), 1));
        assert_eq!(ed.doc.get("Brick", "BrickMode"), Some("BRICK_AHEAD"));
        apply(&mut ed, &mut g, Hit::Step(id.clone(), -1));
        apply(&mut ed, &mut g, Hit::Step(id.clone(), -1));
        assert_eq!(ed.doc.get("Brick", "BrickMode"), Some("BRICK_CAGE"));
        assert_eq!(
            g.world.arena.weapons.brick_mode,
            sim::settings::BrickMode::Cage
        );
    }

    #[test]
    fn slider_values() {
        assert_eq!(slider_value((0, 8000), 0.5), 4000);
        assert_eq!(slider_value((-100, 100), 0.0), -100);
        assert_eq!(slider_value((0, 10), 2.0), 10);
    }
}
