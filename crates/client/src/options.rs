//! The player's own settings (Options > Settings, owner's mockups
//! `docs/mockups/settings-*.png`): video, HUD, audio, key and gamepad
//! bindings, and chat macros.
//!
//! Saved with Ctrl+S to `settings.cfg` next to the program, a plain text
//! file in the same `[Section]` / `Name=Value` style as zone settings.
//! Anything missing or unreadable keeps its default, so an old or damaged
//! file never stops the game.

use macroquad::prelude::KeyCode;

/// Everything a key (or gamepad button) can do, in the Settings order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Forward,
    Backward,
    Left,
    Right,
    Afterburner,
    Gun,
    Bomb,
    Mine,
    Repel,
    Burst,
    Thor,
    Decoy,
    Rocket,
    Brick,
    Portal,
    Warp,
    Multifire,
    Stealth,
    Cloak,
    Xradar,
    Antiwarp,
    Menu,
    Statbox,
    StatboxUp,
    StatboxDown,
    Help,
    BigRadar,
    ShowFps,
    ZoomIn,
    ZoomOut,
    Attach,
    DetachTurrets,
    Screenshot,
    Spectate,
    Graphics,
}

impl Action {
    pub const ALL: [Action; 35] = [
        Action::Forward,
        Action::Backward,
        Action::Left,
        Action::Right,
        Action::Afterburner,
        Action::Gun,
        Action::Bomb,
        Action::Mine,
        Action::Repel,
        Action::Burst,
        Action::Thor,
        Action::Decoy,
        Action::Rocket,
        Action::Brick,
        Action::Portal,
        Action::Warp,
        Action::Multifire,
        Action::Stealth,
        Action::Cloak,
        Action::Xradar,
        Action::Antiwarp,
        Action::Menu,
        Action::Statbox,
        Action::StatboxUp,
        Action::StatboxDown,
        Action::Help,
        Action::BigRadar,
        Action::ShowFps,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::Attach,
        Action::DetachTurrets,
        Action::Screenshot,
        Action::Spectate,
        Action::Graphics,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The name shown in Settings.
    pub fn label(self) -> &'static str {
        match self {
            Action::Forward => "Forward",
            Action::Backward => "Backward",
            Action::Left => "Left",
            Action::Right => "Right",
            Action::Afterburner => "Afterburner",
            Action::Gun => "Gun",
            Action::Bomb => "Bomb",
            Action::Mine => "Mine",
            Action::Repel => "Repel",
            Action::Burst => "Burst",
            Action::Thor => "Thor",
            Action::Decoy => "Decoy",
            Action::Rocket => "Rocket",
            Action::Brick => "Brick",
            Action::Portal => "Portal",
            Action::Warp => "Warp",
            Action::Multifire => "Multifire",
            Action::Stealth => "Stealth",
            Action::Cloak => "Cloak",
            Action::Xradar => "Xradar",
            Action::Antiwarp => "Antiwarp",
            Action::Menu => "Menu",
            Action::Statbox => "Statbox",
            Action::StatboxUp => "Statbox up",
            Action::StatboxDown => "Statbox down",
            Action::Help => "Help (F1)",
            Action::BigRadar => "Big radar",
            Action::ShowFps => "Show fps",
            Action::ZoomIn => "Zoom in",
            Action::ZoomOut => "Zoom out",
            Action::Attach => "Attach",
            Action::DetachTurrets => "Detach turrets",
            Action::Screenshot => "Screenshot",
            Action::Spectate => "Spectate",
            Action::Graphics => "Graphics",
        }
    }

    /// The name in `settings.cfg` (the label without spaces).
    pub fn id(self) -> String {
        self.label().split(' ').map(capitalise).collect()
    }

    /// Whether the game has this yet (every action works since
    /// 2026-12-02; kept for actions added later).
    pub fn built(self) -> bool {
        true
    }

