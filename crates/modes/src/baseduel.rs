//! Base Duel (owner, 2026-12-10): a mode built from one map by the Game
//! mode builder. Each base has a warp-in tile per team (regions named
//! `<prefix><number>_0` and `_1`); touching the other team's tile wins the
//! round. The mode file names its map, with the map's size and CRC-32, so
//! it is only ever played on that map.

// The mode's presentation table defines both its event identifiers and the
// metadata used by the graphics picker. There is no editor-side slot list.
macro_rules! graphic_slots {
    ($($slot:ident => ($id:literal, $label:literal, $digits:literal, $fallback:expr)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum GraphicSlot {
            $($slot),+
        }

        const PRESENTATION_SLOTS: &[GraphicSlot] = &[$(GraphicSlot::$slot),+];

        impl GraphicSlot {
            pub fn id(self) -> &'static str {
                match self { $(Self::$slot => $id),+ }
            }

            pub fn label(self) -> &'static str {
                match self { $(Self::$slot => $label),+ }
            }

            pub fn uses_digits(self) -> bool {
                match self { $(Self::$slot => $digits),+ }
            }

            pub fn fallback(self) -> Option<Self> {
                match self { $(Self::$slot => $fallback),+ }
            }

            /// The slot numbered `n` (`slot as u8`).
            pub fn from_number(n: u8) -> Option<Self> {
                PRESENTATION_SLOTS.get(n as usize).copied()
            }

            /// The slot with id `id` (`warp-in`), any letter case.
            pub fn from_id(id: &str) -> Option<Self> {
                PRESENTATION_SLOTS.iter().copied().find(|s| s.id().eq_ignore_ascii_case(id))
            }
        }
    }
}

graphic_slots! {
    WarpIn => ("warp-in", "Warp-In", false, None),
    MatchStartCountdown => ("match-start-countdown", "Match Start Countdown", true, None),
    NextRoundCountdown => ("next-round-countdown", "Next Round Countdown", true, None),
    RoundStarted => ("round-started", "Round Started", false, None),
    RoundResult => ("round-result", "Round Result", false, None),
    TeamWipe => ("team-wipe", "Team Wipe", false, Some(GraphicSlot::RoundResult)),
    BaseTag => ("base-tag", "Base Tag", false, Some(GraphicSlot::RoundResult)),
    MatchVictory => ("match-victory", "Match Victory", false, None),
    FlagHoldTimer => ("flag-hold-timer", "Flag Hold Timer", true, None),
    FlagGameWon => ("flag-game-won", "Flag Game Won", false, None),
    FlagsDropped => ("flags-dropped", "Flags Dropped", false, None),
    FlagTaken => ("flag-taken", "Flag Taken", false, None),
    FlagClaimed => ("flag-claimed", "Flag Claimed", false, None),
    ShipDestroyed => ("ship-destroyed", "Ship Destroyed", false, None),
}

pub fn graphic_slots() -> Vec<GraphicSlot> {
    PRESENTATION_SLOTS
        .iter()
        .copied()
        .take_while(|slot| *slot <= GraphicSlot::MatchVictory)
        .chain(std::iter::once(GraphicSlot::ShipDestroyed))
        .collect()
}

/// One base: its number, its region prefix and each team's warp-in tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    pub number: u32,
    pub prefix: String,
    /// `warp[f]`: freq f's warp-in tile.
    pub warp: [(i64, i64); 2],
}

impl Base {
    /// The name of freq `freq`'s region in this base (`EG7_1`).
    pub fn region_name(&self, freq: u16) -> String {
        format!("{}{}_{freq}", self.prefix, self.number)
    }
}

/// What a Base Duel mode holds: its map and the bases found on it, and
/// the settings file and maps folder it was built with (the arena builder
/// locks them in; owner, 2026-12-15).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BaseDuelRules {
    /// The map's file name (`bdeg.lvl`).
    pub map: String,
    pub map_size: u64,
    pub map_check: u32,
    pub bases: Vec<Base>,
    /// The maps folder the map was in (`bd`).
    pub map_folder: Option<String>,
    /// The settings file it was built with: folder (`Built-in` for the
    /// game's own) and file name (`bdeg.conf`).
    pub settings_folder: Option<String>,
    pub settings_file: Option<String>,
}

impl BaseDuelRules {
    /// Whether a map file is the one this mode was built for: same file
    /// name (any case), size and CRC-32.
    pub fn fits_map(&self, file: &str, bytes: &[u8]) -> bool {
        file.eq_ignore_ascii_case(&self.map)
            && bytes.len() as u64 == self.map_size
            && crc32(bytes) == self.map_check
    }
}

