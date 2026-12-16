//! Game modes: rule sets a zone crate switches on, on top of the arena's
//! own settings (owner, 2026-12-02: modes are files of rules and values;
//! a Game Mode Editor will change them later).
//!
//! A mode runs outside `sim`, on the world's events and tick count, and is
//! deterministic too. The first one is the Trench Wars turf rounds
//! ([`turf`]).

pub mod baseduel;
pub mod bdscan;
pub mod compat;
pub mod duel;
pub mod pack;
pub mod runner;
pub mod stats;
pub mod turf;

pub use runner::Runner;
pub use turf::{Out, TurfRules};

/// What kind of rules a mode file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModeKind {
    /// No extra rules.
    None,
    /// The standard VIE flag game (`FlagMode` 0): carry every flag to win.
    /// The arena's `[Flag]` settings run it; no rules of its own.
    Carry,
    /// Warzone (`FlagMode` 1): dropped flags stay your team's; own every
    /// flag to win. Run by `[Flag]`; no rules of its own.
    Warzone,
    /// VIE turf (`FlagMode` 2): static turf flags and `[Periodic]` points.
    /// Run by the settings; no rules of its own.
    TurfFlags,
    /// Turf flag rounds: claim the flag room, hold it to win.
    Turf(TurfRules),
    /// Base Duel, built from one map's regions (`baseduel`).
    BaseDuel(baseduel::BaseDuelRules),
}

impl ModeKind {
    /// Presentation events that the rules can drive for the scanned arena.
    pub fn graphic_slots(&self) -> Vec<baseduel::GraphicSlot> {
        use baseduel::GraphicSlot::*;
        let mut slots = match self {
            Self::BaseDuel(_) => return baseduel::graphic_slots(),
            Self::Turf(rules) => {
                let mut slots = vec![RoundStarted, RoundResult, FlagClaimed];
                if rules.countdown > 0
                    && rules.countdown < rules.announce.saturating_add(rules.round_delay)
                {
                    slots.insert(0, NextRoundCountdown);
                }
                if rules.hold > 0 {
                    slots.insert(0, FlagHoldTimer);
                }
                slots
            }
            Self::Carry | Self::Warzone => vec![FlagGameWon, FlagTaken, FlagsDropped],
            Self::TurfFlags => vec![FlagClaimed],
            Self::None => Vec::new(),
        };
        slots.push(ShipDestroyed);
        slots
    }

    /// The type line the Game mode editor shows.
    pub fn label(&self) -> &'static str {
        match self {
            ModeKind::None => "Free play (no rules of its own)",
            ModeKind::Carry => "Carry all flags (FlagMode 0)",
            ModeKind::Warzone => "Own all flags (FlagMode 1)",
            ModeKind::TurfFlags => "Turf flags (FlagMode 2)",
            ModeKind::Turf(_) => "Turf rounds (FlagMode 2)",
            ModeKind::BaseDuel(_) => "Base Duel (built from a map)",
        }
    }
}

/// Structured arena events that can drive a graphic without a mode-specific
/// countdown or announcement handler.
pub fn graphic_slot_for_event(event: &sim::world::Event) -> Option<baseduel::GraphicSlot> {
    use baseduel::GraphicSlot;
    use sim::world::Event;
    Some(match event {
        Event::FlagGameWon { .. } => GraphicSlot::FlagGameWon,
        Event::FlagsDropped { .. } => GraphicSlot::FlagsDropped,
        Event::FlagTaken { .. } => GraphicSlot::FlagTaken,
        Event::FlagClaimed { .. } => GraphicSlot::FlagClaimed,
        Event::Killed { .. } => GraphicSlot::ShipDestroyed,
        _ => return None,
    })
}

/// Whether a raw line is the `[Details]` heading.
fn is_details(line: &str) -> bool {
    line.trim_start_matches('\u{feff}')
        .trim()
        .eq_ignore_ascii_case("[details]")
}

/// `text` with its `name =` line (before `[Details]`) set to `name`, or a
/// `name =` line added at the top. Every other line stays.
pub fn set_name(text: &str, name: &str) -> String {
    let mut out = Vec::new();
    let mut done = false;
    for line in text.lines() {
        if !done && is_details(line) {
            done = true;
        }
        let key = line
            .split_once('=')
            .map(|(k, _)| k.trim().to_ascii_lowercase());
        if !done && !line.trim_start().starts_with(';') && key.as_deref() == Some("name") {
            out.push(format!("name = {name}"));
            done = true;
            continue;
        }
        out.push(line.to_owned());
    }
    let mut s = out.join("\n");
    if !text.lines().any(|l| {
        l.split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("name"))
    }) {
        s = format!("name = {name}\n{s}");
    }
    if text.ends_with('\n') || text.is_empty() {
        s.push('\n');
    }
    s
}

