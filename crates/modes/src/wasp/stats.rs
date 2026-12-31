//! What every pilot did in a round and in the match (owner, 2026-12-29: a
//! stats window as in Base Duel; 2026-12-31: everything there is to know about
//! a pilot and his team). The zone's record book keeps the same numbers under
//! the same names (`server::records`, "kw-...").

use super::scan::Upgrade;
use crate::wire::{Reader, Writer};

/// How a number is added up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sum {
    /// Added, of rounds and of a team.
    All,
    /// Of rounds; a team has what its pilots have: the most of them.
    Team,
    /// The most counts.
    Most,
}

/// How it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Count,
    /// Ticks.
    Time,
}

macro_rules! stats {
    ($($group:literal { $($name:ident = $text:literal, $sum:ident, $unit:ident;)+ })+) => {
        /// Every number kept of a pilot.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum Stat { $($($name),+),+ }
        impl Stat {
            pub const ALL: &'static [Stat] = &[$($(Stat::$name),+),+];
            /// The headings, and what is under each.
            pub const GROUPS: &'static [(&'static str, &'static [Stat])] =
                &[$(($group, &[$(Stat::$name),+])),+];
            const TEXTS: &'static [&'static str] = &[$($($text),+),+];
            const SUMS: &'static [Sum] = &[$($(Sum::$sum),+),+];
            const UNITS: &'static [Unit] = &[$($(Unit::$unit),+),+];
        }
    };
}

stats! {
    "Matches and rounds" {
        MatchesWon = "matches won", Team, Count;
        MatchesLost = "matches lost", Team, Count;
        FromBehind = "matches won from behind", Team, Count;
        MatchesDecided = "matches decided", All, Count;
        WonQueen = "rounds won by queen kills", Team, Count;
        WonCargo = "rounds won by cargo", Team, Count;
        WonFreighter = "rounds won by the freighter", Team, Count;
        WonTime = "rounds won on time", Team, Count;
        LostQueen = "rounds lost by queen kills", Team, Count;
        LostCargo = "rounds lost by cargo", Team, Count;
        LostFreighter = "rounds lost by the freighter", Team, Count;
        LostTime = "rounds lost on time", Team, Count;
        Drawn = "rounds nobody won", Team, Count;
        DecidedQueen = "last queen kill of a round", All, Count;
        DecidedCargo = "last pod of a round", All, Count;
        DecidedFreighter = "freighter pushed over the line", All, Count;
        PartQueen = "part in wins by queen kills", All, Count;
        PartCargo = "part in wins by cargo", All, Count;
        PartFreighter = "part in wins by the freighter", All, Count;
        GaveAway = "rounds given away with a pod", All, Count;
        Deathless = "rounds without dying", All, Count;
        LeftEarly = "times left during a match", All, Count;
    }
    "Roles" {
        AsQueen = "rounds as queen", All, Count;
        AsWorker = "rounds as worker", All, Count;
        WonAsQueen = "rounds won as queen", All, Count;
        WonAsWorker = "rounds won as worker", All, Count;
        LostHer = "rounds lost as queen by dying", All, Count;
        QueenTime = "queen time", All, Time;
        WorkerTime = "worker time", All, Time;
        LaserTime = "laser time", All, Time;
        MaceTime = "mace time", All, Time;
        SwordTime = "sword time", All, Time;
        DeadTime = "dead time", All, Time;
    }
    "Kills" {
        KilledQueens = "queens killed", All, Count;
        KilledWarriors = "warriors killed", All, Count;
        KilledWorkers = "workers killed", All, Count;
        KillsDash = "kills with the dash", All, Count;
        KillsLaser = "kills with the laser", All, Count;
        KillsMace = "kills with the mace", All, Count;
        KillsSword = "kills with the sword", All, Count;
        KilledCarriers = "pod carriers killed", All, Count;
        KilledPushers = "ships killed at the freighter", All, Count;
        Saves = "own blockers saved", All, Count;
        FirstKills = "first kill of a round", All, Count;
        Doubles = "double kills", All, Count;
        Streak = "most kills in one life", Most, Count;
        Attacks = "attacks", All, Count;
        Stopped = "attacks stopped by a shield", All, Count;
    }
    "Deaths" {
        DeathsQueen = "deaths as queen", All, Count;
        DeathsWarrior = "deaths as warrior", All, Count;
        DeathsWorker = "deaths as worker", All, Count;
        ByQueens = "killed by a queen", All, Count;
        ByWarriors = "killed by a warrior", All, Count;
        WithPod = "deaths with a pod", All, Count;
        Burnt = "burnt at the freighter", All, Count;
        ShieldStops = "attacks stopped with the shield", All, Count;
    }
    "Cargo" {
        Delivered = "pods flown home", All, Count;
        Thrown = "pods thrown home", All, Count;
        Gifts = "pods given to the enemy", All, Count;
        Picked = "pods picked up", All, Count;
        Dropped = "pods dropped", All, Count;
        Passes = "passes", All, Count;
        Catches = "catches", All, Count;
        Knocked = "enemy throws knocked away", All, Count;
        PodTime = "pod time", All, Time;
    }
    "Stations" {
        Claims = "stations claimed", All, Count;
        Taken = "stations taken from the enemy", All, Count;
        GotLaser = "laser upgrades", All, Count;
        GotMace = "mace upgrades", All, Count;
        GotSword = "sword upgrades", All, Count;
        GotSpeed = "speed upgrades", All, Count;
        GotShield = "shield upgrades", All, Count;
        PutOut = "put out of a station", All, Count;
    }
    "Freighter" {
        PushTime = "push time", All, Time;
        PushTiles = "tiles pushed", All, Count;
        Docked = "times docked", All, Count;
        Blocks = "freighter blocks", All, Count;
        Saved = "blocks survived", All, Count;
    }
}

