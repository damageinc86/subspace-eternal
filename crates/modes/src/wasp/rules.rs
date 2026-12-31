//! The numbers of a Killer Wasp mode, and its file.

use crate::baseduel::crc32;

/// What a Killer Wasp mode holds: its map, what it was built with, and the
/// numbers (times in seconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaspRules {
    /// The map's file name, size and CRC-32: the mode belongs to it.
    pub map: String,
    pub map_size: u64,
    pub map_check: u32,
    pub map_folder: Option<String>,
    pub settings_folder: Option<String>,
    pub settings_file: Option<String>,
    /// Seats of a team: the queen and her workers.
    pub team_size: u32,
    /// Pods on the map.
    pub cargo: u32,
    /// Seconds until a used pod lies in its field again; 0: never.
    pub cargo_returns: u32,
    /// Seconds a push takes from the middle to a finish line.
    pub push_time: u32,
    /// The queen's dashes: how many follow each other at once, the short
    /// pause between them and the rest after the last (hundredths of a second).
    pub dashes: u32,
    pub dash_pause: u32,
    pub dash_rest: u32,
    /// 1: a dash that kills has no pause after it.
    pub dash_reward: u32,
    /// Molasses: percent of a ship's top speed that is left.
    pub molasses: u32,
    /// 1: the laser goes through walls.
    pub laser_walls: u32,
    /// The queen's lives.
    pub lives: u32,
    /// Rounds that win a match.
    pub rounds: u32,
    /// Seconds a round may last; 0: as long as it takes.
    pub time_limit: u32,
}

impl Default for WaspRules {
    fn default() -> Self {
        WaspRules {
            map: String::new(),
            map_size: 0,
            map_check: 0,
            map_folder: None,
            settings_folder: None,
            settings_file: None,
            team_size: 5,
            cargo: 48,
            cargo_returns: 0,
            push_time: 45,
            dashes: 1,
            dash_pause: 0,
            dash_rest: 30,
            dash_reward: 1,
            molasses: 35,
            laser_walls: 0,
            lives: 3,
            rounds: 3,
            time_limit: 0,
        }
    }
}

impl WaspRules {
    /// Whether a map file is the one this mode was built for.
    pub fn fits_map(&self, file: &str, bytes: &[u8]) -> bool {
        file.eq_ignore_ascii_case(&self.map)
            && bytes.len() as u64 == self.map_size
            && crc32(bytes) == self.map_check
    }

    /// Read one of the numbers' lines; `None` if `key` isn't one of them.
    pub(crate) fn set(&mut self, key: &str, value: &str) -> Option<Result<(), String>> {
        let mut most = 10_000;
        let (slot, least) = match key {
            "team size" => {
                most = 10;
                (&mut self.team_size, 2)
            }
            "cargo" => (&mut self.cargo, 0),
            "cargo returns" => (&mut self.cargo_returns, 0),
            "push time" => (&mut self.push_time, 1),
            "dashes in a row" => (&mut self.dashes, 1),
            "dash pause" => (&mut self.dash_pause, 0),
            "dash rest" => (&mut self.dash_rest, 0),
            "dash again after a kill" => {
                most = 1;
                (&mut self.dash_reward, 0)
            }
            "molasses speed" => {
                most = 100;
                (&mut self.molasses, 5)
            }
            "laser through walls" => {
                most = 1;
                (&mut self.laser_walls, 0)
            }
            "queen lives" => (&mut self.lives, 1),
            "rounds to win" => (&mut self.rounds, 1),
            "time limit" => (&mut self.time_limit, 0),
            _ => return None,
        };
        Some(match value.parse::<u32>() {
            Ok(n) if (least..=most).contains(&n) => {
                *slot = n;
                Ok(())
            }
            _ => Err(format!(
                "{key} must be a whole number from {least} to {most}"
            )),
        })
    }
}

/// The `[Details]` lines.
pub const DETAILS: [&str; 10] = [
    "Teams: freq 0 is Orange, freq 1 is Blue: a queen and four workers each. Type .startkw, then click your role. First to 3 rounds.",
    "Three ways to win a round: kill the enemy's queen three times, fill all your cargo bays, or bring the freighter over your finish line.",
    "Queen: claims upgrade stations by touching them. Ctrl: a deadly dash, then a short pause. If the dash kills, she can dash again at once. She has 3 lives.",
    "Workers carry one pod of cargo at a time. Fly into an empty bay of your hive with it, or press Ctrl to throw it: teammates can catch it, enemies knock it away. Careful: a pod in the enemy's bay counts for them, thrown or carried in.",
    "Upgrade stations: once your queen has claimed one, fly into its middle with a pod. It closes: tap left or right at once for the upgrade on that side.",
    "Laser (a beam as far as the next wall, slow to reload), mace and sword make you a warrior: you fight, but can't carry or dock. Speed and shield leave you a worker: fetch them before the weapon.",
    "Shield: stops 4 hits from the front. It is down while you attack.",
    "Freighter: fly a worker into your team's dock to push it to your finish line. Ctrl lets go.",
    "Blocking: dock while the enemy pushes and the freighter stops. After 4.6 seconds you burn up, unless the pusher is shot first: then you push.",
    "Molasses slows down everybody who flies through it.",
];

