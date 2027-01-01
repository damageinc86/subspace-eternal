//! The rules of a Team versus mode: its file, and the list the Game mode
//! builder shows (owner, 2026-12-31).

use crate::baseduel::crc32;

/// The rules, times in seconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersusRules {
    /// The map the mode was built for: its file name, size and CRC-32, and
    /// where it and its settings lie. No name: it goes with any map.
    pub map: String,
    pub map_size: u64,
    pub map_check: u32,
    pub map_folder: Option<String>,
    pub settings_folder: Option<String>,
    pub settings_file: Option<String>,
    /// The teams start where the settings file's `[Spawn]` says, not where
    /// the map scan finds room.
    pub settings_spots: bool,
    /// After a death pilots appear at their team's start spot, not where the
    /// settings say.
    pub back_to_start: bool,
    /// Pilots per team.
    pub size: u32,
    pub lives: u32,
    /// 0: none.
    pub time_limit: u32,
    pub overtime: u32,
    /// Points a team must be ahead when the time is up.
    pub ahead: u32,
    pub ready: u32,
    pub countdown: u32,
    /// After a death, before it is looked at who has won.
    pub result_delay: u32,
    /// For who left, before his seat is open to others; and how often he may.
    pub come_back: u32,
    pub outs: u32,
    /// Who leaves before a match begins, or isn't ready in time, can't queue
    /// for so long (0: he can). Not alone with bots.
    pub left_wait: u32,
    pub late_wait: u32,
    pub change_time: u32,
    pub changes: u32,
    /// Bots take empty seats, once the first one waited so long.
    pub bots: bool,
    pub bots_after: u32,
    /// Matches at once: a zone has so many copies of the arena.
    pub matches: u32,
}

impl Default for VersusRules {
    fn default() -> Self {
        VersusRules {
            map: String::new(),
            map_size: 0,
            map_check: 0,
            map_folder: None,
            settings_folder: None,
            settings_file: None,
            settings_spots: false,
            back_to_start: false,
            size: 4,
            lives: 3,
            time_limit: 1800,
            overtime: 300,
            ahead: 2,
            ready: 15,
            countdown: 5,
            result_delay: 2,
            come_back: 30,
            outs: 3,
            left_wait: 300,
            late_wait: 180,
            change_time: 60,
            changes: 2,
            bots: true,
            bots_after: 20,
            matches: 3,
        }
    }
}

/// What a rule's number means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Count,
    /// Seconds; 0 reads as the word.
    Seconds(&'static str),
    /// 0 or 1: these words.
    Choice(&'static str, &'static str),
}

/// One rule as the file and the Game mode builder have it.
pub struct Knob {
    /// Its line in the file.
    pub key: &'static str,
    pub label: &'static str,
    /// What it does, in a sentence.
    pub help: &'static str,
    pub least: u32,
    pub most: u32,
    /// A click changes it by so much.
    pub step: u32,
    pub unit: Unit,
}

const DAY: u32 = 86_400;

const fn knob(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    (least, most, step): (u32, u32, u32),
    unit: Unit,
) -> Knob {
    Knob {
        key,
        label,
        help,
        least,
        most,
        step,
        unit,
    }
}

use Unit::{Choice, Count, Seconds};

