//! The Chats window (the owner's sketch, 2026-12-26): from the right edge,
//! under the numbers and above the radar. The game goes on behind it.

use super::store::{Said, State};
use super::{Chats, LONGEST};
use crate::controls::Keyboard;
use crate::mode_details::ModeDetails;
use crate::options::KeyState;
use crate::ui::{self, tube_frame, BitmapFont, TextColour};
use chrono::{Local, NaiveDate, TimeZone};
use look::widgets::TextField;
use macroquad::prelude::*;
use net::cert::Fingerprint;
use net::player::Id;

const W: f32 = BitmapFont::W;
/// A row of the list, and a line of a chat.
const ROW: f32 = 17.0;
const LINE: f32 = 15.0;
/// Just under the numbers at the top right (the owner's outline).
const TOP: f32 = 133.0;
const EDGE: f32 = 4.0;
/// The outline was 424 of 1541 pixels wide.
const LEAST_WIDTH: f32 = 424.0;
const SHARE: f32 = 0.275;
/// Ever so slightly see-through.
const FILL: Color = Color::new(0.02, 0.06, 0.03, 0.88);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    List,
    With(Id),
    Channel(String),
    Squad,
    /// With whom?
    New,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    Close,
    Go(View),
    /// The line to type in.
    Type,
    /// Start the chat with the name typed.
    Begin,
    Delete,
    /// Yes, delete it.
    Sure,
    Keep,
    Ignore,
    Leave,
    /// The window about our pilots.
    Pilot,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub at: Rect,
    pub text: String,
    pub colour: TextColour,
    pub hit: Option<Hit>,
    /// It has a frame.
    pub button: bool,
}

/// What keeps us from chatting here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Missing {
    /// A game on this computer, or a LAN beacon.
    #[default]
    Online,
    /// The zone's directory keeps no pilots.
    Database,
    /// We came in without a pilot.
    Pilot,
}

impl Missing {
    pub fn text(self) -> &'static str {
        match self {
            Missing::Online => {
                "Chats work in online zones, with a pilot of your own. This isn't an online zone."
            }
            Missing::Database => {
                "This zone knows no pilots yet, and chats are between pilots. Its owner turns them on: \
                 in Directory Database Host, with the address of a directory of the network. A minute later leave the zone and \
                 join it again: the game then asks for your pilot."
            }
            Missing::Pilot => {
                "You play here without a pilot, and chats are between pilots. Make one, or enter his \
                 name and password, then leave the zone and join it again."
            }
        }
    }
}

#[derive(Default)]
pub struct Window {
    pub open: bool,
    pub view: View,
    /// For [`Chats::frame`]: the zone the database was told.
    pub zone: Option<Fingerprint>,
    /// Typed letters go here and not to the zone's chat.
    typing: bool,
    field: Option<TextField>,
    /// Lines scrolled: down the list, or back in a chat.
    first: usize,
    sure: bool,
    /// Why there are no chats here.
    pub missing: Missing,
    /// [`Hit::Pilot`] was pressed.
    pub wants_pilot: bool,
    pub note: Option<String>,
}

impl Window {
    pub fn go(&mut self, v: View) {
        self.typing = v != View::List;
        // (What was half typed stays with its chat only.)
        if v != self.view || self.field.is_none() {
            self.field = Some(TextField::new("", LONGEST));
        }
        self.view = v;
        self.open = true;
        (self.first, self.sure, self.note) = (0, false, None);
    }

    pub fn is_typing(&self) -> bool {
        self.open && self.typing
    }
}

fn cell(x: f32, y: f32, text: &str, colour: TextColour) -> Cell {
    Cell {
        at: Rect::new(x, y, BitmapFont::width(text), BitmapFont::H),
        text: text.to_owned(),
        colour,
        hit: None,
        button: false,
    }
}

fn button(x: f32, y: f32, text: &str, hit: Hit) -> Cell {
    Cell {
        at: Rect::new(x, y - 2.0, BitmapFont::width(text) + 8.0, 16.0),
        hit: Some(hit),
        button: true,
        ..cell(x, y, text, TextColour::Green)
    }
}

fn short(t: &str, most: usize) -> String {
    t.chars().take(most).collect()
}

