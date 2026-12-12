//! The Settings window (menu bar > Options), drawn after the owner's
//! mockups (`docs/mockups/settings-*.png`, 592 x 358 pixels at 1:1): the
//! sections on the left, the selected section's settings on the right, a
//! help line and the key hints at the bottom.
//!
//! Keys: Up/Down choose a line, Left/Right change a value (or choose
//! Change / Add / Clear), Enter changes, Tab / Shift+Tab switch section,
//! PgUp/PgDn page, Ctrl+S saves, Esc closes. The mouse works too (click,
//! wheel). Changes apply at once; Ctrl+S keeps them for next time.

use crate::controls::Keyboard;
use crate::options::{
    self, display_binds, display_pad, key_name, Action, Key, KeyBind, KeyState, Macro, Mod, Names,
    Options, PadButton,
};
use crate::ui::{tube_frame, BitmapFont, TextColour};
use crate::view;
use crate::zone_admin::Page;
use macroquad::prelude::*;

/// 592 wide until the Zone Admin's folding list (owner, 2026-12-03)
/// needed 4 more characters on the left for "Zero bots basing".
pub const W: f32 = 592.0 + WIDER;
/// How much the left-hand list grew: everything right of it moved by this.
pub const WIDER: f32 = 32.0;
/// 358 tall until the owner asked for about a quarter more room
/// (2026-12-03): six more lines.
pub const H: f32 = 358.0 + TALLER;
/// The window grew this much (six lines of 14): the list area with it.
pub const TALLER: f32 = 84.0;
const ROW: f32 = 14.0;
/// Lines in the list area.
const LIST_ROWS: usize = 18 + 6;
const SECTION_X: f32 = 10.0;
const DIVIDER_X: f32 = 133.0 + WIDER;
const COL1: f32 = 138.0 + WIDER;
const COL2: f32 = 258.0 + WIDER;

/// Where values start: further right in sections with long setting names
/// ("Fullscreen windowed"), so names and values never overlap.
fn col2(section: Section) -> f32 {
    match section {
        Section::Video | Section::Hud | Section::Audio => 298.0 + WIDER,
        _ => COL2,
    }
}

/// Where a value's ">" goes (22 characters after the "<").
fn arrow_r(section: Section) -> f32 {
    col2(section) + 22.0 * 8.0
}
const HEADER_Y: f32 = 28.0;
const FIRST_ROW_Y: f32 = 42.0;
/// The line under the list area, the help line, the footer.
pub const LINE_Y: f32 = 298.0 + TALLER;
pub const STATUS_Y: f32 = 305.0 + TALLER;
const FOOTER_Y: f32 = 336.0 + TALLER;
/// Button columns on key, gamepad and macro lines.
const KEY_BUTTONS: [(&str, f32); 3] = [
    ("Change", 426.0 + WIDER),
    ("Add", 490.0 + WIDER),
    ("Clear", 530.0 + WIDER),
];
const PAD_BUTTONS: [(&str, f32); 2] = [("Change", 466.0 + WIDER), ("Clear", 530.0 + WIDER)];

const BACKGROUND: Color = rgb(10, 25, 10);
const HIGHLIGHT: Color = rgb(24, 57, 16);
const LINE: Color = rgb(132, 132, 132);
const SHADOW: Color = rgb(0, 0, 0);

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Video,
    Hud,
    Audio,
    Keys,
    Gamepad,
    Misc,
    Macros,
    /// Bots for the arena: only zone admins see it (always last).
    ZoneAdmin,
}

impl Section {
    pub const ALL: [Section; 8] = [
        Section::Video,
        Section::Hud,
        Section::Audio,
        Section::Keys,
        Section::Gamepad,
        Section::Misc,
        Section::Macros,
        Section::ZoneAdmin,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Video => "Video",
            // HUD until the owner moved Continuum's Esc-menu settings
            // here (2026-12-03).
            Section::Hud => "Game screen",
            Section::Audio => "Audio",
            Section::Keys => "Keys",
            Section::Gamepad => "Gamepad",
            Section::Misc => "Misc.",
            Section::Macros => "Macros",
            Section::ZoneAdmin => "Zone Admin",
        }
    }

    fn headers(self) -> (&'static str, &'static str) {
        match self {
            Section::Keys => ("Action", "Keys"),
            Section::Gamepad => ("Action", "Buttons"),
            Section::Macros => ("Key", "Sends"),
            Section::ZoneAdmin => ("", ""),
            _ => ("Setting", "Value"),
        }
    }

    /// Lines of explanation pinned under the headers.
    fn info(self) -> &'static [&'static str] {
        match self {
            Section::Gamepad => &["The left stick always steers and thrusts."],
            Section::Macros => &[
                "A key sends its line as chat, with the prefixes you",
                "would type yourself. A macro on a key that types a",
                "character only fires while the chat line is empty.",
            ],
            _ => &[],
        }
    }
}

/// One adjustable setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Zoom,
    Fullscreen,
    FillScreen,
    Vsync,
    ScreenShake,
    Lighting,
    MapBrightness,
    RadarFade,
    HudSize,
    RadarSize,
    RadarZoom,
    Names,
    ChatLines,
    NameColumn,
    FrameRate,
    StatBox,
    StatBoxLines,
    IgnoreMacros,
    Mute,
    Volume,
    VoiceVolume,
}

