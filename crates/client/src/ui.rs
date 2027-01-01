//! The bottom menu bar and its pop-up menus, after the owner's mockups
//! (`docs/mockups/`). Sizes and colours are measured from the 1920 x 1080
//! mockup and drawn at 1:1 pixels, centred along the bottom of the screen.
//!
//! Esc switches the bar into "selectable" mode and opens Ships; flying (and
//! everything else in game) carries on, except turning: Left/Right (or the
//! gamepad's d-pad) move along the bar, opening each menu; PgUp/PgDn (d-pad
//! up/down) choose a line and Enter (gamepad south) takes it. Q quits. While selectable: 1-8 pick a ship,
//! A expands Arenas, Z Zones, H To Hangar ("Return to hangar?" with a red
//! tick moved by Up/Down or PgUp/PgDn, Enter or click to confirm), O opens Options (the
//! Settings window); Esc returns to Ships, or closes when Ships is already
//! open. (Esc is the Menu key in Settings > Keys and can be changed.) Buttons also open by mouse click.
//! Outside selectable mode the keyboard types into chat.

use crate::art::{self, Rgba};
use crate::view;
use look::rgb;
use macroquad::prelude::*;
use sim::settings::ShipKind;

pub use look::text::{
    cursor_on, fit_text, input_tail, tallfont, wrap_text, BitmapFont, TextColour,
};
pub use look::widgets::{hover_fill, hovered, text_rect, tube_frame, TUBE};

/// Mockup colours.
/// The bar's buttons and pop-ups (owner, 2026-11-28: darker and see-through,
/// the green text as bright as before; the chosen button lit faintly in
/// neon green, after the owner's example).
const BAR_FILL: Color = Color::new(5.0 / 255.0, 14.0 / 255.0, 5.0 / 255.0, 0.55);
const BAR_LIT: Color = Color::new(59.0 / 255.0, 136.0 / 255.0, 51.0 / 255.0, 0.45);
const BAR_TUBE_ALPHA: f32 = 0.6;
/// The hangar's bar: not see-through (owner, 2026-12-01).
const HANGAR_BAR_FILL: Color = Color::new(5.0 / 255.0, 14.0 / 255.0, 5.0 / 255.0, 1.0);
/// The glow around a lit or hovered hangar button: neon teal (owner,
/// 2026-12-01); the button itself lights in the zone's neon green.
const HANGAR_GLOW: Color = Color::new(0.0, 1.0, 0.85, 1.0);
/// Open pop-ups stay nearly solid so chat behind them doesn't show through.
const POPUP_FILL: Color = Color::new(5.0 / 255.0, 14.0 / 255.0, 5.0 / 255.0, 0.9);
const BAR_TUBE_DIM: f32 = 0.7;
const LABEL: Color = rgb(95, 219, 81);
/// The plate with the pilot's name: where its text and the name begin, and how wide it is at
/// least.
const PLATE_X: f32 = 12.0;
const PLATE_NAME: f32 = 70.0;
const PLATE_LEAST: f32 = 200.0;
/// Where it is, from the left (owner, 2027-01-01: 200 pixels further right than at first).
const PLATE_LEFT: f32 = 210.0;

/// A plate this wide, in a window that wide.
fn plate_at(wide: f32, window: f32) -> Rect {
    let x = PLATE_LEFT.min(window - wide - 10.0).max(10.0);
    Rect::new(x, 10.0, wide, 46.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Ships,
    Arenas,
    Zones,
    Hangar,
    Options,
    /// Local VS. (hangar only): opens its note rather than a pop-up.
    LocalVs,
}

/// Which bar: in a game (Ships, Arenas, Zones, To Hangar, Options) or in
/// the hangar (Zones, Local VS., Options).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarMode {
    Game,
    Hangar,
    /// Every editor's arena (ship settings editor, arena builder, Game
    /// mode builder, Arena Extended graphics editor): Ships and To Hangar
    /// only. Arenas, Zones and Options are for the hangar and zones
    /// (owner, 2026-12-15).
    Editor,
}

/// The zones in the Zones list (the directory fills this in later).
/// A zone in the zone list's Local Zones group (a deployed crate).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneEntry {
    pub name: String,
    /// Why it can't be entered (a missing or broken piece).
    pub problem: Option<String>,
    /// Whether "Remove Zone" may take it off the list (zones the player
    /// made; the built-in ones always stay).
    pub removable: bool,
}

impl ZoneEntry {
    pub fn ok(name: &str) -> Self {
        Self {
            name: name.into(),
            problem: None,
            removable: false,
        }
    }
}

/// A line of the zone list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneRow {
    /// "Local Zones": opens and closes the group.
    Group,
    Zone(usize),
    /// "Online Zones" (in the hangar): opens the window with the
    /// directories.
    Online,
    /// A zone on the internet (`BarState::online`).
    OnlineZone(usize),
}

/// A zone on the internet as the Zones list shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnlineEntry {
    /// Which zone: the list sorts itself anew all the time.
    pub id: [u8; 32],
    pub name: String,
    /// "45", in milliseconds; empty if it isn't known.
    pub ping: String,
    pub players: String,
    /// It can be entered: it runs this version of the game.
    pub on: bool,
}

/// What the player asked for this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ChangeShip(ShipKind),
    ReturnToHangar,
    OpenSettings,
    /// Arrowing along the bar reached Options: show Settings, but let
    /// Left/Right keep moving along the bar.
    PeekSettings,
    /// Enter the zone at this index in the zone list (`BarState::zones`).
    EnterZone(usize),
    /// Enter this arena of the zone we're in (a zone of several arenas).
    EnterArena(usize),
    /// "Add Zone" beside Local Zones: open the Add Zone window.
    AddZone,
    /// "Remove Zone", answered Yes: take zone `n` off the list (its file
    /// stays).
    RemoveZone(usize),
    OpenLocalVs,
    /// The window of zones on the internet, with the directories.
    OpenOnline,
    /// Enter this zone on the internet.
    EnterOnline(usize),
    Spectate,
    Quit,
}

/// Lines of the Ships menu: the nine ships, Spectator, Quit Game.
/// Arena lines that fit in the Arenas pop-up.
/// Arenas shown before the list scrolls (owner, 2026-12-16).
pub const ARENA_ROWS: usize = 15;

/// A line of the Arenas list: an arena of the zone we're in and how many
/// players are in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaRow {
    pub name: String,
    pub count: u32,
}

/// Where the "Add Zone" text sits: on the "- Local Zones" line `line`,
/// three letters right of its text (owner, 2026-12-09).
pub fn add_zone_rect(line: Rect) -> Rect {
    let end = line.x + 4.0 + "- Local Zones".len() as f32 * BitmapFont::W;
    Rect::new(
        end + 24.0,
        line.y,
        "Add Zone".len() as f32 * BitmapFont::W,
        line.h,
    )
}

/// Where the red "Remove Zone" text sits: right of "Add Zone".
pub fn remove_zone_rect(line: Rect) -> Rect {
    let a = add_zone_rect(line);
    Rect::new(
        a.x + a.w + 24.0,
        line.y,
        "Remove Zone".len() as f32 * BitmapFont::W,
        line.h,
    )
}

/// The "Remove Zone" question: the window and its Yes and No (HUD pixels
/// on a `w` x `h` HUD).
pub fn confirm_rects(w: f32, h: f32) -> (Rect, Rect, Rect) {
    // As wide as the longest line, with room at both sides.
    let longest = CONFIRM_REMOVE.iter().map(|l| l.len()).max().unwrap_or(0) as f32;
    let ww = longest * BitmapFont::W + 32.0;
    let win = Rect::new(
        ((w - ww) / 2.0).floor(),
        ((h - 76.0) / 2.0).floor(),
        ww,
        76.0,
    );
    let mid = win.x + (ww / 2.0).floor();
    let yes = Rect::new(mid - 70.0, win.y + 52.0, 5.0 * BitmapFont::W, BitmapFont::H);
    let no = Rect::new(mid + 30.0, win.y + 52.0, 4.0 * BitmapFont::W, BitmapFont::H);
    (win, yes, no)
}

/// The question's two lines (owner, 2026-12-09).
pub const CONFIRM_REMOVE: [&str; 2] = [
    "Are you sure you want to remove this zone from your list?",
    "(.crate file remains in directory)",
];

fn hangar_answers(area: Rect) -> [(bool, &'static str, Rect); 2] {
    [(true, "Yes"), (false, "No")].map(|(yes, label)| {
        let row = if yes { 2.0 } else { 3.0 };
        let rect = Rect::new(
            area.x + 7.0,
            area.y + 6.0 + row * BitmapFont::H,
            area.w - 14.0,
            BitmapFont::H,
        );
        (yes, label, rect)
    })
}

/// Zone-list lines that fit in the Zones frame (y 44 to 332 of its art).
pub const ZONE_ROWS: usize = 24;

/// The menu keys this frame (keyboard or gamepad).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuKeys {
    /// The Menu key (Esc, gamepad start).
    pub menu: bool,
    pub left: bool,
    pub right: bool,
    /// Previous / next line (PgUp / PgDn, d-pad up / down).
    pub up: bool,
    pub down: bool,
    pub enter: bool,
    /// Close (gamepad east).
    pub back: bool,
}

