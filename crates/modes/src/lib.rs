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
pub mod king;
pub mod matchmaking;
pub mod pack;
pub mod rating;
pub mod runner;
pub mod stats;
pub mod turf;
pub mod versus;
pub mod versus_hall;
pub mod versus_rules;
pub mod versus_spots;
pub mod versus_stats;
pub mod wasp;
mod wire;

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
    /// Killer Wasp, built from one map's regions (`wasp`).
    KillerWasp(wasp::rules::WaspRules),
    /// King of the Hill: crowns, on the arena's `[King]` settings
    /// ([`king`]).
    King,
    /// Two teams with a few lives each, and substitutes (`versus`).
    TeamVersus(versus::VersusRules),
}

/// The map a mode was built for, and the settings file saved with it (Base
/// Duel, Killer Wasp).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    pub map: String,
    pub map_size: u64,
    pub map_check: u32,
    pub map_folder: Option<String>,
    pub settings_folder: Option<String>,
    pub settings_file: Option<String>,
}

impl Built {
    pub fn fits_map(&self, file: &str, bytes: &[u8]) -> bool {
        file.eq_ignore_ascii_case(&self.map)
            && bytes.len() as u64 == self.map_size
            && baseduel::crc32(bytes) == self.map_check
    }
}

impl ModeKind {
    /// `None`: this mode goes with any map.
    pub fn built_for(&self) -> Option<Built> {
        macro_rules! of {
            ($r:expr) => {
                Some(Built {
                    map: $r.map.clone(),
                    map_size: $r.map_size,
                    map_check: $r.map_check,
                    map_folder: $r.map_folder.clone(),
                    settings_folder: $r.settings_folder.clone(),
                    settings_file: $r.settings_file.clone(),
                })
            };
        }
        match self {
            Self::BaseDuel(r) => of!(r),
            Self::KillerWasp(r) => of!(r),
            Self::TeamVersus(r) if !r.map.is_empty() => of!(r),
            _ => None,
        }
    }