impl Setting {
    fn label(self) -> &'static str {
        match self {
            Setting::Zoom => "Zoom",
            Setting::Fullscreen => "Fullscreen",
            Setting::FillScreen => "Fullscreen windowed",
            Setting::Vsync => "Vsync",
            Setting::ScreenShake => "Screen shake",
            Setting::Lighting => "Light effects",
            Setting::MapBrightness => "Map brightness",
            Setting::RadarFade => "Big radar fade",
            Setting::HudSize => "HUD size",
            Setting::RadarSize => "Radar size",
            Setting::RadarZoom => "Radar zoom",
            Setting::Names => "Name tags",
            Setting::ChatLines => "Messages",
            Setting::StatBox => "Stat box",
            Setting::StatBoxLines => "Stat box lines",
            Setting::IgnoreMacros => "Ignore macros",
            Setting::NameColumn => "Name column",
            Setting::FrameRate => "Frame rate",
            Setting::Mute => "Mute",
            Setting::Volume => "Volume",
            Setting::VoiceVolume => "Voice volume",
        }
    }

    /// On/off settings show no arrows.
    fn is_switch(self) -> bool {
        matches!(
            self,
            Setting::Fullscreen
                | Setting::FillScreen
                | Setting::Vsync
                | Setting::Mute
                | Setting::IgnoreMacros
        )
    }

    /// Takes effect when the game next starts.
    fn next_start(self) -> bool {
        matches!(self, Setting::Vsync | Setting::Mute)
    }

    fn help(self, o: &Options) -> String {
        let first_key = |a: Action| {
            o.binds(a)
                .first()
                .map_or_else(|| "its key".to_owned(), KeyBind::display)
        };
        match self {
            Setting::Zoom => format!(
                "How much of the map is on screen: further right is closer. {} and {} zoom in game. Auto is 1x, the display's own.",
                first_key(Action::ZoomIn),
                first_key(Action::ZoomOut)
            ),
            Setting::Fullscreen => "Fill the whole screen. Applies straight away.".into(),
            Setting::FillScreen => "A normal window as big as the screen allows (above the taskbar); it can still be moved. Applies straight away.".into(),
            Setting::Vsync => "Wait for the screen between pictures: smoother, a little more delay. Applies at the next start.".into(),
            Setting::HudSize => "Text, gauges, chat and menus, against the size the game picks itself.".into(),
            Setting::RadarSize => "How big the small radar is.".into(),
            Setting::RadarZoom => "How close the small radar shows the map: further right is closer.".into(),
            Setting::Names => "What is written under each ship (Continuum's F3 name tags).".into(),
            Setting::ChatLines => "Message lines on screen (Continuum's F5). Auto is 8, more while the menus are open.".into(),
            Setting::StatBox => format!(
                "What the stat box shows; {} goes through these in game.",
                first_key(Action::Statbox)
            ),
            Setting::StatBoxLines => "How many lines tall the stat box is (Continuum's Adjust stat box).".into(),
            Setting::IgnoreMacros => "Hide other players' chat macros (Continuum's Ignore macros).".into(),
            Setting::NameColumn => "How wide the name column in chat is.".into(),
            Setting::FrameRate => format!(
                "Show pictures per second in the top corner. {} switches it in game.",
                first_key(Action::ShowFps)
            ),
            Setting::Mute => "No sound at all. Applies at the next start.".into(),
            Setting::Volume => "Loudness of all game sounds.".into(),
            Setting::VoiceVolume => "Loudness of voices (none in the game yet).".into(),
            Setting::ScreenShake => "How hard the view shakes when a bomb hits you: 100% as the original, 0% not at all.".into(),
            Setting::Lighting => "Weapons, trails and explosions glow in their own colour and light up the walls they pass. 0% is off, the original look.".into(),
            Setting::MapBrightness => "How bright the walls and map pictures are. A little darker makes the light effects stand out; 100% is the original.".into(),
            Setting::RadarFade => format!("How see-through the big radar is while you hold {}: 0% is solid, more lets the game show through.", first_key(Action::BigRadar)),
        }
    }

    /// The value as shown; `tiles` is the window size in tiles at 1x.
    fn value(self, o: &Options, tiles: (f32, f32)) -> String {
        let on = |b: bool| if b { "On" } else { "Off" }.to_owned();
        match self {
            Setting::Zoom => {
                let z = o.zoom as f32 / 100.0;
                let (w, h) = ((tiles.0 / z) as u32, (tiles.1 / z) as u32);
                if o.zoom == 100 {
                    format!("Auto: {w}x{h} tiles")
                } else {
                    format!("{}%: {w}x{h} tiles", o.zoom)
                }
            }
            Setting::Fullscreen => on(o.fullscreen),
            Setting::FillScreen => on(o.fill_screen),
            Setting::Vsync => on(o.vsync),
            Setting::HudSize => format!("{}%", o.hud_size),
            Setting::RadarSize => format!("{}%", o.radar_size),
            Setting::RadarZoom => format!("{}%", o.radar_zoom),
            Setting::Names => o.names.label().to_owned(),
            Setting::ChatLines => match o.chat_lines {
                0 => "Auto".to_owned(),
                1 => "1 line".to_owned(),
                n => format!("{n} lines"),
            },
            Setting::NameColumn => format!("{} letters", o.name_column),
            Setting::FrameRate => on(o.frame_rate),
            Setting::StatBox => crate::statbox::View::ALL[o.statbox_view as usize % 7]
                .label()
                .to_owned(),
            Setting::StatBoxLines => format!("{} lines", o.statbox_lines),
            Setting::IgnoreMacros => on(o.ignore_macros),
            Setting::Mute => on(o.mute),
            Setting::Volume => o.volume.to_string(),
            Setting::VoiceVolume => o.voice_volume.to_string(),
            Setting::ScreenShake => format!("{}%", o.screen_shake),
            Setting::MapBrightness => format!("{}%", o.map_brightness),
            Setting::RadarFade => format!("{}%", o.radar_fade),
            Setting::Lighting => match o.lighting {
                0 => "Off".to_owned(),
                n => format!("{n}%"),
            },
        }
    }

    /// Step the value up (right) or down (left). Switches flip either way.
    pub fn change(self, o: &mut Options, up: bool) {
        let stepped = |v: u32, min: u32, max: u32, by: u32| {
            if up {
                (v + by).min(max)
            } else {
                v.saturating_sub(by).max(min)
            }
        };
        match self {
            Setting::Zoom => o.zoom = options::step(&options::ZOOMS, o.zoom, up),
            Setting::Fullscreen => o.fullscreen = !o.fullscreen,
            Setting::FillScreen => o.fill_screen = !o.fill_screen,
            Setting::Vsync => o.vsync = !o.vsync,
            Setting::HudSize => o.hud_size = options::step(&options::HUD_SIZES, o.hud_size, up),
            Setting::RadarSize => {
                o.radar_size = options::step(&options::RADAR_SIZES, o.radar_size, up)
            }
            Setting::RadarZoom => {
                o.radar_zoom = options::step(&options::RADAR_ZOOMS, o.radar_zoom, up)
            }
            Setting::Names => {
                const ORDER: [Names; 3] = [Names::Off, Names::Name, Names::NameAndBounty];
                let i = ORDER.iter().position(|n| *n == o.names).unwrap_or(2);
                let i = if up {
                    (i + 1).min(2)
                } else {
                    i.saturating_sub(1)
                };
                o.names = ORDER[i];
            }
            Setting::ChatLines => o.chat_lines = stepped(o.chat_lines, 0, 40, 1),
            Setting::NameColumn => o.name_column = stepped(o.name_column, 4, 24, 1),
            Setting::FrameRate => o.frame_rate = !o.frame_rate,
            Setting::StatBox => {
                o.statbox_view = if up {
                    (o.statbox_view + 1) % 7
                } else {
                    (o.statbox_view + 6) % 7
                }
            }
            Setting::StatBoxLines => o.statbox_lines = stepped(o.statbox_lines, 1, 40, 1),
            Setting::IgnoreMacros => o.ignore_macros = !o.ignore_macros,
            Setting::Mute => o.mute = !o.mute,
            Setting::Volume => o.volume = stepped(o.volume, 0, 100, 5),
            Setting::VoiceVolume => o.voice_volume = stepped(o.voice_volume, 0, 100, 5),
            Setting::ScreenShake => o.screen_shake = stepped(o.screen_shake, 0, 100, 5),
            Setting::Lighting => o.lighting = stepped(o.lighting, 0, 100, 5),
            Setting::MapBrightness => o.map_brightness = stepped(o.map_brightness, 40, 100, 5),
            Setting::RadarFade => o.radar_fade = stepped(o.radar_fade, 0, 90, 10),
        }
    }
}

/// A line in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Setting(Setting),
    Action(Action),
    Restore,
    Macro(usize),
    AddMacro,
    SetBanner,
    ShipsetSelector,
    GraphicsPackSelector,
    SoundPackSelector,
}

fn lines(section: Section, o: &Options) -> Vec<Line> {
    use Setting::*;
    let settings = |s: &[Setting]| s.iter().map(|&s| Line::Setting(s)).collect();
    match section {
        Section::Video => settings(&[
            Zoom,
            Fullscreen,
            FillScreen,
            Vsync,
            ScreenShake,
            Lighting,
            MapBrightness,
            RadarFade,
        ]),
        // Continuum's Esc-menu settings first (owner, 2026-12-03).
        Section::Hud => settings(&[
            StatBox,
            StatBoxLines,
            Names,
            RadarSize,
            ChatLines,
            IgnoreMacros,
            HudSize,
            RadarZoom,
            NameColumn,
            FrameRate,
        ]),
        Section::Audio => settings(&[Mute, Volume, VoiceVolume]),
        Section::Keys | Section::Gamepad => Action::ALL
            .iter()
            .map(|&a| Line::Action(a))
            .chain([Line::Restore])
            .collect(),
        Section::Misc => vec![
            Line::SetBanner,
            Line::ShipsetSelector,
            Line::GraphicsPackSelector,
            Line::SoundPackSelector,
        ],
        Section::Macros => (0..o.macros.len())
            .map(Line::Macro)
            .chain([Line::AddMacro])
            .collect(),
        // Drawn and handled by `zone_admin`.
        Section::ZoneAdmin => Vec::new(),
    }
}