/// `text` with everything after `[Details]` replaced by `lines` (a
/// `[Details]` section is added when missing).
pub fn set_details(text: &str, lines: &[String]) -> String {
    let mut out = String::new();
    let mut found = false;
    for line in text.lines() {
        out.push_str(line);
        out.push('\n');
        if is_details(line) {
            found = true;
            break;
        }
    }
    if !found {
        out.push_str("\n[Details]\n");
    }
    for l in lines {
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// A game mode file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mode {
    pub name: String,
    pub kind: ModeKind,
    /// The `[Details]` text shown by the in-zone "Game mode details".
    pub details: Vec<String>,
    /// The picture pack (library name) whose screen pictures the rules
    /// switch on and off (`graphics = NAME`).
    pub graphics: Option<String>,
}

impl Mode {
    /// The free-play mode (no file needed).
    pub fn none() -> Mode {
        Mode {
            name: "Free play".into(),
            kind: ModeKind::None,
            details: Vec::new(),
            graphics: None,
        }
    }

    /// The lines "Game mode details" shows.
    pub fn details(&self) -> Vec<String> {
        self.details.clone()
    }

    /// Whether the mode turns the flag game off whatever the settings say,
    /// and warping to a random spot (Warp key, Warp prize): Base Duel
    /// (owner, 2026-12-10).
    pub fn no_flags_no_warp(&self) -> bool {
        matches!(self.kind, ModeKind::BaseDuel(_))
    }

    /// Whether the mode needs static flags on the map.
    pub fn needs_flags(&self) -> bool {
        matches!(self.kind, ModeKind::Turf(_))
    }
}

/// Read a mode file. Lines are `key = value`; `;` starts a comment; times
/// are seconds; text after `[Details]` is the details. Errors name the
/// line ("line 4: ...").
pub fn parse(text: &str) -> Result<Mode, String> {
    let mut name = None;
    let mut kind = None;
    let mut turf = TurfRules::default();
    let mut details = Vec::new();
    let mut graphics = None;
    let mut in_details = false;
    // Base Duel: the map and its bases.
    let mut bd_map = None;
    let mut bd_size = None;
    let mut bd_check = None;
    let mut bd_map_folder = None;
    let mut bd_settings_folder = None;
    let mut bd_settings = None;
    let mut bases = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim_start_matches('\u{feff}').trim();
        let err = |m: &str| format!("line {}: {m}", n + 1);
        if in_details {
            if !line.is_empty() {
                details.push(line.to_owned());
            }
            continue;
        }
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.eq_ignore_ascii_case("[details]") {
            in_details = true;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(err("expected key = value"));
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        let secs = || -> Result<u32, String> {
            value
                .parse::<u32>()
                .map_err(|_| err(&format!("{key} must be a whole number of seconds")))
        };
        match key.as_str() {
            "name" => name = Some(value.to_owned()),
            "graphics" => graphics = (!value.is_empty()).then(|| value.to_ascii_lowercase()),
            "kind" => {
                kind = Some(match value.to_ascii_lowercase().as_str() {
                    "none" => "none",
                    "carry" => "carry",
                    "warzone" => "warzone",
                    "turf flags" => "turf flags",
                    "turf" => "turf",
                    "base duel" => "base duel",
                    _ => {
                        return Err(err(
                            "kind must be none, carry, warzone, turf flags, turf or base duel",
                        ))
                    }
                })
            }
            "map" => bd_map = Some(value.to_owned()),
            "map folder" => bd_map_folder = Some(value.to_owned()),
            "settings folder" => bd_settings_folder = Some(value.to_owned()),
            "settings" => bd_settings = Some(value.to_owned()),
            "map size" => {
                bd_size = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| err("map size must be a whole number"))?,
                )
            }
            "map check" => {
                bd_check = Some(
                    u32::from_str_radix(value, 16)
                        .map_err(|_| err("map check must be 8 hex digits"))?,
                )
            }
            k if k.starts_with("base ") => {
                bases.push(baseduel::parse_base(k, value).map_err(|e| err(&e))?)
            }
            "claim delay" => turf.claim_delay = secs()?,
            "hold time" => turf.hold = secs()?.max(1),
            "announce delay" => turf.announce = secs()?,
            "round delay" => turf.round_delay = secs()?,
            "countdown" => turf.countdown = secs()?,
            "warp before start" => turf.warp_before_start = secs()?,
            "warn at" => {
                turf.warn_at = value
                    .split_whitespace()
                    .map(|w| w.parse::<u32>().map_err(|_| err("warn at: whole numbers")))
                    .collect::<Result<_, _>>()?
            }
            k if k.starts_with("first warp ") || k.starts_with("start warp ") => {
                let (which, freq) = k.split_at(11);
                let freq: u16 = freq.trim().parse().map_err(|_| {
                    err(&format!("{which}needs a frequency, as \"{which}0 = x y\""))
                })?;
                let xy: Vec<i64> = value
                    .split_whitespace()
                    .map(|w| w.parse::<i64>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| err("expected two tile numbers, x y"))?;
                let [x, y] = xy[..] else {
                    return Err(err("expected two tile numbers, x y"));
                };
                if !(0..1024).contains(&x) || !(0..1024).contains(&y) {
                    return Err(err("tiles go from 0 to 1023"));
                }
                let list = if which.starts_with("first") {
                    &mut turf.first_warp
                } else {
                    &mut turf.start_warp
                };
                list.retain(|s| s.0 != freq);
                list.push((freq, x, y));
            }
            _ => return Err(err(&format!("unknown setting \"{key}\""))),
        }
    }
    let kind = match kind {
        Some("turf") => ModeKind::Turf(turf),
        Some("carry") => ModeKind::Carry,
        Some("warzone") => ModeKind::Warzone,
        Some("turf flags") => ModeKind::TurfFlags,
        Some("base duel") => ModeKind::BaseDuel(baseduel::BaseDuelRules {
            map: bd_map
                .ok_or("missing \"map = ...\" (the map this Base Duel mode was built for)")?,
            map_size: bd_size.ok_or("missing \"map size = ...\"")?,
            map_check: bd_check.ok_or("missing \"map check = ...\"")?,
            bases,
            map_folder: bd_map_folder,
            settings_folder: bd_settings_folder,
            settings_file: bd_settings,
        }),
        Some(_) => ModeKind::None,
        None => return Err("missing \"kind = ...\"".into()),
    };
    Ok(Mode {
        name: name.unwrap_or_else(|| "Unnamed mode".into()),
        kind,
        details,
        graphics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRENCH: &str = include_str!("../../../assets/modes/trench-turf.mode");
    const NONE: &str = include_str!("../../../assets/modes/none.mode");

    #[test]
    fn mode_file_parses_and_reports_bad_lines() {
        let m = parse(TRENCH).unwrap();
        assert_eq!(m.name, "Trench Wars turf");
        assert_eq!(
            m.kind,
            ModeKind::Turf(TurfRules {
                first_warp: vec![(0, 285, 482), (1, 738, 482)],
                start_warp: vec![(0, 486, 256), (1, 538, 256)],
                ..TurfRules::default()
            }),
            "file = defaults, plus the Trench Wars warp spots"
        );
        assert!(m.details().iter().any(|l| l.contains("90 seconds")));
        assert_eq!(m.graphics.as_deref(), Some("trench"));
        assert_eq!(parse("kind = none\n").unwrap().graphics, None);
        assert!(m.needs_flags());
        assert_eq!(
            parse("kind = turf\nhold time = soon\n"),
            Err("line 2: hold time must be a whole number of seconds".into())
        );
        assert_eq!(
            parse("kind = turf\nspeed = 5\n"),
            Err("line 2: unknown setting \"speed\"".into())
        );
        assert!(parse("name = x\n").is_err(), "kind is required");
        let m = parse("kind = turf\nwarn at = 20 5\n").unwrap();
        let ModeKind::Turf(r) = m.kind else { panic!() };
        assert_eq!(r.warn_at, [20, 5]);
    }

    #[test]
    fn new_kinds_parse() {
        assert_eq!(parse("kind = carry\n").unwrap().kind, ModeKind::Carry);
        assert_eq!(parse("kind = Warzone\n").unwrap().kind, ModeKind::Warzone);
        assert_eq!(
            parse("kind = turf flags\n").unwrap().kind,
            ModeKind::TurfFlags
        );
        assert_eq!(
            parse("kind = racing\n"),
            Err("line 1: kind must be none, carry, warzone, turf flags, turf or base duel".into())
        );
        assert!(
            !parse("kind = turf flags\n").unwrap().needs_flags(),
            "only turf rounds need flag tiles"
        );
        assert_eq!(ModeKind::Carry.label(), "Carry all flags (FlagMode 0)");
        assert_eq!(ModeKind::Warzone.label(), "Own all flags (FlagMode 1)");
        assert_eq!(ModeKind::TurfFlags.label(), "Turf flags (FlagMode 2)");
        assert_eq!(ModeKind::None.label(), "Free play (no rules of its own)");
    }

    #[test]
    fn set_name_and_details_keep_the_rest() {
        let t = "; my comment\nname = Old\nkind = turf\nhold time = 60\n\n[Details]\nOld text.\n";
        let r = set_details(
            &set_name(t, "VIE turf"),
            &["Line one.".into(), "Line two.".into()],
        );
        assert_eq!(
            r,
            "; my comment\nname = VIE turf\nkind = turf\nhold time = 60\n\n[Details]\nLine one.\nLine two.\n"
        );
        assert_eq!(set_name("kind = none\n", "X"), "name = X\nkind = none\n");
        assert_eq!(
            set_details("kind = none\n", &["A.".into()]),
            "kind = none\n\n[Details]\nA.\n"
        );
    }

    #[test]
    fn none_mode_parses() {
        let m = parse(NONE).unwrap();
        assert_eq!(m.kind, ModeKind::None);
        assert!(!m.needs_flags());
        assert!(!m.details().is_empty());
    }
}
