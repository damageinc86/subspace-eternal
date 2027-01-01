//! Bot sets: named lists of bots, saved as plain text files the owner can
//! read and edit, e.g.
//!
//! ```text
//! Name=SVS pub (8)
//! Bot=Raptor, Warbird, 1, Hard, Pub fighter
//! Bot=Moth, Weasel, auto, Normal, Pub fighter
//! ```

use crate::behaviours::Behaviour;
use crate::skill::Skill;
use sim::settings::ShipKind;

/// Longest bot name (the F2 list shows 12 letters).
pub const MAX_NAME: usize = 12;

/// A bot's team: a fixed frequency, or chosen when it enters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Auto,
    Fixed(u16),
}

impl Freq {
    pub fn parse(s: &str) -> Option<Freq> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("auto") {
            return Some(Freq::Auto);
        }
        s.parse::<u16>()
            .ok()
            .filter(|f| *f <= 9999)
            .map(Freq::Fixed)
    }

    /// The highest frequency: 0-9999, as ASSS (`game.c`) and Continuum.
    pub const MAX: u16 = 9999;

    /// The next (or previous) choice: auto, 0, 1 ... 9999, then auto again.
    pub fn step(self, up: bool) -> Freq {
        match (self, up) {
            (Freq::Auto, true) => Freq::Fixed(0),
            (Freq::Auto, false) => Freq::Fixed(Self::MAX),
            (Freq::Fixed(f), true) if f >= Self::MAX => Freq::Auto,
            (Freq::Fixed(0), false) => Freq::Auto,
            (Freq::Fixed(f), true) => Freq::Fixed(f + 1),
            (Freq::Fixed(f), false) => Freq::Fixed(f - 1),
        }
    }

    /// A digit typed on the frequency: added on the right (back to just
    /// that digit when the number would pass 9999).
    pub fn type_digit(self, d: u8) -> Freq {
        let d = u16::from(d.min(9));
        match self {
            Freq::Fixed(f) if f <= (Self::MAX - d) / 10 => Freq::Fixed(f * 10 + d),
            _ => Freq::Fixed(d),
        }
    }

    /// Backspace on the frequency: the last digit goes; the last one left
    /// makes it auto.
    pub fn erase(self) -> Freq {
        match self {
            Freq::Fixed(f) if f >= 10 => Freq::Fixed(f / 10),
            _ => Freq::Auto,
        }
    }

    pub fn text(self) -> String {
        match self {
            Freq::Auto => "auto".into(),
            Freq::Fixed(f) => f.to_string(),
        }
    }
}

/// One bot of a set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotSpec {
    pub name: String,
    pub ship: ShipKind,
    pub freq: Freq,
    pub skill: Skill,
    pub behaviour: Behaviour,
}

impl BotSpec {
    /// Change the ship; a zero basing bot's behaviour follows it (owner,
    /// 2026-12-03), as zero itself picks its basing tree by the ship.
    pub fn set_ship(&mut self, ship: ShipKind) {
        self.ship = ship;
        if self.behaviour.is_zero_basing() {
            self.behaviour = Behaviour::basing_for(ship);
        }
    }

    /// Change the behaviour; a zero basing behaviour brings its ship
    /// (unless the ship already flies that tree, e.g. a Warbird keeps
    /// Base Spider).
    pub fn set_behaviour(&mut self, behaviour: Behaviour) {
        self.behaviour = behaviour;
        if let Some(ship) = behaviour.basing_ship() {
            if Behaviour::basing_for(self.ship) != behaviour {
                self.ship = ship;
            }
        }
    }
}

/// A named list of bots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotSet {
    pub name: String,
    pub bots: Vec<BotSpec>,
}

/// The ships bots fly: the eight, then the Nightwasp (ship 9, owner
/// 2026-12-03).
pub const SHIPS: [ShipKind; 9] = [
    ShipKind::Warbird,
    ShipKind::Javelin,
    ShipKind::Spider,
    ShipKind::Leviathan,
    ShipKind::Terrier,
    ShipKind::Weasel,
    ShipKind::Lancaster,
    ShipKind::Shark,
    ShipKind::Nightwasp,
];

