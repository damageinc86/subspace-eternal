//! Records of all zones (owner, 2026-12-26; step 4c): asked of the player's
//! directories, for `?stats all` and the Records window.

use crate::records_window::{
    clock, cut, date, entrant_row, heading, hours, line, ratio, Hit, Line, Page,
};
use crate::ui::TextColour;
use accounts::results::{Head, Played, Sheet, Told};
use net::player::Id;
use server::records::{Entrant, Number, Stats};
use std::path::PathBuf;
use std::thread::JoinHandle;

/// Where to ask.
#[derive(Clone, Debug, Default)]
pub struct Directories {
    pub folder: PathBuf,
    pub addresses: Vec<String>,
}

pub type Asked<T> = JoinHandle<Result<T, String>>;

impl Directories {
    pub fn pilot(&self, name: &str) -> Asked<Told> {
        let (d, name) = (self.clone(), name.to_owned());
        std::thread::spawn(move || {
            let mut t = crate::lan::pilots::any(&d.folder, &d.addresses)?;
            let who = t.who(&name)?;
            let who = who
                .first()
                .ok_or_else(|| format!("There is no pilot called {name}."))?;
            t.records(&who.id)
        })
    }

    pub fn game(&self, key: Id) -> Asked<Option<Played>> {
        let d = self.clone();
        std::thread::spawn(move || crate::lan::pilots::any(&d.folder, &d.addresses)?.game(&key))
    }
}

fn numbers(t: &str) -> Stats {
    Stats::read(t).unwrap_or_default()
}

fn won_lost(s: &Stats) -> (u64, u64) {
    let sum = |a, b, c| s.get(a) + s.get(b) + s.get(c);
    (
        sum(Number::MatchesWon, Number::RoundsWon, Number::GamesWon),
        sum(Number::MatchesLost, Number::RoundsLost, Number::GamesLost),
    )
}

/// For the chat: a line for each arena.
pub fn said(t: &Told) -> Vec<String> {
    if t.sheets.is_empty() && t.games.is_empty() {
        return vec![format!("No zone has told of {} yet.", t.name)];
    }
    let mut out = vec![format!("{} in all zones, all time:", t.name)];
    for (_, s) in &t.sheets {
        let n = numbers(&s.all);
        let (won, lost) = won_lost(&n);
        out.push(format!(
            "{}, {}: kills {} (and {} bots), deaths {} (and {} by bots), won {won}, lost {lost}, {}",
            s.zone_name,
            s.arena_name,
            n.get(Number::KillsPeople),
            n.get(Number::KillsBots),
            n.get(Number::DeathsPeople),
            n.get(Number::DeathsBots),
            hours(n.get(Number::Played)),
        ));
    }
    if !t.games.is_empty() {
        let sure = t.games.iter().filter(|g| g.sure.0 > 0 && g.sure.1 == 0);
        let denied = t.games.iter().filter(|g| g.sure.1 > 0).count();
        out.push(format!(
            "Last {} matches: {} confirmed by the pilots in them, {denied} denied by some.",
            t.games.len(),
            sure.count()
        ));
    }
    out
}

/// How sure a match is, short.
fn sure(s: (u16, u16, u16)) -> String {
    match s {
        (yes, 0, all) => format!("{yes} of {all}"),
        (yes, no, _) => format!("{yes} yes {no} NO"),
    }
}

fn sheet_row((_, s): &(Id, Sheet), season: bool) -> Line {
    let n = numbers(if season { &s.season } else { &s.all });
    let (won, lost) = won_lost(&n);
    let (k, d) = (n.get(Number::KillsPeople), n.get(Number::DeathsPeople));
    line(format!(
        "{:<18}{:<14}{k:>6}{d:>6}{:>7} |{:>7}{:>6} |{:>10}{:>11}",
        cut(&s.zone_name, 17),
        cut(&s.arena_name, 13),
        ratio(k, d),
        n.get(Number::KillsBots),
        n.get(Number::DeathsBots),
        format!("{won}-{lost}"),
        hours(n.get(Number::Played)),
    ))
}

fn game_row(g: &Head) -> Line {
    Line {
        colour: match g.sure.1 {
            0 => TextColour::Green,
            _ => TextColour::Crimson,
        },
        hit: Some(Hit::Go(Page::WorldGame(g.key))),
        ..line(format!(
            "{:<17}{:<18}{:<12}{:<22}{:>7} {:>11}",
            date(g.start),
            cut(&g.zone_name, 17),
            cut(&g.kind, 11),
            cut(&g.result, 21),
            clock(g.seconds.into()),
            sure(g.sure)
        ))
    }
}