fn day(unix: u64) -> NaiveDate {
    let t = Local.timestamp_opt(unix as i64, 0).single();
    t.unwrap_or_default().date_naive()
}

fn clock(unix: u64) -> String {
    let t = Local.timestamp_opt(unix as i64, 0).single();
    t.unwrap_or_default().format("%-H:%M").to_string()
}

/// When a chat was last used: the hour today, else the day.
fn when(unix: u64, now: u64) -> String {
    if day(unix) == day(now) {
        clock(unix)
    } else {
        day(unix).format("%b%-d").to_string()
    }
}

/// One line of a chat as shown: its beginning (time and name), what was
/// said; or a day.
enum Shown {
    Day(String),
    Said {
        time: String,
        name: String,
        mine: bool,
        text: String,
        note: &'static str,
    },
}

/// Longest name in front of a line.
const NAME: usize = 12;

fn lay_out<'a>(
    all: impl Iterator<Item = (u64, &'a str, bool, &'a str, &'static str)>,
    columns: usize,
    now: u64,
) -> Vec<Shown> {
    let mut out = Vec::new();
    let mut last = None;
    for (time, name, mine, text, note) in all {
        let d = day(time);
        if last != Some(d) {
            last = Some(d);
            let t = if d == day(now) {
                "Today".into()
            } else {
                d.format("%A, %B %-d").to_string()
            };
            out.push(Shown::Day(format!("-- {t} --")));
        }
        let name = short(name, NAME);
        let room = columns.saturating_sub(6 + name.len() + 2).max(10);
        let rows = crate::chat::wrap(text, room);
        let n = rows.len();
        let fits = rows.last().is_none_or(|r| r.len() + note.len() <= room);
        for (i, row) in rows.into_iter().enumerate() {
            out.push(Shown::Said {
                time: if i == 0 { clock(time) } else { String::new() },
                name: name.clone(),
                mine,
                text: row.to_owned(),
                note: if i + 1 == n && fits { note } else { "" },
            });
        }
        if !fits {
            for row in crate::chat::wrap(note.trim_start(), room) {
                out.push(Shown::Said {
                    time: String::new(),
                    name: name.clone(),
                    mine,
                    text: String::new(),
                    note: row,
                });
            }
        }
    }
    out
}

fn note_of(s: &Said, there: bool) -> &'static str {
    match s.state {
        _ if !s.mine => "",
        State::Here => " (not sent yet)",
        // (He is on: it arrives any moment.)
        State::Waits if there => "",
        State::Waits => " (player currently offline, waiting for return)",
        State::Arrived => "",
        State::No => " (not sent)",
    }
}

impl Chats {
    /// We are in a zone as our pilot.
    pub fn is_here(&self) -> bool {
        self.store.is_some() && self.window.zone.is_some()
    }

    fn label(&self) -> String {
        match self.new_lines() {
            _ if !self.is_here() => "Chats".into(),
            0 => "Chats".into(),
            n => format!("Chats ({})", n.min(99)),
        }
    }

    /// Right of "Game mode details" (owner).
    fn button_at(&self, ui_w: f32) -> Rect {
        let d = ModeDetails::button_rect_for(ui_w);
        let w = BitmapFont::width(&self.label()) + 10.0;
        Rect::new(d.x + d.w + 8.0, d.y, w, d.h)
    }

    /// `bottom`: where the radar's clock begins.
    pub fn area(ui_w: f32, bottom: f32) -> Rect {
        let w = (ui_w * SHARE).max(LEAST_WIDTH).min(ui_w - 2.0 * EDGE);
        let w = w.floor();
        Rect::new(ui_w - EDGE - w, TOP, w, (bottom - TOP).max(160.0).floor())
    }

