//! The records of a zone (owner, 2026-12-24): pilots, one pilot, matches,
//! one match. In a LAN beacon the host's computer tells them; in the hangar
//! (Data Terminal > Pilot records) the zones this player hosted are read
//! from their books.

use crate::lan::witness::Checked;
use crate::ui::{self, BitmapFont, TextColour};
use crate::world_records;
use accounts::results::{Played, Told};
use macroquad::prelude::*;
use modes::versus_stats;
use modes::wasp::stats as wasp;
use net::player::Id;
use server::records::{Entrant, Head, Mark, Match, Number, Pilot, Record, Stats, View, KING};
use sim::settings::ShipKind;
use wasp::Stat;

const COLUMNS: usize = 90;
/// Lines shown before they scroll.
const ROWS: usize = 26;
pub const LABEL: &str = "Records";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// Hangar: the zones hosted here.
    Zones,
    Pilots,
    Pilot(String),
    Matches,
    Match(u32),
    /// What our own check of it all said.
    Check,
    /// This pilot in all zones, and one match of his there.
    World(String),
    WorldGame(Id),
}

/// What a click does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    Close,
    Go(Page),
    Zone(usize),
    /// This season (true) or all time.
    Season(bool),
    NextArena,
    /// Check the whole record ourselves.
    Check,
    /// All of a pilot's numbers in a match, or no longer.
    Open(String),
}

/// What the window needs from outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Hangar: the zone of this line was chosen.
    Zone(usize),
    Match(u32),
    Check,
    World(String),
    WorldGame(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub colour: TextColour,
    pub hit: Option<Hit>,
}

pub fn line(text: String) -> Line {
    Line {
        text,
        colour: TextColour::Green,
        hit: None,
    }
}

pub fn heading(text: &str) -> Line {
    Line {
        colour: TextColour::Pink,
        ..line(text.to_owned())
    }
}

pub struct RecordsWindow {
    pub open: bool,
    /// Opened in the hangar: it has the keys and the mouse to itself.
    pub hangar: bool,
    page: Page,
    season: bool,
    /// `None`: all arenas together.
    arena: Option<usize>,
    scroll: usize,
    zones: Vec<String>,
    /// In the hangar: our own pilots.
    pub pilots: Vec<String>,
    /// This zone knows pilots, and their directories other zones.
    pub online: bool,
    world: Option<Result<Told, String>>,
    whose: String,
    world_game: Option<Result<Option<Played>, String>>,
    view: Option<View>,
    a_match: Option<Match>,
    /// Whose numbers in it are shown.
    unfolded: Option<String>,
    checked: Option<Checked>,
    /// What our game found wrong with this record, now or earlier (seconds
    /// since 1970, in words).
    pub faults: Vec<(u64, String)>,
    /// Said instead when nothing comes.
    problem: Option<String>,
}

impl Default for RecordsWindow {
    fn default() -> Self {
        RecordsWindow {
            open: false,
            hangar: false,
            page: Page::Pilots,
            season: true,
            arena: None,
            scroll: 0,
            zones: Vec::new(),
            pilots: Vec::new(),
            online: false,
            world: None,
            whose: String::new(),
            world_game: None,
            view: None,
            a_match: None,
            unfolded: None,
            checked: None,
            faults: Vec::new(),
            problem: None,
        }
    }
}

/// "3:07:45", "7:45": hours, minutes, seconds.
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "12h 05m", for long times.
pub fn hours(ticks: u64) -> String {
    let m = ticks / 6000;
    format!("{}h {:02}m", m / 60, m % 60)
}

/// Seconds since 1970.
pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

pub fn date(seconds: u64) -> String {
    use chrono::TimeZone;
    let t = i64::try_from(seconds).unwrap_or(0);
    match chrono::Local.timestamp_opt(t, 0) {
        chrono::LocalResult::Single(t) => t.format("%Y-%m-%d %H:%M").to_string(),
        _ => "?".into(),
    }
}

