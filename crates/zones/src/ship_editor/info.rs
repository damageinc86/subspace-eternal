//! What the editor knows about settings beyond the file: which group a
//! section belongs to, and for each known key a friendly name, the heading
//! it sits under, its unit, a slider range, and what values the game can
//! read for it.

/// The groups the section list is ordered by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Ships,
    Weapons,
    Abilities,
    Prizes,
    Objectives,
    Physics,
    Arena,
    Server,
    Other,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Ships => "Ships",
            Group::Weapons => "Weapons",
            Group::Abilities => "Abilities",
            Group::Prizes => "Prizes",
            Group::Objectives => "Objectives",
            Group::Physics => "Physics",
            Group::Arena => "Arena",
            Group::Server => "Server",
            Group::Other => "Other",
        }
    }
}

/// Sections in each group (the ship sections are `ShipKind`'s names).
const GROUPS: [(Group, &[&str]); 8] = [
    (
        Group::Ships,
        &[
            "Warbird",
            "Javelin",
            "Spider",
            "Leviathan",
            "Terrier",
            "Weasel",
            "Lancaster",
            "Shark",
            "Nightwasp",
        ],
    ),
    (
        Group::Weapons,
        &["Bullet", "Bomb", "Mine", "Shrapnel", "Burst"],
    ),
    (Group::Abilities, &["Toggle", "Repel", "Brick", "Rocket"]),
    (Group::Prizes, &["PrizeWeight", "Prize"]),
    (
        Group::Objectives,
        &["Flag", "Soccer", "King", "Territory", "Periodic"],
    ),
    (Group::Physics, &["Door", "Wormhole", "Misc"]),
    (
        Group::Arena,
        &[
            "Spawn",
            "Team",
            "Kill",
            "Radar",
            "Message",
            "Spectator",
            "Custom",
            "Cost",
        ],
    ),
    (
        Group::Server,
        &["Latency", "PacketLoss", "Routing", "Security", "Owner"],
    ),
];

pub fn group_of(section: &str) -> Group {
    GROUPS
        .iter()
        .find(|(_, names)| names.iter().any(|n| n.eq_ignore_ascii_case(section)))
        .map_or(Group::Other, |(g, _)| *g)
}

/// The sub-headings of a ship section, in order ("Other" last, for keys
/// the table doesn't know).
pub const SHIP_HEADINGS: [&str; 10] = [
    "Movement",
    "Energy",
    "Guns",
    "Bombs and mines",
    "Items",
    "Toggles",
    "Bounty and prizes",
    "Turrets and attaching",
    "Powerball",
    "Other",
];

/// A known key.
#[derive(Clone, Copy, Debug)]
pub struct KeyInfo {
    pub friendly: &'static str,
    pub heading: &'static str,
    pub unit: &'static str,
    pub min: i32,
    pub max: i32,
    /// A word, not a number (no slider).
    pub text: bool,
}

/// How the game reads a key: a 16-bit number (unsigned or signed, as the
/// original), a full 32-bit number (`Cfg::number`), or a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unsigned,
    Signed,
    Wide,
    Text,
}

type Entry = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i32,
    i32,
    Kind,
);

mod table {
    use super::{Entry, Kind};
    include!("info_table.rs");
}

fn entry(section: &str, key: &str) -> Option<&'static Entry> {
    let section = if group_of(section) == Group::Ships {
        "*ship"
    } else {
        section
    };
    table::TABLE
        .iter()
        .find(|e| e.0.eq_ignore_ascii_case(section) && e.1.eq_ignore_ascii_case(key))
}

/// Where `key` of `section` comes in the table (ship rows are listed in the
/// order the editor shows them).
pub fn table_order(section: &str, key: &str) -> Option<usize> {
    let found = entry(section, key)?;
    table::TABLE.iter().position(|e| std::ptr::eq(e, found))
}

/// What the editor knows about `key` of `section`, if anything.
pub fn key_info(section: &str, key: &str) -> Option<KeyInfo> {
    entry(section, key).map(|e| KeyInfo {
        friendly: e.2,
        heading: e.3,
        unit: e.4,
        min: e.5,
        max: e.6,
        text: e.7 == Kind::Text,
    })
}

/// The words a text setting can hold, in order (− / + step through them).
pub fn choices(section: &str, key: &str) -> Option<&'static [&'static str]> {
    (section.eq_ignore_ascii_case("Brick") && key.eq_ignore_ascii_case("BrickMode"))
        .then_some(&["BRICK_VIE", "BRICK_AHEAD", "BRICK_LATERAL", "BRICK_CAGE"][..])
}

/// The table's keys for `section`, in table order.
pub fn table_keys(section: &str) -> Vec<&'static str> {
    let section = if group_of(section) == Group::Ships {
        "*ship"
    } else {
        section
    };
    table::TABLE
        .iter()
        .filter(|e| e.0.eq_ignore_ascii_case(section))
        .map(|e| e.1)
        .collect()
}

/// The table's sections other than ships, in table order.
pub fn table_sections() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for e in table::TABLE {
        if e.0 != "*ship" && !out.iter().any(|s| s.eq_ignore_ascii_case(e.0)) {
            out.push(e.0);
        }
    }
    out
}

/// Which editor edits a section (owner, 2026-12-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// Ship settings: the ships, weapons and abilities (bricks included).
    Ships,
    /// The arena builder: everything else.
    Arena,
}