/// Buttons on a line (Change / Add / Clear).
fn buttons(section: Section, line: Line) -> &'static [(&'static str, f32)] {
    match (section, line) {
        (Section::Keys, Line::Action(_)) => &KEY_BUTTONS,
        (Section::Gamepad, Line::Action(_)) | (Section::Macros, Line::Macro(_)) => &PAD_BUTTONS,
        _ => &[],
    }
}

/// What the window is waiting for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Mode {
    Browse,
    /// A key for an action (`add` keeps the others).
    Key {
        action: Action,
        add: bool,
    },
    /// A gamepad button for an action.
    Pad {
        action: Action,
    },
    /// The key a new macro goes on.
    MacroKey,
    /// Typing a macro's line (`index` None = a new macro on `bind`).
    MacroText {
        index: Option<usize>,
        bind: KeyBind,
        text: String,
    },
}

pub struct SettingsScreen {
    pub open: bool,
    pub banner_requested: bool,
    pub shipset_requested: bool,
    pub graphics_pack_requested: bool,
    pub sound_pack_requested: bool,
    section: usize,
    /// Selected line and button.
    line: usize,
    column: usize,
    scroll: usize,
    mode: Mode,
    /// A message instead of the help line (until the selection moves).
    status: Option<String>,
    /// A modifier pressed alone while waiting for a key.
    lone_modifier: Option<Key>,
    /// Changed since the last save.
    pub dirty: bool,
    warned_unsaved: bool,
    /// Opened by arrowing along the menu bar onto Options: Left/Right
    /// still move along the bar; only Up (or a click) goes into the window.
    from_bar: bool,
    /// Left (false) / Right (true) pressed while `from_bar`: the window
    /// closed itself and the bar should move on.
    pub bar_step: Option<bool>,
    /// Show the Zone Admin section (a zone admin, in a zone).
    pub admin_visible: bool,
    pub shipset_visible: bool,
    /// The Zone Admin line chosen in its folding list (`None`: the Zone
    /// Admin line itself).
    admin_line: Option<Page>,
    /// The Zone Admin and Bot settings folders, folded away (both start
    /// open: owner, 2026-12-03).
    admin_folded: bool,
    bots_folded: bool,
}

/// A line of the left-hand list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideLine {
    /// A section, by its place in [`Section::ALL`].
    Section(usize),
    /// A line under Zone Admin.
    Admin(Page),
}

impl SideLine {
    /// How far in it is drawn: 0 a section, 1 under Zone Admin, 2 under
    /// Bot settings.
    fn depth(self) -> f32 {
        match self {
            SideLine::Section(_) => 0.0,
            SideLine::Admin(Page::General | Page::Arena | Page::BotSettings) => 1.0,
            SideLine::Admin(_) => 2.0,
        }
    }

    fn label(self) -> &'static str {
        match self {
            SideLine::Section(i) => Section::ALL[i].label(),
            SideLine::Admin(p) => p.name(),
        }
    }
}

/// Pixels a nested line moves in.
const INDENT: f32 = 8.0;

/// The roster's arrow (`spectate.bm2` frame 0: a red tick pointing right)
/// as (x, y, brightness 0-1) pixels, for the folding list's arrows,
/// drawn in our neon green (owner, 2026-12-03).
fn arrow_pixels() -> &'static [(u8, u8, f32)] {
    static PIXELS: std::sync::OnceLock<Vec<(u8, u8, f32)>> = std::sync::OnceLock::new();
    PIXELS.get_or_init(|| {
        let img = crate::art::decode(include_bytes!("../../../assets/graphics/spectate.bm2"))
            .expect("built-in ticks");
        let mut v = Vec::new();
        for y in 0..8u32 {
            for x in 0..8u32 {
                let [r, g, b, _] = img.get(x, y);
                let bright = r.max(g).max(b);
                if bright > 0 {
                    // The tick's red is 206: as bright as that, in green.
                    v.push((x as u8, y as u8, (f32::from(bright) / 206.0).min(1.0)));
                }
            }
        }
        v
    })
}

/// The font's neon green (`tallfont.bm2`, its green band).
const NEON: (f32, f32, f32) = (115.0 / 255.0, 1.0, 99.0 / 255.0);

/// Draw a folding arrow at (`x`, `y`): pointing down when `open`, right
/// when folded.
fn draw_fold_arrow(x: f32, y: f32, open: bool) {
    for &(px, py, k) in arrow_pixels() {
        // Turned a quarter clockwise for "open": (x, y) -> (6 - y, x).
        let (dx, dy) = if open {
            (6 - py as i32, px as i32)
        } else {
            (px as i32, py as i32)
        };
        draw_rectangle(
            x + dx as f32,
            y + dy as f32,
            1.0,
            1.0,
            Color::new(NEON.0 * k, NEON.1 * k, NEON.2 * k, 1.0),
        );
    }
}

impl Default for SettingsScreen {
    fn default() -> Self {
        Self {
            open: false,
            banner_requested: false,
            shipset_requested: false,
            graphics_pack_requested: false,
            sound_pack_requested: false,
            section: 0,
            line: 0,
            column: 0,
            scroll: 0,
            mode: Mode::Browse,
            status: None,
            lone_modifier: None,
            dirty: false,
            warned_unsaved: false,
            from_bar: false,
            bar_step: None,
            admin_visible: false,
            shipset_visible: false,
            admin_line: None,
            admin_folded: false,
            bots_folded: false,
        }
    }
}

/// Wrap `text` at spaces into lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split(' ') {
        let last = out.last_mut().unwrap();
        if !last.is_empty() && last.len() + 1 + word.len() > width {
            out.push(word.to_owned());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    out
}

/// Cut `text` to `width` characters, ending in ".." if it was longer.
fn fit(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(width.saturating_sub(2)).collect();
        s.push_str("..");
        s
    }
}

impl SettingsScreen {
    /// Opened by arrowing along the menu bar onto Options.
    pub fn show_from_bar(&mut self) {
        self.show();
        self.from_bar = true;
    }

    /// While opened from the bar: Left/Right close the window and say
    /// which way the bar moves on; using the window (`engage`) keeps it.
    pub fn bar_peek(&mut self, left: bool, right: bool, engage: bool) -> Option<bool> {
        if !self.open || !self.from_bar {
            return None;
        }
        if engage {
            self.from_bar = false;
            None
        } else if left || right {
            self.open = false;
            self.from_bar = false;
            Some(right)
        } else {
            None
        }
    }

    /// The sections shown: Zone Admin only for admins.
    pub fn sections(&self) -> Vec<Section> {
        Section::ALL[..self.count()].to_vec()
    }

    fn count(&self) -> usize {
        if self.admin_visible {
            Section::ALL.len()
        } else {
            Section::ALL.len() - 1
        }
    }

    /// Whether the Zone Admin section is showing (its keys go to it).
    pub fn on_zone_admin(&self) -> bool {
        self.open && self.section() == Section::ZoneAdmin
    }

    /// Where the Zone Admin's pane is drawn from: the window's corner, as
    /// it was before the left-hand list grew [`WIDER`].
    pub fn pane_origin(&self) -> (f32, f32) {
        let (x, y) = self.origin();
        (x + WIDER, y)
    }

    /// The Zone Admin page to show: the chosen line's (the Zone Admin
    /// line itself shows General settings).
    pub fn admin_page(&self) -> Page {
        self.admin_line.unwrap_or(Page::General)
    }

    /// Choose the Zone Admin line `line` (developer option, tests).
    pub fn choose_admin(&mut self, line: Option<Page>) {
        if let Some(i) = Section::ALL.iter().position(|s| *s == Section::ZoneAdmin) {
            self.admin_visible = true;
            if self.section != i {
                self.set_section(i);
            }
            self.admin_line = line;
        }
    }