pub const COUNT: usize = Stat::ALL.len();

impl Stat {
    pub fn text(self) -> &'static str {
        Stat::TEXTS[self as usize]
    }

    /// Its name in the record book.
    pub fn name(self) -> String {
        format!("kw-{}", self.text().replace(' ', "-"))
    }

    pub fn sum(self) -> Sum {
        Stat::SUMS[self as usize]
    }

    pub fn unit(self) -> Unit {
        Stat::UNITS[self as usize]
    }

    /// `n` of it, as it is shown.
    pub fn show(self, n: u32) -> String {
        match self.unit() {
            Unit::Count => n.to_string(),
            Unit::Time => seconds(n),
        }
    }

    pub fn upgrade(u: Upgrade) -> Stat {
        match u {
            Upgrade::Laser => Stat::GotLaser,
            Upgrade::Mace => Stat::GotMace,
            Upgrade::Sword => Stat::GotSword,
            Upgrade::Speed => Stat::GotSpeed,
            Upgrade::Shield => Stat::GotShield,
        }
    }
}

/// Won so, lost so; decided it so, and had a part in it.
pub type Results = (Stat, Stat, Option<(Stat, Stat)>);

/// How a round ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum How {
    Queen,
    Cargo,
    Freighter,
    Time,
    Nobody,
}

impl How {
    pub const ALL: [How; 5] = [
        How::Queen,
        How::Cargo,
        How::Freighter,
        How::Time,
        How::Nobody,
    ];

    /// "Blue ...".
    pub fn text(self) -> &'static str {
        match self {
            How::Queen => "killed the queen three times",
            How::Cargo => "filled all cargo bays",
            How::Freighter => "brought the freighter home",
            How::Time => "was ahead when time ran out",
            How::Nobody => "nobody won",
        }
    }

    /// What the pilot did who decided it.
    pub fn deed(self) -> &'static str {
        match self {
            How::Queen => "last queen kill",
            How::Cargo => "last pod",
            How::Freighter => "at the freighter",
            How::Time | How::Nobody => "",
        }
    }

    pub fn stats(self) -> Option<Results> {
        use Stat::*;
        Some(match self {
            How::Queen => (WonQueen, LostQueen, Some((DecidedQueen, PartQueen))),
            How::Cargo => (WonCargo, LostCargo, Some((DecidedCargo, PartCargo))),
            How::Freighter => (
                WonFreighter,
                LostFreighter,
                Some((DecidedFreighter, PartFreighter)),
            ),
            How::Time => (WonTime, LostTime, None),
            How::Nobody => return None,
        })
    }
}