pub fn pilot_lines(t: &Told, season: bool) -> Vec<Line> {
    let mut out = vec![heading(
        "Zone              Arena              K     D    K/D | Bots K     D |  Won-Lost       Time",
    )];
    out.extend(t.sheets.iter().map(|s| sheet_row(s, season)));
    if t.sheets.is_empty() {
        out.push(line("No zone has told of this pilot yet.".into()));
    }
    out.push(line(String::new()));
    out.push(heading(
        "When             Zone              Match       Result                 Length   Confirmed",
    ));
    out.extend(t.games.iter().map(game_row));
    if t.games.is_empty() {
        out.push(line("No matches yet.".into()));
    }
    out.push(line(String::new()));
    for t in [
        "Each zone's numbers are its owner's word, so they are never added up. A match is",
        "confirmed by the games of the pilots who were in it, each by itself.",
    ] {
        out.push(line(t.into()));
    }
    out
}

pub fn game_lines(p: &Played) -> Vec<Line> {
    let g = &p.game.it;
    let mut out = vec![
        line(format!(
            "{} in {}, {}, {}, {} long",
            g.kind,
            g.zone_name,
            g.arena_name,
            date(g.start),
            clock(g.seconds.into())
        )),
        Line {
            colour: TextColour::Yellow,
            ..line(g.result.clone())
        },
    ];
    let name = |id: &Id| {
        let e = g.entrants.iter().find(|e| e.pilot == Some(*id));
        e.map_or("?", |e| &e.name[..])
    };
    let of = |what: &str, some: Vec<&str>| {
        (!some.is_empty()).then(|| line(format!("{what}: {}", some.join(", "))))
    };
    let votes = |yes| p.votes.iter().filter(move |v| v.yes == yes);
    out.extend(of(
        "Confirmed by",
        votes(true).map(|v| name(&v.pilot)).collect(),
    ));
    let no = of("DENIED by", votes(false).map(|v| name(&v.pilot)).collect());
    out.extend(no.map(|l| Line {
        colour: TextColour::Crimson,
        ..l
    }));
    let silent = g.entrants.iter().filter(|e| {
        e.pilot
            .is_some_and(|p2| p.votes.iter().all(|v| v.pilot != p2))
    });
    out.extend(of("Not heard of", silent.map(|e| &e.name[..]).collect()));
    let mut team = None;
    for e in &g.entrants {
        if team != Some(e.team) {
            team = Some(e.team);
            out.push(line(String::new()));
            out.push(heading(&format!(
                "{:<20}    K     D | Bots K     D |  Given  Taken  Flags Tags    Time",
                format!("Freq {}", e.team)
            )));
        }
        out.push(entrant_row(&Entrant {
            key: None,
            bot: e.bot,
            name: net::directory::plain(&e.name, 32),
            team: e.team,
            stats: numbers(&e.numbers),
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_well_and_fits() {
        let s = Sheet {
            zone_name: "Warzone Night".into(),
            arena_name: "svs".into(),
            all: "kills=12 kills-bots=3 deaths=7 matches-won=3 played=780000".into(),
            season: "kills=1".into(),
            ..Default::default()
        };
        let head = Head {
            zone_name: "Warzone Night".into(),
            kind: "Base Duel".into(),
            result: "Freq 0 won 5 - 3".into(),
            sure: (9, 0, 10),
            seconds: 300,
            ..Default::default()
        };
        let t = Told {
            name: "Dave".into(),
            sheets: vec![([1; 32], s)],
            games: vec![
                head.clone(),
                Head {
                    sure: (3, 2, 10),
                    ..head
                },
            ],
        };
        let all = said(&t);
        assert_eq!(
            all[1],
            "Warzone Night, svs: kills 12 (and 3 bots), deaths 7 (and 0 by bots), won 3, lost 0, 2h 10m"
        );
        assert!(all[2].contains("1 confirmed") && all[2].contains("1 denied"));
        let lines = pilot_lines(&t, true);
        assert!(lines[1].text.contains(" 1 ") && !lines[1].text.contains("12"));
        assert!(lines.iter().any(|l| l.text.ends_with("9 of 10")));
        assert!(lines.iter().any(|l| l.text.ends_with("3 yes 2 NO")));
        for l in lines {
            assert!(l.text.len() <= 90, "{}", l.text);
        }
    }
}