    /// Continuum's default keys (owner's mockup).
    pub fn default_keys(self) -> Vec<KeyBind> {
        use Key::*;
        use KeyCode as K;
        let k = |key| KeyBind::plain(key);
        let no_shift = |key| KeyBind {
            shift: Mod::Forbidden,
            ..KeyBind::plain(key)
        };
        let shift = |key| KeyBind {
            shift: Mod::Required,
            ..KeyBind::plain(key)
        };
        let ctrl = |key| KeyBind {
            ctrl: Mod::Required,
            ..KeyBind::plain(key)
        };
        match self {
            Action::Help => vec![k(Code(K::F1))],
            Action::Forward => vec![k(Code(K::Up))],
            Action::Backward => vec![k(Code(K::Down))],
            Action::Left => vec![k(Code(K::Left))],
            Action::Right => vec![k(Code(K::Right))],
            Action::Afterburner => vec![k(Shift)],
            Action::Gun => vec![no_shift(Ctrl)],
            Action::Bomb => vec![no_shift(Code(K::Tab))],
            Action::Mine => vec![shift(Code(K::Tab))],
            Action::Repel => vec![shift(Ctrl), k(Code(K::GraveAccent))],
            Action::Burst => vec![shift(Code(K::Delete))],
            Action::Thor => vec![k(Code(K::F6))],
            Action::Decoy => vec![k(Code(K::F5))],
            Action::Rocket => vec![k(Code(K::F3))],
            Action::Brick => vec![k(Code(K::F4))],
            Action::Portal => vec![shift(Code(K::Insert))],
            Action::Warp => vec![no_shift(Code(K::Insert))],
            Action::Multifire => vec![no_shift(Code(K::Delete))],
            Action::Stealth => vec![no_shift(Code(K::Home))],
            Action::Cloak => vec![shift(Code(K::Home))],
            Action::Xradar => vec![no_shift(Code(K::End))],
            Action::Antiwarp => vec![shift(Code(K::End))],
            Action::Menu => vec![k(Code(K::Escape))],
            Action::Statbox => vec![k(Code(K::F2))],
            Action::StatboxUp => vec![k(Code(K::PageUp))],
            Action::StatboxDown => vec![k(Code(K::PageDown))],
            Action::BigRadar => vec![k(Alt)],
            Action::ShowFps => vec![k(Code(K::F12))],
            Action::ZoomIn => vec![ctrl(Code(K::Equal)), ctrl(Code(K::KpAdd))],
            Action::ZoomOut => vec![ctrl(Code(K::Minus)), ctrl(Code(K::KpSubtract))],
            Action::Attach => vec![no_shift(Code(K::F7))],
            Action::DetachTurrets => vec![ctrl(Code(K::F7))],
            Action::Screenshot => vec![k(Code(K::PrintScreen))],
            Action::Spectate => vec![k(Code(K::F11))],
            Action::Graphics => vec![k(Code(K::F8))],
        }
    }

    /// The default gamepad layout (owner's mockup). The left stick always
    /// steers and thrusts as well.
    pub fn default_pad(self) -> Vec<PadButton> {
        use PadButton::*;
        match self {
            Action::Forward => vec![DpadUp, R2],
            Action::Backward => vec![DpadDown, L2],
            Action::Left => vec![DpadLeft],
            Action::Right => vec![DpadRight],
            Action::Afterburner => vec![L1, R1],
            Action::Gun => vec![South],
            Action::Bomb => vec![East],
            Action::Mine => vec![West],
            Action::Warp => vec![Select],
            Action::Multifire => vec![North],
            Action::Menu => vec![Start],
            _ => vec![],
        }
    }
}

fn capitalise(word: &str) -> String {
    let mut c = word.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A key: a particular key, or a modifier on either side of the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Code(KeyCode),
    Shift,
    Ctrl,
    Alt,
}

/// A modifier's part in a binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mod {
    /// Doesn't matter.
    Any,
    /// Must be held ("Shift+Tab").
    Required,
    /// Must not be held ("(no Shift) Tab").
    Forbidden,
}

/// A key with the modifiers it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyBind {
    pub key: Key,
    pub shift: Mod,
    pub ctrl: Mod,
    pub alt: Mod,
}

/// Which modifiers are held, and which keys are down / pressed this frame.
pub trait KeyState {
    fn down(&self, key: Key) -> bool;
    fn pressed(&self, key: Key) -> bool;
}

impl KeyBind {
    pub fn plain(key: Key) -> Self {
        Self {
            key,
            shift: Mod::Any,
            ctrl: Mod::Any,
            alt: Mod::Any,
        }
    }

    fn mods(&self) -> [(Mod, Key); 3] {
        [
            (self.shift, Key::Shift),
            (self.ctrl, Key::Ctrl),
            (self.alt, Key::Alt),
        ]
    }

    fn mods_ok(&self, s: &impl KeyState) -> bool {
        self.mods().iter().all(|&(m, k)| match m {
            Mod::Any => true,
            Mod::Required => s.down(k),
            Mod::Forbidden => !s.down(k),
        })
    }

    /// Held now.
    pub fn held(&self, s: &impl KeyState) -> bool {
        s.down(self.key) && self.mods_ok(s)
    }

    /// Became held this frame: everything it needs is down and one of them
    /// was pressed just now (so Shift then Ctrl, or Ctrl then Shift, both
    /// give a repel, as in Continuum).
    pub fn pressed(&self, s: &impl KeyState) -> bool {
        if !self.held(s) {
            return false;
        }
        s.pressed(self.key)
            || self
                .mods()
                .iter()
                .any(|&(m, k)| m == Mod::Required && s.pressed(k))
    }

    /// Whether the key types a character into chat (letters, digits,
    /// punctuation, space) when pressed without Ctrl or Alt.
    pub fn types_character(&self) -> bool {
        let typing_key = match self.key {
            Key::Code(c) => key_types_character(c),
            _ => false,
        };
        typing_key && self.ctrl != Mod::Required && self.alt != Mod::Required
    }