/// A button's place, relative to the screen's bottom centre, from the
/// mockup (x from 960, width, height of its open pop-up).
struct Slot {
    menu: Menu,
    label: &'static str,
    left: f32,
    width: f32,
    popup_height: f32,
}

const SLOTS: [Slot; 5] = [
    Slot {
        menu: Menu::Ships,
        label: "-= Ships =-",
        left: -470.0,
        width: 115.0,
        popup_height: 172.0,
    },
    Slot {
        menu: Menu::Arenas,
        label: "-= Arenas =-",
        left: -250.0,
        width: 170.0,
        // Heading, 15 rows and a small gap above the button (owner,
        // 2026-12-16: the last arena clear of the button).
        popup_height: 6.0 + 18.0 + ARENA_ROWS as f32 * BitmapFont::H + 3.0 + BUTTON_H,
    },
    Slot {
        menu: Menu::Zones,
        label: "-= Zones =-",
        left: 25.0,
        width: 170.0,
        popup_height: 380.0,
    },
    Slot {
        menu: Menu::Hangar,
        label: "-= To Hangar =-",
        left: 300.0,
        width: 170.0,
        popup_height: 123.0,
    },
    // Owner, 2026-11-28: an Options item for the Settings window. It opens
    // the window rather than a pop-up. Same spacing as the others.
    Slot {
        menu: Menu::Options,
        label: "-= Options =-",
        left: 575.0,
        width: 150.0,
        popup_height: 0.0,
    },
];
/// The hangar's faint bar (owner, 2026-12-01: it works as in a zone):
/// Ships, Zones, Local VS., Options.
const HANGAR_SLOTS: [Slot; 4] = [
    Slot {
        menu: Menu::Ships,
        label: "-= Ships =-",
        left: -470.0,
        width: 115.0,
        popup_height: 172.0,
    },
    Slot {
        menu: Menu::Zones,
        label: "-= Zones =-",
        left: -300.0,
        width: 170.0,
        popup_height: 380.0,
    },
    Slot {
        menu: Menu::LocalVs,
        label: "-= Local VS. =-",
        left: -40.0,
        width: 170.0,
        popup_height: 0.0,
    },
    Slot {
        menu: Menu::Options,
        label: "-= Options =-",
        left: 220.0,
        width: 150.0,
        popup_height: 0.0,
    },
];

/// `n` of the game's buttons (by index into [`SLOTS`]) side by side with
/// the game's gap between them, centred.
const fn centred<const N: usize>(pick: [usize; N]) -> [Slot; N] {
    const GAP: f32 = 105.0;
    let mut total = GAP * (N as f32 - 1.0);
    let mut i = 0;
    while i < N {
        total += SLOTS[pick[i]].width;
        i += 1;
    }
    let mut out = [const {
        Slot {
            menu: Menu::Ships,
            label: "",
            left: 0.0,
            width: 0.0,
            popup_height: 0.0,
        }
    }; N];
    let mut left = -total / 2.0;
    let mut i = 0;
    while i < N {
        let s = &SLOTS[pick[i]];
        out[i] = Slot {
            menu: s.menu,
            label: s.label,
            left,
            width: s.width,
            popup_height: s.popup_height,
        };
        left += s.width + GAP;
        i += 1;
    }
    out
}

/// Ships, To Hangar.
const EDITOR_SLOTS: [Slot; 2] = centred([0, 3]);

/// The buttons of a bar.
fn slots(mode: BarMode) -> &'static [Slot] {
    match mode {
        BarMode::Game => &SLOTS,
        BarMode::Hangar => &HANGAR_SLOTS,
        BarMode::Editor => &EDITOR_SLOTS,
    }
}

/// The bar is centred: the Options button made it wider on the right, so
/// everything moves left by half of that (no key hints any more, owner).
const BAR_SHIFT: f32 = -128.0;
const BUTTON_H: f32 = 22.0;
const BOTTOM_GAP: f32 = 5.0;

/// Where the menu bar's buttons start (HUD pixels from the top) in a HUD
/// `hud_height` tall: windows end above it.
pub fn bar_top(hud_height: f32) -> f32 {
    hud_height - BOTTOM_GAP - BUTTON_H
}
/// The zone frame art is wider than its button: its left edge sits 105 px
/// left of the button.
const ZONES_ART_LEFT: f32 = -80.0;

/// What the bar shows and has chosen, apart from its pictures (so the
/// key handling can be tested without a window).
pub struct BarState {
    /// The expanded menu; `Some` means the bar is in selectable mode.
    pub open: Option<Menu>,
    /// "Return to hangar?" answer under the red tick (true = Yes).
    pub hangar_yes: bool,
    /// The chosen line in Ships.
    pub ship_line: usize,
    ship_roster: &'static [ShipKind],
    /// The chosen line in Zones.
    pub zone_line: usize,
    /// The zone list's Local Zones and whether the group is open.
    pub zones: Vec<ZoneEntry>,
    /// Zones on the internet, as the directories list them.
    pub online: Vec<OnlineEntry>,
    pub zones_open: bool,
    /// The first zone-list line shown (the list scrolls past
    /// [`ZONE_ROWS`]).
    pub zone_scroll: usize,
    /// The Arenas list (a zone of several arenas; empty otherwise), the
    /// chosen line and the first line shown.
    pub arenas: Vec<ArenaRow>,
    pub arena_line: usize,
    pub arena_scroll: usize,
    /// The arena we're in: the list opens on it.
    pub arena_here: usize,
    /// "Remove Zone" was clicked for this zone: asking Yes / No.
    pub confirm_remove: Option<usize>,
    pub mode: BarMode,
    /// A button kept lit while its window shows (the hangar's Local VS.).
    pub held: Option<Menu>,
}

impl BarState {
    /// How far the bar sits left of centre: the game's bar is wider on the
    /// right (Options); the hangar's and the editor's are centred.
    pub(crate) fn shift(&self) -> f32 {
        match self.mode {
            BarMode::Game => BAR_SHIFT,
            BarMode::Hangar | BarMode::Editor => 0.0,
        }
    }

    pub fn new(mode: BarMode) -> Self {
        Self {
            open: None,
            hangar_yes: false,
            ship_line: 0,
            ship_roster: &ShipKind::ALL,
            // The first zone, under the Local Zones line.
            zone_line: 1,
            zones: vec![ZoneEntry::ok("Local test zone (SVS)")],
            online: Vec::new(),
            zones_open: true,
            zone_scroll: 0,
            arenas: Vec::new(),
            arena_line: 0,
            arena_scroll: 0,
            arena_here: 0,
            confirm_remove: None,
            mode,
            held: None,
        }
    }

    /// The zone-list lines in view, by index into [`Self::zone_rows`].
    pub fn visible_zone_rows(&self) -> std::ops::Range<usize> {
        let n = self.zone_rows().len();
        self.zone_scroll..(self.zone_scroll + ZONE_ROWS).min(n)
    }

    /// The zone "Remove Zone" would take off the list: the chosen line's,
    /// when the player made it.
    pub fn removable_zone(&self) -> Option<usize> {
        match self.zone_rows().get(self.zone_line)? {
            ZoneRow::Zone(i) if self.zones.get(*i)?.removable => Some(*i),
            _ => None,
        }
    }

    /// The Arenas lines in view (indexes into `arenas`).
    pub fn visible_arena_rows(&self) -> std::ops::Range<usize> {
        self.arena_scroll..(self.arena_scroll + ARENA_ROWS).min(self.arenas.len())
    }

    /// Keep the chosen arena line in view.
    fn follow_arena_line(&mut self) {
        let n = self.arenas.len();
        self.arena_line = self.arena_line.min(n.saturating_sub(1));
        if self.arena_line < self.arena_scroll {
            self.arena_scroll = self.arena_line;
        } else if self.arena_line >= self.arena_scroll + ARENA_ROWS {
            self.arena_scroll = self.arena_line + 1 - ARENA_ROWS;
        }
        self.arena_scroll = self.arena_scroll.min(n.saturating_sub(ARENA_ROWS));
    }

    /// Open the Zones list with zone `i` (of `zones`) chosen and in view.
    pub fn show_zone(&mut self, i: usize) {
        self.zones_open = true;
        self.open = Some(Menu::Zones);
        self.zone_line = i + 1;
        self.follow_zone_line();
    }

    /// Keep the chosen zone line in view.
    fn follow_zone_line(&mut self) {
        let n = self.zone_rows().len();
        if self.zone_line < self.zone_scroll {
            self.zone_scroll = self.zone_line;
        } else if self.zone_line >= self.zone_scroll + ZONE_ROWS {
            self.zone_scroll = self.zone_line + 1 - ZONE_ROWS;
        }
        self.zone_scroll = self.zone_scroll.min(n.saturating_sub(ZONE_ROWS));
    }