    /// Everything in the window.
    pub fn cells(&self, f: Rect, now: u64, blink: bool) -> Vec<Cell> {
        let w = &self.window;
        let (x, right) = (f.x + 8.0, f.x + f.w - 8.0);
        let top = f.y + 8.0;
        let close = button(right - W - 8.0, top, "x", Hit::Close);
        let mut out = Vec::new();
        if !self.is_here() {
            out.push(cell(x, top, "Chats", TextColour::Pink));
            out.push(close);
            let mut y = top + 34.0;
            for t in crate::chat::wrap(w.missing.text(), self.columns(f)) {
                out.push(cell(x, y, t, TextColour::Green));
                y += LINE;
            }
            if w.missing == Missing::Pilot {
                out.push(button(x, y + 12.0, "Your pilot...", Hit::Pilot));
            }
            return out;
        }
        if w.view == View::List {
            out.push(cell(x, top, "Chats", TextColour::Pink));
            let new = "New chat";
            let at = close.at.x - 10.0 - BitmapFont::width(new) - 8.0;
            out.push(button(at, top, new, Hit::Go(View::New)));
            out.push(close);
            self.list(f, now, &mut out);
            return out;
        }
        out.push(button(x, top, "< Chats", Hit::Go(View::List)));
        out.push(close);
        let after = x + 80.0;
        let room = BitmapFont::columns(right - 26.0 - after);
        let line_y = f.y + f.h - 46.0;
        let buttons = f.y + f.h - 20.0;
        match &w.view {
            View::List => {}
            View::New => {
                out.push(cell(after, top, "New chat", TextColour::Pink));
                let y = top + 34.0;
                out.push(cell(x, y, "The name of the pilot:", TextColour::Green));
                self.field(Rect::new(x, y + 18.0, f.w - 16.0, 18.0), blink, &mut out);
                out.push(button(x, y + 46.0, "Start", Hit::Begin));
            }
            View::With(id) => {
                let chat = self.store.as_ref().and_then(|s| s.chat(id));
                let name = chat.map_or("", |c| &c.name[..]);
                let place = self.places.get(id);
                out.push(cell(after, top, &short(name, room), TextColour::Yellow));
                let (t, colour) = match place {
                    None => (String::new(), TextColour::Blue),
                    Some(None) => ("offline".into(), TextColour::Red),
                    Some(Some(z)) if z.is_empty() => ("online".into(), TextColour::Blue),
                    Some(Some(z)) => (format!("in {z}"), TextColour::Blue),
                };
                let used = name.chars().count().min(room) + 1;
                let t = short(&t, room.saturating_sub(used));
                out.push(cell(after + used as f32 * W, top, &t, colour));
                let there = matches!(place, Some(Some(_)));
                let said = chat.map_or(&[][..], |c| &c.said);
                let all = self.newest(said, f).iter().map(|s| {
                    let who = if s.mine { "You" } else { name };
                    (s.time, who, s.mine, &s.text[..], note_of(s, there))
                });
                self.lines(f, line_y, lay_out(all, self.columns(f), now), &mut out);
                self.field(Rect::new(x, line_y, f.w - 16.0, 18.0), blink, &mut out);
                if w.sure {
                    let t = "Delete this chat for good?";
                    out.push(cell(x, buttons, t, TextColour::Yellow));
                    let b = button(
                        x + BitmapFont::width(t) + 10.0,
                        buttons,
                        "Delete",
                        Hit::Sure,
                    );
                    let next = b.at.x + b.at.w + 10.0;
                    out.push(b);
                    out.push(button(next, buttons, "Keep", Hit::Keep));
                } else {
                    let b = button(x, buttons, "Delete chat", Hit::Delete);
                    let next = b.at.x + b.at.w + 10.0;
                    out.push(b);
                    let ignored = (self.store.iter()).any(|s| s.ignored.iter().any(|i| i.0 == *id));
                    let t = if ignored { "Don't ignore" } else { "Ignore" };
                    out.push(button(next, buttons, t, Hit::Ignore));
                }
            }
            View::Channel(_) | View::Squad => {
                let c = self.room(&w.view);
                let squad = w.view == View::Squad;
                let sign = if squad { "#" } else { "" };
                let name = c.map_or("your squad", |c| &c.name[..]);
                let name = &format!("{sign}{name}");
                out.push(cell(after, top, &short(name, room), TextColour::Yellow));
                let people = c.map_or(0, |c| c.people);
                let t = format!("{people} {}", if squad { "online" } else { "here" });
                let at = after + (name.chars().count().min(room) + 1) as f32 * W;
                out.push(cell(at, top, &t, TextColour::Blue));
                let said = c.map_or(&[][..], |c| &c.said);
                let all = self.newest(said, f).iter().map(|s| {
                    let mine = s.from.is_empty();
                    let who = if mine { "You" } else { &s.from[..] };
                    (s.time, who, mine, &s.text[..], "")
                });
                self.lines(f, line_y, lay_out(all, self.columns(f), now), &mut out);
                self.field(Rect::new(x, line_y, f.w - 16.0, 18.0), blink, &mut out);
                if squad {
                    let t = "?squadlist lists its pilots.";
                    out.push(cell(x, buttons, t, TextColour::Green));
                } else {
                    out.push(button(x, buttons, "Leave channel", Hit::Leave));
                }
            }
        }
        if let Some(n) = &w.note {
            let y = if w.view == View::New {
                top + 108.0
            } else {
                line_y - 18.0
            };
            let columns = self.columns(f);
            for (i, t) in crate::chat::wrap(n, columns).into_iter().enumerate() {
                out.push(cell(x, y + i as f32 * LINE, t, TextColour::Yellow));
            }
        }
        out
    }