pub const KNOBS: [Knob; 19] = [
    knob(
        "pilots per team",
        "Pilots per team",
        "4 makes it a 4v4.",
        (1, 8, 1),
        Count,
    ),
    knob(
        "lives",
        "Lives per pilot",
        "Who has lost them all is out of the match.",
        (1, 99, 1),
        Count,
    ),
    knob(
        "time limit",
        "Time limit",
        "When it is up, the team that is ahead wins.",
        (0, DAY, 60),
        Seconds("none"),
    ),
    knob(
        "points ahead",
        "Points ahead to win on time",
        "A team must be so many points ahead when the time is up, else there is overtime.",
        (1, 99, 1),
        Count,
    ),
    knob(
        "overtime",
        "Overtime",
        "After it, any lead wins; equal points are a draw.",
        (0, DAY, 30),
        Seconds("none"),
    ),
    knob(
        "start spots",
        "Where teams start",
        "The map scan's spots, or the settings file's Team0 and Team1 under [Spawn].",
        (0, 1, 1),
        Choice("map scan", "settings"),
    ),
    knob(
        "after a death",
        "After a death",
        "Pilots appear as the settings file says, or at their team's start spot again.",
        (0, 1, 1),
        Choice("settings", "start spot"),
    ),
    knob(
        "ready time",
        "Time to get ready",
        "Pilots turn or fire within it to show that they are there.",
        (1, 600, 5),
        Seconds("0:00"),
    ),
    knob(
        "countdown",
        "Countdown",
        "From everybody ready to GO.",
        (0, 60, 1),
        Seconds("none"),
    ),
    knob(
        "bots",
        "Bots fill empty seats",
        "No: a match needs people for every seat.",
        (0, 1, 1),
        Choice("no", "yes"),
    ),
    knob(
        "bots after",
        "Bots come after",
        "So long the first one in the queue waits for people.",
        (0, 600, 5),
        Seconds("at once"),
    ),
    knob(
        "matches at once",
        "Matches at once",
        "Online: a zone holds so many copies of the arena, with one queue for all.",
        (1, 10, 1),
        Count,
    ),
    knob(
        "time to come back",
        "A seat is kept for",
        "Who left or lost his connection has so long to type ?return.",
        (0, 600, 5),
        Seconds("not at all"),
    ),
    knob(
        "times out",
        "Times a pilot may leave",
        "After so many he can't come back to that match.",
        (1, 99, 1),
        Count,
    ),
    knob(
        "ship change time",
        "Time to change ship",
        "After each death.",
        (0, 600, 5),
        Seconds("none"),
    ),
    knob(
        "ship changes",
        "Ship changes per life",
        "0: everybody keeps his ship.",
        (0, 99, 1),
        Count,
    ),
    knob(
        "result delay",
        "Wait after the last death",
        "A shot on its way may still make it a draw.",
        (0, 60, 1),
        Seconds("none"),
    ),
    knob(
        "wait after leaving",
        "No queue after leaving",
        "For who leaves before a match begins and doesn't come back.",
        (0, DAY, 30),
        Seconds("none"),
    ),
    knob(
        "wait after being late",
        "No queue after being late",
        "For who wasn't ready in time.",
        (0, DAY, 30),
        Seconds("none"),
    ),
];

impl Knob {
    /// "4", "30:00", "none", "yes".
    pub fn text(&self, value: u32) -> String {
        match self.unit {
            Count => value.to_string(),
            Seconds(zero) if value == 0 => zero.into(),
            Seconds(_) if value < 60 => format!("{value} s"),
            Seconds(_) => format!("{}:{:02} min", value / 60, value % 60),
            Choice(no, yes) => if value == 0 { no } else { yes }.into(),
        }
    }

    /// One click up or down from `value`; a choice goes round.
    pub fn stepped(&self, value: u32, up: bool) -> u32 {
        if matches!(self.unit, Choice(..)) {
            return 1 - value.min(1);
        }
        // (To whole steps: 1, 5, 10.)
        let next = if up {
            (value / self.step + 1) * self.step
        } else {
            value.saturating_sub(1) / self.step * self.step
        };
        next.clamp(self.least, self.most)
    }
}

impl VersusRules {
    /// Whether a map file is the one this mode was built for.
    pub fn fits_map(&self, file: &str, bytes: &[u8]) -> bool {
        file.eq_ignore_ascii_case(&self.map)
            && bytes.len() as u64 == self.map_size
            && crc32(bytes) == self.map_check
    }

    pub fn value(&self, key: &str) -> u32 {
        // (Reads through the same table as `put`.)
        let mut copy = self.clone();
        match key {
            "bots" => u32::from(self.bots),
            "start spots" => u32::from(self.settings_spots),
            "after a death" => u32::from(self.back_to_start),
            _ => copy.number(key).map_or(0, |n| *n),
        }
    }