    /// The left-hand list: the sections, and under Zone Admin (unless
    /// folded) its lines.
    pub fn side_lines(&self) -> Vec<SideLine> {
        let mut v = Vec::new();
        for (i, s) in self.sections().iter().enumerate() {
            v.push(SideLine::Section(i));
            if *s == Section::ZoneAdmin && !self.admin_folded {
                v.extend([Page::General, Page::Arena, Page::BotSettings].map(SideLine::Admin));
                if !self.bots_folded {
                    v.extend(
                        [Page::Bots, Page::Basing, Page::Solo, Page::Turret].map(SideLine::Admin),
                    );
                }
            }
        }
        v
    }

    /// The chosen line of the left-hand list.
    pub fn side_line(&self) -> SideLine {
        match (self.section(), self.admin_line) {
            (Section::ZoneAdmin, Some(p)) => SideLine::Admin(p),
            _ => SideLine::Section(self.section),
        }
    }

    fn choose_side(&mut self, line: SideLine) {
        match line {
            SideLine::Section(i) => {
                if i != self.section || self.admin_line.is_some() {
                    self.set_section(i);
                }
                self.admin_line = None;
            }
            SideLine::Admin(p) => self.choose_admin(Some(p)),
        }
    }

    /// A folder line's folded flag (`None`: not a folder).
    fn folder(&self, line: SideLine) -> Option<bool> {
        match line {
            SideLine::Section(i) if Section::ALL[i] == Section::ZoneAdmin => {
                Some(self.admin_folded)
            }
            SideLine::Admin(Page::BotSettings) => Some(self.bots_folded),
            _ => None,
        }
    }

    /// Fold (`fold`) or open a folder line. Folding away the chosen line
    /// chooses the folder.
    pub fn fold(&mut self, line: SideLine, fold: bool) {
        match line {
            SideLine::Section(i) if Section::ALL[i] == Section::ZoneAdmin => {
                self.admin_folded = fold;
                if fold && self.section() == Section::ZoneAdmin {
                    self.admin_line = None;
                }
            }
            SideLine::Admin(Page::BotSettings) => {
                self.bots_folded = fold;
                if fold
                    && self
                        .admin_line
                        .is_some_and(|p| SideLine::Admin(p).depth() == 2.0)
                {
                    self.admin_line = Some(Page::BotSettings);
                }
            }
            _ => {}
        }
    }

    /// The mouse wheel over the left-hand list: `rows` lines down
    /// (negative: up), stopping at the ends (owner, 2026-12-09).
    fn wheel_side(&mut self, rows: i32) {
        let lines = self.side_lines();
        let at = lines
            .iter()
            .position(|l| *l == self.side_line())
            .unwrap_or(0);
        let to = (at as i64 + rows as i64).clamp(0, lines.len() as i64 - 1) as usize;
        if to != at {
            self.choose_side(lines[to]);
        }
    }

    /// Tab / Shift+Tab: the next (previous) line of the list.
    fn step_side(&mut self, back: bool) {
        let lines = self.side_lines();
        let n = lines.len();
        let at = lines
            .iter()
            .position(|l| *l == self.side_line())
            .unwrap_or(0);
        let next = if back { (at + n - 1) % n } else { (at + 1) % n };
        self.choose_side(lines[next]);
    }

    /// Where a line's folding arrow is (x, from the window's left).
    fn arrow_x(line: SideLine) -> f32 {
        SECTION_X + line.depth() * INDENT + line.label().len() as f32 * 8.0 + 6.0
    }

    pub fn show(&mut self) {
        if self.section >= self.count() {
            self.set_section(0);
            self.admin_line = None;
        }
        self.from_bar = false;
        self.open = true;
        self.mode = Mode::Browse;
        self.status = None;
        self.warned_unsaved = false;
    }

    /// Open on the section named `name` (developer option SSR_SETTINGS,
    /// for screenshots), with line `line` selected.
    pub fn show_at(&mut self, name: &str, line: usize) {
        self.show();
        if let Some(i) = Section::ALL
            .iter()
            .position(|s| s.label().eq_ignore_ascii_case(name))
        {
            if Section::ALL[i] == Section::ZoneAdmin {
                // Shown only to admins in a zone; the game re-checks each frame.
                self.admin_visible = true;
            }
            self.set_section(i);
            self.line = line;
            self.scroll = line.saturating_sub(self.visible() - 1);
        }
    }

    fn section(&self) -> Section {
        Section::ALL[self.section]
    }

    /// Lines the list shows at once (pinned explanations take some).
    fn visible(&self) -> usize {
        LIST_ROWS - self.section().info().len()
    }

    fn set_section(&mut self, i: usize) {
        self.section = i % self.count();
        self.line = 0;
        self.column = 0;
        self.scroll = 0;
        self.status = None;
    }

    fn select(&mut self, line: usize, count: usize) {
        self.line = line.min(count.saturating_sub(1));
        let visible = self.visible();
        if self.line < self.scroll {
            self.scroll = self.line;
        } else if self.line >= self.scroll + visible {
            self.scroll = self.line + 1 - visible;
        }
        self.status = None;
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.warned_unsaved = false;
    }