/// `text` at most `n` letters long.
pub fn cut(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

/// "K / D" to two places, deaths counted as one at least.
pub fn ratio(kills: u64, deaths: u64) -> String {
    format!("{:.2}", kills as f64 / deaths.max(1) as f64)
}

fn won_lost(r: &Record<String>) -> (u64, u64) {
    let s = |a, b, c| r.stats.get(a) + r.stats.get(b) + r.stats.get(c);
    (
        s(Number::MatchesWon, Number::RoundsWon, Number::GamesWon)
            + r.stats.get(Number::KingWon)
            + r.stats.get(Number::TvMatchesWon),
        s(Number::MatchesLost, Number::RoundsLost, Number::GamesLost)
            + r.stats.get(Number::KingLost)
            + r.stats.get(Number::TvMatchesLost),
    )
}

const PILOTS_HEAD: &str =
    "Pilot                 K     D   K/D | Bots K     D | Streak   Damage   Won-Lost     Time";

fn pilot_row(name: &str, r: &Record<String>) -> String {
    let n = |x| r.stats.get(x);
    let (won, lost) = won_lost(r);
    let (k, d) = (n(Number::KillsPeople), n(Number::DeathsPeople));
    format!(
        "{:<18}{k:>5} {d:>5} {:>5} |{:>7} {:>5} |{:>7} {:>8}  {:>9} {:>8}",
        cut(name, 18),
        ratio(k, d),
        n(Number::KillsBots),
        n(Number::DeathsBots),
        n(Number::Streak),
        n(Number::Given),
        format!("{won}-{lost}"),
        hours(n(Number::Played)),
    )
}

const WEAPONS: [&str; 6] = ["Bullets", "Bombs", "Mines", "Thors", "Bursts", "Shrapnel"];

/// `sure`: his kills on people and bots of all time, confirmed and all.
fn pilot_lines(p: &Pilot, r: &Record<String>, sure: [(u64, u64); 2]) -> Vec<Line> {
    let n = |x| r.stats.get(x);
    let mut out = vec![
        line(format!("Last seen {}", date(p.seen))),
        line(format!(
            "Played {}, watched {}",
            hours(n(Number::Played)),
            hours(n(Number::Watched))
        )),
        line(String::new()),
        heading("Fighting              Kills   Deaths    K/D"),
    ];
    for (who, k, d) in [
        ("People", Number::KillsPeople, Number::DeathsPeople),
        ("Bots", Number::KillsBots, Number::DeathsBots),
    ] {
        let (k, d) = (n(k), n(d));
        out.push(line(format!("{who:<18}{k:>9}{d:>9}{:>7}", ratio(k, d))));
    }
    let [(people, of_people), (bots, of_bots)] = sure;
    out.push(line(format!(
        "Confirmed by others than the host: {people} of {of_people} on people, {bots} of {of_bots} on bots (all time)"
    )));
    out.push(line(format!(
        "Best streak {}   Team kills {}   Own fault {}",
        n(Number::Streak),
        n(Number::TeamKills),
        n(Number::DeathsOwn)
    )));
    out.push(line(format!(
        "Damage given {}   taken {}   Repels {}   Rides {}   Riders {}",
        n(Number::Given),
        n(Number::Taken),
        n(Number::Repels),
        n(Number::Rides),
        n(Number::Riders)
    )));
    out.push(line(format!(
        "Greens {}   Bricks {}   Rockets {}   Decoys {}   Portals {}",
        n(Number::Greens),
        n(Number::Bricks),
        n(Number::Rockets),
        n(Number::Decoys),
        n(Number::Portals)
    )));
    out.push(line(String::new()));
    out.push(heading(
        "Weapon                Shots     Hits  Kills with it",
    ));
    for (i, w) in WEAPONS.iter().enumerate() {
        let of = |first: Number| n(first.row(i));
        let (shots, hits, kills) = (
            of(Number::ShotsBullet),
            of(Number::HitsBullet),
            of(Number::WithBullet),
        );
        // Shrapnel isn't shot, it comes out of bombs.
        let shots = if i == 5 {
            "-".into()
        } else {
            shots.to_string()
        };
        out.push(line(format!("{w:<18}{shots:>9}{hits:>9}{kills:>15}")));
    }
    out.push(line(String::new()));
    out.push(heading("Ship                   Time    Kills   Deaths"));
    for (i, ship) in ShipKind::ALL.iter().enumerate() {
        let of = |first: Number| n(first.row(i));
        let time = of(Number::TimeShip1);
        if time > 0 {
            out.push(line(format!(
                "{:<18}{:>9}{:>9}{:>9}",
                format!("{ship:?}"),
                hours(time),
                of(Number::KillsShip1),
                of(Number::DeathsShip1)
            )));
        }
    }
    out.push(line(String::new()));
    out.push(heading("Flags and games"));
    out.push(line(format!(
        "Flags taken {}   dropped {}   claimed {}   carried for {}",
        n(Number::FlagsTaken),
        n(Number::FlagsDropped),
        n(Number::FlagsClaimed),
        clock(n(Number::FlagTime) / 100)
    )));
    // (Killer Wasp's are among them, and have their own place below.)
    let wasp = wasp_line(&r.stats, "", 0);
    let but = |x, w: u32| n(x).saturating_sub(w.into());
    let (won, lost) = (wasp.get(Stat::MatchesWon), wasp.get(Stat::MatchesLost));
    for (what, won, lost) in [
        ("Flag games", n(Number::GamesWon), n(Number::GamesLost)),
        (
            "Turf rounds",
            but(Number::RoundsWon, wasp.won()),
            but(Number::RoundsLost, wasp.lost()),
        ),
        (
            "Base Duels",
            but(Number::MatchesWon, won),
            but(Number::MatchesLost, lost),
        ),
        (
            "Base Duel rounds",
            n(Number::DuelsWon),
            n(Number::DuelsLost),
        ),
    ] {
        if won + lost > 0 {
            out.push(line(format!("{what:<18} won {won:<6} lost {lost}")));
        }
    }
    let rounds = n(Number::KingRounds) + n(Number::KingWon) + n(Number::CrownsBack);
    if rounds > 0 {
        out.push(line(String::new()));
        out.push(heading("King of the Hill"));
        out.push(line(format!(
            "Rounds played {}   won {}   points won {}",
            n(Number::KingRounds),
            n(Number::KingWon),
            n(Number::KingPoints)
        )));
        out.push(line(format!(
            "Crowns earned back {}   lost by dying {}, by time {}, by leaving {}",
            n(Number::CrownsBack),
            n(Number::CrownsDied),
            n(Number::CrownsExpired),
            n(Number::CrownsLeft)
        )));
        out.push(line(format!(
            "Killed with a crown: people {}, bots {}   Kills while crowned {}",
            n(Number::CrownKills),
            n(Number::CrownKillsBots),
            n(Number::CrownedKills)
        )));
        out.push(line(format!(
            "Time with a crown {}   longest {}",
            hours(n(Number::CrownTime)),
            clock(n(Number::Reign) / 100)
        )));
    }
    if n(Number::Tags) > 0 {
        out.push(line(format!("Warp-in tiles touched {}", n(Number::Tags))));
    }
    for mode in [WASP, VERSUS] {
        let all = mode_numbers(mode, &r.stats, None);
        if !all.is_empty() {
            out.push(line(String::new()));
            out.push(heading(&format!("{mode} ====")));
            if mode == VERSUS {
                out.push(line(format!("  Rating {}", rating(p))));
            }
            out.extend(all);
        }
    }
    let mut beaten: Vec<(&String, &u32)> = r.beaten.iter().collect();
    beaten.sort_by_key(|b| std::cmp::Reverse(b.1));
    if !beaten.is_empty() {
        out.push(line(String::new()));
        out.push(heading("Beat most"));
        out.extend((beaten.iter().take(10)).map(|(who, k)| line(format!("{who:<24}{k:>6}"))));
    }
    out
}

/// The modes whose own numbers are kept: their matches' kind.
const WASP: &str = "Killer Wasp";
const VERSUS: &str = "Team versus";

/// What the book has of a pilot's Killer Wasp, as the mode itself keeps it.
fn wasp_line(s: &Stats, name: &str, team: u16) -> wasp::Line {
    let small = |n: u64| n.min(u32::MAX.into()) as u32;
    let mut l = wasp::Line::default();
    (l.name, l.team) = (name.to_owned(), team);
    l.ticks = small(s.get(Number::Played));
    for &x in Stat::ALL {
        l.gain(x, small(s.get(Number::KwMatchesWon.row(x as usize))));
    }
    l
}

/// Every number of that mode he has, two in a line; with `team`, his team's
/// behind them.
fn mode_numbers(mode: &str, s: &Stats, team: Option<&Stats>) -> Vec<Line> {
    const HALF: usize = COLUMNS / 2;
    type Group = (&'static str, Vec<(&'static str, Number, bool)>);
    let groups: Vec<Group> = match mode {
        WASP => (Stat::GROUPS.iter())
            .map(|(head, all)| {
                let one = |s: &Stat| {
                    let number = Number::KwMatchesWon.row(*s as usize);
                    (s.text(), number, s.unit() == wasp::Unit::Time)
                };
                (*head, all.iter().map(one).collect())
            })
            .collect(),
        _ => {
            let all = versus_stats::NUMBERS.iter().enumerate();
            let one = |(i, n): (usize, &'static &'static str)| {
                (*n, Number::TvMatchesWon.row(i), n.ends_with(" time"))
            };
            vec![("Numbers", all.map(one).collect())]
        }
    };
    let mut out = Vec::new();
    for (head, all) in groups {
        let show = |s: &Stats, x: Number, time: bool| match time {
            true => clock(s.get(x) / 100),
            false => s.get(x).to_string(),
        };
        let some: Vec<String> = (all.iter())
            .filter(|(_, x, _)| s.get(*x) + team.map_or(0, |t| t.get(*x)) > 0)
            .map(|&(text, x, time)| {
                let team = team.map_or(String::new(), |t| show(t, x, time));
                format!("  {:<30}{:>6} {team:>6}", cut(text, 30), show(s, x, time))
            })
            .collect();
        if some.is_empty() {
            continue;
        }
        out.push(heading(head));
        out.extend(some.chunks(2).map(|two| {
            let last = two.get(1).map_or("", |t| t);
            line(format!("{:<HALF$}{last}", two[0]).trim_end().to_owned())
        }));
    }
    out
}