    /// As shown in Settings: "(no Shift) Ctrl", "Shift+Tab", "Ctrl+=".
    pub fn display(&self) -> String {
        let mut s = String::new();
        for (m, name) in [
            (self.shift, "Shift"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
        ] {
            if m == Mod::Forbidden {
                s += &format!("(no {name}) ");
            }
        }
        for (m, name) in [
            (self.shift, "Shift"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
        ] {
            if m == Mod::Required {
                s += name;
                s.push('+');
            }
        }
        s += &key_name(self.key);
        s
    }

    /// Read what [`KeyBind::display`] writes.
    pub fn parse(text: &str) -> Option<Self> {
        let mut rest = text.trim();
        let mut bind = KeyBind::plain(Key::Shift);
        while let Some(after) = rest.strip_prefix("(no ") {
            let (name, after) = after.split_once(')')?;
            *bind.modifier(name)? = Mod::Forbidden;
            rest = after.trim_start();
        }
        // "Shift+Ctrl" or "Ctrl+=": modifiers, then the key (which may itself
        // be "+" or a modifier).
        loop {
            match rest.split_once('+') {
                Some((name, after)) if !after.is_empty() && is_modifier(name) => {
                    *bind.modifier(name)? = Mod::Required;
                    rest = after;
                }
                _ => break,
            }
        }
        bind.key = parse_key(rest)?;
        Some(bind)
    }

    fn modifier(&mut self, name: &str) -> Option<&mut Mod> {
        match name.to_ascii_lowercase().as_str() {
            "shift" => Some(&mut self.shift),
            "ctrl" => Some(&mut self.ctrl),
            "alt" => Some(&mut self.alt),
            _ => None,
        }
    }
}

fn is_modifier(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(), "shift" | "ctrl" | "alt")
}

/// Several bindings as one line: "Shift+Ctrl, `".
pub fn display_binds(binds: &[KeyBind]) -> String {
    if binds.is_empty() {
        return "(none)".to_owned();
    }
    binds
        .iter()
        .map(KeyBind::display)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Read a line written by [`display_binds`]; unreadable parts are skipped.
pub fn parse_binds(text: &str) -> Vec<KeyBind> {
    text.split(", ")
        .filter(|t| !t.trim().is_empty() && t.trim() != "(none)")
        .filter_map(KeyBind::parse)
        .collect()
}

/// Names of the keys that can be bound.
const KEY_NAMES: &[(KeyCode, &str)] = &[
    (KeyCode::Up, "Up"),
    (KeyCode::Down, "Down"),
    (KeyCode::Left, "Left"),
    (KeyCode::Right, "Right"),
    (KeyCode::Space, "Space"),
    (KeyCode::Enter, "Enter"),
    (KeyCode::Tab, "Tab"),
    (KeyCode::Backspace, "Backspace"),
    (KeyCode::Escape, "Esc"),
    (KeyCode::Insert, "Insert"),
    (KeyCode::Delete, "Delete"),
    (KeyCode::Home, "Home"),
    (KeyCode::End, "End"),
    (KeyCode::PageUp, "PgUp"),
    (KeyCode::PageDown, "PgDn"),
    (KeyCode::PrintScreen, "Print Screen"),
    (KeyCode::Pause, "Pause"),
    (KeyCode::ScrollLock, "Scroll Lock"),
    (KeyCode::CapsLock, "Caps Lock"),
    (KeyCode::NumLock, "Num Lock"),
    (KeyCode::Menu, "Menu key"),
    (KeyCode::Apostrophe, "'"),
    (KeyCode::Comma, "Comma"),
    (KeyCode::Minus, "-"),
    (KeyCode::Period, "."),
    (KeyCode::Slash, "/"),
    (KeyCode::Semicolon, ";"),
    (KeyCode::Equal, "="),
    (KeyCode::LeftBracket, "["),
    (KeyCode::Backslash, "\\"),
    (KeyCode::RightBracket, "]"),
    (KeyCode::GraveAccent, "`"),
    (KeyCode::Key0, "0"),
    (KeyCode::Key1, "1"),
    (KeyCode::Key2, "2"),
    (KeyCode::Key3, "3"),
    (KeyCode::Key4, "4"),
    (KeyCode::Key5, "5"),
    (KeyCode::Key6, "6"),
    (KeyCode::Key7, "7"),
    (KeyCode::Key8, "8"),
    (KeyCode::Key9, "9"),
    (KeyCode::A, "A"),
    (KeyCode::B, "B"),
    (KeyCode::C, "C"),
    (KeyCode::D, "D"),
    (KeyCode::E, "E"),
    (KeyCode::F, "F"),
    (KeyCode::G, "G"),
    (KeyCode::H, "H"),
    (KeyCode::I, "I"),
    (KeyCode::J, "J"),
    (KeyCode::K, "K"),
    (KeyCode::L, "L"),
    (KeyCode::M, "M"),
    (KeyCode::N, "N"),
    (KeyCode::O, "O"),
    (KeyCode::P, "P"),
    (KeyCode::Q, "Q"),
    (KeyCode::R, "R"),
    (KeyCode::S, "S"),
    (KeyCode::T, "T"),
    (KeyCode::U, "U"),
    (KeyCode::V, "V"),
    (KeyCode::W, "W"),
    (KeyCode::X, "X"),
    (KeyCode::Y, "Y"),
    (KeyCode::Z, "Z"),
    (KeyCode::F1, "F1"),
    (KeyCode::F2, "F2"),
    (KeyCode::F3, "F3"),
    (KeyCode::F4, "F4"),
    (KeyCode::F5, "F5"),
    (KeyCode::F6, "F6"),
    (KeyCode::F7, "F7"),
    (KeyCode::F8, "F8"),
    (KeyCode::F9, "F9"),
    (KeyCode::F10, "F10"),
    (KeyCode::F11, "F11"),
    (KeyCode::F12, "F12"),
    (KeyCode::Kp0, "Numpad0"),
    (KeyCode::Kp1, "Numpad1"),
    (KeyCode::Kp2, "Numpad2"),
    (KeyCode::Kp3, "Numpad3"),
    (KeyCode::Kp4, "Numpad4"),
    (KeyCode::Kp5, "Numpad5"),
    (KeyCode::Kp6, "Numpad6"),
    (KeyCode::Kp7, "Numpad7"),
    (KeyCode::Kp8, "Numpad8"),
    (KeyCode::Kp9, "Numpad9"),
    (KeyCode::KpAdd, "Numpad+"),
    (KeyCode::KpSubtract, "Numpad-"),
    (KeyCode::KpMultiply, "Numpad*"),
    (KeyCode::KpDivide, "Numpad/"),
    (KeyCode::KpDecimal, "Numpad."),
    (KeyCode::KpEnter, "Numpad Enter"),
];

/// The key's name in Settings.
pub fn key_name(key: Key) -> String {
    match key {
        Key::Shift => "Shift".to_owned(),
        Key::Ctrl => "Ctrl".to_owned(),
        Key::Alt => "Alt".to_owned(),
        Key::Code(c) => KEY_NAMES
            .iter()
            .find(|(k, _)| *k == c)
            .map_or_else(|| format!("{c:?}"), |(_, n)| (*n).to_owned()),
    }
}

fn parse_key(name: &str) -> Option<Key> {
    match name.to_ascii_lowercase().as_str() {
        "shift" => return Some(Key::Shift),
        "ctrl" => return Some(Key::Ctrl),
        "alt" => return Some(Key::Alt),
        _ => {}
    }
    KEY_NAMES
        .iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(name))
        .map(|(k, _)| Key::Code(*k))
}

/// A key that can be bound, as the capture sees it (modifier keys become
/// "either side"); `None` for keys Settings can't name.
pub fn bindable(code: KeyCode) -> Option<Key> {
    match code {
        KeyCode::LeftShift | KeyCode::RightShift => Some(Key::Shift),
        KeyCode::LeftControl | KeyCode::RightControl => Some(Key::Ctrl),
        KeyCode::LeftAlt | KeyCode::RightAlt => Some(Key::Alt),
        c if KEY_NAMES.iter().any(|(k, _)| *k == c) => Some(Key::Code(c)),
        _ => None,
    }
}

fn key_types_character(c: KeyCode) -> bool {
    use KeyCode as K;
    matches!(
        c,
        K::Space
            | K::Apostrophe
            | K::Comma
            | K::Minus
            | K::Period
            | K::Slash
            | K::Semicolon
            | K::Equal
            | K::LeftBracket
            | K::Backslash
            | K::RightBracket
            | K::GraveAccent
            | K::Key0
            | K::Key1
            | K::Key2
            | K::Key3
            | K::Key4
            | K::Key5
            | K::Key6
            | K::Key7
            | K::Key8
            | K::Key9
            | K::A
            | K::B
            | K::C
            | K::D
            | K::E
            | K::F
            | K::G
            | K::H
            | K::I
            | K::J
            | K::K
            | K::L
            | K::M
            | K::N
            | K::O
            | K::P
            | K::Q
            | K::R
            | K::S
            | K::T
            | K::U
            | K::V
            | K::W
            | K::X
            | K::Y
            | K::Z
            | K::Kp0
            | K::Kp1
            | K::Kp2
            | K::Kp3
            | K::Kp4
            | K::Kp5
            | K::Kp6
            | K::Kp7
            | K::Kp8
            | K::Kp9
            | K::KpAdd
            | K::KpSubtract
            | K::KpMultiply
            | K::KpDivide
            | K::KpDecimal
    )
}

/// Gamepad buttons, named as in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    L1,
    R1,
    L2,
    R2,
    L3,
    R3,
    Select,
    Start,
    Mode,
}