    /// Handle this frame's keys and mouse. `pad` holds gamepad buttons
    /// pressed this frame.
    pub fn update(&mut self, o: &mut Options, kb: &Keyboard, pad: &[PadButton]) {
        if !self.open {
            return;
        }
        let ctrl = kb.down(Key::Ctrl);
        let shift = kb.down(Key::Shift);
        let pressed = |k: KeyCode| kb.pressed(Key::Code(k));
        if !matches!(self.mode, Mode::MacroText { .. }) {
            while get_char_pressed().is_some() {}
        }
        if matches!(self.mode, Mode::Browse) && self.from_bar {
            let has = |b: PadButton| pad.contains(&b);
            let left = pressed(KeyCode::Left) || has(PadButton::DpadLeft);
            let right = pressed(KeyCode::Right) || has(PadButton::DpadRight);
            // Only Up (or a click) goes into the window (owner,
            // 2026-12-01); Left/Right keep moving along the bar.
            let engage = pressed(KeyCode::Up)
                || has(PadButton::DpadUp)
                || is_mouse_button_pressed(MouseButton::Left);
            if let Some(step) = self.bar_peek(left, right, engage) {
                self.bar_step = Some(step);
                return;
            }
        }
        match self.mode.clone() {
            Mode::Browse => {}
            Mode::Key { action, add } => {
                self.capture_key(o, kb, |s, o, bind| s.bind_key(o, action, bind, add));
                return;
            }
            Mode::MacroKey => {
                self.capture_key(o, kb, |s, _, bind| {
                    while get_char_pressed().is_some() {}
                    s.mode = Mode::MacroText {
                        index: None,
                        bind,
                        text: String::new(),
                    };
                    s.status = Some(format!(
                        "{}: type what it sends, then Enter. Esc cancels.",
                        bind.display()
                    ));
                });
                return;
            }
            Mode::Pad { action } => {
                if pressed(KeyCode::Escape) {
                    self.mode = Mode::Browse;
                    self.status = Some("Not changed.".into());
                } else if let Some(&b) = pad.first() {
                    for (i, list) in o.pad.iter_mut().enumerate() {
                        if i != action.index() && list.contains(&b) {
                            list.retain(|x| *x != b);
                        }
                    }
                    o.pad[action.index()] = vec![b];
                    self.mode = Mode::Browse;
                    self.status = Some(format!("{}: {}", action.label(), b.name()));
                    self.changed();
                }
                return;
            }
            Mode::MacroText {
                index,
                bind,
                mut text,
            } => {
                while let Some(c) = get_char_pressed() {
                    if !c.is_control() && text.chars().count() < 200 {
                        text.push(c);
                    }
                }
                if pressed(KeyCode::Backspace) {
                    text.pop();
                }
                if pressed(KeyCode::Escape) {
                    self.mode = Mode::Browse;
                    self.status = Some("Not changed.".into());
                    return;
                }
                if pressed(KeyCode::Enter) || pressed(KeyCode::KpEnter) {
                    self.mode = Mode::Browse;
                    if text.trim().is_empty() {
                        self.status = Some("Nothing typed: not changed.".into());
                        return;
                    }
                    match index {
                        Some(i) => o.macros[i].text = text,
                        None => {
                            o.macros.retain(|m| m.bind != bind);
                            o.macros.push(Macro { bind, text });
                            self.line = o.macros.len() - 1;
                        }
                    }
                    self.status = Some("Macro saved for now (Ctrl+S keeps it).".into());
                    self.changed();
                    return;
                }
                self.mode = Mode::MacroText { index, bind, text };
                return;
            }
        }

        // Browsing.
        let section = self.section();
        if section == Section::ZoneAdmin {
            // The section's own keys are handled by `zone_admin`; here
            // only closing, switching section and the mouse on sections.
            if pressed(KeyCode::Escape) {
                self.open = false;
            } else if pressed(KeyCode::Tab) {
                self.step_side(shift);
            } else if ctrl && (pressed(KeyCode::Left) || pressed(KeyCode::Right)) {
                // Ctrl+Left folds, Ctrl+Right opens the chosen folder.
                let line = self.side_line();
                if self.folder(line).is_some() {
                    self.fold(line, pressed(KeyCode::Left));
                }
            } else {
                self.mouse(o, &[]);
            }
            return;
        }
        let mut list = lines(section, o);
        if !self.shipset_visible {
            list.retain(|line| {
                !matches!(
                    line,
                    Line::ShipsetSelector | Line::GraphicsPackSelector | Line::SoundPackSelector
                )
            });
        }
        let count = list.len();
        if pressed(KeyCode::Escape) {
            if self.dirty && !self.warned_unsaved {
                self.warned_unsaved = true;
                self.status = Some(
                    "Not saved: Ctrl+S saves. Esc again closes (changes last until you quit)."
                        .into(),
                );
            } else {
                self.open = false;
            }
            return;
        }
        if ctrl && pressed(KeyCode::S) {
            self.status = Some(match o.save() {
                Ok(()) => {
                    self.dirty = false;
                    "Settings saved.".to_owned()
                }
                Err(e) => format!("Could not save: {e}"),
            });
            return;
        }
        if pressed(KeyCode::Tab) {
            self.step_side(shift);
            return;
        }
        if pressed(KeyCode::Up) {
            self.select(self.line.saturating_sub(1), count);
        }
        if pressed(KeyCode::Down) {
            self.select(self.line + 1, count);
        }
        if pressed(KeyCode::PageUp) {
            self.select(self.line.saturating_sub(self.visible()), count);
        }
        if pressed(KeyCode::PageDown) {
            self.select(self.line + self.visible(), count);
        }
        let line = list.get(self.line).copied();
        let n_buttons = line.map_or(0, |l| buttons(section, l).len());
        self.column = self.column.min(n_buttons.saturating_sub(1));
        for (key, up) in [(KeyCode::Left, false), (KeyCode::Right, true)] {
            if !pressed(key) {
                continue;
            }
            match line {
                Some(Line::Setting(s)) => {
                    s.change(o, up);
                    self.changed();
                }
                Some(_) if n_buttons > 0 => {
                    self.column = if up {
                        (self.column + 1).min(n_buttons - 1)
                    } else {
                        self.column.saturating_sub(1)
                    };
                }
                _ => {}
            }
        }
        if pressed(KeyCode::Enter) || pressed(KeyCode::KpEnter) {
            if let Some(line) = line {
                self.activate(o, line, self.column);
            }
        }
        self.mouse(o, &list);
    }

    /// Enter (or a click) on a line, on button `column`.
    fn activate(&mut self, o: &mut Options, line: Line, column: usize) {
        let section = self.section();
        let label = buttons(section, line).get(column).map(|b| b.0);
        match line {
            Line::Setting(s) => {
                // Enter steps forward, wrapping from the last choice.
                let before = o.clone();
                s.change(o, true);
                if *o == before && !s.is_switch() {
                    for _ in 0..50 {
                        s.change(o, false);
                    }
                }
                self.changed();
            }
            Line::Action(a) if section == Section::Keys => match label {
                Some("Clear") => {
                    o.keys[a.index()].clear();
                    self.status = Some(format!("{}: (none)", a.label()));
                    self.changed();
                }
                Some(l) => {
                    self.mode = Mode::Key {
                        action: a,
                        add: l == "Add",
                    };
                    self.lone_modifier = None;
                    self.status = Some(format!(
                        "Press the new key for {} (Esc cancels).",
                        a.label()
                    ));
                }
                None => {}
            },
            Line::Action(a) => match label {
                Some("Clear") => {
                    o.pad[a.index()].clear();
                    self.status = Some(format!("{}: (none)", a.label()));
                    self.changed();
                }
                _ => {
                    self.mode = Mode::Pad { action: a };
                    self.status = Some(format!(
                        "Press a gamepad button for {} (Esc cancels).",
                        a.label()
                    ));
                }
            },
            Line::Restore => {
                if section == Section::Keys {
                    o.keys = Options::default().keys;
                    self.status = Some("Continuum's keys are back.".into());
                } else {
                    o.pad = Options::default().pad;
                    self.status = Some("The default gamepad layout is back.".into());
                }
                self.changed();
            }
            Line::Macro(i) => match label {
                Some("Clear") => {
                    o.macros.remove(i);
                    self.line = self.line.min(o.macros.len());
                    self.status = Some("Macro removed.".into());
                    self.changed();
                }
                _ => {
                    while get_char_pressed().is_some() {}
                    let m = o.macros[i].clone();
                    self.status = Some(format!(
                        "{}: type what it sends, then Enter. Esc cancels.",
                        m.bind.display()
                    ));
                    self.mode = Mode::MacroText {
                        index: Some(i),
                        bind: m.bind,
                        text: m.text,
                    };
                }
            },
            Line::SetBanner => self.banner_requested = true,
            Line::SoundPackSelector => {
                if self.shipset_visible {
                    self.sound_pack_requested = true;
                }
            }
            Line::GraphicsPackSelector => {
                if self.shipset_visible {
                    self.graphics_pack_requested = true;
                }
            }
            Line::ShipsetSelector => {
                if self.shipset_visible {
                    self.shipset_requested = true;
                }
            }
            Line::AddMacro => {
                self.mode = Mode::MacroKey;
                self.lone_modifier = None;
                self.status = Some("Press the key the new macro goes on (Esc cancels).".into());
            }
        }
    }

    /// Wait for a key with its modifiers; a modifier pressed and let go on
    /// its own is the key itself. Esc cancels.
    fn capture_key(
        &mut self,
        o: &mut Options,
        kb: &Keyboard,
        done: impl FnOnce(&mut Self, &mut Options, KeyBind),
    ) {
        if kb.pressed(Key::Code(KeyCode::Escape)) {
            self.mode = Mode::Browse;
            self.status = Some("Not changed.".into());
            return;
        }
        let modifiers = [Key::Shift, Key::Ctrl, Key::Alt];
        let main = kb
            .pressed_keys()
            .into_iter()
            .find(|k| !modifiers.contains(k));
        let bind = if let Some(key) = main {
            let need = |m: Key| {
                if kb.down(m) {
                    Mod::Required
                } else {
                    Mod::Any
                }
            };
            Some(KeyBind {
                key,
                shift: need(Key::Shift),
                ctrl: need(Key::Ctrl),
                alt: need(Key::Alt),
            })
        } else {
            if let Some(m) = kb
                .pressed_keys()
                .into_iter()
                .find(|k| modifiers.contains(k))
            {
                if self.lone_modifier.is_none() {
                    self.lone_modifier = Some(m);
                }
            }
            match self.lone_modifier {
                Some(m) if !kb.down(m) => Some(KeyBind::plain(m)),
                _ => None,
            }
        };
        if let Some(bind) = bind {
            self.mode = Mode::Browse;
            self.lone_modifier = None;
            done(self, o, bind);
        }
    }