/// His Team versus rating: the highest, if he has one in several arenas.
fn rating(p: &Pilot) -> i64 {
    let of = |r: &Record<String>| {
        let n = |x| r.stats.get(x);
        let seen = n(Number::TvRatedKills) + n(Number::TvRatedDeaths);
        let r = modes::rating::Rating::new(n(Number::TvRatingWon), n(Number::TvRatingLost), seen);
        (seen > 0).then_some(r.points)
    };
    let all = p.all.values().filter_map(of).max();
    all.unwrap_or(modes::rating::START)
}

/// How sure a match is: in a list, and in words.
fn sure(m: Mark) -> (&'static str, &'static str) {
    match m {
        Mark::Everyone => ("all", "Confirmed by everyone who was there."),
        Mark::Few => ("some", "Confirmed by some of those who were there."),
        Mark::Nobody => (
            "-",
            "Unconfirmed: nobody but the host was there, or nobody's game signed it.",
        ),
        Mark::Altered => ("ALTERED", "ALTERED after it was written. It doesn't count."),
        Mark::Odd => ("ODD", "ODD: it has numbers that can't be."),
    }
}

fn sure_colour(m: Mark) -> TextColour {
    match m {
        Mark::Altered | Mark::Odd => TextColour::Crimson,
        _ => TextColour::Green,
    }
}

fn match_row(h: &Head) -> String {
    format!(
        "{:<17}{:<17}{:<12}{:<22}{:>7} {:>6} {:>7}",
        date(h.start),
        cut(&h.arena_name, 16),
        cut(&h.kind, 11),
        cut(&h.result, 21),
        clock(h.seconds.into()),
        h.people,
        sure(h.mark).0
    )
}

const MATCHES_HEAD: &str =
    "When             Arena            Match       Result                 Length People  Signed";

fn match_lines(m: &Match, open: Option<&str>) -> Vec<Line> {
    let h = &m.head;
    let mut out = vec![
        line(format!(
            "{} in {}, {}, {} long",
            h.kind,
            h.arena_name,
            date(h.start),
            clock(h.seconds.into())
        )),
        line(format!(
            "Season {}   Zone version {}",
            h.season + 1,
            h.version
        )),
    ];
    if !h.result.is_empty() {
        out.push(Line {
            colour: TextColour::Yellow,
            ..line(h.result.clone())
        });
    }
    out.push(Line {
        colour: sure_colour(h.mark),
        ..line(sure(h.mark).1.into())
    });
    for (what, did) in [("Signed by", true), ("Not signed by", false)] {
        let who = m.signers.iter().filter(|s| s.1 == did);
        let names: Vec<&str> = who.map(|s| &s.0[..]).collect();
        if !names.is_empty() {
            out.push(line(format!("{what}: {}", names.join(", "))));
        }
    }
    let all: Vec<&Entrant> = m.entrants.iter().collect();
    out.extend(table(&h.kind, all, open));
    out.push(line(String::new()));
    if h.kind == KING {
        out.push(line(
            "Crown: kills of pilots who had a crown. King: 1 for the winner.".into(),
        ));
    }
    out.push(line(
        "(b): a bot. Bots have no records of their own.".into(),
    ));
    if !m.story.is_empty() {
        out.push(line(String::new()));
        out.push(heading("What happened to people, one by one"));
        let story = m.story.iter();
        out.extend(story.map(|(at, what)| line(format!("{:>8}  {what}", clock((*at).into())))));
    } else {
        // (Owner, 2026-12-25: final results only.)
        out.push(line(
            "What happened one by one is shown only until the session ends.".into(),
        ));
    }
    out
}

fn crown_kills(e: &Entrant) -> u64 {
    e.stats.get(Number::CrownKills) + e.stats.get(Number::CrownKillsBots)
}

/// Everybody's numbers in a match of that kind.
/// `open`: whose own numbers show below him, in modes that have some.
pub fn table(kind: &str, mut all: Vec<&Entrant>, open: Option<&str>) -> Vec<Line> {
    if matches!(kind, WASP | VERSUS) {
        return mode_table(kind, &all, open);
    }
    let king = kind == KING;
    let head = |who: String| {
        let last = if king { "Crown King" } else { "Flags Tags" };
        heading(&format!(
            "{who:<20}    K     D | Bots K     D |  Given  Taken  {last}    Time"
        ))
    };
    let mut out = Vec::new();
    if king {
        // Everybody for himself: one list, the king on top.
        all.sort_by_key(|e| std::cmp::Reverse((e.stats.get(Number::KingWon), crown_kills(e))));
        out.push(line(String::new()));
        out.push(head("Pilot".into()));
    }
    let mut team = None;
    for e in all {
        if !king && team != Some(e.team) {
            team = Some(e.team);
            out.push(line(String::new()));
            out.push(head(format!("Freq {}", e.team)));
        }
        out.push(entrant_row(e, king));
    }
    out
}