/// A round that is over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub winner: Option<u16>,
    pub how: How,
    /// Who decided it.
    pub by: Option<String>,
    pub ticks: u32,
}

impl Round {
    /// "Blue filled all cargo bays (last pod: Ann) in 2:31".
    pub fn text(&self) -> String {
        let time = seconds(self.ticks);
        let Some(w) = self.winner else {
            return format!("nobody won in {time}");
        };
        let by = match &self.by {
            Some(n) => format!(" ({}: {n})", self.how.deed()),
            None => String::new(),
        };
        let team = super::game::TEAMS[usize::from(w == 1)];
        format!("{team} {}{by} in {time}", self.how.text())
    }
}

/// One pilot's (or a team's) numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: u16,
    pub name: String,
    pub team: u16,
    /// Ticks in play.
    pub ticks: u32,
    pub left: bool,
    n: [u32; COUNT],
}

impl Default for Line {
    fn default() -> Self {
        Line {
            id: 0,
            name: String::new(),
            team: 0,
            ticks: 0,
            left: false,
            n: [0; COUNT],
        }
    }
}

impl Line {
    pub fn get(&self, s: Stat) -> u32 {
        self.n[s as usize]
    }

    /// `n` more; a best only grows to it.
    pub fn gain(&mut self, s: Stat, n: u32) {
        let v = &mut self.n[s as usize];
        *v = match s.sum() {
            Sum::Most => (*v).max(n),
            _ => v.saturating_add(n),
        };
    }

    pub fn of(&self, all: &[Stat]) -> u32 {
        all.iter().fold(0, |s, x| s.saturating_add(self.get(*x)))
    }

    /// Other rounds of his; or, `team`, another pilot's of his team.
    fn add(&mut self, o: &Line, team: bool) {
        self.ticks = self.ticks.saturating_add(o.ticks);
        for &s in Stat::ALL {
            let n = o.get(s);
            if team && s.sum() == Sum::Team {
                self.n[s as usize] = self.get(s).max(n);
            } else {
                self.gain(s, n);
            }
        }
    }

    pub fn kills(&self) -> u32 {
        self.of(&[
            Stat::KilledQueens,
            Stat::KilledWarriors,
            Stat::KilledWorkers,
        ])
    }

    pub fn deaths(&self) -> u32 {
        self.of(&[Stat::DeathsQueen, Stat::DeathsWarrior, Stat::DeathsWorker])
    }

    pub fn pods(&self) -> u32 {
        self.of(&[Stat::Delivered, Stat::Thrown])
    }

    pub fn upgrades(&self) -> u32 {
        self.of(&Upgrade::ALL.map(Stat::upgrade))
    }

    pub fn won(&self) -> u32 {
        use Stat::*;
        self.of(&[WonQueen, WonCargo, WonFreighter, WonTime])
    }

    pub fn lost(&self) -> u32 {
        use Stat::*;
        self.of(&[LostQueen, LostCargo, LostFreighter, LostTime])
    }

    pub fn decided(&self) -> u32 {
        use Stat::*;
        self.of(&[DecidedQueen, DecidedCargo, DecidedFreighter])
    }

    /// As a warrior.
    pub fn armed(&self) -> u32 {
        self.of(&[Stat::LaserTime, Stat::MaceTime, Stat::SwordTime])
    }