    /// Put `bind` on `action` (replacing its keys unless `add`), taking it
    /// off any other action, and keep Shift combinations apart.
    pub fn bind_key(&mut self, o: &mut Options, action: Action, bind: KeyBind, add: bool) {
        let mut bind = bind;
        let same_key = |b: &KeyBind| b.key == bind.key && b.ctrl == bind.ctrl && b.alt == bind.alt;
        let modifier_key = matches!(bind.key, Key::Shift | Key::Ctrl | Key::Alt);
        if !modifier_key && bind.shift == Mod::Any {
            // Shift+this key does something else: this one is "(no Shift)".
            let shifted_elsewhere = Action::ALL.iter().any(|&a| {
                a != action
                    && o.binds(a)
                        .iter()
                        .any(|b| same_key(b) && b.shift == Mod::Required)
            });
            if shifted_elsewhere {
                bind.shift = Mod::Forbidden;
            }
        }
        if !modifier_key && bind.shift == Mod::Required {
            // This key without Shift does something else: make that one
            // "(no Shift)" so the two don't both happen.
            for (i, list) in o.keys.iter_mut().enumerate() {
                if i != action.index() {
                    for b in list.iter_mut() {
                        if same_key(b) && b.shift == Mod::Any {
                            b.shift = Mod::Forbidden;
                        }
                    }
                }
            }
        }
        let mut taken_from = None;
        for a in Action::ALL {
            if a != action && o.binds(a).contains(&bind) {
                o.keys[a.index()].retain(|b| *b != bind);
                taken_from = Some(a);
            }
        }
        let list = &mut o.keys[action.index()];
        if !add {
            list.clear();
        }
        if !list.contains(&bind) {
            list.push(bind);
        }
        self.status = Some(match taken_from {
            Some(a) => format!(
                "{}: {} (taken from {}).",
                action.label(),
                display_binds(o.binds(action)),
                a.label()
            ),
            None => format!("{}: {}", action.label(), display_binds(o.binds(action))),
        });
        self.changed();
    }

    /// Top-left corner of the window (centred in the HUD layer).
    fn origin(&self) -> (f32, f32) {
        let area = Self::area(vec2(view::ui_w(), view::ui_h()));
        (area.x, area.y)
    }

    fn area(hud_size: Vec2) -> Rect {
        Rect::new(
            ((hud_size.x - W) / 2.0).floor(),
            ((hud_size.y - H) / 2.0).floor().max(0.0),
            W,
            H,
        )
    }

    /// Dismiss Settings on an outside click, keeping changes for this session.
    pub fn dismiss_outside(&mut self, point: Vec2, hud_size: Vec2) -> bool {
        if !self.open || Self::area(hud_size).contains(point) {
            return false;
        }
        self.open = false;
        self.from_bar = false;
        true
    }

    fn mouse(&mut self, o: &mut Options, list: &[Line]) {
        let (ox, oy) = self.origin();
        let (mx, my) = view::ui_mouse();
        let (x, y) = (mx - ox, my - oy);
        let wheel = mouse_wheel().1;
        if wheel != 0.0 && x >= DIVIDER_X {
            let max = list.len().saturating_sub(self.visible());
            self.scroll = if wheel > 0.0 {
                self.scroll.saturating_sub(3)
            } else {
                (self.scroll + 3).min(max)
            };
        }
        if wheel != 0.0
            && (0.0..DIVIDER_X).contains(&x)
            && (0.0..LIST_ROWS as f32 * ROW).contains(&(y - FIRST_ROW_Y))
        {
            self.wheel_side(if wheel > 0.0 { -1 } else { 1 });
        }
        if !is_mouse_button_pressed(MouseButton::Left) {
            return;
        }
        let info = self.section().info().len();
        let row = ((y - FIRST_ROW_Y) / ROW).floor();
        if !(0.0..LIST_ROWS as f32).contains(&row) {
            return;
        }
        let row = row as usize;
        if (0.0..DIVIDER_X).contains(&x) {
            if let Some(&line) = self.side_lines().get(row) {
                let ax = Self::arrow_x(line);
                match self.folder(line) {
                    // The arrow folds or opens.
                    Some(folded) if (ax - 3.0..ax + 11.0).contains(&x) => self.fold(line, !folded),
                    _ => self.choose_side(line),
                }
            }
            return;
        }
        if row < info || x >= W {
            return;
        }
        let i = self.scroll + row - info;
        let Some(&line) = list.get(i) else { return };
        self.select(i, list.len());
        let section = self.section();
        match line {
            Line::Setting(s) if !s.is_switch() => {
                if (col2(self.section())..col2(self.section()) + 16.0).contains(&x) {
                    s.change(o, false);
                    self.changed();
                } else if (arrow_r(self.section()) - 8.0..arrow_r(self.section()) + 16.0)
                    .contains(&x)
                {
                    s.change(o, true);
                    self.changed();
                }
            }
            Line::Setting(_) if x >= col2(self.section()) => self.activate(o, line, 0),
            Line::Restore
            | Line::AddMacro
            | Line::SetBanner
            | Line::ShipsetSelector
            | Line::GraphicsPackSelector
            | Line::SoundPackSelector => self.activate(o, line, 0),
            _ => {
                for (c, (label, bx)) in buttons(section, line).iter().enumerate() {
                    if (bx - 8.0..bx + label.len() as f32 * 8.0 + 8.0).contains(&x) {
                        self.column = c;
                        self.activate(o, line, c);
                    }
                }
            }
        }
    }