/// The same for a mode that keeps its own numbers.
fn mode_table(kind: &str, all: &[&Entrant], open: Option<&str>) -> Vec<Line> {
    let mut out = Vec::new();
    for team in [0, 1] {
        let his: Vec<&&Entrant> = all.iter().filter(|e| e.team == team).collect();
        if his.is_empty() {
            continue;
        }
        let wasp = kind == WASP;
        let name = match wasp {
            true => modes::wasp::game::TEAMS[usize::from(team)].to_owned(),
            false => format!("Freq {team}"),
        };
        let head = match wasp {
            true => format!(
                "{name:<20} Won Lost Decid|Kill Quee Dead|Pods Upgr Clai|Push Block Shield|  Time"
            ),
            false => format!(
                "{name:<20}  Kills  Died Alone Assist Forced|   Given   Taken|Left|    Time"
            ),
        };
        out.push(line(String::new()));
        out.push(heading(&head));
        let row = |e: &Entrant| {
            let n = |x| e.stats.get(x);
            let who = match e.bot {
                true => format!("{} (b)", cut(&e.name, 16)),
                false => cut(&e.name, 20),
            };
            if !wasp {
                return format!(
                    "{who:<20}{:>7}{:>6}{:>6}{:>7}{:>7}|{:>8}{:>8}|{:>4}|{:>8}",
                    n(Number::TvKills),
                    n(Number::TvDeaths),
                    n(Number::TvAlone),
                    n(Number::TvAssists),
                    n(Number::TvForced),
                    n(Number::TvGiven),
                    n(Number::TvTaken),
                    n(Number::TvLeft),
                    clock(n(Number::TvSeatTime) / 100),
                );
            }
            let l = wasp_line(&e.stats, "", 0);
            format!(
                "{who:<20}{:>4}{:>5}{:>6}|{:>4}{:>5}{:>5}|{:>4}{:>5}{:>5}|{:>4}{:>6}{:>7}|{:>6}",
                l.won(),
                l.lost(),
                l.decided(),
                l.kills(),
                l.get(Stat::KilledQueens),
                l.deaths(),
                l.pods(),
                l.upgrades(),
                l.get(Stat::Claims),
                clock(u64::from(l.get(Stat::PushTime)) / 100),
                l.get(Stat::Blocks),
                l.get(Stat::ShieldStops),
                clock(u64::from(l.ticks) / 100),
            )
        };
        for e in &his {
            out.push(Line {
                colour: match e.bot {
                    true => TextColour::Blue,
                    false => TextColour::Green,
                },
                hit: Some(Hit::Open(e.name.clone())),
                ..line(row(e))
            });
            if open == Some(&e.name[..]) {
                out.push(heading(&format!("  {} | his team", e.name)));
                out.extend(mode_numbers(kind, &e.stats, Some(&team_stats(kind, &his))));
                out.push(line(String::new()));
            }
        }
    }
    out.push(line("Click a pilot for everything about him.".into()));
    out
}

/// What a team did together.
fn team_stats(kind: &str, his: &[&&Entrant]) -> Stats {
    let mut out = Stats::default();
    if kind == WASP {
        let t = wasp::Table {
            lines: (his.iter())
                .map(|e| wasp_line(&e.stats, &e.name, 0))
                .collect(),
            ..Default::default()
        };
        let t = t.total(0);
        for &x in Stat::ALL {
            out.add(Number::KwMatchesWon.row(x as usize), t.get(x).into());
        }
        return out;
    }
    for i in 0..versus_stats::COUNT {
        let x = Number::TvMatchesWon.row(i);
        let all = his.iter().map(|e| e.stats.get(x));
        // (Won, lost or drawn is the team's, however many it has.)
        let n = match i < 3 {
            true => all.max().unwrap_or(0),
            false => all.sum(),
        };
        out.add(x, n);
    }
    out
}

/// `king`: with crowns in place of flags and tiles.
fn entrant_row(e: &Entrant, king: bool) -> Line {
    let n = |x| e.stats.get(x);
    let (a, b) = if king {
        (crown_kills(e), n(Number::KingWon))
    } else {
        let flags = n(Number::FlagsTaken) + n(Number::FlagsClaimed);
        (flags, n(Number::Tags))
    };
    let name = if e.bot {
        format!("{} (b)", cut(&e.name, 16))
    } else {
        cut(&e.name, 20)
    };
    let text = format!(
        "{name:<20}{:>5} {:>5} |{:>7} {:>5} |{:>7}{:>7}{:>7}{:>5}{:>8}",
        n(Number::KillsPeople),
        n(Number::DeathsPeople),
        n(Number::KillsBots),
        n(Number::DeathsBots),
        n(Number::Given),
        n(Number::Taken),
        a,
        b,
        clock(n(Number::Played) / 100),
    );
    Line {
        colour: if e.bot {
            TextColour::Blue
        } else {
            TextColour::Green
        },
        ..line(text)
    }
}

impl RecordsWindow {
    /// In a beacon.
    pub fn open_here(&mut self) {
        *self = RecordsWindow {
            open: true,
            ..Default::default()
        };
    }

    /// In the hangar: the zones hosted here.
    pub fn open_hangar(&mut self, zones: Vec<String>) {
        *self = RecordsWindow {
            open: true,
            hangar: true,
            page: Page::Zones,
            zones,
            ..Default::default()
        };
    }

    /// Whether there is nothing to show yet.
    pub fn waits(&self) -> bool {
        self.view.is_none() && self.problem.is_none()
    }

    /// Which match is waited for, if any.
    pub fn wants_match(&self) -> Option<u32> {
        match self.page {
            Page::Match(n) if self.a_match.is_none() => Some(n),
            _ => None,
        }
    }

    pub fn show(&mut self, view: Option<View>) {
        match view {
            Some(v) => {
                if self.arena.is_some_and(|a| a >= v.arenas.len()) {
                    self.arena = None;
                }
                self.view = Some(v);
                self.problem = None;
            }
            None => self.problem = Some("This zone's scores and records aren't kept.".into()),
        }
    }

    pub fn show_match(&mut self, n: u32, m: Option<Match>) {
        if self.page == Page::Match(n) {
            match m {
                Some(m) => self.a_match = Some(m),
                None => self.problem = Some("This match isn't in the records any more.".into()),
            }
        }
    }