/// CRC-32 (IEEE 802.3, as zip uses).
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The `[Details]` lines of a Base Duel mode.
pub const DETAILS: [&str; 5] = [
    "Teams: freq 0 and freq 1. Type .startbd to start a match.",
    "Rounds: after a 10-second countdown both teams are warped into a base picked at random: freq 0 to its tile, freq 1 to its tile.",
    "Winning a round: touch the other team's warp-in tile, or wipe them out (every player of a team dead or back in the middle). Each round won is a point.",
    "Between rounds: the result shows, then a 5-second countdown, then everyone is warped into the next base.",
    "Match: first team to 5 points, ahead by 2. Then everyone goes back to the middle for the next .startbd.",
];

/// The text of a Base Duel mode file.
pub fn mode_text(name: &str, rules: &BaseDuelRules) -> String {
    let mut t = String::from("; A Base Duel mode built by the Game mode builder for one map.\n");
    t.push_str(&format!("name = {name}\nkind = base duel\n"));
    t.push_str(&format!("map = {}\n", rules.map));
    t.push_str(&format!("map size = {}\n", rules.map_size));
    t.push_str(&format!("map check = {:08x}\n", rules.map_check));
    if let Some(f) = &rules.map_folder {
        t.push_str(&format!("map folder = {f}\n"));
    }
    if let Some(f) = &rules.settings_folder {
        t.push_str(&format!("settings folder = {f}\n"));
    }
    if let Some(f) = &rules.settings_file {
        t.push_str(&format!("settings = {f}\n"));
    }
    for b in &rules.bases {
        let [(x0, y0), (x1, y1)] = b.warp;
        t.push_str(&format!(
            "base {} = {} {x0} {y0} {x1} {y1}\n",
            b.number, b.prefix
        ));
    }
    t.push_str("\n[Details]\n");
    for l in DETAILS {
        t.push_str(l);
        t.push('\n');
    }
    t
}