    /// Draw the window. `tiles` is the window size in tiles at 1x zoom.
    pub fn draw(&self, o: &Options, font: &BitmapFont, tiles: (f32, f32)) {
        if !self.open {
            return;
        }
        let (ox, oy) = self.origin();
        let text = |s: &str, x: f32, y: f32, c: TextColour| font.draw(s, ox + x, oy + y, c);
        let fill =
            |x: f32, y: f32, w: f32, h: f32, c: Color| draw_rectangle(ox + x, oy + y, w, h, c);

        // Frame: a shadow, the grey tube, title, divider lines.
        fill(3.0, 3.0, W, H, SHADOW);
        tube_frame(Rect::new(ox, oy, W, H), BACKGROUND);
        let title = "-= Settings =-";
        text(
            title,
            ((W - title.len() as f32 * 8.0) / 2.0).floor(),
            7.0,
            TextColour::Green,
        );
        fill(3.0, 21.0, W - 6.0, 1.0, LINE);
        fill(DIVIDER_X, 24.0, 1.0, LINE_Y - 26.0, LINE);
        fill(3.0, LINE_Y, W - 6.0, 1.0, LINE);

        // Sections.
        text("Section", SECTION_X, HEADER_Y, TextColour::Crimson);
        let chosen = self.side_line();
        for (i, line) in self.side_lines().into_iter().enumerate() {
            let y = FIRST_ROW_Y + i as f32 * ROW;
            if line == chosen {
                fill(8.0, y - 1.0, DIVIDER_X - 11.0, ROW, HIGHLIGHT);
            }
            let c = if line == chosen {
                TextColour::White
            } else {
                TextColour::Green
            };
            text(line.label(), SECTION_X + line.depth() * INDENT, y, c);
            if let Some(folded) = self.folder(line) {
                draw_fold_arrow(ox + Self::arrow_x(line), oy + y + 2.0, !folded);
            }
        }

        // The list.
        let section = self.section();
        let (h1, h2) = section.headers();
        text(h1, COL1, HEADER_Y, TextColour::Crimson);
        let (c2, ar) = (col2(section), arrow_r(section));
        text(h2, c2, HEADER_Y, TextColour::Crimson);
        let mut list = lines(section, o);
        if !self.shipset_visible {
            list.retain(|line| {
                !matches!(
                    line,
                    Line::ShipsetSelector | Line::GraphicsPackSelector | Line::SoundPackSelector
                )
            });
        }
        let info = section.info();
        let visible = self.visible();
        if list.len() > visible {
            let last = (self.scroll + visible).min(list.len());
            let count = format!("{}-{} of {}", self.scroll + 1, last, list.len());
            text(
                &count,
                ar + 96.0 - count.len() as f32 * 8.0 - 8.0,
                HEADER_Y,
                TextColour::Crimson,
            );
            let up = if self.scroll > 0 {
                TextColour::Yellow
            } else {
                TextColour::White
            };
            let down = if last < list.len() {
                TextColour::Yellow
            } else {
                TextColour::White
            };
            text("^", W - 30.0, HEADER_Y, up);
            text("v", W - 14.0, HEADER_Y, down);
        }
        for (i, l) in info.iter().enumerate() {
            text(l, COL1, FIRST_ROW_Y + i as f32 * ROW, TextColour::White);
        }
        for (row, (i, line)) in list
            .iter()
            .enumerate()
            .skip(self.scroll)
            .take(visible)
            .enumerate()
        {
            let y = FIRST_ROW_Y + (row + info.len()) as f32 * ROW;
            let selected = i == self.line;
            if selected {
                fill(
                    DIVIDER_X + 3.0,
                    y - 1.0,
                    W - DIVIDER_X - 9.0,
                    ROW,
                    HIGHLIGHT,
                );
            }
            let name_colour = if selected {
                TextColour::Yellow
            } else {
                TextColour::Green
            };
            match *line {
                Line::Setting(s) => {
                    text(s.label(), COL1, y, name_colour);
                    let v = s.value(o, tiles);
                    if s.is_switch() {
                        text(&v, c2, y, TextColour::White);
                        if s.next_start() {
                            text("(next start)", c2 + 48.0, y, TextColour::Green);
                        }
                    } else {
                        text("<", c2, y, TextColour::Yellow);
                        text(&fit(&v, 20), c2 + 16.0, y, TextColour::White);
                        text(">", ar, y, TextColour::Yellow);
                    }
                }
                Line::Action(a) => {
                    text(a.label(), COL1, y, name_colour);
                    let (shown, width) = if section == Section::Keys {
                        (display_binds(o.binds(a)), 20)
                    } else {
                        (display_pad(o.pad_buttons(a)), 25)
                    };
                    text(&fit(&shown, width), c2, y, TextColour::White);
                }
                Line::Restore => {
                    let label = if section == Section::Keys {
                        "Restore Continuum defaults"
                    } else {
                        "Restore default gamepad layout"
                    };
                    text(label, COL1 + 8.0, y, TextColour::Yellow);
                }
                Line::Macro(m) => {
                    let mac = &o.macros[m];
                    text(&fit(&mac.bind.display(), 14), COL1, y, name_colour);
                    text(&fit(&mac.text, 25), c2, y, TextColour::White);
                }
                Line::SetBanner => text("Set Banner", COL1, y, name_colour),
                Line::ShipsetSelector => text("Shipset Selector", COL1, y, name_colour),
                Line::GraphicsPackSelector => text("Graphics Pack Selector", COL1, y, name_colour),
                Line::SoundPackSelector => text("Sound Pack Selector", COL1, y, name_colour),
                Line::AddMacro => {
                    text("[Add a macro key]", COL1, y, TextColour::Yellow);
                }
            }
            for (c, (label, bx)) in buttons(section, *line).iter().enumerate() {
                if selected && c == self.column {
                    text(&format!("[{label}]"), bx - 8.0, y, TextColour::Yellow);
                } else {
                    text(label, *bx, y, TextColour::Yellow);
                }
            }
        }

        // Help or message, then the key hints.
        let message = match &self.mode {
            Mode::MacroText { bind, text, .. } => {
                let cursor = if (get_time() * 2.0) as i64 % 2 == 0 {
                    "_"
                } else {
                    " "
                };
                format!("{} sends: {text}{cursor}", bind.display())
            }
            _ => self
                .status
                .clone()
                .unwrap_or_else(|| self.help(o, list.get(self.line).copied())),
        };
        let message = if section == Section::ZoneAdmin {
            String::new()
        } else {
            message
        };
        for (i, l) in wrap(&message, 71).iter().take(2).enumerate() {
            text(l, SECTION_X, STATUS_Y + i as f32 * ROW, TextColour::Green);
        }
        let footer = "Tab = Section    Enter = Change    Ctrl+S = Save    Esc = Close";
        text(
            footer,
            ((W - footer.len() as f32 * 8.0) / 2.0).floor(),
            FOOTER_Y,
            TextColour::Yellow,
        );
    }