/// Which editor edits `section`.
pub fn owner_of(section: &str) -> Owner {
    match group_of(section) {
        Group::Ships | Group::Weapons | Group::Abilities => Owner::Ships,
        _ => Owner::Arena,
    }
}

/// The value the game uses when a file leaves `key` out: what
/// SubSpace/Continuum uses (owner, 2026-12-08), as `sim` reads it. Client
/// settings are 0; the server-side ones below are ASSS's defaults.
pub fn default_value(section: &str, key: &str) -> &'static str {
    let s = section.to_ascii_lowercase();
    match (s.as_str(), key.to_ascii_lowercase().as_str()) {
        ("brick", "brickspan") => "10",
        ("brick", "bricktime") => "6000",
        ("brick", "brickmode") => "BRICK_VIE",
        ("brick", "countbricksaswalls") => "1",
        ("flag", "flagreward") => "5000",
        ("king", "crownrecoverkills") => "0",
        ("king", "expiretime") => "18000",
        ("king", "noncrownadjusttime") => "1500",
        ("king", "rewardfactor") => "1000",
        ("misc", "shipcount") => "9",
        ("periodic", "rewardpoints") => "100",
        ("team", "desiredteams") => "2",
        ("team", "spectatorfrequency") => "8025",
        _ => "0",
    }
}

/// The values the number box accepts: what the game can read for the key
/// (unknown keys: any 32-bit number, as other servers read them).
pub fn value_limits(section: &str, key: &str) -> (i32, i32) {
    match entry(section, key).map(|e| e.7) {
        Some(Kind::Unsigned) => (0, 65535),
        Some(Kind::Signed) => (-32768, 32767),
        Some(Kind::Wide | Kind::Text) | None => (i32::MIN, i32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship_editor::conf_doc::ConfDoc;

    const FILES: [&str; 2] = [
        include_str!("../../../../assets/ships/svs.conf"),
        include_str!("../../../../assets/ships/trench.conf"),
    ];

    #[test]
    fn screenshot_names() {
        let i = key_info("Warbird", "MaximumSpeed").unwrap();
        assert_eq!((i.friendly, i.heading), ("Top Speed", "Movement"));
        let i = key_info("shark", "InitialEnergy").unwrap();
        assert_eq!((i.friendly, i.heading), ("Spawn Energy Capacity", "Energy"));
        assert_eq!(
            key_info("Javelin", "AfterburnerEnergy").unwrap().friendly,
            "Afterburner Drain"
        );
        assert_eq!(
            key_info("Spider", "UpgradeRotation").unwrap().friendly,
            "Turn Upgrade Step"
        );
    }

    #[test]
    fn groups() {
        assert_eq!(group_of("terrier"), Group::Ships);
        assert_eq!(group_of("Nightwasp"), Group::Ships);
        assert_eq!(group_of("Bomb"), Group::Weapons);
        assert_eq!(group_of("Repel"), Group::Abilities);
        assert_eq!(group_of("PrizeWeight"), Group::Prizes);
        assert_eq!(group_of("Flag"), Group::Objectives);
        assert_eq!(group_of("Door"), Group::Physics);
        assert_eq!(group_of("Spawn"), Group::Arena);
        assert_eq!(group_of("Latency"), Group::Server);
        assert_eq!(group_of("Zzz"), Group::Other);
        assert_eq!(Group::Ships.label(), "Ships");
        assert_eq!(Group::Server.label(), "Server");
    }

    /// Every numeric key in a section the game or an arena uses.
    fn numeric_keys() -> Vec<(String, String, i64)> {
        let mut out = Vec::new();
        for f in FILES {
            let d = ConfDoc::parse(f);
            for s in d.sections() {
                if matches!(group_of(&s), Group::Server | Group::Other) {
                    continue;
                }
                for (k, v) in d.keys(&s) {
                    if let Ok(n) = v.parse::<i64>() {
                        out.push((s.clone(), k, n));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_known_key_has_info() {
        let missing: Vec<_> = numeric_keys()
            .into_iter()
            .filter(|(s, k, _)| key_info(s, k).is_none())
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn ranges_hold_file_values() {
        for (s, k, n) in numeric_keys() {
            let i = key_info(&s, &k).unwrap();
            assert!(
                i.min as i64 <= n && n <= i.max as i64,
                "{s}:{k}={n} not in {}..{}",
                i.min,
                i.max
            );
            let (lo, hi) = value_limits(&s, &k);
            assert!(
                lo as i64 <= n && n <= hi as i64,
                "{s}:{k}={n} beyond limits"
            );
        }
    }

    #[test]
    fn table_text_fits_the_font() {
        // The game's bitmap font draws ASCII only; units fit under a value
        // box (12 letters).
        for e in table::TABLE {
            for t in [e.2, e.3, e.4] {
                assert!(t.is_ascii(), "{t:?}");
            }
            assert!(e.4.len() <= 12, "unit too long: {:?}", e.4);
        }
    }

    #[test]
    fn limits() {
        assert_eq!(value_limits("Warbird", "Gravity"), (-32768, 32767));
        assert_eq!(value_limits("Warbird", "MaximumSpeed"), (0, 65535));
        assert_eq!(value_limits("Spawn", "Team0-X"), (-32768, 32767));
        assert_eq!(value_limits("Flag", "FlagResetDelay"), (i32::MIN, i32::MAX));
        assert_eq!(value_limits("Warbird", "SuperTime"), (i32::MIN, i32::MAX));
        assert_eq!(value_limits("Whatever", "Unknown"), (i32::MIN, i32::MAX));
    }
}