impl PadButton {
    pub const ALL: [PadButton; 17] = [
        PadButton::South,
        PadButton::East,
        PadButton::West,
        PadButton::North,
        PadButton::DpadUp,
        PadButton::DpadDown,
        PadButton::DpadLeft,
        PadButton::DpadRight,
        PadButton::L1,
        PadButton::R1,
        PadButton::L2,
        PadButton::R2,
        PadButton::L3,
        PadButton::R3,
        PadButton::Select,
        PadButton::Start,
        PadButton::Mode,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PadButton::South => "south",
            PadButton::East => "east",
            PadButton::West => "west",
            PadButton::North => "north",
            PadButton::DpadUp => "dpad_up",
            PadButton::DpadDown => "dpad_down",
            PadButton::DpadLeft => "dpad_left",
            PadButton::DpadRight => "dpad_right",
            PadButton::L1 => "l1",
            PadButton::R1 => "r1",
            PadButton::L2 => "l2",
            PadButton::R2 => "r2",
            PadButton::L3 => "l3",
            PadButton::R3 => "r3",
            PadButton::Select => "select",
            PadButton::Start => "start",
            PadButton::Mode => "mode",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|b| b.name().eq_ignore_ascii_case(name.trim()))
    }
}

pub fn display_pad(buttons: &[PadButton]) -> String {
    if buttons.is_empty() {
        return "(none)".to_owned();
    }
    buttons
        .iter()
        .map(|b| b.name())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Names on ships.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Names {
    Off,
    Name,
    NameAndBounty,
}

impl Names {
    /// The tag under a ship: "Name(bounty)", or "Name(bounty:flags)" while
    /// it carries flags, as in Continuum.
    pub fn tag(self, name: &str, bounty: impl std::fmt::Display, flags: u16) -> Option<String> {
        match self {
            Names::Off => None,
            Names::Name => Some(name.to_owned()),
            Names::NameAndBounty if flags > 0 => Some(format!("{name}({bounty}:{flags})")),
            Names::NameAndBounty => Some(format!("{name}({bounty})")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Names::Off => "Off",
            Names::Name => "Name",
            Names::NameAndBounty => "Name & bounty",
        }
    }
}

/// A chat macro: a key and the line it sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Macro {
    pub bind: KeyBind,
    pub text: String,
}

/// Choices for the stepped settings (percent).
pub const ZOOMS: [u32; 10] = [50, 67, 75, 90, 100, 125, 150, 200, 250, 300];
pub const HUD_SIZES: [u32; 9] = [50, 75, 100, 125, 150, 175, 200, 250, 300];
pub const RADAR_SIZES: [u32; 7] = [50, 75, 100, 125, 150, 175, 200];
pub const RADAR_ZOOMS: [u32; 7] = [50, 75, 100, 150, 200, 300, 400];

/// A windowed resolution in drawable pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolution(pub u32, pub u32);

impl Resolution {
    pub const DEFAULT: Self = Self(1280, 720);
    const PRESETS: &[Self] = &[
        Self(960, 540),
        Self::DEFAULT,
        Self(1366, 768),
        Self(1600, 900),
        Self(1920, 1080),
        Self(2560, 1440),
        Self(3840, 2160),
    ];

    pub fn label(self) -> String {
        format!("{}x{}", self.0, self.1)
    }

    fn from_saved(value: &str) -> Option<Self> {
        let (w, h) = value.trim().split_once(['x', 'X'])?;
        let size = Self(w.trim().parse().ok()?, h.trim().parse().ok()?);
        Self::PRESETS.contains(&size).then_some(size)
    }

    /// This size, or the largest preset that fits a screen area of `w` x
    /// `h` drawable pixels (the smallest preset if none does).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn fit_within(self, w: u32, h: u32) -> Self {
        if self.0 <= w && self.1 <= h {
            return self;
        }
        Self::PRESETS
            .iter()
            .rev()
            .find(|r| r.0 <= w && r.1 <= h)
            .copied()
            .unwrap_or(Self::PRESETS[0])
    }

    pub fn step(self, up: bool) -> Self {
        let i = Self::PRESETS
            .iter()
            .position(|&size| size == self)
            .unwrap_or(1);
        let next = if up {
            (i + 1).min(Self::PRESETS.len() - 1)
        } else {
            i.saturating_sub(1)
        };
        Self::PRESETS[next]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    // Video
    pub resolution: Resolution,
    /// Percent; 100 = Auto (one screen pixel per game pixel).
    pub zoom: u32,
    pub fullscreen: bool,
    /// Video > Fullscreen windowed: a movable window filling the screen's
    /// work area (owner, 2026-11-29).
    pub fill_screen: bool,
    pub vsync: bool,
    /// Percent of the bomb camera shake (0 = none).
    pub screen_shake: u32,
    /// Percent of the glow bullets and bombs cast (0 = off, the classic
    /// look).
    pub lighting: u32,
    /// How bright the map is (percent, 100 = the original pictures; a
    /// little darker makes the light effects stand out).
    pub map_brightness: u32,
    /// How see-through the big radar (held Alt) is, percent (0 = solid).
    pub radar_fade: u32,
    // HUD
    pub hud_size: u32,
    pub radar_size: u32,
    pub radar_zoom: u32,
    pub names: Names,
    /// 0 = Auto (8 lines, more while the menus are open).
    pub chat_lines: u32,
    pub name_column: u32,
    pub frame_rate: bool,
    /// The F2 stat box's view, by its place in `statbox::View::ALL`
    /// (3: Team Sort).
    pub statbox_view: u32,
    /// Stat box lines (Continuum's PgUp/PgDn "Adjust stat box"; owner,
    /// 2026-12-03).
    pub statbox_lines: u32,
    /// Hide other players' chat macros (Continuum's I = Ignore macros).
    pub ignore_macros: bool,
    // Audio
    pub mute: bool,
    pub volume: u32,
    pub voice_volume: u32,
    // Keys, gamepad, macros (by `Action::index`)
    pub keys: Vec<Vec<KeyBind>>,
    pub pad: Vec<Vec<PadButton>>,
    pub macros: Vec<Macro>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            resolution: Resolution::DEFAULT,
            zoom: 100,
            fullscreen: false,
            fill_screen: false,
            vsync: false,
            screen_shake: 100,
            lighting: 50,
            map_brightness: 80,
            radar_fade: 0,
            hud_size: 100,
            radar_size: 100,
            radar_zoom: 100,
            names: Names::NameAndBounty,
            chat_lines: 0,
            name_column: 10,
            frame_rate: false,
            statbox_view: 3,
            statbox_lines: 20,
            ignore_macros: false,
            mute: false,
            volume: 60,
            voice_volume: 100,
            keys: Action::ALL.iter().map(|a| a.default_keys()).collect(),
            pad: Action::ALL.iter().map(|a| a.default_pad()).collect(),
            macros: Vec::new(),
        }
    }
}