    /// The mouse wheel over an open list moves its chosen line `rows` down
    /// (negative: up), as the arrow keys do (owner, 2026-12-09: every list
    /// scrolls with the wheel).
    pub fn wheel(&mut self, rows: i32) {
        let step =
            |line: usize, n: usize| (line as i64 + rows as i64).clamp(0, n as i64 - 1) as usize;
        match self.open {
            Some(Menu::Zones) => {
                self.zone_line = step(self.zone_line, self.zone_rows().len());
                self.follow_zone_line();
            }
            Some(Menu::Ships) => self.ship_line = step(self.ship_line, self.ship_lines()),
            Some(Menu::Arenas) if !self.arenas.is_empty() => {
                self.arena_line = step(self.arena_line, self.arenas.len());
                self.follow_arena_line();
            }
            _ => {}
        }
    }

    /// The zones on the internet as they are now; the chosen line stays with
    /// its zone.
    pub fn set_online(&mut self, now: Vec<OnlineEntry>) {
        let row = self.zone_rows().get(self.zone_line).copied();
        let chosen = match row {
            Some(ZoneRow::OnlineZone(i)) => Some(self.online[i].id),
            _ => None,
        };
        self.online = now;
        if let Some(id) = chosen {
            let first = self.zone_rows().len() - self.online.len();
            let at = self.online.iter().position(|z| z.id == id);
            // (Gone: the line with the directories.)
            self.zone_line = at.map_or(first - 1, |i| first + i);
        }
        self.zone_line = self.zone_line.min(self.zone_rows().len() - 1);
        self.follow_zone_line();
    }

    /// The lines of the zone list as shown.
    pub fn zone_rows(&self) -> Vec<ZoneRow> {
        let mut rows = vec![ZoneRow::Group];
        if self.zones_open {
            rows.extend((0..self.zones.len()).map(ZoneRow::Zone));
        }
        if self.mode == BarMode::Hangar {
            rows.push(ZoneRow::Online);
            rows.extend((0..self.online.len()).map(ZoneRow::OnlineZone));
        }
        rows
    }

    /// Enter on a zone-list line: fold the group, or enter a zone that can
    /// be entered.
    fn choose_zone_row(&mut self, row: usize) -> Option<Action> {
        match self.zone_rows().get(row)? {
            ZoneRow::Online => Some(Action::OpenOnline),
            ZoneRow::OnlineZone(i) => {
                let i = *i;
                self.online[i].on.then_some(Action::EnterOnline(i))
            }
            ZoneRow::Group => {
                self.zones_open = !self.zones_open;
                self.zone_line = 0;
                self.zone_scroll = 0;
                None
            }
            ZoneRow::Zone(i) => {
                let i = *i;
                self.zones[i]
                    .problem
                    .is_none()
                    .then_some(Action::EnterZone(i))
            }
        }
    }

    /// True while the keyboard belongs to the menus (not to chat).
    pub fn selectable(&self) -> bool {
        self.open.is_some()
    }

    pub fn open_menu(&mut self, menu: Menu) {
        // Only this bar's own menus (an editor's bar has no Zones).
        if !slots(self.mode).iter().any(|s| s.menu == menu) {
            return;
        }
        if menu == Menu::Hangar && self.open != Some(Menu::Hangar) {
            self.hangar_yes = false;
        }
        if menu == Menu::Ships && self.open != Some(Menu::Ships) {
            self.ship_line = 0;
        }
        if menu == Menu::Arenas && self.open != Some(Menu::Arenas) {
            self.arena_line = self.arena_here;
            self.follow_arena_line();
        }
        self.open = Some(menu);
    }

    /// Arriving on a button (arrow keys or a click): Options and Local VS.
    /// open their windows, the others their pop-ups.
    pub fn activate(&mut self, menu: Menu) -> Option<Action> {
        match menu {
            Menu::Options => {
                self.open = None;
                Some(Action::OpenSettings)
            }
            Menu::LocalVs => {
                self.open = None;
                Some(Action::OpenLocalVs)
            }
            _ => {
                self.open_menu(menu);
                None
            }
        }
    }

    fn button_rect(&self, slot: &Slot, hud_size: Vec2) -> Rect {
        let x = (hud_size.x / 2.0 + self.shift() + slot.left).round();
        let y = hud_size.y - BOTTOM_GAP - BUTTON_H;
        Rect::new(x, y, slot.width, BUTTON_H)
    }

    fn button_at(&self, point: Vec2, hud_size: Vec2) -> Option<&'static Slot> {
        slots(self.mode)
            .iter()
            .find(|slot| self.button_rect(slot, hud_size).contains(point))
    }

    fn click_button(&mut self, menu: Menu) -> Option<Action> {
        if self.open == Some(menu) || self.held == Some(menu) {
            self.open = None;
            None
        } else {
            self.activate(menu)
        }
    }

    fn popup_rect(&self, slot: &Slot, hud_size: Vec2) -> Rect {
        let button = self.button_rect(slot, hud_size);
        if slot.menu == Menu::Zones {
            // The art's left edge sits 105 px left of the Zones button.
            let x = button.x + ZONES_ART_LEFT - SLOTS[2].left;
            return Rect::new(x, hud_size.y - slot.popup_height, 382.0, slot.popup_height);
        }
        let height = if slot.menu == Menu::Ships {
            slot.popup_height
                - (ShipKind::ALL.len() - self.ship_roster.len()) as f32 * BitmapFont::H
        } else {
            slot.popup_height
        };
        Rect::new(button.x, button.y + button.h - height, button.w, height)
    }

    fn dismiss_popup_outside(&mut self, point: Vec2, hud_size: Vec2) -> bool {
        let outside = slots(self.mode)
            .iter()
            .find(|slot| self.open == Some(slot.menu))
            .is_some_and(|slot| !self.popup_rect(slot, hud_size).contains(point));
        if outside {
            self.open = None;
        }
        outside
    }

    fn confirm_hangar(&mut self, yes: bool) -> Option<Action> {
        self.open = None;
        yes.then_some(Action::ReturnToHangar)
    }

    fn click_hangar_answer(&mut self, point: Vec2, hud_size: Vec2) -> Option<Action> {
        let slot = slots(self.mode)
            .iter()
            .find(|slot| slot.menu == Menu::Hangar)?;
        let (yes, _, _) = hangar_answers(self.popup_rect(slot, hud_size))
            .into_iter()
            .find(|(_, _, answer)| answer.contains(point))?;
        self.confirm_hangar(yes)
    }

    /// After an outside click closes Settings, only a bar button can take it.
    pub fn switch_from_options(&mut self, point: Vec2, hud_size: Vec2) -> Option<Action> {
        self.open = None;
        let next = self.button_at(point, hud_size)?.menu;
        if next == Menu::Options {
            return None;
        }
        self.activate(next)
    }

    pub fn set_ship_roster(&mut self, roster: &'static [ShipKind]) {
        self.ship_roster = roster;
        self.ship_line = self.ship_line.min(self.ship_lines() - 1);
    }

    fn ship_lines(&self) -> usize {
        self.ship_roster.len() + 2
    }

    /// What a Ships line does.
    fn ship_choice(&self, line: usize) -> Option<Action> {
        if let Some(&kind) = self.ship_roster.get(line) {
            Some(Action::ChangeShip(kind))
        } else {
            match line - self.ship_roster.len() {
                0 => Some(Action::Spectate),
                1 => Some(Action::Quit),
                _ => None,
            }
        }
    }

    /// The menu keys (keyboard or gamepad) for one frame.
    pub fn keys(&mut self, k: MenuKeys) -> Option<Action> {
        let mut action = None;
        // Asking about Remove Zone: Enter is Yes, Esc / Back is No.
        if let Some(i) = self.confirm_remove {
            if k.enter {
                self.confirm_remove = None;
                return Some(Action::RemoveZone(i));
            }
            if k.back || k.menu {
                self.confirm_remove = None;
            }
            return None;
        }
        if k.menu {
            // Esc opens or closes Ships (in the hangar too, owner
            // 2026-12-01).
            if self.open == Some(Menu::Ships) {
                self.open = None;
            } else {
                self.open_menu(Menu::Ships);
            }
            return None;
        }
        let open = self.open?;
        if k.back {
            self.open = None;
            return None;
        }
        // Along the bar (in a game; the hangar moves its own loop).
        if k.left || k.right {
            let bar = slots(self.mode);
            let n = bar.len();
            let i = bar.iter().position(|s| s.menu == open).unwrap_or(0);
            let i = if k.right {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            };
            if bar[i].menu == Menu::Options {
                self.open = None;
                return Some(Action::PeekSettings);
            }
            if let Some(a) = self.activate(bar[i].menu) {
                return Some(a);
            }
        }
        match self.open {
            Some(Menu::Ships) => {
                let lines = self.ship_lines();
                if k.up {
                    self.ship_line = (self.ship_line + lines - 1) % lines;
                }
                if k.down {
                    self.ship_line = (self.ship_line + 1) % lines;
                }
                if k.enter {
                    action = self.ship_choice(self.ship_line);
                }
            }
            Some(Menu::Zones) => {
                let rows = self.zone_rows().len();
                if k.up {
                    self.zone_line = self.zone_line.saturating_sub(1);
                }
                if k.down {
                    self.zone_line = (self.zone_line + 1).min(rows - 1);
                }
                self.follow_zone_line();
                if k.enter {
                    // Folding the group (or a zone that can't be entered)
                    // keeps the list open.
                    action = Some(self.choose_zone_row(self.zone_line)?);
                }
            }
            Some(Menu::Arenas) if !self.arenas.is_empty() => {
                if k.up {
                    self.arena_line = self.arena_line.saturating_sub(1);
                }
                if k.down {
                    self.arena_line += 1;
                }
                self.follow_arena_line();
                if k.enter {
                    self.open = None;
                    action = Some(Action::EnterArena(self.arena_line));
                }
            }
            Some(Menu::Hangar) => {
                if k.up {
                    self.hangar_yes = true;
                }
                if k.down {
                    self.hangar_yes = false;
                }
                if k.enter {
                    action = self.confirm_hangar(self.hangar_yes);
                }
            }
            Some(Menu::Options) if k.enter => action = Some(Action::OpenSettings),
            _ => {}
        }
        if action.is_some() {
            self.open = None;
        }
        action
    }
}