/// Read a ship by name (any letter case) or number 1-9.
pub fn parse_ship(s: &str) -> Option<ShipKind> {
    let s = s.trim();
    if let Ok(n) = s.parse::<usize>() {
        return (1..=SHIPS.len()).contains(&n).then(|| SHIPS[n - 1]);
    }
    SHIPS
        .into_iter()
        .find(|k| k.section_name().eq_ignore_ascii_case(s))
}

/// Cut a name to [`MAX_NAME`] letters.
pub fn cut_name(s: &str) -> String {
    s.trim().chars().take(MAX_NAME).collect()
}

/// Read a set file. Bad lines are skipped, each with a message
/// ("Line N: ...").
pub fn parse_set(text: &str) -> (BotSet, Vec<String>) {
    let mut set = BotSet {
        name: String::new(),
        bots: Vec::new(),
    };
    let mut msgs = Vec::new();
    // Notepad may start a file with a byte-order mark.
    let text = text.trim_start_matches('\u{feff}');
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            msgs.push(format!("Line {n}: not understood: {line}"));
            continue;
        };
        match key.trim().to_lowercase().as_str() {
            "name" => set.name = value.trim().to_string(),
            "bot" => match parse_bot(value) {
                Ok((bot, note)) => {
                    if let Some(note) = note {
                        msgs.push(format!("Line {n}: {note}"));
                    }
                    set.bots.push(bot);
                }
                Err(e) => msgs.push(format!("Line {n}: {e}")),
            },
            other => msgs.push(format!("Line {n}: unknown setting \"{other}\"")),
        }
    }
    (set, msgs)
}

/// Read "name, ship, freq, skill, behaviour". Returns a note when the
/// name had to be cut.
fn parse_bot(value: &str) -> Result<(BotSpec, Option<String>), String> {
    let mut f: Vec<&str> = value.split(',').map(str::trim).collect();
    while f.last() == Some(&"") {
        f.pop();
    }
    if f.len() != 5 {
        return Err(format!(
            "a bot needs name, ship, freq, skill, behaviour; got: {value}"
        ));
    }
    if f[0].is_empty() {
        return Err("a bot needs a name".into());
    }
    let ship = parse_ship(f[1]).ok_or_else(|| format!("unknown ship \"{}\"", f[1]))?;
    let freq = Freq::parse(f[2])
        .ok_or_else(|| format!("frequency must be a number or auto, not \"{}\"", f[2]))?;
    let skill = Skill::parse(f[3])
        .ok_or_else(|| format!("skill must be Easy, Normal or Hard, not \"{}\"", f[3]))?;
    let behaviour =
        Behaviour::parse(f[4]).ok_or_else(|| format!("unknown behaviour \"{}\"", f[4]))?;
    let name = cut_name(f[0]);
    let note = (name.chars().count() < f[0].chars().count())
        .then(|| format!("name cut to {MAX_NAME} letters: {name}"));
    Ok((
        BotSpec {
            name,
            ship,
            freq,
            skill,
            behaviour,
        },
        note,
    ))
}

/// Write a set in the file format [`parse_set`] reads.
pub fn write_set(set: &BotSet) -> String {
    let mut out = format!("Name={}\n", set.name);
    for b in &set.bots {
        out += &bot_line(b);
        out.push('\n');
    }
    out
}

/// One bot as a `Bot=` line.
pub fn bot_line(b: &BotSpec) -> String {
    format!(
        "Bot={}, {}, {}, {}, {}",
        b.name,
        b.ship.section_name(),
        b.freq.text(),
        b.skill.name(),
        b.behaviour.name()
    )
}

/// The file name for a set: lower case, spaces become dashes, other
/// marks dropped ("SVS pub (8)" -> "svs-pub-8.txt").
pub fn file_name(set_name: &str) -> String {
    let words: Vec<String> = set_name
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect();
    format!("{}.txt", words.join("-"))
}