    /// Of 100 attacks, how many killed.
    pub fn accuracy(&self) -> u32 {
        (self.kills().saturating_mul(100))
            .checked_div(self.get(Stat::Attacks))
            .unwrap_or(0)
            .min(100)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub lines: Vec<Line>,
    pub ticks: u32,
    pub winner: Option<u16>,
    /// Those that are over.
    pub rounds: Vec<Round>,
}

type Best = (&'static str, fn(&Line) -> u32, fn(u32) -> String);

/// Lines and rounds told of one table.
const MOST_LINES: usize = 120;
const MOST_ROUNDS: usize = 100;

impl Table {
    /// Player `id`'s line on team `team`; a new one when he has none.
    pub fn line(&mut self, id: u16, team: u16, name: &dyn Fn(u16) -> String) -> &mut Line {
        let at = (self.lines.iter()).position(|l| l.id == id && l.team == team && !l.left);
        let at = at.unwrap_or_else(|| {
            self.lines.push(Line {
                id,
                team,
                name: name(id),
                ..Line::default()
            });
            self.lines.len() - 1
        });
        &mut self.lines[at]
    }

    pub fn total(&self, team: u16) -> Line {
        let mut t = Line {
            name: "Team".into(),
            team,
            ..Line::default()
        };
        for l in self.lines.iter().filter(|l| l.team == team) {
            t.add(l, true);
        }
        t
    }

    /// A round's numbers added to the match's.
    fn join(&mut self, round: &Table) {
        self.ticks += round.ticks;
        self.rounds.extend(round.rounds.iter().cloned());
        for l in &round.lines {
            let same = |m: &&mut Line| (m.id, m.team, &m.name) == (l.id, l.team, &l.name);
            match self.lines.iter_mut().find(same) {
                Some(m) => {
                    m.add(l, false);
                    m.left = l.left;
                }
                None => self.lines.push(l.clone()),
            }
        }
    }

    /// Rounds won by each team.
    pub fn score(&self) -> [usize; 2] {
        [0, 1].map(|t| (self.rounds.iter()).filter(|r| r.winner == Some(t)).count())
    }

    /// The winning team first, then who did most.
    pub fn sorted(&self) -> Vec<&Line> {
        let worth = |l: &Line| {
            l.kills()
                + 2 * l.get(Stat::KilledQueens)
                + 3 * l.decided()
                + l.pods()
                + l.get(Stat::Claims)
                + l.get(Stat::PushTime) / 500
        };
        let mut v: Vec<&Line> = self.lines.iter().collect();
        v.sort_by_key(|l| {
            let lost = Some(l.team) != self.winner;
            (lost, l.team, std::cmp::Reverse(worth(l)), l.id)
        });
        v
    }

    /// Who was best at what; nothing where nobody did it.
    pub fn highlights(&self) -> Vec<String> {
        let plain = |v: u32| v.to_string();
        let list: [Best; 13] = [
            ("Decided most rounds", Line::decided, plain),
            ("Most kills", Line::kills, plain),
            ("Most queen kills", |l| l.get(Stat::KilledQueens), plain),
            ("Best streak", |l| l.get(Stat::Streak), plain),
            ("Most pods home", Line::pods, plain),
            ("Longest pushing", |l| l.get(Stat::PushTime), seconds),
            ("Most blocks", |l| l.get(Stat::Blocks), plain),
            ("Most claims", |l| l.get(Stat::Claims), plain),
            ("Best shield", |l| l.get(Stat::ShieldStops), plain),
            ("Most passes", |l| l.get(Stat::Passes), plain),
            ("Most throws stopped", |l| l.get(Stat::Knocked), plain),
            ("Most deaths", Line::deaths, plain),
            (
                "Most generous",
                |l| l.get(Stat::Gifts),
                |v| format!("{v} into the enemy's hive"),
            ),
        ];
        let mut out = Vec::new();
        for (label, get, show) in list {
            let best = self.lines.iter().map(get).max().unwrap_or(0);
            if best == 0 {
                continue;
            }
            let names: Vec<&str> = (self.lines.iter())
                .filter(|l| get(l) == best)
                .map(|l| l.name.as_str())
                .collect();
            let mut who = names[..names.len().min(3)].join(", ");
            if names.len() > 3 {
                who += &format!(" +{} more", names.len() - 3);
            }
            out.push(format!("{label:<20}: {who} ({})", show(best)));
        }
        out
    }

    /// For the wire: what is there, and nothing of what is 0.
    pub fn told(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u32(self.ticks);
        w.u8(self.winner.map_or(2, |t| t as u8));
        w.u8(self.rounds.len().min(MOST_ROUNDS) as u8);
        for r in self.rounds.iter().take(MOST_ROUNDS) {
            w.u8(r.winner.map_or(2, |t| t as u8));
            w.u8(r.how as u8);
            w.u32(r.ticks);
            w.text(r.by.as_deref().unwrap_or(""));
        }
        w.u8(self.lines.len().min(MOST_LINES) as u8);
        for l in self.lines.iter().take(MOST_LINES) {
            w.u16(l.id);
            w.text(&l.name);
            w.u8(l.team as u8 | u8::from(l.left) << 1);
            w.u32(l.ticks);
            let some: Vec<Stat> = (Stat::ALL.iter().copied())
                .filter(|s| l.get(*s) > 0)
                .collect();
            w.u8(some.len() as u8);
            for s in some {
                w.u8(s as u8);
                w.u32(l.get(s));
            }
        }
        w.0
    }

    /// `here`: a player of the host's, on this computer.
    pub fn hear(b: &[u8], here: &dyn Fn(u16) -> Option<u16>) -> Option<Table> {
        let mut r = Reader { left: b, ids: here };
        let team = |n: u8| (n < 2).then_some(u16::from(n));
        let mut t = Table {
            ticks: r.u32()?,
            winner: team(r.u8()?),
            ..Table::default()
        };
        for _ in 0..r.u8()? {
            t.rounds.push(Round {
                winner: team(r.u8()?),
                how: *How::ALL.get(r.u8()? as usize)?,
                ticks: r.u32()?,
                by: Some(r.text()?).filter(|n| !n.is_empty()),
            });
        }
        for _ in 0..r.u8()? {
            let id = r.id()?.unwrap_or(u16::MAX);
            let name = r.text()?;
            let bits = r.u8()?;
            let mut l = Line {
                id,
                name,
                team: u16::from(bits & 1),
                left: bits & 2 != 0,
                ticks: r.u32()?,
                ..Line::default()
            };
            for _ in 0..r.u8()? {
                let s = *Stat::ALL.get(r.u8()? as usize)?;
                l.n[s as usize] = r.u32()?.min(1 << 24);
            }
            t.lines.push(l);
        }
        r.left.is_empty().then_some(t)
    }
}

/// "1:05" from ticks.
pub fn seconds(ticks: u32) -> String {
    format!("{}:{:02}", ticks / 6000, ticks / 100 % 60)
}

/// The numbers of the running match and the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recorder {
    pub last_match: Option<Table>,
    /// All rounds so far, the running one too.
    pub this_match: Option<Table>,
    pub last_round: Option<Table>,
    /// The rounds before this one, and this one.
    before: Table,
    pub(super) round: Table,
    /// What was gained on this tick, for the zone's record book.
    pub fresh: Vec<(u16, Stat, u32)>,
}

impl Recorder {
    pub fn match_begins(&mut self) {
        (self.before, self.round) = Default::default();
        self.this_match = Some(Table::default());
    }