pub struct MenuBar {
    pub state: BarState,
    pub font: BitmapFont,
    pub tick: Texture2D,
    label_font: Font,
    zones_art: Texture2D,
    /// The last click on a zone line (time, line), for double-clicks.
    last_zone_click: Option<(f64, usize)>,
}

impl std::ops::Deref for MenuBar {
    type Target = BarState;
    fn deref(&self) -> &BarState {
        &self.state
    }
}

impl std::ops::DerefMut for MenuBar {
    fn deref_mut(&mut self) -> &mut BarState {
        &mut self.state
    }
}

impl MenuBar {
    pub fn new(font: BitmapFont, label_font: Font, zones_art: &Rgba, ticks: &Rgba) -> Self {
        let tex = |img: &Rgba| {
            let t = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
            t.set_filter(FilterMode::Nearest);
            t
        };
        Self {
            state: BarState::new(BarMode::Game),
            font,
            tick: tex(ticks),
            label_font,
            zones_art: tex(zones_art),
            last_zone_click: None,
        }
    }

    /// Switch between the game's bar and the hangar's (closes any menu).
    pub fn set_mode(&mut self, mode: BarMode) {
        self.state.mode = mode;
        self.state.open = None;
        self.state.held = None;
        if mode == BarMode::Hangar {
            self.state.set_ship_roster(&ShipKind::ALL);
        }
    }

    fn button_rect(&self, slot: &Slot) -> Rect {
        self.state
            .button_rect(slot, vec2(view::ui_w(), view::ui_h()))
    }

    fn popup_rect(&self, slot: &Slot) -> Rect {
        self.state
            .popup_rect(slot, vec2(view::ui_w(), view::ui_h()))
    }

    /// Where zone line `i` sits in the open Zones list (scrolled; only the
    /// lines in [`BarState::visible_zone_rows`] are on screen).
    fn zone_line_rect(&self, i: usize) -> Rect {
        let slot = slots(self.mode)
            .iter()
            .find(|s| s.menu == Menu::Zones)
            .unwrap();
        let r = self.popup_rect(slot);
        Rect::new(
            r.x + 8.0,
            r.y + 44.0 + (i as f32 - self.zone_scroll as f32) * BitmapFont::H,
            360.0,
            BitmapFont::H,
        )
    }

    /// Where "Add Zone" is, while the Zones list shows its Local Zones line.
    fn add_zone_at(&self) -> Option<Rect> {
        (self.open == Some(Menu::Zones) && self.visible_zone_rows().contains(&0))
            .then(|| add_zone_rect(self.zone_line_rect(0)))
    }

    /// Where "Remove Zone" is: beside "Add Zone" while a zone the player
    /// made is chosen.
    fn remove_zone_at(&self) -> Option<Rect> {
        self.removable_zone()?;
        self.add_zone_at()
            .map(|_| remove_zone_rect(self.zone_line_rect(0)))
    }

    /// Where arena line `i` sits in the open Arenas list.
    fn arena_line_rect(&self, i: usize) -> Option<Rect> {
        let slot = slots(self.mode).iter().find(|s| s.menu == Menu::Arenas)?;
        let r = self.popup_rect(slot);
        let row = i.checked_sub(self.arena_scroll)? as f32;
        Some(Rect::new(
            r.x + 3.0,
            r.y + 6.0 + 18.0 + row * BitmapFont::H - 1.0,
            r.w - 6.0,
            BitmapFont::H,
        ))
    }