    /// Set rule `key`; the caller keeps to its limits.
    pub fn put(&mut self, key: &str, value: u32) {
        match key {
            "bots" => self.bots = value != 0,
            "start spots" => self.settings_spots = value != 0,
            "after a death" => self.back_to_start = value != 0,
            _ => {
                if let Some(n) = self.number(key) {
                    *n = value;
                }
            }
        }
    }

    fn number(&mut self, key: &str) -> Option<&mut u32> {
        Some(match key {
            "pilots per team" => &mut self.size,
            "lives" => &mut self.lives,
            "time limit" => &mut self.time_limit,
            "overtime" => &mut self.overtime,
            "points ahead" => &mut self.ahead,
            "ready time" => &mut self.ready,
            "countdown" => &mut self.countdown,
            "result delay" => &mut self.result_delay,
            "time to come back" => &mut self.come_back,
            "times out" => &mut self.outs,
            "wait after leaving" => &mut self.left_wait,
            "wait after being late" => &mut self.late_wait,
            "ship change time" => &mut self.change_time,
            "ship changes" => &mut self.changes,
            "bots after" => &mut self.bots_after,
            "matches at once" => &mut self.matches,
            _ => return None,
        })
    }

    /// A line of a mode file, `None` if it isn't one of these.
    pub fn set(&mut self, key: &str, value: &str) -> Option<Result<(), String>> {
        let k = KNOBS.iter().find(|k| k.key == key)?;
        let v = match k.unit {
            Choice(no, yes) => match () {
                _ if value.eq_ignore_ascii_case(no) => 0,
                _ if value.eq_ignore_ascii_case(yes) => 1,
                _ => return Some(Err(format!("{key} must be {yes} or {no}"))),
            },
            _ => match value.parse::<u32>() {
                Ok(v) if (k.least..=k.most).contains(&v) => v,
                _ => {
                    return Some(Err(format!(
                        "{key} must be a whole number from {} to {}",
                        k.least, k.most
                    )))
                }
            },
        };
        self.put(key, v);
        Some(Ok(()))
    }

    /// The `[Details]` lines, with these numbers.
    pub fn details(&self) -> Vec<String> {
        let t = |s: u32| match s {
            s if s < 120 => format!("{s} seconds"),
            s if s % 60 == 0 => format!("{} minutes", s / 60),
            s => format!("{}:{:02} minutes", s / 60, s % 60),
        };
        let n = |v: u32, one: &str, many: &str| match v {
            1 => format!("1 {one}"),
            v => format!("{v} {many}"),
        };
        let mut all = Vec::new();
        let queue = if self.bots {
            format!(
                " With fewer than {} people, bots take the empty seats after {}.",
                2 * self.size,
                t(self.bots_after)
            )
        } else {
            format!(" It begins once {} people wait.", 2 * self.size)
        };
        all.push(format!(
            "Playing: {0}v{0}. Type ?next to wait for a match.{queue} Turn or fire to show that you are ready.",
            self.size
        ));
        if self.matches > 1 {
            all.push(format!(
                "Several at once: online, up to {} matches are played at the same time from one queue. You are brought to yours by itself.",
                self.matches
            ));
        }
        let mut win = format!(
            "Winning: every pilot has {}. The last team with a pilot left wins.",
            n(self.lives, "life", "lives")
        );
        if self.time_limit > 0 {
            win += &format!(
                " After {} a team {} ahead wins, else {}.",
                t(self.time_limit),
                n(self.ahead, "point", "points"),
                match self.overtime {
                    0 => "it is a draw".into(),
                    o => format!("there are {} of overtime", t(o)),
                }
            );
        }
        all.push(win);
        all.push("Points: a kill is a point for your team. Killing a teammate, or yourself, is a point for the others.".into());
        all.push("Items: what you don't use is gone when you die; each life starts with the ship's own items again.".into());
        all.push(match (self.change_time, self.changes) {
            (0, _) | (_, 0) => "Ships: you keep your ship for the whole match.".into(),
            (s, c) => format!(
                "Ships: you can change ship for {} after a death, {} at most. ?sc and a ship's number chooses the one for your next life.",
                t(s),
                n(c, "time", "times")
            ),
        });
        all.push("Attaching: select a teammate in the player list and press F7 to be with him at once. Say \"attach\" on team chat and your bots come to you, one after the other.".into());
        all.push(format!(
            "Leaving: you have {} to come back with ?return, before the match begins too.{} After you left {} you can't.",
            t(self.come_back),
            if self.bots {
                " Then a bot takes your seat, and in a match that is on you can still take it back."
            } else {
                ""
            },
            n(self.outs, "time", "times")
        ));
        all.push("Substitutes: ?requestsub asks for somebody to take your seat. ?sub takes a free seat, or a bot's, with its ship, its lives and what is left of its items, as soon as that ship has full energy.".into());
        all.push("Groups: ?group invite NAME asks somebody into your group, ?group accept NAME says yes. A group as big as a team plays on one team; its leader types ?next.".into());
        all.push("Rating: everybody begins at 1500. Only a person who kills a person moves it, never bots, nor who wins the match. ?rating tells yours, ?rating NAME another pilot's.".into());
        all.push("Also: ?matchinfo, ?items (your team's repels and rockets), ?cancelnext, ?cancelsub, ?next -a (wait again after each match).".into());
        all
    }
}