/// The settings file, next to the program.
pub fn file_path() -> std::path::PathBuf {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    dir.join("settings.cfg")
}

/// The next or previous choice in a list of steps (stays at the ends).
pub fn step(list: &[u32], value: u32, up: bool) -> u32 {
    let i = list
        .iter()
        .position(|&v| v >= value)
        .unwrap_or(list.len() - 1);
    let i = if up {
        (i + 1).min(list.len() - 1)
    } else {
        i.saturating_sub(1)
    };
    list[i]
}

fn on_off(b: bool) -> &'static str {
    if b {
        "1"
    } else {
        "0"
    }
}

impl Options {
    pub fn binds(&self, a: Action) -> &[KeyBind] {
        &self.keys[a.index()]
    }

    pub fn pad_buttons(&self, a: Action) -> &[PadButton] {
        &self.pad[a.index()]
    }

    /// Load `settings.cfg`; missing file or values keep the defaults.
    pub fn load() -> Self {
        std::fs::read_to_string(file_path())
            .map(|t| Self::from_text(&t))
            .unwrap_or_default()
    }

    /// Write `settings.cfg`.
    pub fn save(&self) -> std::io::Result<()> {
        let text = self.to_text();
        crate::freeze_log::settings(&text);
        std::fs::write(file_path(), text)
    }