    /// Everybody's record as chosen: the season or all time, one arena or
    /// all.
    fn pilots<'a>(&self, v: &'a View) -> Vec<(&'a Pilot, Record<String>)> {
        let mut out: Vec<(&Pilot, Record<String>)> = (v.pilots.iter())
            .map(|p| {
                let of = if self.season { &p.season } else { &p.all };
                let mut r = Record::default();
                for (_, one) in of
                    .iter()
                    .filter(|(a, _)| self.arena.is_none_or(|w| w == **a))
                {
                    r.merge(one);
                }
                (p, r)
            })
            .filter(|(_, r)| !r.is_empty())
            .collect();
        let key = |r: &Record<String>| {
            let n = |x| r.stats.get(x);
            (
                n(Number::KillsPeople),
                n(Number::KillsBots),
                n(Number::Played),
            )
        };
        out.sort_by_key(|(_, r)| std::cmp::Reverse(key(r)));
        out
    }

    pub fn title(&self) -> String {
        let zone = self.view.as_ref().map_or("", |v| &v.zone);
        match &self.page {
            Page::Zones => "Pilot records: zones hosted here, and your copies of others".into(),
            Page::Pilot(n) => format!("{zone}: {n}"),
            Page::Match(n) => format!("{zone}: match {}", n % 10_000_000),
            Page::Check => format!("{zone}: checked by your computer"),
            Page::World(n) => format!("{n} in all zones"),
            Page::WorldGame(_) => "A match, as its zone told it".into(),
            _ => format!("{zone}: records"),
        }
    }

    /// The clickable labels under the title; `true`: chosen.
    pub fn buttons(&self) -> Vec<(String, Hit, bool)> {
        let mut out = Vec::new();
        let mut add = |label: &str, hit, on| out.push((format!("[{label}]"), hit, on));
        let lists = matches!(self.page, Page::Pilots | Page::Matches);
        if lists {
            let pilots = self.page == Page::Pilots;
            add("Pilots", Hit::Go(Page::Pilots), pilots);
            add("Matches", Hit::Go(Page::Matches), !pilots);
        }
        match &self.page {
            Page::World(_) | Page::WorldGame(_) => add("Back", Hit::Go(self.behind()), false),
            Page::Pilot(_) => add("Back", Hit::Go(Page::Pilots), false),
            Page::Match(_) | Page::Check => add("Back", Hit::Go(Page::Matches), false),
            _ if lists && self.hangar => add("Zones", Hit::Go(Page::Zones), false),
            _ => {}
        }
        if let Page::Pilot(n) = &self.page {
            if self.online && !n.starts_with('^') {
                add("All zones", Hit::Go(Page::World(n.clone())), false);
            }
        }
        if matches!(self.page, Page::Pilots | Page::Pilot(_) | Page::World(_)) {
            add("This season", Hit::Season(true), self.season);
            add("All time", Hit::Season(false), !self.season);
        }
        if lists || matches!(self.page, Page::Pilot(_)) {
            let arenas = self.view.as_ref().map_or(&[][..], |v| &v.arenas);
            if arenas.len() > 1 {
                let name = self.arena.and_then(|a| arenas.get(a));
                let label = format!("Arena: {}", name.map_or("all", |n| n));
                add(&label, Hit::NextArena, self.arena.is_some());
            }
        }
        if lists && self.view.is_some() {
            add("Check", Hit::Check, self.checked.is_some());
        }
        add("Close", Hit::Close, false);
        out
    }

    pub fn lines(&self) -> Vec<Line> {
        if let Some(p) = &self.problem {
            return vec![line(p.clone())];
        }
        match (&self.page, &self.world, &self.world_game) {
            (Page::World(_), Some(Ok(t)), _) => return world_records::pilot_lines(t, self.season),
            (Page::WorldGame(_), _, Some(Ok(Some(g)))) => {
                return world_records::game_lines(g, self.unfolded.as_deref())
            }
            (Page::WorldGame(_), _, Some(Ok(None))) => {
                return vec![line(
                    "The directory doesn't keep that match any more.".into(),
                )]
            }
            (Page::World(_), Some(Err(e)), _) | (Page::WorldGame(_), _, Some(Err(e))) => {
                let all = ui::wrap_text(e, COLUMNS);
                return all.into_iter().map(line).collect();
            }
            (Page::World(_) | Page::WorldGame(_), ..) => {
                return vec![line("Asking your directory...".into())]
            }
            _ => {}
        }
        if self.page == Page::Zones {
            let own = self.pilots.iter().map(|n| Line {
                hit: Some(Hit::Go(Page::World(n.clone()))),
                ..line(format!("{n} in all zones"))
            });
            let mut own: Vec<Line> = own.collect();
            if !own.is_empty() {
                own.insert(0, heading("Your pilots, online"));
                own.push(line(String::new()));
                own.push(heading("Zones hosted here, and copies"));
            }
            if self.zones.is_empty() {
                own.extend(vec![
                    line("Nobody has a record yet.".into()),
                    line("Deploy a LAN beacon, and play in it with your friends.".into()),
                ]);
            }
            own.extend((self.zones.iter().enumerate()).map(|(i, z)| Line {
                hit: Some(Hit::Zone(i)),
                ..line(z.clone())
            }));
            return own;
        }
        let Some(v) = &self.view else {
            return vec![line("Waiting for the records...".into())];
        };
        let nothing = || vec![line("Nothing here yet.".into())];
        match &self.page {
            Page::Zones | Page::World(_) | Page::WorldGame(_) => Vec::new(),
            Page::Pilots => {
                let all = self.pilots(v);
                if all.is_empty() {
                    return nothing();
                }
                let rows = all.iter().map(|(p, r)| Line {
                    hit: Some(Hit::Go(Page::Pilot(p.name.clone()))),
                    ..line(pilot_row(&p.name, r))
                });
                std::iter::once(heading(PILOTS_HEAD)).chain(rows).collect()
            }
            Page::Pilot(name) => {
                let p = self.pilots(v).into_iter().find(|(p, _)| p.name == *name);
                p.map_or_else(nothing, |(p, r)| pilot_lines(p, &r, self.sure(p)))
            }
            Page::Matches => {
                let here = |h: &&Head| self.arena.is_none_or(|a| a == h.arena);
                let rows: Vec<Line> = (v.matches.iter().filter(here))
                    .map(|h| {
                        let mark = self.mark(h);
                        Line {
                            hit: Some(Hit::Go(Page::Match(h.number))),
                            colour: sure_colour(mark),
                            text: match_row(&Head { mark, ..h.clone() }),
                        }
                    })
                    .collect();
                if rows.is_empty() {
                    return nothing();
                }
                std::iter::once(heading(MATCHES_HEAD)).chain(rows).collect()
            }
            Page::Check => self.check_lines(),
            Page::Match(_) => match &self.a_match {
                Some(m) => {
                    let mut m = m.clone();
                    m.head.mark = self.mark(&m.head);
                    match_lines(&m, self.unfolded.as_deref())
                }
                None => vec![line("Waiting for the match...".into())],
            },
        }
    }

    /// How sure a match is: by our own check, or else as the host says.
    fn mark(&self, h: &Head) -> Mark {
        let ours = self.checked.as_ref().and_then(|c| c.marks.get(&h.number));
        ours.copied().unwrap_or(h.mark)
    }

    fn sure(&self, p: &Pilot) -> [(u64, u64); 2] {
        let mut out = [(0, 0); 2];
        for (a, r) in &p.all {
            if self.arena.is_none_or(|w| w == *a) {
                let sure = p.sure.get(a).copied().unwrap_or_default();
                let all = r.stats.kills();
                for (o, (s, of)) in out.iter_mut().zip([(sure.0, all.0), (sure.1, all.1)]) {
                    o.0 += s.min(of);
                    o.1 += of;
                }
            }
        }
        out
    }

    pub fn show_check(&mut self, c: Checked) {
        self.checked = Some(c);
    }

    fn check_lines(&self) -> Vec<Line> {
        let bad = |t: String| Line {
            colour: TextColour::Crimson,
            ..line(t)
        };
        let mut out = match &self.checked {
            None => vec![line("Checking every entry and every signature...".into())],
            Some(c) => {
                let first = if c.good {
                    heading("Everything is as it was written.")
                } else {
                    bad("Something isn't as it was written:".into())
                };
                let lines = c.lines.iter().flat_map(|l| ui::wrap_text(l, COLUMNS));
                std::iter::once(first).chain(lines.map(line)).collect()
            }
        };
        if !self.faults.is_empty() {
            out.push(line(String::new()));
            out.push(heading("What your game noticed while you played here:"));
            for (when, what) in self.faults.iter().rev() {
                let all = ui::wrap_text(&format!("{}  {what}", date(*when)), COLUMNS);
                out.extend(all.into_iter().map(bad));
            }
        }
        out
    }

    pub fn act(&mut self, hit: Hit) -> Option<Ask> {
        if let Hit::Open(n) = hit {
            let same = self.unfolded.as_ref() == Some(&n);
            self.unfolded = (!same).then_some(n);
            return None;
        }
        self.scroll = 0;
        self.problem = None;
        match hit {
            Hit::Open(_) => {}
            Hit::Close => self.open = false,
            Hit::Season(on) => self.season = on,
            Hit::NextArena => {
                let n = self.view.as_ref().map_or(0, |v| v.arenas.len());
                self.arena = match self.arena {
                    None if n > 0 => Some(0),
                    Some(a) if a + 1 < n => Some(a + 1),
                    _ => None,
                };
            }
            Hit::Zone(i) => {
                self.view = None;
                self.page = Page::Pilots;
                self.arena = None;
                return Some(Ask::Zone(i));
            }
            Hit::Check => {
                self.page = Page::Check;
                self.checked = None;
                return Some(Ask::Check);
            }
            Hit::Go(page) => {
                let from = std::mem::replace(&mut self.page, page);
                self.a_match = None;
                self.unfolded = None;
                match &self.page {
                    // (Back from one of his matches: it is there still.)
                    Page::World(_) if matches!(from, Page::WorldGame(_)) => return None,
                    Page::World(n) => {
                        (self.world, self.whose) = (None, n.clone());
                        return Some(Ask::World(n.clone()));
                    }
                    Page::WorldGame(k) => {
                        self.world_game = None;
                        return Some(Ask::WorldGame(*k));
                    }
                    _ => {}
                }
                return self.wants_match().map(Ask::Match);
            }
        }
        None
    }

    /// Where [Back] leads from the pages about all zones.
    fn behind(&self) -> Page {
        match &self.page {
            Page::WorldGame(_) => Page::World(self.whose.clone()),
            _ if self.hangar && self.view.is_none() => Page::Zones,
            _ => Page::Pilot(self.whose.clone()),
        }
    }

    pub fn show_world(&mut self, t: Result<Told, String>) {
        self.world = Some(t);
    }

    pub fn show_world_game(&mut self, g: Result<Option<Played>, String>) {
        self.world_game = Some(g);
    }

    /// Esc: a step back, then closed.
    pub fn back(&mut self) {
        let to = match self.page {
            Page::World(_) | Page::WorldGame(_) => Some(self.behind()),
            Page::Pilot(_) => Some(Page::Pilots),
            Page::Match(_) | Page::Check => Some(Page::Matches),
            Page::Pilots | Page::Matches if self.hangar => Some(Page::Zones),
            _ => None,
        };
        match to {
            Some(p) => {
                self.act(Hit::Go(p));
            }
            None => self.open = false,
        }
    }

    pub fn scroll(&mut self, by: i32) {
        let most = self.lines().len().saturating_sub(ROWS) as i32;
        self.scroll = (self.scroll as i32 + by).clamp(0, most.max(0)) as usize;
    }

    /// The button in a beacon: under "Game mode details".
    pub fn button_rect(ui_w: f32) -> Rect {
        let d = crate::mode_details::ModeDetails::button_rect_for(ui_w);
        let w = LABEL.len() as f32 * BitmapFont::W + 10.0;
        Rect::new(d.x, d.y + d.h + 3.0, w, d.h)
    }

    fn frame(ui_w: f32) -> Rect {
        let w = COLUMNS as f32 * BitmapFont::W + 20.0;
        let h = (ROWS as f32 + 5.0) * BitmapFont::H + 10.0;
        Rect::new(((ui_w - w) / 2.0).max(2.0).floor(), 50.0, w, h)
    }

    fn button_rects(&self, f: Rect) -> Vec<(String, Hit, bool, Rect)> {
        let mut x = f.x + 10.0;
        (self.buttons().into_iter())
            .map(|(label, hit, on)| {
                let r = ui::text_rect(x, f.y + 6.0 + 1.5 * BitmapFont::H, &label);
                x += r.w + 8.0;
                (label, hit, on, r)
            })
            .collect()
    }

    fn row_rect(f: Rect, i: usize) -> Rect {
        let y = f.y + 6.0 + (i as f32 + 3.5) * BitmapFont::H;
        Rect::new(f.x + 6.0, y - 1.0, f.w - 12.0, BitmapFont::H)
    }

    /// What a click at `p` hits.
    pub fn hit(&self, ui_w: f32, p: (f32, f32)) -> Option<Hit> {
        let f = Self::frame(ui_w);
        let at = vec2(p.0, p.1);
        if let Some(b) = self.button_rects(f).into_iter().find(|b| b.3.contains(at)) {
            return Some(b.1);
        }
        let rows = self.lines().into_iter().skip(self.scroll).take(ROWS);
        rows.enumerate()
            .find(|(i, _)| Self::row_rect(f, *i).contains(at))
            .and_then(|(_, l)| l.hit)
    }

    /// A click in a game: on the button, or in the window. Whether it was
    /// used, and what to fetch.
    pub fn click(&mut self, ui_w: f32, p: (f32, f32)) -> (bool, Option<Ask>) {
        if !self.hangar && Self::button_rect(ui_w).contains(vec2(p.0, p.1)) {
            if self.open {
                self.open = false;
            } else {
                self.open_here();
            }
            return (true, None);
        }
        if !self.open {
            return (false, None);
        }
        let inside = Self::frame(ui_w).contains(vec2(p.0, p.1));
        let hit = self.hit(ui_w, p);
        (inside, hit.and_then(|h| self.act(h)))
    }

    /// Whether the mouse is over the open window.
    pub fn under(&self, ui_w: f32, p: (f32, f32)) -> bool {
        self.open && Self::frame(ui_w).contains(vec2(p.0, p.1))
    }

    /// `button`: we're in a beacon.
    pub fn draw(&self, font: &BitmapFont, button: bool) {
        let ui_w = crate::view::ui_w();
        if button {
            let b = Self::button_rect(ui_w);
            let lit = self.open || ui::hovered(b, crate::view::ui_mouse());
            ui::tube_frame(
                b,
                if lit {
                    Color::new(0.10, 0.35, 0.12, 0.95)
                } else {
                    Color::new(0.02, 0.08, 0.03, 0.85)
                },
            );
            font.draw(LABEL, b.x + 5.0, b.y + 3.0, TextColour::Green);
        }
        if !self.open {
            return;
        }
        let f = Self::frame(ui_w);
        ui::tube_frame(f, Color::new(0.02, 0.06, 0.03, 0.95));
        font.draw(
            &cut(&self.title(), 60),
            f.x + 10.0,
            f.y + 6.0,
            TextColour::Crimson,
        );
        for (label, _, on, r) in self.button_rects(f) {
            ui::hover_fill(r);
            let c = if on {
                TextColour::Yellow
            } else {
                TextColour::Blue
            };
            font.draw(&label, r.x + 2.0, r.y + 1.0, c);
        }
        let lines = self.lines();
        let first = self.scroll.min(lines.len().saturating_sub(1));
        for (i, l) in lines.iter().skip(first).take(ROWS).enumerate() {
            let r = Self::row_rect(f, i);
            if l.hit.is_some() {
                ui::hover_fill(r);
            }
            font.draw(&cut(&l.text, COLUMNS), f.x + 10.0, r.y + 1.0, l.colour);
        }
        if lines.len() > ROWS {
            let last = (first + ROWS).min(lines.len());
            let more = format!("{}-{last} of {}", first + 1, lines.len());
            let x = f.x + f.w - 10.0 - more.len() as f32 * BitmapFont::W;
            font.draw_faded(&more, x, f.y + 6.0, TextColour::Green, 0.6);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn record(list: &[(Number, u64)]) -> Record<String> {
        let mut r = Record::default();
        for (n, v) in list {
            r.stats.add(*n, *v);
        }
        r
    }

    fn view() -> View {
        let pilot = |name: &str, kills: u64| Pilot {
            name: name.into(),
            seen: 1_798_162_915,
            season: BTreeMap::from([(0, record(&[(Number::KillsPeople, kills)]))]),
            sure: BTreeMap::from([(1, (0, 90))]),
            all: BTreeMap::from([
                (0, record(&[(Number::KillsPeople, kills + 10)])),
                (
                    1,
                    record(&[(Number::KillsBots, 99), (Number::Played, 6000)]),
                ),
            ]),
        };
        let head = |number, arena| Head {
            number,
            arena,
            arena_name: "duel".into(),
            kind: "Base Duel".into(),
            result: "Freq 0 won 5 - 3".into(),
            seconds: 125,
            people: 2,
            ..Default::default()
        };
        View {
            zone: "Night".into(),
            season: 1,
            arenas: vec!["duel".into(), "turf".into()],
            pilots: vec![pilot("Ann", 3), pilot("Bob", 7)],
            matches: vec![head(2, 1), head(1, 0)],
        }
    }

    fn texts(w: &RecordsWindow) -> Vec<String> {
        w.lines().into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn pilots_by_season_and_arena() {
        let mut w = RecordsWindow::default();
        w.open_here();
        assert!(texts(&w)[0].contains("Waiting"));
        w.show(Some(view()));
        let t = texts(&w);
        assert!(
            t[1].starts_with("Bob ") && t[2].starts_with("Ann "),
            "most kills first"
        );
        assert!(t[1].contains("     7 "));
        w.act(Hit::Season(false));
        let t = texts(&w);
        assert!(
            t[1].contains("   17 ") && t[1].contains("   99 "),
            "all arenas: {}",
            t[1]
        );
        w.act(Hit::NextArena);
        w.act(Hit::NextArena);
        assert!(w.buttons().iter().any(|b| b.0 == "[Arena: turf]" && b.2));
        assert!(texts(&w)[1].contains("    0 "), "that arena alone");
        w.act(Hit::Season(true));
        assert_eq!(texts(&w), ["Nothing here yet."]);
        w.act(Hit::NextArena);
        assert_eq!(w.arena, None, "round to all");
    }

    #[test]
    fn from_a_list_to_one_and_back() {
        let mut w = RecordsWindow::default();
        w.open_hangar(vec!["Night".into()]);
        assert_eq!(w.act(Hit::Zone(0)), Some(Ask::Zone(0)));
        w.show(Some(view()));
        let hit = w.lines()[1].hit.clone().unwrap();
        assert_eq!(hit, Hit::Go(Page::Pilot("Bob".into())));
        assert_eq!(w.act(hit), None);
        assert!(w.title().contains("Bob"));
        assert!(texts(&w).iter().any(|t| t.starts_with("People ")));
        let sure = "0 of 17 on people, 90 of 99 on bots";
        assert!(
            texts(&w).iter().any(|t| t.contains(sure)),
            "{:?}",
            texts(&w)
        );
        w.back();
        // Our own check counts more than what the host says.
        w.act(Hit::Go(Page::Matches));
        assert!(texts(&w)[1].ends_with("  -"));
        assert_eq!(w.act(Hit::Check), Some(Ask::Check));
        assert!(texts(&w)[0].starts_with("Checking"));
        w.faults = vec![(1_798_162_915, "kills of Ann".into())];
        w.show_check(Checked {
            good: false,
            lines: vec!["Entry 3: it was changed.".into()],
            marks: BTreeMap::from([(2, Mark::Altered)]),
            ..Default::default()
        });
        let t = texts(&w).join("\n");
        assert!(
            t.contains("isn't as it was") && t.contains("Entry 3") && t.contains("kills of Ann")
        );
        w.back();
        assert!(texts(&w)[1].ends_with("ALTERED"));
        let hit = w.lines()[1].hit.clone().unwrap();
        assert_eq!(w.act(hit), Some(Ask::Match(2)));
        assert_eq!(w.wants_match(), Some(2));
        let bot = Entrant {
            bot: true,
            name: "Anvil".into(),
            team: 1,
            ..Default::default()
        };
        let ann = Entrant {
            name: "Ann".into(),
            ..Default::default()
        };
        let m = Match {
            head: view().matches[0].clone(),
            entrants: vec![ann, bot],
            signers: vec![("Ann".into(), true), ("Bob".into(), false)],
            story: vec![(65, "Ann killed Bob (bomb)".into())],
        };
        w.show_match(9, None);
        w.show_match(2, Some(m));
        assert_eq!(w.wants_match(), None);
        let t = texts(&w);
        assert!(t.iter().any(|l| l == "Freq 0 won 5 - 3"));
        assert!(t.iter().any(|l| l.starts_with("ALTERED")));
        assert!(
            t.iter().any(|l| l == "Signed by: Ann") && t.iter().any(|l| l == "Not signed by: Bob")
        );
        assert!(t.iter().any(|l| l.starts_with("Anvil (b)")));
        assert!(t.iter().any(|l| l.trim() == "1:05  Ann killed Bob (bomb)"));
        w.back();
        assert_eq!(w.page, Page::Matches);
        w.back();
        assert_eq!(w.page, Page::Zones);
        w.back();
        assert!(!w.open);
    }

    #[test]
    fn everything_fits_and_clicks_land() {
        let mut w = RecordsWindow::default();
        w.open_here();
        let mut v = view();
        let mut big = record(&[]);
        for i in 0..230 {
            big.stats.add(Number::KillsPeople.row(i), 1_500);
        }
        let long = "W".repeat(23);
        for i in 0..60 {
            v.pilots.push(Pilot {
                name: format!("{long}{i}"),
                season: BTreeMap::from([(0, big.clone())]),
                ..Default::default()
            });
        }
        v.matches[0].arena_name = "a".repeat(40);
        w.show(Some(v));
        for l in [PILOTS_HEAD, MATCHES_HEAD] {
            assert!(l.len() <= COLUMNS, "{} letters", l.len());
        }
        for page in [
            Page::Pilots,
            Page::Matches,
            Page::Pilot(format!("{long}0")),
            Page::Check,
        ] {
            w.act(Hit::Go(page));
            for l in w.lines() {
                assert!(l.text.len() <= COLUMNS, "{}: {}", l.text.len(), l.text);
            }
        }
        w.act(Hit::Go(Page::Pilots));
        // The second line is the first pilot, whatever is scrolled.
        let f = RecordsWindow::frame(1000.0);
        let c = RecordsWindow::row_rect(f, 1).center();
        assert_eq!(w.hit(1000.0, (c.x, c.y)), w.lines()[1].hit);
        w.scroll(5);
        assert_eq!(w.hit(1000.0, (c.x, c.y)), w.lines()[6].hit);
        w.scroll(9999);
        assert_eq!(w.scroll, w.lines().len() - ROWS);
        let close = w.button_rects(f).pop().unwrap();
        assert!(close.3.x + close.3.w < f.x + f.w, "the buttons fit");
        let at = close.3.center();
        assert_eq!(w.click(1000.0, (at.x, at.y)), (true, None));
        assert!(!w.open);
        let b = RecordsWindow::button_rect(1000.0).center();
        assert_eq!(w.click(1000.0, (b.x, b.y)), (true, None));
        assert!(w.open);
    }

    #[test]
    fn a_match_of_a_mode_with_its_own_numbers() {
        let one = |name: &str, team, list: &[(Number, u64)]| Entrant {
            name: name.into(),
            team,
            stats: record(list).stats,
            ..Default::default()
        };
        let m = |kind: &str, entrants| Match {
            head: Head {
                number: 2,
                kind: kind.into(),
                ..Default::default()
            },
            entrants,
            ..Default::default()
        };
        let ann = [
            (Number::KwWonCargo, 2),
            (Number::KwKilledQueens, 3),
            (Number::KwPushTime, 6_500),
        ];
        let bob = [(Number::KwWonCargo, 2), (Number::KwKilledQueens, 1)];
        let mut w = RecordsWindow::default();
        w.open_here();
        w.show(Some(view()));
        w.act(Hit::Go(Page::Match(2)));
        w.show_match(
            2,
            Some(m(WASP, vec![one("Ann", 1, &ann), one("Bob", 1, &bob)])),
        );
        let all = texts(&w);
        assert!(all.iter().any(|t| t.starts_with("Blue ")), "{all:#?}");
        let row = w.lines().into_iter().find(|l| l.text.starts_with("Ann "));
        let hit = row.unwrap().hit.unwrap();
        assert_eq!(hit, Hit::Open("Ann".into()));
        assert_eq!(w.act(hit.clone()), None);
        let all = texts(&w).join("\n");
        // His own, and his team's: two rounds won, not four; four queens.
        let has = |t: &str| {
            all.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .contains(t)
        };
        assert!(has("rounds won by cargo 2 2"), "{all}");
        assert!(has("queens killed 3 4") && has("push time 1:05 1:05"));
        for l in w.lines() {
            assert!(l.text.len() <= COLUMNS, "{}: {}", l.text.len(), l.text);
        }
        w.act(hit);
        assert!(!texts(&w).join("").contains("rounds won by cargo"));
        let cy = [(Number::TvKills, 4), (Number::TvSeatTime, 6_000)];
        w.act(Hit::Go(Page::Match(2)));
        w.show_match(2, Some(m(VERSUS, vec![one("Cy", 0, &cy)])));
        w.act(Hit::Open("Cy".into()));
        let all = texts(&w).join("\n");
        assert!(all.contains("Freq 0") && all.contains("seat time"), "{all}");
        for l in w.lines() {
            assert!(l.text.len() <= COLUMNS, "{}: {}", l.text.len(), l.text);
        }
    }
}