    /// Keyboard, gamepad and mouse handling. Returns what the player chose.
    /// The hangar's letter and number keys while its bar is open, as in a
    /// zone: 1-9 pick a ship, Q quits, Z opens Zones, O opens Settings.
    pub fn hangar_keys(&mut self) -> Option<Action> {
        if self.mode != BarMode::Hangar || self.open.is_none() {
            return None;
        }
        const SHIP_KEYS: [KeyCode; 9] = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
            KeyCode::Key9,
        ];
        let mut action = None;
        for (i, key) in SHIP_KEYS.into_iter().enumerate() {
            if is_key_pressed(key) {
                action = Some(Action::ChangeShip(ShipKind::ALL[i]));
            }
        }
        if is_key_pressed(KeyCode::Q) {
            action = Some(Action::Quit);
        }
        if is_key_pressed(KeyCode::O) {
            action = Some(Action::OpenSettings);
        }
        if is_key_pressed(KeyCode::Z) {
            self.open_menu(Menu::Zones);
        }
        if action.is_some() {
            self.open = None;
        }
        action
    }

    pub fn update(&mut self, k: MenuKeys) -> Option<Action> {
        let mut action = self.state.keys(k);
        if self.mode != BarMode::Hangar && self.open.is_some() && action.is_none() {
            const SHIP_KEYS: [KeyCode; 9] = [
                KeyCode::Key1,
                KeyCode::Key2,
                KeyCode::Key3,
                KeyCode::Key4,
                KeyCode::Key5,
                KeyCode::Key6,
                KeyCode::Key7,
                KeyCode::Key8,
                KeyCode::Key9,
            ];
            for &kind in self.ship_roster {
                if is_key_pressed(SHIP_KEYS[kind.index()]) {
                    action = Some(Action::ChangeShip(kind));
                }
            }
            if is_key_pressed(KeyCode::S) {
                action = Some(Action::Spectate);
            }
            if is_key_pressed(KeyCode::Q) {
                action = Some(Action::Quit);
            }
            for (key, menu) in [
                (KeyCode::A, Menu::Arenas),
                (KeyCode::Z, Menu::Zones),
                (KeyCode::H, Menu::Hangar),
            ] {
                if is_key_pressed(key) {
                    self.open_menu(menu);
                }
            }
            if is_key_pressed(KeyCode::O) && self.mode == BarMode::Game {
                action = Some(Action::OpenSettings);
            }
            if action.is_some() {
                self.open = None;
            }
        }
        if let Some(a) = self.mouse() {
            action = Some(a);
        }
        action
    }

    /// Mouse clicks on the bar and its open pop-up.
    pub fn mouse(&mut self) -> Option<Action> {
        // Asking about Remove Zone: only Yes and No answer.
        if let Some(i) = self.confirm_remove {
            if is_mouse_button_pressed(MouseButton::Left) {
                let (mx, my) = view::ui_mouse();
                let (_, yes, no) = confirm_rects(view::ui_w(), view::ui_h());
                if yes.contains(vec2(mx, my)) {
                    self.confirm_remove = None;
                    return Some(Action::RemoveZone(i));
                }
                if no.contains(vec2(mx, my)) {
                    self.confirm_remove = None;
                }
            }
            return None;
        }
        let mut action = None;
        let dy = mouse_wheel().1;
        if dy != 0.0 {
            self.state.wheel(if dy > 0.0 { -1 } else { 1 });
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            let (mx, my) = view::ui_mouse();
            let p = vec2(mx, my);
            let hud_size = vec2(view::ui_w(), view::ui_h());
            let clicked_button = self.state.button_at(p, hud_size);
            if let Some(slot) = clicked_button {
                self.last_zone_click = None;
                action = self.state.click_button(slot.menu);
            } else if self.state.dismiss_popup_outside(p, hud_size) {
                self.last_zone_click = None;
            } else if self.open == Some(Menu::Hangar) {
                action = self.state.click_hangar_answer(p, hud_size);
            } else if self.open == Some(Menu::Ships) {
                // A click on a line takes it.
                let r = self.popup_rect(&SLOTS[0]);
                let line = ((my - (r.y + 6.0)) / BitmapFont::H).floor();
                if r.contains(p) && (0.0..self.ship_lines() as f32).contains(&line) {
                    action = self.ship_choice(line as usize);
                    self.open = None;
                }
            } else if self.remove_zone_at().is_some_and(|r| r.contains(p)) {
                self.confirm_remove = self.removable_zone();
            } else if self.add_zone_at().is_some_and(|a| a.contains(p)) {
                self.open = None;
                action = Some(Action::AddZone);
            } else if self.open == Some(Menu::Arenas) && !self.arenas.is_empty() {
                // A click on an arena enters it.
                let hit = self
                    .visible_arena_rows()
                    .find(|&i| self.arena_line_rect(i).is_some_and(|r| r.contains(p)));
                if let Some(i) = hit {
                    self.arena_line = i;
                    self.open = None;
                    action = Some(Action::EnterArena(i));
                }
            } else if self.open == Some(Menu::Zones) {
                // A click picks a zone line; a second click on it (double
                // click) enters the zone.
                let now = get_time();
                let rows = self.state.zone_rows();
                if let Some(i) = self
                    .visible_zone_rows()
                    .find(|&i| self.zone_line_rect(i).contains(p))
                {
                    self.zone_line = i;
                    if matches!(rows[i], ZoneRow::Group | ZoneRow::Online) {
                        // One click folds or opens the group, or opens the
                        // window.
                        action = self.state.choose_zone_row(i);
                        if action.is_some() {
                            self.open = None;
                        }
                    } else if self
                        .last_zone_click
                        .is_some_and(|(t, l)| l == i && now - t < 0.4)
                    {
                        action = self.state.choose_zone_row(i);
                        if action.is_some() {
                            self.open = None;
                        }
                        self.last_zone_click = None;
                    } else {
                        self.last_zone_click = Some((now, i));
                    }
                }
            }
        }
        action
    }

    /// The Remove Zone question, over everything.
    fn draw_confirm(&self) {
        let (win, yes, no) = confirm_rects(view::ui_w(), view::ui_h());
        bar_frame(win, Color::from_rgba(8, 18, 8, 255));
        for (i, l) in CONFIRM_REMOVE.iter().enumerate() {
            let x = win.x + ((win.w - l.len() as f32 * BitmapFont::W) / 2.0).floor();
            self.font.draw(
                l,
                x,
                win.y + 12.0 + i as f32 * BitmapFont::H,
                TextColour::White,
            );
        }
        let (mx, my) = view::ui_mouse();
        for (r, label, colour) in [
            (yes, "[Yes]", TextColour::Red),
            (no, "[No]", TextColour::Green),
        ] {
            if r.contains(vec2(mx, my)) {
                draw_rectangle(r.x - 2.0, r.y - 1.0, r.w + 4.0, r.h, BAR_LIT);
            }
            self.font.draw(label, r.x, r.y, colour);
        }
    }

    /// Draw the bar; `options_lit` while the Settings window is open.
    pub fn draw(&self, options_lit: bool) {
        for slot in slots(self.mode) {
            if self.open == Some(slot.menu) && slot.menu != Menu::Options {
                self.draw_popup(slot);
            } else {
                let lit = (slot.menu == Menu::Options
                    && (options_lit || self.open == Some(Menu::Options)))
                    || self.held == Some(slot.menu);
                self.draw_button(self.button_rect(slot), slot.label, lit);
            }
        }
        if self.confirm_remove.is_some() {
            self.draw_confirm();
        }
    }

    /// The pilot's name at the top of the hangar (owner, 2027-01-01). It is as wide as
    /// what it says.
    pub fn plate_rect(&self, p: &crate::lan::Plate) -> Rect {
        let wide = |t: &str, size| measure_text(t, Some(&self.label_font), size, 1.0).width;
        let w = (PLATE_NAME + wide(&p.name, 15)).max(PLATE_X + wide(&p.word, 12));
        plate_at((w + PLATE_X).ceil().max(PLATE_LEAST), view::ui_w())
    }

    pub fn draw_plate(&self, p: &crate::lan::Plate) {
        let r = self.plate_rect(p);
        let (mx, my) = view::ui_mouse();
        if r.contains(vec2(mx, my)) {
            for (grow, a) in [(6.0, 0.16), (4.0, 0.26), (2.0, 0.4)] {
                draw_rectangle(
                    r.x - grow,
                    r.y - grow,
                    r.w + 2.0 * grow,
                    r.h + 2.0 * grow,
                    Color { a, ..HANGAR_GLOW },
                );
            }
        }
        bar_frame_alpha(r, HANGAR_BAR_FILL, 1.0);
        let text = |t: &str, x: f32, y: f32, font_size: u16, color: Color| {
            let font = Some(&self.label_font);
            let all = TextParams {
                font,
                font_size,
                color,
                ..Default::default()
            };
            draw_text_ex(t, r.x + x, r.y + y, all);
        };
        text("Pilot:", PLATE_X, 19.0, 15, rgb(165, 170, 165));
        text(&p.name, PLATE_NAME, 19.0, 15, LABEL);
        let word = if p.good { LABEL } else { rgb(255, 176, 64) };
        text(&p.word, PLATE_X, 36.0, 12, word);
    }

    fn draw_button(&self, r: Rect, label: &str, lit: bool) {
        if self.mode == BarMode::Hangar {
            // The hangar's bar (owner, 2026-12-01): solid; lit buttons fill
            // with the zone's neon green, and a neon-teal glow surrounds a
            // lit or hovered button.
            let (mx, my) = view::ui_mouse();
            if lit || r.contains(vec2(mx, my)) {
                for (grow, a) in [(6.0, 0.16), (4.0, 0.26), (2.0, 0.4)] {
                    draw_rectangle(
                        r.x - grow,
                        r.y - grow,
                        r.w + 2.0 * grow,
                        r.h + 2.0 * grow,
                        Color { a, ..HANGAR_GLOW },
                    );
                }
            }
            bar_frame_alpha(r, HANGAR_BAR_FILL, 1.0);
            if lit {
                // The zone's lit green, over the solid fill.
                draw_rectangle(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0, BAR_LIT);
            }
        } else {
            bar_frame(r, if lit { BAR_LIT } else { BAR_FILL });
        }
        // Centred both ways: measured at the size it is drawn.
        const SIZE: u16 = 14;
        let d = measure_text(label, Some(&self.label_font), SIZE, 1.0);
        draw_text_ex(
            label,
            (r.x + (r.w - d.width) / 2.0).round(),
            (r.y + (r.h - d.height) / 2.0 + d.offset_y).round(),
            TextParams {
                font: Some(&self.label_font),
                font_size: SIZE,
                color: LABEL,
                ..Default::default()
            },
        );
    }

    fn draw_popup(&self, slot: &Slot) {
        let r = self.popup_rect(slot);
        if slot.menu == Menu::Zones {
            draw_texture(&self.zones_art, r.x, r.y, WHITE);
            // Our own lit button below the frame (the mockup's bezel bar is
            // not part of the menu).
            self.draw_button(self.button_rect(slot), slot.label, true);
            // The list area of the built-in art is already empty (the
            // mockup's sample zones were taken out of the picture, keeping
            // its shaded lines, owner 2026-11-28). Double-click or Enter
            // enters a zone.
            let rows = self.zone_rows();
            for i in self.visible_zone_rows() {
                let row = rows[i];
                let lr = self.zone_line_rect(i);
                let lit = i == self.zone_line;
                if lit {
                    draw_rectangle(lr.x, lr.y - 1.0, lr.w, lr.h, BAR_LIT);
                }
                let (text, x, colour) = match row {
                    ZoneRow::Online => {
                        // (The whole line opens it.)
                        let text = "  Online Zones";
                        let x = lr.x + 4.0 + text.len() as f32 * BitmapFont::W + 24.0;
                        // (It was "Directories..." until the owner's change of
                        // 2026-12-31: the window takes a zone's address, too.)
                        let label = "Add Zone...";
                        let hover = lr.contains(Vec2::from(view::ui_mouse()));
                        if hover {
                            let w = label.len() as f32 * BitmapFont::W;
                            draw_rectangle(x - 2.0, lr.y - 1.0, w + 4.0, lr.h, BAR_LIT);
                        }
                        let colour = if hover {
                            TextColour::White
                        } else {
                            TextColour::Yellow
                        };
                        self.font.draw(label, x, lr.y, colour);
                        (text.to_owned(), lr.x + 4.0, TextColour::White)
                    }
                    ZoneRow::OnlineZone(z) => {
                        // Below the picture's own headings.
                        let e = &self.online[z];
                        let colour = if e.on {
                            TextColour::Green
                        } else {
                            TextColour::White
                        };
                        self.font.draw(&e.ping, lr.x + 4.0, lr.y, colour);
                        let w = e.players.len() as f32 * BitmapFont::W;
                        (self.font).draw(&e.players, lr.x + lr.w - w - 12.0, lr.y, colour);
                        (e.name.clone(), lr.x + 48.0, colour)
                    }
                    ZoneRow::Group => (
                        format!("{} Local Zones", if self.zones_open { "-" } else { "+" }),
                        lr.x + 4.0,
                        TextColour::White,
                    ),
                    ZoneRow::Zone(z) => {
                        let e = &self.zones[z];
                        match &e.problem {
                            None => (e.name.clone(), lr.x + 16.0, TextColour::Green),
                            Some(p) => (format!("{} ({p})", e.name), lr.x + 16.0, TextColour::Red),
                        }
                    }
                };
                let colour = if lit && colour == TextColour::Green {
                    TextColour::Yellow
                } else {
                    colour
                };
                self.font.draw(&text, x, lr.y, colour);
            }
            if let Some(a) = self.add_zone_at() {
                let (mx, my) = view::ui_mouse();
                let hover = a.contains(vec2(mx, my));
                if hover {
                    draw_rectangle(a.x - 2.0, a.y - 1.0, a.w + 4.0, a.h, BAR_LIT);
                }
                self.font.draw(
                    "Add Zone",
                    a.x,
                    a.y,
                    if hover {
                        TextColour::White
                    } else {
                        TextColour::Yellow
                    },
                );
            }
            if let Some(r) = self.remove_zone_at() {
                let (mx, my) = view::ui_mouse();
                if r.contains(vec2(mx, my)) {
                    draw_rectangle(r.x - 2.0, r.y - 1.0, r.w + 4.0, r.h, BAR_LIT);
                }
                self.font.draw("Remove Zone", r.x, r.y, TextColour::Red);
            }
            return;
        }
        let b = self.button_rect(slot);
        // Panel above the button, sharing its sides; the button's top tube
        // is the divider.
        bar_frame(Rect::new(r.x, r.y, r.w, b.y - r.y + 3.0), POPUP_FILL);
        self.draw_button(b, slot.label, true);
        let (tx, ty) = (r.x + 7.0, r.y + 6.0);
        match slot.menu {
            Menu::Ships => {
                let names = self
                    .ship_roster
                    .iter()
                    .map(|kind| format!("{} = {}", kind.index() + 1, kind.section_name()))
                    .chain(["S = Spectator".to_owned(), "Q = Quit Game".to_owned()])
                    .enumerate();
                for (i, line) in names {
                    let y = ty + i as f32 * BitmapFont::H;
                    let colour = if i == self.ship_line {
                        draw_rectangle(r.x + 3.0, y - 1.0, r.w - 6.0, BitmapFont::H, BAR_LIT);
                        TextColour::Yellow
                    } else {
                        TextColour::White
                    };
                    self.font.draw(&line, tx, y, colour);
                }
            }
            Menu::Arenas => {
                self.font
                    .draw("Arena-name     Count", tx, ty, TextColour::Green);
                draw_rectangle(r.x + 3.0, ty + BitmapFont::H + 2.0, r.w - 6.0, 1.0, TUBE[2]);
                if !self.arenas.is_empty() {
                    // This zone's arenas, the main one first (owner,
                    // 2026-12-09); the wheel and arrows move through them.
                    for i in self.visible_arena_rows() {
                        let a = &self.arenas[i];
                        let Some(lr) = self.arena_line_rect(i) else {
                            continue;
                        };
                        let lit = i == self.arena_line;
                        if lit {
                            draw_rectangle(lr.x, lr.y, lr.w, lr.h, BAR_LIT);
                        }
                        let name: String = a.name.chars().take(14).collect();
                        let colour = if lit {
                            TextColour::Yellow
                        } else {
                            TextColour::White
                        };
                        self.font.draw(&name, tx, lr.y + 1.0, colour);
                        let count = a.count.to_string();
                        let cx = tx + 20.0 * BitmapFont::W - count.len() as f32 * BitmapFont::W;
                        self.font.draw(&count, cx, lr.y + 1.0, colour);
                    }
                    return;
                }
                self.font
                    .draw("(Arenas appear", tx, ty + 18.0, TextColour::Yellow);
                self.font.draw(
                    " here with the",
                    tx,
                    ty + 18.0 + BitmapFont::H,
                    TextColour::White,
                );
                self.font.draw(
                    " server, M3)",
                    tx,
                    ty + 18.0 + 2.0 * BitmapFont::H,
                    TextColour::White,
                );
            }
            Menu::Hangar => {
                self.font
                    .draw("Return to hangar?", tx, ty, TextColour::Green);
                for (yes, answer, row) in hangar_answers(r) {
                    let y = row.y;
                    self.font.draw(answer, tx + 14.0, y, TextColour::White);
                    if self.hangar_yes == yes {
                        // The roster's red selection tick (spectate.bm2, frame 0).
                        draw_texture_ex(
                            &self.tick,
                            tx + 2.0,
                            y + 2.0,
                            WHITE,
                            DrawTextureParams {
                                source: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                                ..Default::default()
                            },
                        );
                    }
                }
                self.font.draw(
                    "Up/Down or PgUp/PgDn",
                    tx,
                    ty + 5.0 * BitmapFont::H,
                    TextColour::Green,
                );
                self.font.draw(
                    "Click or Enter",
                    tx,
                    ty + 6.0 * BitmapFont::H,
                    TextColour::Green,
                );
            }
            Menu::Zones | Menu::Options | Menu::LocalVs => {}
        }
    }
}