    fn help(&self, o: &Options, line: Option<Line>) -> String {
        let section = self.section();
        match line {
            Some(Line::Setting(s)) => s.help(o),
            Some(Line::Action(a)) => {
                let shown = if section == Section::Keys {
                    display_binds(o.binds(a))
                } else {
                    display_pad(o.pad_buttons(a))
                };
                let later = if a.built() {
                    ""
                } else {
                    " (not in the game yet)"
                };
                format!("{}: {shown}{later}", a.label())
            }
            Some(Line::Restore) if section == Section::Keys => {
                "Put every key back as in Continuum.".into()
            }
            Some(Line::Restore) => "Put every button back to the default layout.".into(),
            Some(Line::Macro(i)) => {
                let m = &o.macros[i];
                format!("{}: {}", key_name(m.bind.key), m.text)
            }
            Some(Line::SetBanner) => "Choose a banner while spectating (Esc+B).".into(),
            Some(Line::ShipsetSelector) => "Choose ship graphics before leaving the hangar.".into(),
            Some(Line::GraphicsPackSelector) => {
                "Choose weapon and effect graphics in the hangar.".into()
            }
            Some(Line::SoundPackSelector) => {
                "Listen to and choose sound effects in the hangar.".into()
            }
            Some(Line::AddMacro) => "Then press the key the new macro goes on.".into(),
            None => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_admin_hidden_when_not_admin() {
        let s = SettingsScreen::default();
        assert!(!s.sections().contains(&Section::ZoneAdmin));
        assert_eq!(s.sections().len(), 7);
    }

    #[test]
    fn zone_admin_folds_like_a_tree() {
        let mut s = SettingsScreen {
            admin_visible: true,
            ..Default::default()
        };
        let za = SideLine::Section(7);
        let names = |s: &SettingsScreen| -> Vec<&str> {
            s.side_lines().into_iter().map(|l| l.label()).collect()
        };
        // Both folders start open (owner, 2026-12-03).
        assert_eq!(
            names(&s)[7..],
            [
                "Zone Admin",
                "General settings",
                "Arena settings",
                "Bot settings",
                "Bots",
                "Zero bots basing",
                "Zero bot solo",
                "Zero bot turret"
            ]
        );
        // Every line fits left of the divider (with an arrow on folders).
        for l in s.side_lines() {
            let end = SECTION_X + l.depth() * INDENT + l.label().len() as f32 * 8.0;
            let end = if s.folder(l).is_some() {
                SettingsScreen::arrow_x(l) + 8.0
            } else {
                end
            };
            assert!(end < DIVIDER_X, "{} ends at {end}", l.label());
        }
        // Choose a bot page, then fold Bot settings: Bot settings is chosen.
        s.choose_admin(Some(Page::Solo));
        assert_eq!(s.admin_page(), Page::Solo);
        s.fold(SideLine::Admin(Page::BotSettings), true);
        assert_eq!(names(&s).len(), 11);
        assert_eq!(s.side_line(), SideLine::Admin(Page::BotSettings));
        // Fold Zone Admin: Zone Admin is chosen, showing General settings.
        s.fold(za, true);
        assert_eq!(names(&s).len(), 8);
        assert_eq!(s.side_line(), za);
        assert_eq!(s.admin_page(), Page::General);
        s.fold(za, false);
        s.fold(SideLine::Admin(Page::BotSettings), false);
        assert_eq!(names(&s).len(), 15);
    }

    #[test]
    fn the_mouse_wheel_moves_down_and_up_the_left_list() {
        let mut s = SettingsScreen {
            admin_visible: true,
            ..Default::default()
        };
        let lines = s.side_lines();
        s.wheel_side(2);
        assert_eq!(s.side_line(), lines[2]);
        s.wheel_side(-5);
        assert_eq!(s.side_line(), lines[0], "stops at the top");
        s.wheel_side(99);
        assert_eq!(s.side_line(), *lines.last().unwrap(), "stops at the bottom");
    }

    #[test]
    fn tab_steps_through_every_line() {
        let mut s = SettingsScreen {
            admin_visible: true,
            ..Default::default()
        };
        let mut seen = vec![s.side_line()];
        for _ in 0..14 {
            s.step_side(false);
            seen.push(s.side_line());
        }
        assert_eq!(seen, s.side_lines());
        s.step_side(false);
        assert_eq!(s.side_line(), SideLine::Section(0), "wraps");
        s.step_side(true);
        assert_eq!(
            s.side_line(),
            SideLine::Admin(Page::Turret),
            "Shift+Tab back"
        );
        assert!(s.on_zone_admin() || !s.open);
    }

    #[test]
    fn the_fold_arrow_is_the_roster_tick() {
        let px = arrow_pixels();
        assert_eq!(px.len(), 16, "the tick's 16 pixels");
        assert!(px
            .iter()
            .all(|&(x, y, k)| x < 7 && y < 7 && k > 0.0 && k <= 1.0));
    }

    #[test]
    fn zone_admin_is_last() {
        let s = SettingsScreen {
            admin_visible: true,
            ..Default::default()
        };
        assert_eq!(s.sections().last(), Some(&Section::ZoneAdmin));
        assert_eq!(Section::ZoneAdmin.label(), "Zone Admin");
    }

    #[test]
    fn hiding_zone_admin_moves_off_it() {
        let mut s = SettingsScreen {
            admin_visible: true,
            open: true,
            ..Default::default()
        };
        s.set_section(7);
        assert!(s.on_zone_admin());
        s.admin_visible = false;
        s.show();
        assert!(!s.on_zone_admin());
        assert_eq!(s.section, 0);
    }

    #[test]
    fn values_read_as_in_the_mockups() {
        let o = Options::default();
        // 1920 x 900 at 1x is 120 x 56 tiles.
        assert_eq!(
            Setting::Zoom.value(&o, (120.0, 56.25)),
            "Auto: 120x56 tiles"
        );
        let mut z = o.clone();
        z.zoom = 200;
        assert_eq!(Setting::Zoom.value(&z, (120.0, 56.25)), "200%: 60x28 tiles");
        assert_eq!(Setting::HudSize.value(&o, (0.0, 0.0)), "100%");
        assert_eq!(Setting::Names.value(&o, (0.0, 0.0)), "Name & bounty");
        assert_eq!(Setting::ChatLines.value(&o, (0.0, 0.0)), "Auto");
        assert_eq!(Setting::NameColumn.value(&o, (0.0, 0.0)), "10 letters");
        assert_eq!(Setting::FrameRate.value(&o, (0.0, 0.0)), "Off");
        assert_eq!(Setting::Mute.value(&o, (0.0, 0.0)), "Off");
        assert_eq!(Setting::Volume.value(&o, (0.0, 0.0)), "60");
        assert_eq!(Setting::VoiceVolume.value(&o, (0.0, 0.0)), "100");
        // Lists: 35 actions and the restore line, as "1-18 of 36".
        assert_eq!(lines(Section::Keys, &o).len(), 36);
        assert_eq!(lines(Section::Macros, &o), vec![Line::AddMacro]);
        assert_eq!(fit("Ctrl+=, Ctrl+Numpad+", 19), "Ctrl+=, Ctrl+Nump..");
    }

    #[test]
    fn binding_a_key_keeps_actions_apart() {
        let mut o = Options::default();
        let mut s = SettingsScreen::default();
        // F6 (Thor's) onto Rocket: taken from Thor.
        let f6 = KeyBind::parse("F6").unwrap();
        s.bind_key(&mut o, Action::Rocket, f6, false);
        assert_eq!(o.binds(Action::Rocket), [f6]);
        assert!(o.binds(Action::Thor).is_empty());
        assert!(s.status.as_deref().unwrap().contains("taken from Thor"));
        // Plain Tab onto Gun: Shift+Tab is Mine, so Gun gets "(no Shift) Tab"
        // and Bomb loses its "(no Shift) Tab" (the same key and modifiers).
        let tab = KeyBind::parse("Tab").unwrap();
        s.bind_key(&mut o, Action::Gun, tab, true);
        assert_eq!(
            display_binds(o.binds(Action::Gun)),
            "(no Shift) Ctrl, (no Shift) Tab"
        );
        assert!(o.binds(Action::Bomb).is_empty());
        // Shift+F3 onto Decoy: Rocket's plain F3 becomes "(no Shift) F3".
        let mut o = Options::default();
        let sf3 = KeyBind::parse("Shift+F3").unwrap();
        s.bind_key(&mut o, Action::Decoy, sf3, false);
        assert_eq!(display_binds(o.binds(Action::Rocket)), "(no Shift) F3");
        assert_eq!(display_binds(o.binds(Action::Decoy)), "Shift+F3");
    }

    #[test]
    fn enter_wraps_steppers_and_flips_switches() {
        let mut o = Options::default();
        let mut s = SettingsScreen::default();
        o.volume = 100;
        s.activate(&mut o, Line::Setting(Setting::Volume), 0);
        assert_eq!(o.volume, 0);
        s.activate(&mut o, Line::Setting(Setting::Fullscreen), 0);
        assert!(o.fullscreen);
        assert!(s.dirty);
        s.activate(&mut o, Line::Setting(Setting::FillScreen), 0);
        assert!(o.fill_screen);
        assert_eq!(Setting::FillScreen.label(), "Fullscreen windowed");
    }

    #[test]
    fn opened_from_the_bar_left_right_move_on() {
        // Arrowing along the menu bar onto Options opens Settings; more
        // Left/Right keep moving along the bar (owner, 2026-11-29) until
        // Up/Down, Enter or a click starts using the window.
        let mut s = SettingsScreen::default();
        s.show_from_bar();
        assert_eq!(s.bar_peek(false, true, false), Some(true));
        assert!(!s.open);
        s.show_from_bar();
        assert_eq!(s.bar_peek(true, false, false), Some(false));
        s.show_from_bar();
        assert_eq!(s.bar_peek(false, false, true), None);
        assert!(s.open);
        assert_eq!(
            s.bar_peek(false, true, false),
            None,
            "now Right changes values"
        );
        s.show();
        assert_eq!(
            s.bar_peek(false, true, false),
            None,
            "opened with Enter or a click"
        );
    }

    #[test]
    fn clicking_outside_settings_closes_it_and_keeps_session_changes() {
        let mut s = SettingsScreen::default();
        s.show_from_bar();
        s.changed();
        let hud_size = vec2(1280.0, 720.0);
        assert!(!s.dismiss_outside(SettingsScreen::area(hud_size).center(), hud_size));
        assert!(s.open);
        assert!(s.dismiss_outside(vec2(0.0, 0.0), hud_size));
        assert!(!s.open);
        assert!(s.dirty);
    }

    #[test]
    fn wrapping_the_help() {
        let lines = wrap(&Setting::Zoom.help(&Options::default()), 71);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.len() <= 71));
    }
}