    /// Presentation events that the rules can drive for the scanned arena.
    pub fn graphic_slots(&self) -> Vec<baseduel::GraphicSlot> {
        use baseduel::GraphicSlot::*;
        let mut slots = match self {
            Self::BaseDuel(_) => return baseduel::graphic_slots(),
            Self::KillerWasp(_) => vec![
                MatchStartCountdown,
                NextRoundCountdown,
                RoundStarted,
                RoundResult,
                MatchVictory,
            ],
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
            Self::TeamVersus(_) => vec![NextRoundCountdown, RoundStarted, MatchVictory],
            Self::None | Self::King => Vec::new(),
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
            ModeKind::KillerWasp(_) => "Killer Wasp (built from a map)",
            ModeKind::King => "King of the Hill (crowns)",
            ModeKind::TeamVersus(_) => "Team versus (lives and substitutes)",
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

/// `text` with the `graphic` lines for `map` (None: the unkeyed set)
/// replaced by `set`, written before `[Details]`; other lines stay.
pub fn set_extended(
    text: &str,
    map: Option<&str>,
    set: &[(baseduel::GraphicSlot, String)],
) -> String {
    let mut head = Vec::new();
    let mut tail = Vec::new();
    let mut in_details = false;
    for line in text.lines() {
        if !in_details && is_details(line) {
            in_details = true;
        }
        if in_details {
            tail.push(line.to_owned());
            continue;
        }
        let ours = graphic_key(line).is_some_and(|(_, m)| match (m, map) {
            (None, None) => true,
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        });
        if !ours {
            head.push(line.to_owned());
        }
    }
    while head.last().is_some_and(|l| l.trim().is_empty()) {
        head.pop();
    }
    if set.is_empty() {
        // Remembers that this set was saved empty.
        head.push(match map {
            Some(m) => format!("graphic {NONE} on {m} = {NONE}"),
            None => format!("graphic {NONE} = {NONE}"),
        });
    }
    for (slot, picture) in set {
        head.push(match map {
            Some(m) => format!("graphic {} on {m} = {picture}", slot.id()),
            None => format!("graphic {} = {picture}", slot.id()),
        });
    }
    let mut out = head.join("\n");
    out.push('\n');
    if !tail.is_empty() {
        out.push('\n');
        out.push_str(&tail.join("\n"));
        out.push('\n');
    }
    out
}

/// An arena pack's own graphics list (`graphics.txt`, owner 2026-12-16):
/// one `graphic <slot> = <picture>` line each, or `graphic none = none`
/// for a set saved empty.
pub fn graphics_list_text(set: &[(baseduel::GraphicSlot, String)]) -> String {
    let mut t = set_extended("", None, set);
    if !t.ends_with('\n') {
        t.push('\n');
    }
    t
}

/// The graphics in a pack's `graphics.txt`; the `none` line and events
/// this game doesn't know are skipped.
pub fn parse_graphics_list(text: &str) -> Vec<(baseduel::GraphicSlot, String)> {
    text.lines()
        .filter_map(|line| {
            let (slot, map) = graphic_key(line)?;
            if map.is_some() {
                return None;
            }
            let slot = baseduel::GraphicSlot::from_id(&slot)?;
            let (_, picture) = line.split_once('=')?;
            Some((slot, picture.trim().to_owned()))
        })
        .collect()
}

/// The slot of the line that records a set saved with no graphics.
const NONE: &str = "none";

/// A `graphic <slot>[ on <map>] = ...` line's slot text and map.
fn graphic_key(line: &str) -> Option<(String, Option<String>)> {
    let t = line.trim();
    if t.starts_with(';') {
        return None;
    }
    let (key, _) = t.split_once('=')?;
    let rest = key.trim().strip_prefix("graphic ")?;
    Some(match rest.split_once(" on ") {
        Some((slot, map)) => (slot.trim().to_owned(), Some(map.trim().to_owned())),
        None => (rest.trim().to_owned(), None),
    })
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
    /// Extended graphics assigned in the Arena Extended graphics editor
    /// (`graphic <slot> [on <maps folder>/<map>] = <folder>/<file>`).
    pub extended: Vec<ExtendedGraphic>,
}

/// One extended graphic: which event, which map (None: a Base Duel mode's
/// own map, or every map), which picture (relative to `extended
/// graphics\`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtendedGraphic {
    pub slot: baseduel::GraphicSlot,
    pub map: Option<String>,
    pub picture: String,
}

impl Mode {
    /// The free-play mode (no file needed).
    pub fn none() -> Mode {
        Mode {
            name: "Free play".into(),
            kind: ModeKind::None,
            details: Vec::new(),
            graphics: None,
            extended: Vec::new(),
        }
    }

    /// The graphics for an arena on map `map_key` (`bd/bdeg.lvl`): a Base
    /// Duel mode's own set, or the set saved for that map.
    pub fn graphics_for(&self, map_key: &str) -> Vec<(baseduel::GraphicSlot, String)> {
        let base_duel = matches!(self.kind, ModeKind::BaseDuel(_));
        self.extended
            .iter()
            .filter(|g| match &g.map {
                None => base_duel,
                Some(m) => !base_duel && m.eq_ignore_ascii_case(map_key),
            })
            .map(|g| (g.slot, g.picture.clone()))
            .collect()
    }

    /// The lines "Game mode details" shows.
    pub fn details(&self) -> Vec<String> {
        self.details.clone()
    }

    /// Whether the mode turns off warping to a random spot (Warp key, Warp
    /// prize): Base Duel (owner, 2026-12-10), and Killer Wasp.
    pub fn no_warp(&self) -> bool {
        matches!(self.kind, ModeKind::BaseDuel(_) | ModeKind::KillerWasp(_))
    }

    /// Whether the mode has no flags whatever the settings say.
    pub fn no_flags(&self) -> bool {
        matches!(
            self.kind,
            ModeKind::BaseDuel(_)
                | ModeKind::KillerWasp(_)
                | ModeKind::King
                | ModeKind::TeamVersus(_)
        )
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
    let mut versus = versus::VersusRules::default();
    let mut details = Vec::new();
    let mut graphics = None;
    let mut in_details = false;
    // Base Duel: the map and its bases.
    let mut bd_map = None;
    let mut bd_size = None;
    let mut bd_check = None;
    let mut extended = Vec::new();
    let mut bd_map_folder = None;
    let mut bd_settings_folder = None;
    let mut bd_settings = None;
    let mut bases = Vec::new();
    // Killer Wasp: its numbers, and the first line that has one.
    let mut wasp = wasp::rules::WaspRules::default();
    let mut wasp_line = None;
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
        if let Some((slot, map)) = graphic_key(line) {
            if slot.eq_ignore_ascii_case(NONE) {
                continue;
            }
            let slot = baseduel::GraphicSlot::from_id(&slot)
                .ok_or_else(|| err(&format!("unknown graphics event \"{slot}\"")))?;
            extended.push(ExtendedGraphic {
                slot,
                map,
                picture: value.to_owned(),
            });
            continue;
        }
        if kind == Some("team versus") {
            if let Some(r) = versus.set(&key, value) {
                r.map_err(|e| err(&e))?;
                continue;
            }
        }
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
                    "killer wasp" => "killer wasp",
                    "king" => "king",
                    "team versus" => "team versus",
                    _ => return Err(err(
                        "kind must be none, carry, warzone, turf flags, turf, base duel, killer wasp, king \
                         or team versus. (A mode made with a newer version of Subspace Eternal needs that \
                         version here, too.)",
                    )),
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
            k => match wasp.set(k, value) {
                Some(done) => {
                    done.map_err(|e| err(&e))?;
                    wasp_line.get_or_insert(err(&format!("unknown setting \"{key}\"")));
                }
                None => return Err(err(&format!("unknown setting \"{key}\""))),
            },
        }
    }
    if let (Some(e), false) = (wasp_line, kind == Some("killer wasp")) {
        return Err(e);
    }
    let kind = match kind {
        Some("killer wasp") => ModeKind::KillerWasp(wasp::rules::WaspRules {
            map: bd_map
                .ok_or("missing \"map = ...\" (the map this Killer Wasp mode was built for)")?,
            map_size: bd_size.ok_or("missing \"map size = ...\"")?,
            map_check: bd_check.ok_or("missing \"map check = ...\"")?,
            map_folder: bd_map_folder,
            settings_folder: bd_settings_folder,
            settings_file: bd_settings,
            ..wasp
        }),
        Some("turf") => ModeKind::Turf(turf),
        Some("team versus") => ModeKind::TeamVersus(match bd_map {
            // (It may go with any map.)
            None => versus,
            Some(map) => versus::VersusRules {
                map,
                map_size: bd_size.ok_or("missing \"map size = ...\"")?,
                map_check: bd_check.ok_or("missing \"map check = ...\"")?,
                map_folder: bd_map_folder,
                settings_folder: bd_settings_folder,
                settings_file: bd_settings,
                ..versus
            },
        }),
        Some("carry") => ModeKind::Carry,
        Some("warzone") => ModeKind::Warzone,
        Some("turf flags") => ModeKind::TurfFlags,
        Some("king") => ModeKind::King,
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
        extended,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphics_list_round_trips() {
        use baseduel::GraphicSlot;
        let set = vec![(GraphicSlot::FlagTaken, "red/taken.png".to_owned())];
        let t = graphics_list_text(&set);
        assert_eq!(t, "graphic flag-taken = red/taken.png\n");
        assert_eq!(parse_graphics_list(&t), set);
        assert_eq!(graphics_list_text(&[]), "graphic none = none\n");
        assert!(parse_graphics_list("graphic none = none\n").is_empty());
        assert!(parse_graphics_list("; c\ngraphic bogus = a.png\n").is_empty());
    }

    #[test]
    fn graphic_lines_round_trip() {
        use baseduel::GraphicSlot::*;
        let text = "name = BD\nkind = turf\ngraphic warp-in = deva/warp.png\ngraphic round-result on bd/bdeg.lvl = gold/win.png\n\n[Details]\nOne line.\n";
        let m = parse(text).unwrap();
        assert_eq!(
            m.extended,
            vec![
                ExtendedGraphic {
                    slot: WarpIn,
                    map: None,
                    picture: "deva/warp.png".into()
                },
                ExtendedGraphic {
                    slot: RoundResult,
                    map: Some("bd/bdeg.lvl".into()),
                    picture: "gold/win.png".into()
                },
            ]
        );
        assert_eq!(
            m.graphics_for("BD/BDEG.LVL"),
            vec![(RoundResult, "gold/win.png".to_owned())]
        );
        let changed = set_extended(
            text,
            None,
            &[(MatchStartCountdown, "red/red.digits.png".into())],
        );
        let m2 = parse(&changed).unwrap();
        assert_eq!(m2.extended.len(), 2);
        assert!(changed.contains("graphic match-start-countdown = red/red.digits.png"));
        assert!(
            !changed.contains("deva/warp.png"),
            "the unkeyed set replaced"
        );
        assert!(changed.contains("graphic round-result on bd/bdeg.lvl = gold/win.png"));
        assert!(
            changed.trim_end().ends_with("One line."),
            "[Details] kept: {changed}"
        );
        assert_eq!(m2.details, vec!["One line.".to_owned()]);
        // Base Duel takes the unkeyed set.
        let bd = parse(&set_extended(
            &baseduel::mode_text("BD", &baseduel::BaseDuelRules::default()),
            None,
            &[(WarpIn, "deva/warp.png".into())],
        ))
        .unwrap();
        assert_eq!(
            bd.graphics_for("any/map.lvl"),
            vec![(WarpIn, "deva/warp.png".to_owned())]
        );
    }

    #[test]
    fn unknown_graphic_slot_is_an_error() {
        let e = parse("kind = none\ngraphic nonsense = a/b.png\n").unwrap_err();
        assert!(e.contains("line 2"), "{e}");
    }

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
            Err("line 1: kind must be none, carry, warzone, turf flags, turf, base duel, killer wasp, king or team versus. (A mode made with a newer version of Subspace Eternal needs that version here, too.)".into())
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

    #[test]
    fn saving_no_graphics_is_remembered() {
        let base = include_str!("../../../assets/modes/vie-flags.mode");
        let none = set_extended(base, Some("jav/a.lvl"), &[]);
        let m = parse(&none).unwrap();
        assert!(m.extended.is_empty(), "the marker is no graphic");
        let one = set_extended(
            &none,
            Some("jav/a.lvl"),
            &[(baseduel::GraphicSlot::WarpIn, "deva/w.png".into())],
        );
        assert_eq!(parse(&one).unwrap().extended.len(), 1);
        assert!(!one.contains("graphic none"), "one marker or the lines");
    }
}