/// The menu bar's frame: the tube, dimmed and see-through, with `fill`.
fn bar_frame(r: Rect, fill: Color) {
    bar_frame_alpha(r, fill, BAR_TUBE_ALPHA);
}

/// The menu bar's frame with the tube at `tube_alpha` (1 = solid).
fn bar_frame_alpha(r: Rect, fill: Color, tube_alpha: f32) {
    draw_rectangle(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0, fill);
    for (i, c) in TUBE.iter().enumerate() {
        let c = Color::new(
            c.r * BAR_TUBE_DIM,
            c.g * BAR_TUBE_DIM,
            c.b * BAR_TUBE_DIM,
            tube_alpha,
        );
        let i = i as f32;
        let (x0, y0, x1, y1) = (r.x + i, r.y + i, r.x + r.w - 1.0 - i, r.y + r.h - 1.0 - i);
        draw_rectangle(x0 + 1.0, y0, x1 - x0 - 1.0, 1.0, c);
        draw_rectangle(x0 + 1.0, y1, x1 - x0 - 1.0, 1.0, c);
        draw_rectangle(x0, y0 + 1.0, 1.0, y1 - y0 - 1.0, c);
        draw_rectangle(x1, y0 + 1.0, 1.0, y1 - y0 - 1.0, c);
    }
}

/// Decode the built-in menu art.
pub fn zones_frame() -> Rgba {
    art::decode(include_bytes!("../../../assets/ui/zones-frame.png")).expect("built-in zone frame")
}