/// A Base Duel mode's text with its locked settings file changed to
/// `folder`/`file` (lines replaced, or added after `map check`).
pub fn set_settings(text: &str, folder: &str, file: &str) -> String {
    let key = |l: &str| {
        l.split_once('=')
            .map(|(k, _)| k.trim().to_ascii_lowercase())
            .filter(|_| !l.trim_start().starts_with(';'))
    };
    let mut out = Vec::new();
    let mut put = false;
    for line in text.lines() {
        match key(line).as_deref() {
            Some("settings folder") | Some("settings") => continue,
            Some("map check") if !put => {
                out.push(line.to_owned());
                out.push(format!("settings folder = {folder}"));
                out.push(format!("settings = {file}"));
                put = true;
            }
            _ => out.push(line.to_owned()),
        }
    }
    if !put {
        out.insert(out.len().min(2), format!("settings = {file}"));
        out.insert(out.len().min(2), format!("settings folder = {folder}"));
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// Read one `base N = PREFIX x0 y0 x1 y1` line (key already lower-cased).
pub(crate) fn parse_base(key: &str, value: &str) -> Result<Base, String> {
    let bad = || "expected base N = PREFIX x0 y0 x1 y1".to_owned();
    let number: u32 = key
        .strip_prefix("base ")
        .and_then(|n| n.trim().parse().ok())
        .ok_or_else(bad)?;
    let words: Vec<&str> = value.split_whitespace().collect();
    let [prefix, rest @ ..] = &words[..] else {
        return Err(bad());
    };
    let nums: Vec<i64> = rest
        .iter()
        .map(|w| w.parse::<i64>())
        .collect::<Result<_, _>>()
        .map_err(|_| bad())?;
    let [x0, y0, x1, y1] = nums[..] else {
        return Err(bad());
    };
    if [x0, y0, x1, y1].iter().any(|v| !(0..1024).contains(v)) {
        return Err("tiles go from 0 to 1023".into());
    }
    Ok(Base {
        number,
        prefix: (*prefix).to_owned(),
        warp: [(x0, y0), (x1, y1)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_settings_rewrites_the_locked_settings_file() {
        let r = BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: 10,
            map_check: 1,
            settings_folder: Some("bd".into()),
            settings_file: Some("bdeg.conf".into()),
            bases: vec![Base {
                number: 1,
                prefix: "EG".into(),
                warp: [(1, 2), (3, 4)],
            }],
            ..Default::default()
        };
        let text = set_settings(&mode_text("BD", &r), "bd", "bdeg doors.conf");
        let crate::ModeKind::BaseDuel(back) = crate::parse(&text).unwrap().kind else {
            panic!("not Base Duel")
        };
        assert_eq!(back.settings_file.as_deref(), Some("bdeg doors.conf"));
        assert_eq!(back.settings_folder.as_deref(), Some("bd"));
        assert_eq!(back.bases, r.bases);
        // A mode that recorded none gets them.
        let old = mode_text(
            "BD",
            &BaseDuelRules {
                settings_folder: None,
                settings_file: None,
                ..r
            },
        );
        let crate::ModeKind::BaseDuel(back) = crate::parse(&set_settings(&old, "pub", "x.conf"))
            .unwrap()
            .kind
        else {
            panic!("not Base Duel")
        };
        assert_eq!(back.settings_file.as_deref(), Some("x.conf"));
    }

    #[test]
    fn mode_text_keeps_its_settings_file_and_maps_folder() {
        let r = BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: 10,
            map_check: 0xdead_beef,
            map_folder: Some("bd".into()),
            settings_folder: Some("Built-in".into()),
            settings_file: Some("svs.conf".into()),
            ..Default::default()
        };
        let text = mode_text("BD", &r);
        assert!(text.contains("map folder = bd\n"), "{text}");
        assert!(text.contains("settings folder = Built-in\n"));
        assert!(text.contains("settings = svs.conf\n"));
        let crate::ModeKind::BaseDuel(back) = crate::parse(&text).unwrap().kind else {
            panic!("not Base Duel")
        };
        assert_eq!(back, r);
        // Older modes without them still read.
        let old = mode_text(
            "BD",
            &BaseDuelRules {
                map_folder: None,
                settings_folder: None,
                settings_file: None,
                ..r
            },
        );
        let crate::ModeKind::BaseDuel(back) = crate::parse(&old).unwrap().kind else {
            panic!("not Base Duel")
        };
        assert_eq!(back.settings_file, None);
    }

    #[test]
    fn crc32_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn mode_text_round_trips() {
        let r = BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: 569_164,
            map_check: 0x0123_abcd,
            bases: vec![
                Base {
                    number: 1,
                    prefix: "EG".into(),
                    warp: [(128, 42), (107, 83)],
                },
                Base {
                    number: 35,
                    prefix: "2NR".into(),
                    warp: [(5, 6), (7, 8)],
                },
            ],
            ..Default::default()
        };
        let text = mode_text("Base Duel - bdeg", &r);
        assert!(text.contains("map check = 0123abcd\n"), "{text}");
        assert!(text.contains("base 35 = 2NR 5 6 7 8\n"), "{text}");
        let m = crate::parse(&text).unwrap();
        assert_eq!(m.name, "Base Duel - bdeg");
        assert_eq!(m.kind, crate::ModeKind::BaseDuel(r));
        assert!(m.details[0].starts_with("Teams: freq 0 and freq 1."));
        assert!(crate::compat::requirements(&m.kind).is_empty());
        assert!(!m.needs_flags());
    }

    #[test]
    fn bad_base_lines_name_the_line() {
        let head = "kind = base duel\nmap = a.lvl\nmap size = 1\nmap check = 00000000\n";
        assert_eq!(
            crate::parse(&format!("{head}base 1 = EG 1 2 3\n")).unwrap_err(),
            "line 5: expected base N = PREFIX x0 y0 x1 y1"
        );
        assert_eq!(
            crate::parse(&format!("{head}base 1 = EG 1 2 3 1024\n")).unwrap_err(),
            "line 5: tiles go from 0 to 1023"
        );
        assert_eq!(
            crate::parse(&format!("{head}base x = EG 1 2 3 4\n")).unwrap_err(),
            "line 5: expected base N = PREFIX x0 y0 x1 y1"
        );
        assert!(crate::parse("kind = base duel\n")
            .unwrap_err()
            .contains("map"));
        assert!(
            crate::parse("kind = base duel\nmap = a.lvl\nmap size = 1\nmap check = zz\n")
                .unwrap_err()
                .contains("line 4")
        );
    }

    #[test]
    fn fits_only_its_own_map() {
        let bytes = b"abc".to_vec();
        let r = BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: 3,
            map_check: crc32(&bytes),
            bases: vec![],
            ..Default::default()
        };
        assert!(r.fits_map("BDEG.lvl", &bytes));
        assert!(!r.fits_map("other.lvl", &bytes));
        assert!(!r.fits_map("bdeg.lvl", b"abd"));
        let b = Base {
            number: 7,
            prefix: "EG".into(),
            warp: [(0, 0); 2],
        };
        assert_eq!(b.region_name(1), "EG7_1");
    }

    #[test]
    fn label_names_the_kind() {
        let k = crate::ModeKind::BaseDuel(BaseDuelRules {
            map: String::new(),
            map_size: 0,
            map_check: 0,
            bases: vec![],
            ..Default::default()
        });
        assert_eq!(k.label(), "Base Duel (built from a map)");
    }
}