fn bot(name: &str, ship: ShipKind, freq: Freq, skill: Skill, behaviour: Behaviour) -> BotSpec {
    BotSpec {
        name: name.into(),
        ship,
        freq,
        skill,
        behaviour,
    }
}

/// The sets that come with the game.
/// The built-in Base Duel set's name (owner, 2026-12-16): its own entry in
/// the Bot set editor and on Zone Admin's Base Duel bots page.
pub const BASE_DUEL_SET: &str = "Base Duel bots";
pub const KILLER_WASP_SET: &str = "Killer Wasp bots";
pub const WARZONE_SET: &str = "Warzone Flagging (16)";
/// The bots who take empty seats in Team versus (owner, 2026-12-30).
pub const VERSUS_SET: &str = "Team versus";
/// The King of the Hill zone's: a copy of the SVS set whose pilots know
/// about crowns (owner, 2026-12-30).
pub const KING_SET: &str = "King of the Hill";

pub fn builtin_sets() -> Vec<BotSet> {
    use Behaviour::{
        BaseShark, BaseSpider, BaseTerrier, Duelist, KingDuelist, KingFighter, PubFighter, Turret,
    };
    use Freq::{Auto, Fixed};
    use ShipKind::*;
    use Skill::{Easy, Hard, Normal};
    vec![
        BotSet {
            name: "SVS pub (8)".into(),
            bots: vec![
                bot("Raptor", Warbird, Fixed(1), Hard, PubFighter),
                bot("Viper", Javelin, Fixed(1), Normal, PubFighter),
                bot("Hornet", Terrier, Fixed(1), Easy, PubFighter),
                bot("Ghost", Warbird, Fixed(0), Normal, Duelist),
                bot("Brick", Leviathan, Fixed(0), Normal, PubFighter),
                bot("Sting", Shark, Fixed(0), Easy, PubFighter),
                bot("Moth", Weasel, Auto, Normal, PubFighter),
                bot("Lance", Lancaster, Auto, Hard, Duelist),
            ],
        },
        BotSet {
            name: "1v1 duelist".into(),
            bots: vec![bot("Duelist", Warbird, Auto, Hard, Duelist)],
        },
        BotSet {
            name: "Target practice".into(),
            bots: vec![
                bot("Turret 1", Warbird, Auto, Normal, Turret),
                bot("Turret 2", Javelin, Auto, Normal, Turret),
                bot("Turret 3", Spider, Auto, Normal, Turret),
                bot("Turret 4", Leviathan, Auto, Normal, Turret),
            ],
        },
        // Standard Trench Wars basing teams (owner, 2026-12-02): per team
        // 5 Spiders, 2 Sharks and 1 Terrier.
        BotSet {
            name: "TW base (16)".into(),
            bots: [
                (
                    0u16,
                    [
                        "Anvil", "Blaze", "Cinder", "Dagger", "Ember", "Flint", "Gale", "Haven",
                    ],
                ),
                (
                    1,
                    [
                        "Ion", "Jolt", "Krait", "Lynx", "Mako", "Nova", "Onyx", "Pike",
                    ],
                ),
            ]
            .into_iter()
            .flat_map(|(team, names)| {
                let ships = [
                    Spider, Spider, Spider, Spider, Spider, Shark, Shark, Terrier,
                ];
                names.into_iter().zip(ships).map(move |(n, ship)| {
                    let behaviour = match ship {
                        Shark => BaseShark,
                        Terrier => BaseTerrier,
                        _ => BaseSpider,
                    };
                    bot(n, ship, Fixed(team), Normal, behaviour)
                })
            })
            .collect(),
        },
        // Base Duel 5 v 5 (owner, 2026-12-16): per team a Terrier anchor and
        // four Spider rushers, as the Game mode builder's teams.
        BotSet {
            name: BASE_DUEL_SET.into(),
            bots: [
                (0u16, ["Alpha", "Bravo", "Charlie", "Delta", "Echo"]),
                (1, ["Foxtrot", "Golf", "Hotel", "India", "Juliet"]),
            ]
            .into_iter()
            .flat_map(|(team, names)| {
                names.into_iter().enumerate().map(move |(i, n)| {
                    if i == 0 {
                        bot(n, Terrier, Fixed(team), Normal, Behaviour::BaseDuelAnchor)
                    } else {
                        bot(n, Spider, Fixed(team), Normal, Behaviour::BaseDuelRusher)
                    }
                })
            })
            .collect(),
        },
        BotSet {
            name: VERSUS_SET.into(),
            bots: [
                ("Comet", Warbird),
                ("Quasar", Javelin),
                ("Pulsar", Spider),
                ("Titan", Leviathan),
                ("Vega", Terrier),
                ("Orion", Lancaster),
                ("Rigel", Shark),
                ("Sirius", Warbird),
            ]
            .into_iter()
            .map(|(name, ship)| bot(name, ship, Auto, Normal, Behaviour::VersusFighter))
            .collect(),
        },
        BotSet {
            name: WARZONE_SET.into(),
            bots: [
                (
                    0,
                    [
                        "Rogue", "Viper", "Raptor", "Atlas", "Blitz", "Cobra", "Drift", "Falcon",
                    ],
                ),
                (
                    1,
                    [
                        "Ghost", "Hawk", "Jinx", "Kraken", "Lancer", "Mantis", "Nova", "Onyx",
                    ],
                ),
            ]
            .into_iter()
            .flat_map(|(team, names)| {
                let ships = [
                    Warbird, Javelin, Spider, Terrier, Warbird, Lancaster, Shark, Spider,
                ];
                names.into_iter().zip(ships).map(move |(name, ship)| {
                    bot(name, ship, Fixed(team), Normal, Behaviour::WarzoneFlagging)
                })
            })
            .collect(),
        },
        // Killer Wasp 5 v 5 (owner, 2026-12-30). Their roles, and so their
        // ships, are the match's business.
        BotSet {
            name: KILLER_WASP_SET.into(),
            bots: [
                (0u16, ["Amber", "Rust", "Copper", "Saffron", "Cinder"]),
                (1, ["Azure", "Cobalt", "Frost", "Indigo", "Tide"]),
            ]
            .into_iter()
            .flat_map(|(team, names)| {
                names
                    .into_iter()
                    .map(move |n| bot(n, Spider, Fixed(team), Normal, Behaviour::KillerWasp))
            })
            .collect(),
        },
        BotSet {
            name: KING_SET.into(),
            bots: vec![
                bot("Raptor", Warbird, Fixed(1), Hard, KingFighter),
                bot("Viper", Javelin, Fixed(1), Normal, KingFighter),
                bot("Hornet", Terrier, Fixed(1), Easy, KingFighter),
                bot("Ghost", Warbird, Fixed(0), Normal, KingDuelist),
                bot("Brick", Leviathan, Fixed(0), Normal, KingFighter),
                bot("Sting", Shark, Fixed(0), Easy, KingFighter),
                bot("Moth", Weasel, Auto, Normal, KingFighter),
                bot("Lance", Lancaster, Auto, Hard, KingDuelist),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_duel_bots_are_a_built_in_set() {
        // Owner, 2026-12-16: editable from the hangar's Bot set editor.
        let sets = builtin_sets();
        let bd = sets.iter().find(|s| s.name == BASE_DUEL_SET).unwrap();
        assert_eq!(bd.bots.len(), 10);
        for team in [0, 1] {
            let t: Vec<_> = bd
                .bots
                .iter()
                .filter(|b| b.freq == Freq::Fixed(team))
                .collect();
            assert_eq!(t.len(), 5);
            let anchors: Vec<_> = t
                .iter()
                .filter(|b| b.behaviour == Behaviour::BaseDuelAnchor)
                .collect();
            assert_eq!(anchors.len(), 1);
            assert_eq!(anchors[0].ship, ShipKind::Terrier);
            assert!(t
                .iter()
                .filter(|b| b.behaviour == Behaviour::BaseDuelRusher)
                .all(|b| b.ship == ShipKind::Spider));
        }
    }
    #[test]
    fn a_basing_bots_behaviour_follows_its_ship_and_back() {
        let mut b = BotSpec {
            name: "Anvil".into(),
            ship: ShipKind::Spider,
            freq: Freq::Auto,
            skill: Skill::Normal,
            behaviour: Behaviour::BaseSpider,
        };
        b.set_ship(ShipKind::Shark);
        assert_eq!(b.behaviour, Behaviour::BaseShark);
        b.set_ship(ShipKind::Leviathan);
        assert_eq!(
            b.behaviour,
            Behaviour::BaseJavelin,
            "zero flies its Javelin tree"
        );
        b.set_ship(ShipKind::Lancaster);
        assert_eq!(b.behaviour, Behaviour::BaseSpider);
        b.set_behaviour(Behaviour::BaseTerrier);
        assert_eq!(b.ship, ShipKind::Terrier);
        b.set_ship(ShipKind::Warbird);
        b.set_behaviour(Behaviour::BaseSpider);
        assert_eq!(b.ship, ShipKind::Warbird, "already flies the Spider tree");
        // A borrowed style shows as plain "Basing".
        assert_eq!(
            b.behaviour.shown_name(b.ship),
            "Basing",
            "a Warbird on the Spider's"
        );
        b.set_ship(ShipKind::Spider);
        assert_eq!(b.behaviour.shown_name(b.ship), "Base Spider");
        b.set_ship(ShipKind::Leviathan);
        assert_eq!(b.behaviour.shown_name(b.ship), "Basing");
        assert_eq!(
            Behaviour::PubFighter.shown_name(ShipKind::Weasel),
            "Pub fighter"
        );
        // Our own behaviours aren't tied to a ship.
        b.set_behaviour(Behaviour::PubFighter);
        b.set_ship(ShipKind::Shark);
        assert_eq!(b.behaviour, Behaviour::PubFighter);
    }

    #[test]
    fn freq_steps_types_and_erases_up_to_9999() {
        assert_eq!(Freq::Auto.step(true), Freq::Fixed(0));
        assert_eq!(Freq::Fixed(9).step(true), Freq::Fixed(10), "past 9");
        assert_eq!(Freq::Fixed(9999).step(true), Freq::Auto);
        assert_eq!(Freq::Auto.step(false), Freq::Fixed(9999));
        assert_eq!(Freq::Fixed(0).step(false), Freq::Auto);
        let f = [1, 2, 3, 4]
            .iter()
            .fold(Freq::Auto, |f, &d| f.type_digit(d));
        assert_eq!(f, Freq::Fixed(1234));
        assert_eq!(f.type_digit(5), Freq::Fixed(5), "a fifth digit starts over");
        assert_eq!(Freq::Fixed(999).type_digit(9), Freq::Fixed(9999));
        assert_eq!(Freq::Fixed(1234).erase(), Freq::Fixed(123));
        assert_eq!(Freq::Fixed(7).erase(), Freq::Auto);
        assert_eq!(Freq::parse("8025"), Some(Freq::Fixed(8025)));
    }

    #[test]
    fn tw_base_set_is_5_spiders_2_sharks_1_terrier_per_team() {
        let sets = builtin_sets();
        let tw = sets
            .iter()
            .find(|s| s.name == "TW base (16)")
            .expect("the set");
        for team in [0u16, 1] {
            let ships: Vec<ShipKind> = tw
                .bots
                .iter()
                .filter(|b| b.freq == Freq::Fixed(team))
                .map(|b| b.ship)
                .collect();
            let n = |k| ships.iter().filter(|&&s| s == k).count();
            assert_eq!(
                (
                    n(ShipKind::Spider),
                    n(ShipKind::Shark),
                    n(ShipKind::Terrier)
                ),
                (5, 2, 1),
                "team {team}"
            );
            assert_eq!(ships.len(), 8);
        }
        let mut names: Vec<&str> = tw.bots.iter().map(|b| b.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 16, "names are unique");
    }

    #[test]
    fn the_king_set_is_the_svs_set_with_other_heads() {
        let sets = builtin_sets();
        let mut king = sets.iter().find(|s| s.name == KING_SET).unwrap().clone();
        for b in &mut king.bots {
            b.behaviour = match b.behaviour {
                Behaviour::KingFighter => Behaviour::PubFighter,
                Behaviour::KingDuelist => Behaviour::Duelist,
                other => other,
            };
        }
        assert_eq!(king.bots, sets[0].bots);
    }

    #[test]
    fn round_trip_builtins() {
        let sets = builtin_sets();
        let names: Vec<&str> = sets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "SVS pub (8)",
                "1v1 duelist",
                "Target practice",
                "TW base (16)",
                "Base Duel bots",
                VERSUS_SET,
                WARZONE_SET,
                KILLER_WASP_SET,
                KING_SET
            ]
        );
        for set in &sets {
            let (back, msgs) = parse_set(&write_set(set));
            assert!(msgs.is_empty(), "{msgs:?}");
            assert_eq!(&back, set);
        }
        let pub8 = &sets[0];
        assert_eq!(pub8.bots.len(), 8);
        assert_eq!(
            pub8.bots[0],
            BotSpec {
                name: "Raptor".into(),
                ship: ShipKind::Warbird,
                freq: Freq::Fixed(1),
                skill: Skill::Hard,
                behaviour: Behaviour::PubFighter,
            }
        );
        assert_eq!(pub8.bots[6].freq, Freq::Auto);
        assert_eq!(pub8.bots[7].behaviour, Behaviour::Duelist);
        assert_eq!(sets[2].bots.len(), 4);
        assert!(sets[2]
            .bots
            .iter()
            .all(|b| b.behaviour == Behaviour::Turret));
    }

    #[test]
    fn bad_lines_are_reported() {
        let text = "Name=Mixed\n\
                    ; a comment\n\
                    \n\
                    Bot=Good, warbird, 0, easy, pub\n\
                    Bot=Odd, Zeppelin, 0, Easy, Pub fighter\n\
                    Bot=Short, Javelin\n\
                    Bot=Freqy, Spider, many, Normal, Duelist\n\
                    Bot=Extra, Shark, 1, Hard, Turret, , ,\n\
                    Bot=Num, 3, AUTO, NORMAL, TURRET\n\
                    Colour=blue\n";
        let (set, msgs) = parse_set(text);
        assert_eq!(set.name, "Mixed");
        let names: Vec<&str> = set.bots.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Good", "Extra", "Num"]);
        assert_eq!(set.bots[2].ship, ShipKind::Spider);
        assert_eq!(msgs.len(), 4, "{msgs:?}");
        assert!(
            msgs[0].starts_with("Line 5:") && msgs[0].contains("Zeppelin"),
            "{}",
            msgs[0]
        );
        assert!(msgs[1].starts_with("Line 6:"));
        assert!(msgs[2].starts_with("Line 7:") && msgs[2].contains("many"));
        assert!(msgs[3].starts_with("Line 10:"));
    }

    #[test]
    fn notepad_byte_order_mark_is_ignored() {
        let (set, msgs) = parse_set("\u{feff}Name=Mine\nBot=A, Warbird, 0, Easy, Pub\n");
        assert!(msgs.is_empty(), "{msgs:?}");
        assert_eq!(set.name, "Mine");
        assert_eq!(set.bots.len(), 1);
    }

    #[test]
    fn long_name_is_cut_to_12() {
        let (set, msgs) = parse_set("Name=X\nBot=Abcdefghijklmnop, Warbird, 0, Normal, Pub\n");
        assert_eq!(set.bots[0].name, "Abcdefghijkl");
        assert_eq!(msgs.len(), 1);
    }

    #[test]
    fn file_name_examples() {
        assert_eq!(file_name("SVS pub (8)"), "svs-pub-8.txt");
        assert_eq!(file_name("1v1 duelist"), "1v1-duelist.txt");
        assert_eq!(file_name("  Target   practice! "), "target-practice.txt");
    }
}