/// The text of a Killer Wasp mode file.
pub fn mode_text(name: &str, r: &WaspRules) -> String {
    let mut t = String::from("; A Killer Wasp mode built by the Game mode builder for one map.\n");
    t.push_str(&format!("name = {name}\nkind = killer wasp\n"));
    t.push_str(&format!("map = {}\nmap size = {}\n", r.map, r.map_size));
    t.push_str(&format!("map check = {:08x}\n", r.map_check));
    for (key, value) in [
        ("map folder", &r.map_folder),
        ("settings folder", &r.settings_folder),
        ("settings", &r.settings_file),
    ] {
        if let Some(v) = value {
            t.push_str(&format!("{key} = {v}\n"));
        }
    }
    t.push_str("; Pilots of a team: a queen and her workers.\n");
    t.push_str(&format!("team size = {}\n", r.team_size));
    t.push_str("; Pods on the map, and seconds until a used one is back (0: never).\n");
    t.push_str(&format!(
        "cargo = {}\ncargo returns = {}\n",
        r.cargo, r.cargo_returns
    ));
    t.push_str("; Seconds a push takes from the middle to a finish line.\n");
    t.push_str(&format!("push time = {}\n", r.push_time));
    t.push_str(
        "; The queen's dashes: how many without a break, the pause after each, and the rest\n",
    );
    t.push_str("; after the last, in hundredths of a second. (Killer Queen Black: 1, 0 and 30.)\n; 1: a dash that kills has no pause after it.\n");
    t.push_str(&format!(
        "dashes in a row = {}\ndash pause = {}\ndash rest = {}\ndash again after a kill = {}\n",
        r.dashes, r.dash_pause, r.dash_rest, r.dash_reward
    ));
    t.push_str("; Percent of its top speed a ship keeps in molasses.\n");
    t.push_str(&format!("molasses speed = {}\n", r.molasses));
    t.push_str("; 1: the laser goes through walls. 0: walls stop it.\n");
    t.push_str(&format!("laser through walls = {}\n", r.laser_walls));
    t.push_str(&format!(
        "queen lives = {}\nrounds to win = {}\n",
        r.lives, r.rounds
    ));
    t.push_str("; Seconds a round may last (0: as long as it takes).\n");
    t.push_str(&format!("time limit = {}\n\n[Details]\n", r.time_limit));
    for l in DETAILS {
        t.push_str(l);
        t.push('\n');
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, ModeKind};

    #[test]
    fn the_file_reads_back_the_same() {
        let r = WaspRules {
            map: "Killer Wasp.lvl".into(),
            map_size: 12,
            map_check: 0xAB,
            map_folder: Some("kw".into()),
            settings_folder: Some("kw".into()),
            settings_file: Some("kw.conf".into()),
            team_size: 4,
            cargo: 40,
            cargo_returns: 90,
            push_time: 60,
            dashes: 2,
            dash_pause: 7,
            dash_rest: 120,
            dash_reward: 0,
            molasses: 50,
            laser_walls: 1,
            lives: 2,
            rounds: 1,
            time_limit: 600,
        };
        let m = parse(&mode_text("KW", &r)).unwrap();
        assert_eq!(m.kind, ModeKind::KillerWasp(r));
        assert_eq!(m.details.len(), DETAILS.len());
        assert!(m.no_flags() && m.no_warp());
        assert!(crate::compat::requirements(&m.kind).is_empty());
    }

    #[test]
    fn a_bad_number_names_its_line() {
        let t = mode_text("KW", &WaspRules::default()).replace("push time = 45", "push time = x");
        let e = parse(&t).unwrap_err();
        assert!(
            e.starts_with("line ") && e.contains("push time must be a whole number from 1"),
            "{e}"
        );
        // Not in other modes.
        assert!(parse("kind = none\npush time = 3").is_err());
    }

    #[test]
    fn it_belongs_to_its_map() {
        let r = WaspRules {
            map: "a.lvl".into(),
            map_size: 3,
            map_check: crc32(b"abc"),
            ..Default::default()
        };
        assert!(r.fits_map("A.LVL", b"abc"));
        assert!(!r.fits_map("a.lvl", b"abd"));
        assert!(!r.fits_map("b.lvl", b"abc"));
    }
}