    fn room(&self, v: &View) -> Option<&super::Channel> {
        match v {
            View::Channel(n) => self.channels.iter().find(|c| c.name == *n),
            View::Squad => self.squad.as_ref(),
            _ => None,
        }
    }

    /// Enough of a chat to fill the window: each line takes a row at least.
    fn newest<'a, T>(&self, all: &'a [T], f: Rect) -> &'a [T] {
        let n = Self::chat_rows(f) + self.window.first + 1;
        &all[all.len().saturating_sub(n)..]
    }

    fn columns(&self, f: Rect) -> usize {
        BitmapFont::columns(f.w - 16.0)
    }

    fn field(&self, r: Rect, blink: bool, out: &mut Vec<Cell>) {
        let w = &self.window;
        let text = w.field.as_ref().map_or("", |f| &f.text[..]);
        let blink = w.typing && blink;
        let room = BitmapFont::columns(r.w - 8.0);
        out.push(Cell {
            at: r,
            text: if w.typing || !text.is_empty() {
                look::text::input_tail(text, room, w.typing, blink)
            } else {
                "Click here to write.".into()
            },
            colour: if w.typing {
                TextColour::White
            } else {
                TextColour::Green
            },
            hit: Some(Hit::Type),
            button: false,
        });
    }

    /// The newest at the bottom.
    fn lines(&self, f: Rect, bottom: f32, all: Vec<Shown>, out: &mut Vec<Cell>) {
        let x = f.x + 8.0;
        let rows = Self::chat_rows(f);
        let back = self.window.first.min(all.len().saturating_sub(rows));
        let end = all.len() - back;
        let mut y = bottom - 8.0 - LINE;
        for s in all[end.saturating_sub(rows)..end].iter().rev() {
            match s {
                Shown::Day(t) => {
                    let at = f.x + ((f.w - BitmapFont::width(t)) / 2.0).floor();
                    out.push(cell(at, y, t, TextColour::Pink));
                }
                Shown::Said {
                    time,
                    name,
                    mine,
                    text,
                    note,
                } => {
                    let after = x + (6 + name.chars().count() + 2) as f32 * W;
                    if !time.is_empty() {
                        out.push(cell(x, y, &format!("{time:>5}"), TextColour::Blue));
                        let c = if *mine {
                            TextColour::Green
                        } else {
                            TextColour::Yellow
                        };
                        out.push(cell(x + 6.0 * W, y, &format!("{name}>"), c));
                    }
                    out.push(cell(after, y, text, TextColour::White));
                    let at = after + BitmapFont::width(text);
                    if !note.is_empty() && at + BitmapFont::width(note) <= f.x + f.w - 8.0 {
                        out.push(cell(at, y, note, TextColour::Crimson));
                    }
                }
            }
            y -= LINE;
        }
    }

    fn chat_rows(f: Rect) -> usize {
        ((f.h - 46.0 - 8.0 - 32.0) / LINE).max(1.0) as usize
    }

    fn list_rows(f: Rect) -> usize {
        ((f.h - 30.0 - 24.0) / ROW).max(1.0) as usize
    }

    fn list(&self, f: Rect, now: u64, out: &mut Vec<Cell>) {
        struct Item {
            text: [String; 4],
            view: Option<View>,
            new: bool,
            gone: bool,
        }
        let head = |t: &str| Item {
            text: [t.into(), String::new(), String::new(), String::new()],
            view: None,
            new: false,
            gone: false,
        };
        let news = |n: usize| match n {
            0 => String::new(),
            n => format!("{} new", n.min(999)),
        };
        let mut all = vec![head("Private")];
        let chats = self.store.iter().flat_map(|s| &s.chats);
        for c in chats {
            let (place, gone) = match self.places.get(&c.with) {
                None => (String::new(), false),
                Some(None) => ("offline".into(), true),
                Some(Some(z)) if z.is_empty() => ("online".into(), false),
                Some(Some(z)) => (z.clone(), false),
            };
            let n = c.new_lines();
            let last = c.said.last().map_or(String::new(), |s| when(s.time, now));
            all.push(Item {
                text: [c.name.clone(), place, news(n), last],
                view: Some(View::With(c.with)),
                new: n > 0,
                gone,
            });
        }
        if all.len() == 1 {
            all.push(head("  No chats yet."));
        }
        all.push(head(""));
        all.push(head("Squad"));
        all.push(match &self.squad {
            None => head("  None. ?squadjoin=NAME:PASSWORD joins one."),
            Some(c) => Item {
                text: [
                    format!("#{}", c.name),
                    format!("{} online", c.people),
                    news(c.new),
                    c.said.last().map_or(String::new(), |s| when(s.time, now)),
                ],
                view: Some(View::Squad),
                new: c.new > 0,
                gone: false,
            },
        });
        all.push(head(""));
        all.push(head("Channels"));
        for (i, c) in self.channels.iter().enumerate() {
            let last = c.said.last().map_or(String::new(), |s| when(s.time, now));
            all.push(Item {
                text: [
                    format!("{} {}", i + 1, c.name),
                    format!("{} here", c.people),
                    news(c.new),
                    last,
                ],
                view: Some(View::Channel(c.name.clone())),
                new: c.new > 0,
                gone: false,
            });
        }
        if self.channels.is_empty() {
            all.push(head("  Type ?chat=NAME to join one."));
        }
        let (x, y) = (f.x + 8.0, f.y + 34.0);
        let columns = self.columns(f);
        // Where each of the four begins.
        let place = (columns * 30 / 100).max(14);
        let new = columns * 68 / 100;
        let rows = Self::list_rows(f);
        let first = self.window.first.min(all.len().saturating_sub(rows));
        for (i, item) in all.into_iter().skip(first).take(rows).enumerate() {
            let y = y + i as f32 * ROW;
            let [a, b, c, d] = item.text;
            let Some(v) = item.view else {
                let hint = a.starts_with(' ');
                let colour = if hint {
                    TextColour::White
                } else {
                    TextColour::Pink
                };
                out.push(cell(x, y, &a, colour));
                continue;
            };
            out.push(Cell {
                at: Rect::new(f.x + 4.0, y - 3.0, f.w - 8.0, ROW),
                text: String::new(),
                colour: TextColour::White,
                hit: Some(Hit::Go(v)),
                button: false,
            });
            let colour = if item.new {
                TextColour::Yellow
            } else {
                TextColour::White
            };
            out.push(cell(x + 4.0, y, &short(&a, place - 2), colour));
            let where_ = if item.gone {
                TextColour::Red
            } else {
                TextColour::Blue
            };
            let at = |n: usize| x + n as f32 * W;
            out.push(cell(at(place), y, &short(&b, new - place - 1), where_));
            out.push(cell(at(new), y, &c, TextColour::Yellow));
            let end = columns.saturating_sub(d.len());
            out.push(cell(at(end), y, &d, TextColour::Green));
        }
        let t = if self.is_up() {
            "Click a chat to open it."
        } else {
            "Looking for the pilot database..."
        };
        out.push(cell(x, f.y + f.h - 20.0, t, TextColour::Green));
    }

    /// The mouse wheel, over the window: whether it was used.
    pub fn wheel(&mut self, p: (f32, f32), f: Rect, up: bool) -> bool {
        if !self.window.open || !f.contains(vec2(p.0, p.1)) {
            return false;
        }
        // (In a chat, up is back in time.)
        let back = up == (self.window.view != View::List);
        let most = match &self.window.view {
            View::New => 0,
            View::List => {
                let n = self.store.as_ref().map_or(0, |s| s.chats.len()).max(1);
                (n + self.channels.len().max(1) + 6).saturating_sub(Self::list_rows(f))
            }
            v => {
                let n = self.lines_of(v, self.columns(f));
                n.saturating_sub(Self::chat_rows(f))
            }
        };
        let w = &mut self.window;
        w.first = if back {
            (w.first + 3).min(most)
        } else {
            w.first.min(most).saturating_sub(3)
        };
        true
    }

    fn lines_of(&self, v: &View, columns: usize) -> usize {
        match v {
            View::With(id) => {
                let c = self.store.as_ref().and_then(|s| s.chat(id));
                let Some(c) = c else {
                    return 0;
                };
                let there = matches!(self.places.get(id), Some(Some(_)));
                let all = c.said.iter().map(|s| {
                    let who = if s.mine { "You" } else { &c.name[..] };
                    (s.time, who, s.mine, &s.text[..], note_of(s, there))
                });
                lay_out(all, columns, 0).len()
            }
            View::Channel(_) | View::Squad => {
                let c = self.room(v);
                let all = c.iter().flat_map(|c| &c.said).map(|s| {
                    let who = if s.from.is_empty() { "You" } else { &s.from };
                    (s.time, who, s.from.is_empty(), &s.text[..], "")
                });
                lay_out(all, columns, 0).len()
            }
            _ => 0,
        }
    }

    /// A click: whether it was for the window or its button.
    pub fn click(&mut self, p: (f32, f32), ui_w: f32, f: Rect, now: u64) -> bool {
        let at = vec2(p.0, p.1);
        if self.button_at(ui_w).contains(at) {
            if self.window.open {
                self.window.open = false;
            } else {
                let v = std::mem::take(&mut self.window.view);
                // (Back where it was, but not typing.)
                self.window.open = true;
                self.window.view = v;
                self.window.typing = false;
            }
            return true;
        }
        if !self.window.open {
            return false;
        }
        if !f.contains(at) {
            // The keys go back to the zone's chat.
            self.window.typing = false;
            return false;
        }
        let cells = self.cells(f, now, false);
        let hit = cells
            .into_iter()
            .find(|c| c.hit.is_some() && c.at.contains(at));
        match hit.and_then(|c| c.hit) {
            Some(h) => self.press(h),
            None => self.window.typing = false,
        }
        true
    }

    pub fn press(&mut self, h: Hit) {
        match h {
            Hit::Close => {
                self.window.open = false;
                self.window.typing = false;
            }
            Hit::Go(v) => self.window.go(v),
            Hit::Pilot => self.window.wants_pilot = true,
            Hit::Type => self.window.typing = true,
            Hit::Begin => self.enter(),
            Hit::Delete => self.window.sure = true,
            Hit::Keep => self.window.sure = false,
            Hit::Sure => {
                if let (View::With(id), Some(s)) = (&self.window.view, &mut self.store) {
                    s.delete(id);
                    self.window.go(View::List);
                }
            }
            Hit::Ignore => {
                if let (View::With(id), Some(s)) = (&self.window.view, &mut self.store) {
                    let name = s.chat(id).map(|c| c.name.clone()).unwrap_or_default();
                    let on = !s.is_ignored(id);
                    s.ignore(*id, &name, on);
                    self.ignore_news.push((name, on));
                }
            }
            Hit::Leave => {
                if let View::Channel(n) = self.window.view.clone() {
                    let all = self.channels.iter().map(|c| c.name.clone());
                    let all = all.filter(|c| *c != n).collect();
                    self.join(all);
                    self.window.go(View::List);
                }
            }
        }
    }

    /// Enter was pressed in the line.
    fn enter(&mut self) {
        let Some(f) = &mut self.window.field else {
            return;
        };
        let text = std::mem::take(&mut f.text);
        if text.trim().is_empty() {
            return;
        }
        // A command is one here too, never something the others read (a
        // squad's password; owner, 2026-12-28).
        let mut signs = text.trim_start().chars();
        let is_command = signs.next() == Some('?') && signs.next().is_some_and(char::is_alphabetic);
        let done = match self.window.view.clone() {
            View::List => Ok(()),
            v if is_command && v != View::New => {
                self.typed.push(text.trim().to_owned());
                self.typed_in = Some(v);
                Ok(())
            }
            View::New => self.begin(&text),
            View::With(id) => {
                let c = self.store.as_ref().and_then(|s| s.chat(&id));
                let name = c.map(|c| c.name.clone()).unwrap_or_default();
                let done = self.tell_him(id, &name, &text);
                if done.is_ok() {
                    // (As the original shows ours; owner.)
                    self.spoken.push((0, accounts::talk::plain(&text)));
                }
                done
            }
            View::Channel(n) => self.speak_in(&n, &text),
            View::Squad => self.speak_to_squad("", &text),
        };
        self.window.first = 0;
        // (What couldn't be sent stays in the line.)
        self.window.note = done.err();
        if self.window.note.is_some() {
            if let Some(f) = &mut self.window.field {
                f.text = text;
            }
        }
    }

    /// Esc, before any menu: whether it only gave the keys back.
    pub fn escape(&mut self) -> bool {
        let ours = self.is_here() && self.window.is_typing();
        if ours {
            self.window.typing = false;
        }
        ours
    }

    /// As if it was typed and Enter pressed.
    #[cfg(test)]
    pub fn write(&mut self, t: &str) {
        self.window.field = Some(TextField::new(t, LONGEST));
        self.enter();
    }

    /// Typing, before the zone's chat: whether the keys were ours.
    pub fn keys(&mut self, keyboard: &Keyboard) -> bool {
        if !self.is_here() || !self.window.is_typing() {
            return false;
        }
        let letters: Vec<char> = std::iter::from_fn(get_char_pressed).collect();
        if let Some(f) = &mut self.window.field {
            if keyboard.backspaces() > 0 && keyboard.down(crate::options::Key::Ctrl) {
                f.text.clear();
            } else {
                f.typed(&letters, keyboard.backspaces());
            }
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            self.enter();
        }
        true
    }

    pub fn draw_button(&self, font: &BitmapFont) {
        let b = self.button_at(crate::view::ui_w());
        let (mx, my) = crate::view::ui_mouse();
        let lit = self.window.open || b.contains(vec2(mx, my));
        tube_frame(
            b,
            if lit {
                Color::new(0.10, 0.35, 0.12, 0.95)
            } else {
                Color::new(0.02, 0.08, 0.03, 0.85)
            },
        );
        let new = self.is_here() && self.new_lines() > 0;
        let colour = if new {
            TextColour::Yellow
        } else {
            TextColour::Green
        };
        font.draw(&self.label(), b.x + 5.0, b.y + 3.0, colour);
    }

    pub fn draw(&self, font: &BitmapFont, f: Rect, now: u64) {
        if !self.window.open {
            return;
        }
        tube_frame(f, FILL);
        let (mx, my) = crate::view::ui_mouse();
        for c in self.cells(f, now, ui::cursor_on()) {
            let over = c.hit.is_some() && c.at.contains(vec2(mx, my));
            if c.button {
                let fill = if over {
                    Color::new(0.10, 0.35, 0.12, 0.95)
                } else {
                    Color::new(0.02, 0.10, 0.04, 0.85)
                };
                tube_frame(c.at, fill);
                font.draw(&c.text, c.at.x + 4.0, c.at.y + 2.0, c.colour);
            } else if c.hit == Some(Hit::Type) {
                let frame = if self.window.typing || over {
                    Color::new(0.45, 0.85, 0.5, 0.9)
                } else {
                    Color::new(0.3, 0.5, 0.35, 0.8)
                };
                let r = c.at;
                draw_rectangle(r.x, r.y, r.w, 1.0, frame);
                draw_rectangle(r.x, r.y + r.h - 1.0, r.w, 1.0, frame);
                draw_rectangle(r.x, r.y, 1.0, r.h, frame);
                draw_rectangle(r.x + r.w - 1.0, r.y, 1.0, r.h, frame);
                font.draw(&c.text, c.at.x + 4.0, c.at.y + 3.0, c.colour);
            } else {
                if over {
                    draw_rectangle(c.at.x, c.at.y, c.at.w, c.at.h, look::widgets::CHOSEN);
                }
                font.draw(&c.text, c.at.x, c.at.y, c.colour);
            }
        }
    }
}