/// The text of a Team versus mode file.
pub fn mode_text(name: &str, r: &VersusRules) -> String {
    let mut t = String::from(
        "; Team versus: two teams, a few lives each, substitutes. Times are in seconds.\n",
    );
    t.push_str(&format!("name = {name}\nkind = team versus\n"));
    if !r.map.is_empty() {
        t.push_str("; Built by the Game mode builder for one map.\n");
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
    }
    for k in &KNOBS {
        let v = r.value(k.key);
        let v = match k.unit {
            Choice(..) => k.text(v),
            _ => v.to_string(),
        };
        t.push_str(&format!("; {}\n{} = {v}\n", k.help, k.key));
    }
    t.push_str("\n[Details]\n");
    for l in r.details() {
        t.push_str(&l);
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
        let mut r = VersusRules {
            map: "My 4v4.lvl".into(),
            map_size: 12,
            map_check: 0xAB,
            map_folder: Some("mine".into()),
            settings_folder: Some("mine".into()),
            settings_file: Some("my.conf".into()),
            ..Default::default()
        };
        // Every rule another number than it has at first.
        for k in &KNOBS {
            let was = r.value(k.key);
            let v = k.stepped(was, true);
            assert_ne!(v, was, "{}", k.key);
            r.put(k.key, v);
            assert_eq!(r.value(k.key), v, "{}", k.key);
        }
        let m = parse(&mode_text("Mine", &r)).unwrap();
        assert_eq!(m.details, r.details());
        assert!(m.kind.built_for().unwrap().map == "My 4v4.lvl");
        assert_eq!(m.kind, ModeKind::TeamVersus(r));
        // Without a map it goes with any.
        let m = parse(&mode_text("Any", &VersusRules::default())).unwrap();
        assert_eq!(m.kind.built_for(), None);
        assert_eq!(m.kind, ModeKind::TeamVersus(VersusRules::default()));
    }

    /// The mode that comes with the game has the usual rules.
    #[test]
    fn the_built_in_mode_is_the_usual_one() {
        let m = parse(include_str!("../../../assets/modes/team-versus.mode")).unwrap();
        assert_eq!(m.kind, ModeKind::TeamVersus(VersusRules::default()));
    }

    #[test]
    fn a_click_keeps_to_whole_steps_and_the_limits() {
        let k = |key| KNOBS.iter().find(|k| k.key == key).unwrap();
        let ready = k("ready time");
        assert_eq!(ready.stepped(1, true), 5);
        assert_eq!(ready.stepped(7, false), 5);
        assert_eq!(ready.stepped(5, false), 1);
        assert_eq!(ready.stepped(600, true), 600);
        assert_eq!(k("lives").stepped(1, false), 1);
        assert_eq!(k("bots").stepped(1, true), 0);
        assert_eq!(k("time limit").text(1800), "30:00 min");
        assert_eq!(k("time limit").text(0), "none");
        assert_eq!(k("bots").text(1), "yes");
    }
}