    pub fn to_text(&self) -> String {
        let mut t = String::from(
            "; Subspace Eternal settings, saved by the game (Options, Settings, Ctrl+S).\n",
        );
        let mut section = |name: &str, lines: Vec<(String, String)>| {
            t += &format!("\n[{name}]\n");
            for (k, v) in lines {
                t += &format!("{k}={v}\n");
            }
        };
        let s = |k: &str, v: String| (k.to_owned(), v);
        section(
            "Video",
            vec![
                s("Resolution", self.resolution.label()),
                s("Zoom", self.zoom.to_string()),
                s("Fullscreen", on_off(self.fullscreen).into()),
                s("FullscreenWindowed", on_off(self.fill_screen).into()),
                s("Vsync", on_off(self.vsync).into()),
                s("ScreenShake", self.screen_shake.to_string()),
                s("Lighting", self.lighting.to_string()),
                s("MapBrightness", self.map_brightness.to_string()),
                s("BigRadarFade", self.radar_fade.to_string()),
            ],
        );
        section(
            "HUD",
            vec![
                s("HudSize", self.hud_size.to_string()),
                s("RadarSize", self.radar_size.to_string()),
                s("RadarZoom", self.radar_zoom.to_string()),
                s(
                    "NamesOnShips",
                    match self.names {
                        Names::Off => "0",
                        Names::Name => "1",
                        Names::NameAndBounty => "2",
                    }
                    .into(),
                ),
                s("ChatLines", self.chat_lines.to_string()),
                s("NameColumn", self.name_column.to_string()),
                s("FrameRate", on_off(self.frame_rate).into()),
                s("StatBox", self.statbox_view.to_string()),
                s("StatBoxLines", self.statbox_lines.to_string()),
                s("IgnoreMacros", on_off(self.ignore_macros).into()),
            ],
        );
        section(
            "Audio",
            vec![
                s("Mute", on_off(self.mute).into()),
                s("Volume", self.volume.to_string()),
                s("VoiceVolume", self.voice_volume.to_string()),
            ],
        );
        section(
            "Keys",
            Action::ALL
                .iter()
                .map(|a| (a.id(), display_binds(self.binds(*a))))
                .collect(),
        );
        section(
            "Gamepad",
            Action::ALL
                .iter()
                .map(|a| (a.id(), display_pad(self.pad_buttons(*a))))
                .collect(),
        );
        let mut macros = Vec::new();
        for (i, m) in self.macros.iter().enumerate() {
            macros.push((format!("Key{}", i + 1), m.bind.display()));
            macros.push((format!("Text{}", i + 1), m.text.clone()));
        }
        section("Macros", macros);
        t
    }