/// Decode the built-in roster ticks (`spectate.bm2`, 11 frames of 8 x 8).
pub fn ticks() -> Rgba {
    let mut img = art::decode(include_bytes!("../../../assets/graphics/spectate.bm2"))
        .expect("built-in ticks");
    img.black_to_transparent();
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plate_stays_in_the_window() {
        assert_eq!(plate_at(222.0, 1280.0).x, 210.0);
        assert_eq!(plate_at(222.0, 400.0).right(), 390.0);
        assert_eq!(plate_at(222.0, 200.0).x, 10.0);
    }

    #[test]
    fn hover_is_inside_the_rect_only() {
        let r = Rect::new(10.0, 20.0, 40.0, 14.0);
        assert!(hovered(r, (11.0, 21.0)));
        assert!(hovered(r, (49.0, 33.0)));
        assert!(!hovered(r, (50.5, 25.0)));
        assert!(!hovered(r, (5.0, 25.0)));
        assert_eq!(
            text_rect(10.0, 20.0, "[Set]"),
            Rect::new(8.0, 19.0, 44.0, 14.0)
        );
    }

    #[test]
    fn the_arena_list_holds_15_arenas_above_its_button() {
        // Owner, 2026-12-16: 15 arenas before it scrolls, and the last
        // one clear of the -= Arenas =- button.
        assert_eq!(ARENA_ROWS, 15);
        let slot = SLOTS.iter().find(|s| s.menu == Menu::Arenas).unwrap();
        let hud = vec2(1600.0, 900.0);
        let b = BarState::new(BarMode::Game);
        let r = b.popup_rect(slot, hud);
        let button = b.button_rect(slot, hud);
        let last_row_bottom = r.y + 6.0 + 18.0 - 1.0 + ARENA_ROWS as f32 * BitmapFont::H;
        assert!(
            last_row_bottom <= button.y,
            "{last_row_bottom} > {}",
            button.y
        );
        assert!(button.y - last_row_bottom <= 6.0, "no big empty gap");
    }

    #[test]
    fn return_to_hangar_accepts_mouse_and_keyboard_answers() {
        let mut bar = BarState::new(BarMode::Game);
        let hud = vec2(1280.0, 720.0);
        let popup = bar.popup_rect(&SLOTS[3], hud);
        let [(_, _, yes), (_, _, no)] = hangar_answers(popup);
        bar.open_menu(Menu::Hangar);
        assert!(!bar.hangar_yes, "starts on No");
        assert_eq!(
            bar.click_hangar_answer(vec2(popup.x + 8.0, popup.y + 8.0), hud),
            None
        );
        assert_eq!(bar.open, Some(Menu::Hangar));
        assert_eq!(
            bar.click_hangar_answer(yes.center(), hud),
            Some(Action::ReturnToHangar)
        );
        assert_eq!(bar.open, None);

        bar.open_menu(Menu::Hangar);
        bar.keys(MenuKeys {
            up: true,
            ..Default::default()
        });
        assert!(bar.hangar_yes);
        assert_eq!(bar.click_hangar_answer(no.center(), hud), None);
        assert_eq!(bar.open, None);

        bar.open_menu(Menu::Hangar);
        bar.keys(MenuKeys {
            up: true,
            ..Default::default()
        });
        bar.keys(MenuKeys {
            down: true,
            ..Default::default()
        });
        assert!(!bar.hangar_yes);
        assert_eq!(
            bar.keys(MenuKeys {
                enter: true,
                ..Default::default()
            }),
            None
        );
        assert_eq!(bar.open, None);
        bar.open_menu(Menu::Hangar);
        assert_eq!(
            bar.keys(MenuKeys {
                up: true,
                enter: true,
                ..Default::default()
            }),
            Some(Action::ReturnToHangar)
        );
    }

    #[test]
    fn ships_popup_uses_the_arena_roster_for_all_rows() {
        let mut bar = BarState::new(BarMode::Game);
        let hud = vec2(1280.0, 720.0);
        let full = bar.popup_rect(&SLOTS[0], hud);
        bar.set_ship_roster(&ShipKind::ALL[..ShipKind::SNIPER_COUNT]);
        bar.open_menu(Menu::Ships);
        assert_eq!(bar.ship_lines(), 6);
        assert_eq!(
            bar.ship_choice(3),
            Some(Action::ChangeShip(ShipKind::Leviathan))
        );
        assert_eq!(bar.ship_choice(4), Some(Action::Spectate));
        assert_eq!(bar.ship_choice(5), Some(Action::Quit));
        assert_eq!(bar.ship_choice(6), None);
        let restricted = bar.popup_rect(&SLOTS[0], hud);
        assert_eq!(full.h - restricted.h, 5.0 * BitmapFont::H);
        bar.wheel(100);
        assert_eq!(bar.ship_line, 5);
        assert_eq!(
            bar.keys(MenuKeys {
                down: true,
                enter: true,
                ..Default::default()
            }),
            Some(Action::ChangeShip(ShipKind::Warbird))
        );
        bar.set_ship_roster(&ShipKind::CLASSIC);
        assert_eq!(bar.ship_lines(), 10);
        assert_eq!(
            bar.ship_choice(7),
            Some(Action::ChangeShip(ShipKind::Shark))
        );
        assert_eq!(bar.ship_choice(8), Some(Action::Spectate));
    }

    #[test]
    fn menu_bar_popups_close_on_outside_clicks() {
        let hud_size = vec2(1920.0, 1080.0);
        for mode in [BarMode::Game, BarMode::Hangar, BarMode::Editor] {
            let mut bar = BarState::new(mode);
            for slot in slots(mode).iter().filter(|slot| slot.popup_height > 0.0) {
                bar.open_menu(slot.menu);
                let center = bar.popup_rect(slot, hud_size).center();
                assert!(!bar.dismiss_popup_outside(center, hud_size));
                assert_eq!(bar.open, Some(slot.menu));
                assert!(bar.dismiss_popup_outside(vec2(0.0, 0.0), hud_size));
                assert_eq!(bar.open, None);
            }
        }
    }

    #[test]
    fn clicking_a_bar_button_from_options_switches_to_that_menu() {
        let hud_size = vec2(1920.0, 1080.0);
        let mut bar = BarState::new(BarMode::Hangar);
        let zones = bar.button_rect(&HANGAR_SLOTS[1], hud_size).center();
        let local = bar.button_rect(&HANGAR_SLOTS[2], hud_size).center();
        let options = bar.button_rect(&HANGAR_SLOTS[3], hud_size).center();

        bar.open_menu(Menu::Options);
        assert_eq!(bar.switch_from_options(zones, hud_size), None);
        assert_eq!(bar.open, Some(Menu::Zones));
        assert_eq!(
            bar.switch_from_options(local, hud_size),
            Some(Action::OpenLocalVs)
        );
        assert_eq!(bar.open, None);

        bar.open_menu(Menu::Options);
        assert_eq!(bar.switch_from_options(options, hud_size), None);
        assert_eq!(bar.open, None);
    }

    #[test]
    fn clicking_the_active_local_vs_button_does_not_reopen_it() {
        let mut bar = BarState::new(BarMode::Hangar);
        assert_eq!(bar.click_button(Menu::LocalVs), Some(Action::OpenLocalVs));
        bar.held = Some(Menu::LocalVs);
        assert_eq!(bar.click_button(Menu::LocalVs), None);
        assert_eq!(bar.click_button(Menu::Ships), None);
        assert_eq!(bar.open, Some(Menu::Ships));
    }

    #[test]
    fn built_in_menu_art_has_expected_sizes() {
        let f = tallfont();
        assert_eq!((f.width, f.height), (384, 192));
        let z = zones_frame();
        assert_eq!((z.width, z.height), (382, 351));
    }

    #[test]
    fn hangar_mode_has_three_buttons() {
        let menus: Vec<Menu> = slots(BarMode::Hangar).iter().map(|s| s.menu).collect();
        assert_eq!(
            menus,
            [Menu::Ships, Menu::Zones, Menu::LocalVs, Menu::Options]
        );
        let game: Vec<Menu> = slots(BarMode::Game).iter().map(|s| s.menu).collect();
        assert_eq!(game.len(), 5);
        assert!(!game.contains(&Menu::LocalVs));
    }

    #[test]
    fn editor_bar_is_ships_and_to_hangar() {
        // Owner, 2026-12-15: Zones, Arenas and Options are for the hangar
        // and zones; every editor's bar has only Ships and To Hangar.
        let s = slots(BarMode::Editor);
        let menus: Vec<Menu> = s.iter().map(|s| s.menu).collect();
        assert_eq!(menus, [Menu::Ships, Menu::Hangar]);
        // Centred: as far right of the middle as it starts left of it.
        let b = BarState::new(BarMode::Editor);
        assert_eq!(b.shift() + s[0].left, -(b.shift() + s[1].left + s[1].width));
        // Nothing opens Arenas, Zones or Options; arrowing stays on the two.
        let mut b = BarState::new(BarMode::Editor);
        b.open = Some(Menu::Ships);
        for m in [Menu::Arenas, Menu::Zones, Menu::Options] {
            b.open_menu(m);
            assert_eq!(b.open, Some(Menu::Ships));
        }
        for _ in 0..6 {
            let a = b.keys(MenuKeys {
                right: true,
                ..Default::default()
            });
            assert_ne!(a, Some(Action::OpenSettings));
            assert!(matches!(b.open, Some(Menu::Ships | Menu::Hangar)));
        }
    }

    #[test]
    fn zone_enter_gives_action() {
        for mode in [BarMode::Hangar, BarMode::Game] {
            let mut b = BarState::new(mode);
            b.open = Some(Menu::Zones);
            let a = b.keys(MenuKeys {
                enter: true,
                ..Default::default()
            });
            assert!(matches!(a, Some(Action::EnterZone(0))), "{mode:?}");
            assert_eq!(b.open, None);
        }
    }

    fn zones(b: &mut BarState) {
        b.zones = vec![
            ZoneEntry::ok("Local test zone (SVS)"),
            ZoneEntry::ok("Trench Wars test zone"),
            ZoneEntry {
                name: "Broken".into(),
                problem: Some("map \"x\" is missing".into()),
                removable: true,
            },
        ];
    }

    #[test]
    fn the_mouse_wheel_moves_through_a_long_zone_list() {
        let mut b = BarState::new(BarMode::Game);
        b.zones = (0..40)
            .map(|i| ZoneEntry::ok(&format!("Zone {i}")))
            .collect();
        b.open = Some(Menu::Zones);
        b.zone_line = 0;
        assert_eq!(b.visible_zone_rows(), 0..ZONE_ROWS);
        for _ in 0..30 {
            b.wheel(1);
        }
        assert_eq!(b.zone_line, 30);
        assert_eq!(
            b.visible_zone_rows(),
            7..7 + ZONE_ROWS,
            "line 30 at the bottom"
        );
        b.wheel(50);
        assert_eq!(b.zone_line, 40, "stops at the last zone");
        assert_eq!(b.visible_zone_rows(), 41 - ZONE_ROWS..41);
        b.wheel(-60);
        assert_eq!((b.zone_line, b.visible_zone_rows().start), (0, 0));
        // The arrow keys scroll the same way.
        for _ in 0..25 {
            b.keys(MenuKeys {
                down: true,
                ..Default::default()
            });
        }
        assert_eq!(b.visible_zone_rows(), 2..2 + ZONE_ROWS);
    }

    #[test]
    fn add_zone_sits_right_of_local_zones() {
        let line = Rect::new(100.0, 200.0, 360.0, BitmapFont::H);
        let r = add_zone_rect(line);
        let text_end = line.x + 4.0 + "- Local Zones".len() as f32 * BitmapFont::W;
        assert_eq!(r.x, text_end + 24.0);
        assert_eq!((r.y, r.h), (line.y, line.h));
        assert_eq!(r.w, "Add Zone".len() as f32 * BitmapFont::W);
    }

    #[test]
    fn the_arenas_list_opens_on_the_arena_you_are_in() {
        let mut b = BarState::new(BarMode::Game);
        b.arenas = (0..10)
            .map(|i| ArenaRow {
                name: format!("a{i}"),
                count: 0,
            })
            .collect();
        b.arena_here = 8;
        b.arena_line = 2;
        b.activate(Menu::Arenas);
        assert_eq!(b.arena_line, 8);
        assert!(b.visible_arena_rows().contains(&8));
    }

    #[test]
    fn remove_zone_shows_for_a_chosen_zone_the_player_made() {
        let mut b = BarState::new(BarMode::Game);
        zones(&mut b); // SVS, Trench Wars, Broken (removable)
        b.open = Some(Menu::Zones);
        b.zone_line = 1; // SVS
        assert_eq!(b.removable_zone(), None, "built-in");
        b.zone_line = 3;
        assert_eq!(b.removable_zone(), Some(2));
        b.zone_line = 0;
        assert_eq!(b.removable_zone(), None, "the group line");
        let line = Rect::new(100.0, 200.0, 360.0, BitmapFont::H);
        let a = add_zone_rect(line);
        let r = remove_zone_rect(line);
        assert_eq!((r.x, r.y), (a.x + a.w + 24.0, line.y));
        assert_eq!(r.w, "Remove Zone".len() as f32 * BitmapFont::W);
    }

    #[test]
    fn the_remove_question_fits_its_window() {
        let (win, yes, no) = confirm_rects(1280.0, 720.0);
        for l in CONFIRM_REMOVE {
            assert!(l.len() as f32 * BitmapFont::W + 24.0 <= win.w, "{l}");
        }
        assert!(win.contains(yes.point()) && win.contains(no.point()));
        assert!((win.x + win.w / 2.0 - 640.0).abs() <= 1.0, "centred");
    }

    #[test]
    fn removing_a_zone_asks_first() {
        let mut b = BarState::new(BarMode::Game);
        zones(&mut b);
        b.open = Some(Menu::Zones);
        b.confirm_remove = Some(2);
        let back = MenuKeys {
            back: true,
            ..Default::default()
        };
        assert_eq!(b.keys(back), None);
        assert_eq!(
            (b.confirm_remove, b.open),
            (None, Some(Menu::Zones)),
            "No keeps the list open"
        );
        b.confirm_remove = Some(2);
        let enter = MenuKeys {
            enter: true,
            ..Default::default()
        };
        assert_eq!(b.keys(enter), Some(Action::RemoveZone(2)));
        assert_eq!(b.confirm_remove, None);
        // While asking, other keys do nothing.
        b.confirm_remove = Some(2);
        let down = MenuKeys {
            down: true,
            ..Default::default()
        };
        let line = b.zone_line;
        assert_eq!(b.keys(down), None);
        assert_eq!(b.zone_line, line);
    }

    #[test]
    fn arenas_list_keys_and_wheel() {
        let mut b = BarState::new(BarMode::Game);
        b.arenas = (0..30)
            .map(|i| ArenaRow {
                name: format!("A{i}"),
                count: 0,
            })
            .collect();
        b.open = Some(Menu::Arenas);
        let down = MenuKeys {
            down: true,
            ..Default::default()
        };
        for _ in 0..(ARENA_ROWS + 1) {
            b.keys(down);
        }
        assert_eq!(b.arena_line, ARENA_ROWS + 1);
        assert_eq!(b.visible_arena_rows(), 2..2 + ARENA_ROWS);
        let enter = MenuKeys {
            enter: true,
            ..Default::default()
        };
        assert_eq!(b.keys(enter), Some(Action::EnterArena(ARENA_ROWS + 1)));
        b.open = Some(Menu::Arenas);
        b.wheel(50);
        assert_eq!(b.arena_line, 29, "the wheel reaches the last arena");
        b.wheel(-50);
        assert_eq!((b.arena_line, b.visible_arena_rows().start), (0, 0));
        // No arenas (a one-arena zone): nothing to choose.
        b.arenas.clear();
        assert_eq!(b.keys(enter), None);
    }

    #[test]
    fn the_mouse_wheel_moves_the_ships_line() {
        let mut b = BarState::new(BarMode::Game);
        b.open = Some(Menu::Ships);
        b.wheel(2);
        assert_eq!(b.ship_line, 2);
        b.wheel(-5);
        assert_eq!(b.ship_line, 0);
        b.wheel(99);
        assert_eq!(b.ship_line, b.ship_lines() - 1);
    }

    #[test]
    fn zone_list_shows_local_zones_group() {
        let mut b = BarState::new(BarMode::Game);
        zones(&mut b);
        assert_eq!(
            b.zone_rows(),
            [
                ZoneRow::Group,
                ZoneRow::Zone(0),
                ZoneRow::Zone(1),
                ZoneRow::Zone(2)
            ]
        );
        b.open = Some(Menu::Zones);
        let key = |b: &mut BarState, k: MenuKeys| b.keys(k);
        let down = MenuKeys {
            down: true,
            ..Default::default()
        };
        let up = MenuKeys {
            up: true,
            ..Default::default()
        };
        let enter = MenuKeys {
            enter: true,
            ..Default::default()
        };
        key(&mut b, down); // Trench Wars
        assert!(matches!(key(&mut b, enter), Some(Action::EnterZone(1))));
        // Close the group: only its line is left.
        b.open = Some(Menu::Zones);
        key(&mut b, up);
        key(&mut b, up);
        assert_eq!(b.zone_line, 0);
        assert_eq!(key(&mut b, enter), None);
        assert_eq!(b.zone_rows(), [ZoneRow::Group]);
        assert_eq!(b.open, Some(Menu::Zones), "still open after folding");
        key(&mut b, enter); // open again
        assert_eq!(b.zone_rows().len(), 4);
    }

    /// In the hangar the zones of the internet stand below the player's own.
    #[test]
    fn online_zones_are_in_the_hangars_list() {
        let mut b = BarState::new(BarMode::Hangar);
        zones(&mut b);
        let zone = |on| OnlineEntry {
            name: "Night".into(),
            on,
            ..Default::default()
        };
        b.online = vec![zone(true), zone(false)];
        let rows = b.zone_rows();
        assert_eq!(rows[4], ZoneRow::Online);
        assert_eq!(rows[5..], [ZoneRow::OnlineZone(0), ZoneRow::OnlineZone(1)]);
        let enter = |b: &mut BarState, line| {
            b.open = Some(Menu::Zones);
            b.zone_line = line;
            b.keys(MenuKeys {
                enter: true,
                ..Default::default()
            })
        };
        assert_eq!(enter(&mut b, 4), Some(Action::OpenOnline));
        assert_eq!(enter(&mut b, 5), Some(Action::EnterOnline(0)));
        assert_eq!(enter(&mut b, 6), None, "another version");
        // They change places while one is chosen; then it goes.
        let named = |id| OnlineEntry {
            id: [id; 32],
            on: true,
            ..Default::default()
        };
        b.set_online(vec![named(1), named(2)]);
        b.zone_line = 5;
        b.set_online(vec![named(3), named(2), named(1)]);
        assert_eq!(b.zone_line, 7);
        b.set_online(vec![named(3)]);
        assert_eq!(b.zone_rows()[b.zone_line], ZoneRow::Online);
        assert!(!BarState::new(BarMode::Game)
            .zone_rows()
            .contains(&ZoneRow::Online));
    }

    #[test]
    fn broken_crate_cannot_be_entered() {
        let mut b = BarState::new(BarMode::Game);
        zones(&mut b);
        b.open = Some(Menu::Zones);
        b.zone_line = 3; // "Broken"
        let a = b.keys(MenuKeys {
            enter: true,
            ..Default::default()
        });
        assert_eq!(a, None);
        assert_eq!(b.open, Some(Menu::Zones));
    }

    #[test]
    fn local_vs_gives_action() {
        let mut b = BarState::new(BarMode::Hangar);
        assert!(matches!(
            b.activate(Menu::LocalVs),
            Some(Action::OpenLocalVs)
        ));
        assert!(matches!(
            b.activate(Menu::Options),
            Some(Action::OpenSettings)
        ));
        assert!(b.activate(Menu::Zones).is_none());
        assert_eq!(b.open, Some(Menu::Zones));
    }

    #[test]
    fn arrowing_onto_options_peeks() {
        let mut b = BarState::new(BarMode::Game);
        b.open = Some(Menu::Hangar);
        let a = b.keys(MenuKeys {
            right: true,
            ..Default::default()
        });
        assert!(matches!(a, Some(Action::PeekSettings)));
        // A click still opens it for use.
        assert!(matches!(
            b.activate(Menu::Options),
            Some(Action::OpenSettings)
        ));
    }

    #[test]
    fn hangar_bar_works_as_in_a_zone() {
        let mut b = BarState::new(BarMode::Hangar);
        let esc = MenuKeys {
            menu: true,
            ..Default::default()
        };
        assert!(b.keys(esc).is_none());
        assert_eq!(b.open, Some(Menu::Ships), "Esc opens Ships, as in a zone");
        let right = MenuKeys {
            right: true,
            ..Default::default()
        };
        b.keys(right);
        assert_eq!(
            b.open,
            Some(Menu::Zones),
            "Right moves along the hangar's bar"
        );
        assert!(
            matches!(b.keys(right), Some(Action::OpenLocalVs)),
            "then Local VS."
        );
        b.open = Some(Menu::Ships);
        b.keys(esc);
        assert_eq!(b.open, None, "Esc closes it again");
    }

    #[test]
    fn slots_match_mockup_layout() {
        // Mockup x positions minus the screen centre (960).
        // (The bar as a whole moves by BAR_SHIFT to fit Options.)
        let lefts: Vec<f32> = SLOTS.iter().map(|s| s.left).collect();
        assert_eq!(
            lefts,
            [
                490.0 - 960.0,
                710.0 - 960.0,
                985.0 - 960.0,
                1260.0 - 960.0,
                1260.0 + 170.0 + 105.0 - 960.0
            ]
        );
        assert_eq!(ZONES_ART_LEFT, 880.0 - 960.0);
    }
}