    pub fn round_begins(&mut self) {
        self.round = Table::default();
    }

    /// Player `id` left team or arena; `now`: the team he is on now.
    pub(super) fn gone(&mut self, id: u16, now: Option<u16>) {
        for l in (self.round.lines.iter_mut()).chain(&mut self.before.lines) {
            if l.id == id && Some(l.team) != now {
                l.left = true;
            }
        }
    }

    /// Bring the match's table up to date.
    pub fn sum(&mut self) {
        if let Some(t) = &mut self.this_match {
            *t = self.before.clone();
            t.join(&self.round);
        }
    }

    pub fn round_ends(&mut self, winner: Option<u16>, how: How, by: Option<String>) {
        self.round.winner = winner;
        self.round.rounds = vec![Round {
            winner,
            how,
            by,
            ticks: self.round.ticks,
        }];
        self.last_round = Some(self.round.clone());
        self.before.join(&self.round);
        self.round = Table::default();
        self.sum();
    }

    /// `winner` `None`: given up.
    pub fn match_ends(&mut self, winner: Option<u16>) {
        if let Some(mut t) = self.this_match.take() {
            if winner.is_some() {
                t.winner = winner;
                self.last_match = Some(t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(id: u16) -> String {
        format!("P{id}")
    }

    #[test]
    fn rounds_add_up_to_a_match() {
        let mut r = Recorder::default();
        r.match_begins();
        for round in 0..2 {
            r.round_begins();
            let l = r.round.line(3, 1, &name);
            l.gain(Stat::KilledQueens, 1);
            l.gain(Stat::KilledWorkers, 1);
            l.gain(Stat::Streak, 2 - round);
            l.gain(Stat::WonQueen, 1);
            r.round.line(5, 1, &name).gain(Stat::WonQueen, 1);
            r.round.line(4, 0, &name).gain(Stat::Delivered, 5 + round);
            r.round.ticks = 1000;
            r.sum();
            r.round_ends(Some(1), How::Queen, Some("P3".into()));
        }
        let t = r.this_match.clone().unwrap();
        assert_eq!((t.ticks, t.lines.len()), (2000, 3));
        let blue = t.total(1);
        assert_eq!((blue.kills(), blue.get(Stat::KilledQueens)), (4, 2));
        assert_eq!(blue.get(Stat::Streak), 2, "the best, not the sum");
        assert_eq!(blue.won(), 2, "both had it, the team won two");
        assert_eq!((t.total(0).pods(), t.score()), (11, [0, 2]));
        assert_eq!(r.last_round.as_ref().unwrap().total(0).pods(), 6);
        r.match_ends(Some(1));
        assert!(r.this_match.is_none());
        let t = r.last_match.unwrap();
        assert_eq!(t.sorted()[0].name, "P3");
        assert_eq!(t.highlights()[0], "Most kills          : P3 (4)");
        assert!(!t.highlights().iter().any(|h| h.contains("blocks")));
        assert_eq!(
            t.rounds[0].text(),
            "Blue killed the queen three times (last queen kill: P3) in 0:10"
        );
    }

    #[test]
    fn numbers_survive_the_wire() {
        let mut t = Table {
            ticks: 700,
            winner: Some(1),
            ..Table::default()
        };
        for (i, &s) in Stat::ALL.iter().enumerate() {
            t.line(i as u16 % 3, 1, &name).gain(s, i as u32 + 1);
        }
        t.lines[1].left = true;
        for how in How::ALL {
            t.rounds.push(Round {
                winner: (how != How::Nobody).then_some(0),
                how,
                by: (how == How::Cargo).then(|| "P2".into()),
                ticks: 9,
            });
        }
        let b = t.told();
        assert_eq!(Table::hear(&b, &Some), Some(t.clone()));
        for n in 0..b.len() {
            assert_eq!(Table::hear(&b[..n], &Some), None);
        }
        // Ids are the host's.
        let t = Table::hear(&b, &|id| Some(id + 7)).unwrap();
        assert_eq!(t.lines[0].id, 7);
    }

    #[test]
    fn every_number_has_its_place() {
        let n: usize = Stat::GROUPS.iter().map(|g| g.1.len()).sum();
        assert_eq!((n, Stat::TEXTS.len()), (COUNT, COUNT));
        const { assert!(COUNT < 256) };
        let mut names: Vec<String> = Stat::ALL.iter().map(|s| s.name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), COUNT);
    }
}