    pub fn from_text(text: &str) -> Self {
        // Section -> (name -> value), names case-insensitive. Only the
        // first '=' splits, so values may hold '=' and ';'.
        let mut values: Vec<(String, String, String)> = Vec::new();
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                values.push((
                    section.clone(),
                    k.trim().to_ascii_lowercase(),
                    v.trim_start().to_owned(),
                ));
            }
        }
        let get = |sec: &str, key: &str| {
            values
                .iter()
                .rev()
                .find(|(s, k, _)| s == sec && k == &key.to_ascii_lowercase())
                .map(|(_, _, v)| v.as_str())
        };
        let num = |sec: &str, key: &str, list: Option<&[u32]>, min: u32, max: u32, d: u32| {
            get(sec, key)
                .and_then(|v| v.trim().parse::<u32>().ok())
                .filter(|v| (min..=max).contains(v))
                .filter(|v| list.is_none_or(|l| l.contains(v)))
                .unwrap_or(d)
        };
        let flag = |sec: &str, key: &str, d: bool| {
            get(sec, key).map_or(d, |v| matches!(v.trim(), "1" | "yes" | "on" | "true"))
        };
        let d = Options::default();
        let mut o = Options {
            resolution: get("video", "Resolution")
                .and_then(Resolution::from_saved)
                .unwrap_or(d.resolution),
            zoom: num("video", "Zoom", Some(&ZOOMS), 0, 1000, d.zoom),
            fullscreen: flag("video", "Fullscreen", d.fullscreen),
            fill_screen: flag("video", "FullscreenWindowed", d.fill_screen),
            vsync: flag("video", "Vsync", d.vsync),
            screen_shake: num("video", "ScreenShake", None, 0, 100, d.screen_shake),
            lighting: num("video", "Lighting", None, 0, 100, d.lighting),
            map_brightness: num("video", "MapBrightness", None, 40, 100, d.map_brightness),
            radar_fade: num("video", "BigRadarFade", None, 0, 90, d.radar_fade),
            hud_size: num("hud", "HudSize", Some(&HUD_SIZES), 0, 1000, d.hud_size),
            radar_size: num(
                "hud",
                "RadarSize",
                Some(&RADAR_SIZES),
                0,
                1000,
                d.radar_size,
            ),
            radar_zoom: num(
                "hud",
                "RadarZoom",
                Some(&RADAR_ZOOMS),
                0,
                1000,
                d.radar_zoom,
            ),
            names: match num("hud", "NamesOnShips", None, 0, 2, 2) {
                0 => Names::Off,
                1 => Names::Name,
                _ => Names::NameAndBounty,
            },
            chat_lines: num("hud", "ChatLines", None, 0, 40, d.chat_lines),
            name_column: num("hud", "NameColumn", None, 4, 24, d.name_column),
            frame_rate: flag("hud", "FrameRate", d.frame_rate),
            statbox_view: num("hud", "StatBox", None, 0, 6, d.statbox_view),
            statbox_lines: num("hud", "StatBoxLines", None, 1, 40, d.statbox_lines),
            ignore_macros: flag("hud", "IgnoreMacros", d.ignore_macros),
            mute: flag("audio", "Mute", d.mute),
            volume: num("audio", "Volume", None, 0, 100, d.volume),
            voice_volume: num("audio", "VoiceVolume", None, 0, 100, d.voice_volume),
            ..d
        };
        for a in Action::ALL {
            if let Some(v) = get("keys", &a.id()) {
                o.keys[a.index()] = parse_binds(v);
            }
            if let Some(v) = get("gamepad", &a.id()) {
                o.pad[a.index()] = v.split(',').filter_map(PadButton::parse).collect();
            }
        }
        for i in 1.. {
            let (Some(k), Some(t)) = (
                get("macros", &format!("Key{i}")),
                get("macros", &format!("Text{i}")),
            ) else {
                break;
            };
            if let Some(bind) = KeyBind::parse(k) {
                o.macros.push(Macro {
                    bind,
                    text: t.to_owned(),
                });
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_tags_as_in_continuum() {
        assert_eq!(
            Names::NameAndBounty.tag("You", 76, 0),
            Some("You(76)".into())
        );
        // Carrying flags: bounty, a colon, the number of flags.
        assert_eq!(
            Names::NameAndBounty.tag("masterofpuppetz", 76, 1),
            Some("masterofpuppetz(76:1)".into())
        );
        assert_eq!(Names::Name.tag("You", 76, 3), Some("You".into()));
        assert_eq!(Names::Off.tag("You", 76, 3), None);
    }

    #[test]
    fn default_keys_read_as_in_the_mockup() {
        let o = Options::default();
        let shown = |a: Action| display_binds(o.binds(a));
        assert_eq!(shown(Action::Forward), "Up");
        assert_eq!(shown(Action::Afterburner), "Shift");
        assert_eq!(shown(Action::Gun), "(no Shift) Ctrl");
        assert_eq!(shown(Action::Bomb), "(no Shift) Tab");
        assert_eq!(shown(Action::Mine), "Shift+Tab");
        assert_eq!(shown(Action::Repel), "Shift+Ctrl, `");
        assert_eq!(shown(Action::Burst), "Shift+Delete");
        assert_eq!(shown(Action::Portal), "Shift+Insert");
        assert_eq!(shown(Action::Warp), "(no Shift) Insert");
        assert_eq!(shown(Action::Stealth), "(no Shift) Home");
        assert_eq!(shown(Action::StatboxUp), "PgUp");
        assert_eq!(shown(Action::BigRadar), "Alt");
        assert_eq!(shown(Action::ZoomIn), "Ctrl+=, Ctrl+Numpad+");
        assert_eq!(shown(Action::ZoomOut), "Ctrl+-, Ctrl+Numpad-");
        assert_eq!(shown(Action::Attach), "(no Shift) F7");
        assert_eq!(shown(Action::DetachTurrets), "Ctrl+F7");
        assert_eq!(shown(Action::Screenshot), "Print Screen");
        assert_eq!(display_pad(o.pad_buttons(Action::Forward)), "dpad_up, r2");
        assert_eq!(display_pad(o.pad_buttons(Action::Afterburner)), "l1, r1");
        assert_eq!(display_pad(o.pad_buttons(Action::Repel)), "(none)");
        // Every action has a label and a unique file name.
        let mut ids: Vec<String> = Action::ALL.iter().map(|a| a.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 35);
        assert_eq!(Action::StatboxUp.id(), "StatboxUp");
    }

    #[test]
    fn binds_read_back_what_they_show() {
        for a in Action::ALL {
            for b in a.default_keys() {
                assert_eq!(KeyBind::parse(&b.display()), Some(b), "{}", b.display());
            }
        }
        let b = KeyBind::parse("(no Shift) Shift+Ctrl+Alt+Numpad+").unwrap();
        assert_eq!(b.key, Key::Code(KeyCode::KpAdd));
        assert_eq!((b.ctrl, b.alt), (Mod::Required, Mod::Required));
        assert_eq!(KeyBind::parse("nonsense"), None);
        assert_eq!(parse_binds("Up, nonsense, Ctrl+Comma").len(), 2);
    }

    struct Held(Vec<Key>, Vec<Key>);
    impl KeyState for Held {
        fn down(&self, key: Key) -> bool {
            self.0.contains(&key)
        }
        fn pressed(&self, key: Key) -> bool {
            self.1.contains(&key)
        }
    }

    #[test]
    fn modifiers_choose_between_actions_as_in_continuum() {
        let o = Options::default();
        let tab = Key::Code(KeyCode::Tab);
        let held_by = |a: Action, s: &Held| o.binds(a).iter().any(|b| b.held(s));
        let s = Held(vec![tab], vec![]);
        assert!(held_by(Action::Bomb, &s) && !held_by(Action::Mine, &s));
        let s = Held(vec![tab, Key::Shift], vec![]);
        assert!(!held_by(Action::Bomb, &s) && held_by(Action::Mine, &s));
        // Shift held, then Ctrl pressed: repel (and not guns).
        let s = Held(vec![Key::Shift, Key::Ctrl], vec![Key::Ctrl]);
        assert!(o.binds(Action::Repel)[0].pressed(&s));
        assert!(!held_by(Action::Gun, &s));
        // Ctrl held, then Shift pressed: repel too.
        let s = Held(vec![Key::Shift, Key::Ctrl], vec![Key::Shift]);
        assert!(o.binds(Action::Repel)[0].pressed(&s));
        // Both held from before: no new repel.
        let s = Held(vec![Key::Shift, Key::Ctrl], vec![]);
        assert!(!o.binds(Action::Repel)[0].pressed(&s));
    }

    #[test]
    fn a_resolution_too_big_for_the_screen_shrinks_to_the_largest_that_fits() {
        // The screen's work area (above the taskbar), minus the window's
        // frame: a 1080p monitor fits 1600x900 windows, not 1920x1080.
        assert_eq!(
            Resolution(1920, 1080).fit_within(1904, 1001),
            Resolution(1600, 900)
        );
        assert_eq!(
            Resolution(1280, 720).fit_within(1904, 1001),
            Resolution(1280, 720)
        );
        assert_eq!(
            Resolution(3840, 2160).fit_within(2544, 1381),
            Resolution(1920, 1080)
        );
        // Nothing fits: the smallest preset.
        assert_eq!(
            Resolution(1280, 720).fit_within(800, 500),
            Resolution(960, 540)
        );
    }

    #[test]
    fn settings_file_round_trip_and_bad_values() {
        let mut o = Options {
            resolution: Resolution(1920, 1080),
            zoom: 150,
            fullscreen: true,
            fill_screen: true,
            hud_size: 200,
            names: Names::Name,
            chat_lines: 12,
            volume: 35,
            screen_shake: 35,
            lighting: 80,
            map_brightness: 65,
            radar_fade: 40,
            ..Default::default()
        };
        o.keys[Action::Thor.index()] = vec![KeyBind::parse("Ctrl+=").unwrap()];
        o.pad[Action::Repel.index()] = vec![PadButton::L3];
        o.macros.push(Macro {
            bind: KeyBind::parse("F9").unwrap(),
            text: ";1;Hello = world; ok".to_owned(),
        });
        o.macros.push(Macro {
            bind: KeyBind::parse("Ctrl+=").unwrap(),
            text: "'team".to_owned(),
        });
        let text = o.to_text();
        assert_eq!(Options::from_text(&text), o);
        // Missing or nonsense values keep their defaults; junk is ignored.
        let d = Options::default();
        let o = Options::from_text(
            "[Video]\nZoom=123\n[HUD]\nHudSize=abc\nRubbish\n[Keys]\nThor=???\n",
        );
        assert_eq!(o.zoom, d.zoom);
        assert_eq!(o.hud_size, d.hud_size);
        assert!(o.binds(Action::Thor).is_empty()); // cleared on purpose
        assert_eq!(Options::from_text(""), d);
    }

    #[test]
    fn steps_stay_in_range() {
        assert_eq!(step(&ZOOMS, 100, true), 125);
        assert_eq!(step(&ZOOMS, 100, false), 90);
        assert_eq!(step(&ZOOMS, 300, true), 300);
        assert_eq!(step(&ZOOMS, 50, false), 50);
        assert_eq!(step(&ZOOMS, 110, true), 150); // between steps
    }

    #[test]
    fn character_keys() {
        assert!(KeyBind::parse("A").unwrap().types_character());
        assert!(!KeyBind::parse("Ctrl+A").unwrap().types_character());
        assert!(!KeyBind::parse("F9").unwrap().types_character());
    }
}
