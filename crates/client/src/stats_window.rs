//! "Stats for last round" (owner, 2026-12-10): a button just left of the
//! energy bar (mirroring "Game mode details" on its right) opens a window
//! with Base Duel's stats, laid out as the legacy end-of-match readout, so
//! chat can't scroll them away. Killer Wasp's and Team versus' own go into the
//! same window. Tabs: Last round, This match, Last match.

use crate::ui::{tube_frame, BitmapFont, TextColour};
use macroquad::prelude::*;
use modes::stats::{Line, Recorder, Table};
use modes::versus_stats as versus;
use modes::wasp::stats as wasp;
use wasp::Stat;

pub const LABEL: &str = "Stats for last match";
pub const TABS: [&str; 3] = ["Last match", "This match", "Last round"];
/// Rows shown at once (the wheel scrolls the rest).
const ROWS: usize = 30;

pub const HEADER: &str = "| Player       | ST |   K |   D | TK | KS |KS# |KSE |    R |  KPM |        Time |     DG |     DT | Att |AtBy | Rep |Brst";
pub const KEY: &str = "Key: *S = left the fight,  *D = left the arena (either is a loss)";
pub const NO_STATS: &str = "No stats yet: they show when a round ends.";
pub const NO_MATCH: &str = "No match running.";

/// Whose stats: each mode has its columns.
#[derive(Clone, Copy)]
pub enum Source<'a> {
    Duel(&'a Recorder),
    Versus(&'a versus::Recorder),
    Wasp(&'a wasp::Recorder),
}

/// The stats of the mode being played, if it keeps any.
pub fn source(game: &crate::game::Game) -> Option<Source<'_>> {
    let duel = game.mode.stats().map(Source::Duel);
    let wasp = || game.mode.wasp().map(|w| Source::Wasp(&w.stats));
    let versus = || game.mode.versus().map(|v| Source::Versus(&v.stats));
    duel.or_else(wasp).or_else(versus)
}

/// A line of the window; `who`: a click shows all about that pilot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub who: Option<Who>,
}

/// A pilot in a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub team: u16,
    pub name: String,
}

fn plain(rows: Vec<String>) -> Vec<Row> {
    let row = |text| Row { text, who: None };
    rows.into_iter().map(row).collect()
}

impl Source<'_> {
    /// How many letters wide the window is.
    fn wide(self) -> usize {
        match self {
            Source::Duel(_) => HEADER.len(),
            Source::Versus(_) => VERSUS_HEADER.len(),
            Source::Wasp(_) => WASP_WIDE,
        }
    }

    /// (A Team versus match has no rounds.)
    fn tabs(self) -> &'static [&'static str] {
        match self {
            Source::Duel(_) | Source::Wasp(_) => &TABS,
            Source::Versus(_) => &TABS[..2],
        }
    }

    /// Pages of each tab, if there are several.
    fn pages(self) -> &'static [&'static str] {
        match self {
            Source::Wasp(_) => &WASP_PAGES,
            _ => &[],
        }
    }

    fn rows(self, tab: usize, page: usize, who: Option<&Who>) -> Vec<Row> {
        plain(match self {
            Source::Duel(r) => rows(r, tab),
            Source::Versus(r) => match (tab, &r.last_match, &r.this_match) {
                (0, Some(t), _) | (1, _, Some(t)) => versus_rows(t),
                (1, ..) => vec![NO_MATCH.into()],
                _ => vec![NO_VERSUS.into()],
            },
            Source::Wasp(r) => match [&r.last_match, &r.this_match, &r.last_round][tab.min(2)] {
                Some(t) => return wasp_rows(t, page, who),
                None if tab == 1 => vec![NO_MATCH.into()],
                None => vec![NO_STATS.into()],
            },
        })
    }
}

pub const VERSUS_HEADER: &str = "| Pilot        | Kills | Deaths | TK | Alone | Assists | Forced | RpLost | RkLost |  Given |  Taken | Guns | Bombs | Out |  Time";
pub const NO_VERSUS: &str = "No stats yet: they show when a match ends.";
const VERSUS_KEY: [&str; 4] = [
    "TK: teammates killed.  Alone: kills nobody helped with.  Forced: repels enemies used because of him.",
    "RpLost, RkLost: repels and rockets that were gone with his ships.  Given, Taken: damage.",
    "Guns, Bombs: how many of 100 shots hit.  Out: times he left his seat.  Time: in his seat.",
    "* = gave up his seat, or left.",
];

fn versus_row(l: &versus::Line) -> String {
    let mut name: String = l.name.chars().take(12).collect();
    if l.gone {
        name = format!("{} *", name.chars().take(10).collect::<String>());
    }
    format!(
        "| {name:<12} | {:>5} | {:>6} | {:>2} | {:>5} | {:>7} | {:>6} | {:>6} | {:>6} | {:>6} | {:>6} | {:>3}% | {:>4}% | {:>3} | {:>5}",
        l.kills,
        l.deaths,
        l.team_kills,
        l.alone,
        l.assists,
        l.forced,
        l.repels_lost,
        l.rockets_lost,
        l.given,
        l.taken,
        l.accuracy(0),
        l.accuracy(1),
        l.outs,
        l.time()
    )
}

fn versus_rows(t: &versus::Table) -> Vec<String> {
    let mut out = vec![VERSUS_HEADER.to_owned()];
    let first = t.winner.unwrap_or(0).min(1);
    for team in [first, 1 - first] {
        let head = match t.winner {
            Some(w) if w == team => "Winner: ",
            Some(_) => "Loser: ",
            None => "",
        };
        out.push(format!(
            "{head}Freq {team}, {} points",
            t.score[team as usize]
        ));
        let mut lines: Vec<_> = t.lines.iter().filter(|l| l.team == team).collect();
        lines.sort_by_key(|l| (std::cmp::Reverse(l.kills), l.deaths));
        out.extend(lines.into_iter().map(versus_row));
        out.push(versus_row(&t.team_total(team)));
    }
    out.push(format!("The match took {}.", modes::versus::clock(t.ticks)));
    out.extend(VERSUS_KEY.map(String::from));
    out
}

/// One row of the table.
fn row(l: &Line, period: u32) -> String {
    let mut name = l.name.clone();
    if l.left_arena {
        name.push_str(" *D");
    } else if l.left_fight {
        name.push_str(" *S");
    }
    let name: String = name.chars().take(12).collect();
    format!(
        "| {name:<12} | {:>2} | {:>3} | {:>3} | {:>2} | {:>2} |{:>3} |{:>3} | {:>4} | {:>4} | {:>11} | {:>6} | {:>6} | {:>3} |{:>4} | {:>3} |{:>4}",
        l.st,
        l.k,
        l.d,
        l.tk,
        l.ks,
        l.ks_count,
        l.kse,
        l.rating(),
        l.kpm(),
        l.time(period),
        l.dg,
        l.dt,
        l.att,
        l.atby,
        l.rep,
        l.brst
    )
}

/// A table's rows: the header, each team (winner first) with its players
/// and total, the highlights and the key.
fn table_rows(t: &Table) -> Vec<String> {
    let mut out = vec![HEADER.to_owned()];
    let teams: [u16; 2] = match t.winner {
        Some(w) => [w, 1 - w.min(1)],
        None => [0, 1],
    };
    let sorted = t.sorted();
    for team in teams {
        if !t.lines.iter().any(|l| l.team == team) {
            continue;
        }
        out.push(match t.winner {
            Some(w) if w == team => format!("Winner: Freq {team}"),
            Some(_) => format!("Loser: Freq {team}"),
            None => format!("Freq {team}"),
        });
        for l in sorted.iter().filter(|l| l.team == team) {
            out.push(row(l, t.ticks));
        }
        out.push(row(&t.team_total(team), t.ticks * t.team_size(team)));
    }
    out.push("Highlights ====".into());
    out.extend(t.highlights());
    out.push(KEY.into());
    out
}

/// The window's text for tab `tab`.
pub fn rows(r: &Recorder, tab: usize) -> Vec<String> {
    let table = match tab {
        0 => r.last_match.as_ref(),
        1 => match &r.this_match {
            Some(t) => Some(t),
            None => return vec![NO_MATCH.into()],
        },
        _ => r.last_round.as_ref(),
    };
    match table {
        Some(t) => table_rows(t),
        None => vec![NO_STATS.into()],
    }
}

/// Killer Wasp's (owner, 2026-12-31: a thorough drill-down): pages of a table,
/// and a sheet with everything about one pilot.
pub const WASP_PAGES: [&str; 5] = [
    "Overview",
    "Victories",
    "Fights",
    "Pods and stations",
    "Roles and freighter",
];
const WASP_WIDE: usize = 128;
const NAME: usize = 14;

/// A column: what is above it, how wide it is, and what is in it.
type Column = (&'static str, usize, fn(&wasp::Line) -> String);

fn number(l: &wasp::Line, s: Stat) -> String {
    s.show(l.get(s))
}

macro_rules! columns {
    ($($head:literal $wide:literal $what:expr),+ $(,)?) => {
        &[$(($head, $wide, |l| { let f: fn(&wasp::Line) -> String = $what; f(l) })),+]
    };
}
macro_rules! of {
    ($s:ident) => {
        |l| number(l, Stat::$s)
    };
}

fn wasp_columns(page: usize) -> &'static [Column] {
    match page {
        1 => columns![
            "Won" 5 |l| l.won().to_string(),
            "queen" 6 of!(WonQueen),
            "cargo" 6 of!(WonCargo),
            "ship" 5 of!(WonFreighter),
            "time" 5 of!(WonTime),
            "| Lost" 7 |l| l.lost().to_string(),
            "queen" 6 of!(LostQueen),
            "cargo" 6 of!(LostCargo),
            "ship" 5 of!(LostFreighter),
            "time" 5 of!(LostTime),
            "| Decided" 10 |l| l.decided().to_string(),
            "queen" 6 of!(DecidedQueen),
            "cargo" 6 of!(DecidedCargo),
            "ship" 5 of!(DecidedFreighter),
            "| Part in" 10 |l| l.of(&[Stat::PartQueen, Stat::PartCargo, Stat::PartFreighter]).to_string(),
            "| Gave" 7 of!(GaveAway),
            "No death" 9 of!(Deathless),
        ],
        2 => columns![
            "Kills" 6 |l| l.kills().to_string(),
            "Attacks" 8 of!(Attacks),
            "Hit" 5 |l| format!("{}%", l.accuracy()),
            "| Dash" 7 of!(KillsDash),
            "Laser" 6 of!(KillsLaser),
            "Mace" 5 of!(KillsMace),
            "Sword" 6 of!(KillsSword),
            "| Queens" 9 of!(KilledQueens),
            "Warr." 6 of!(KilledWarriors),
            "Work." 6 of!(KilledWorkers),
            "Pod" 4 of!(KilledCarriers),
            "Ship" 5 of!(KilledPushers),
            "| Double" 9 of!(Doubles),
            "Streak" 7 of!(Streak),
            "| Deaths" 9 |l| l.deaths().to_string(),
            "Pod" 4 of!(WithPod),
            "Shield" 7 of!(ShieldStops),
        ],
        3 => columns![
            "Home" 5 |l| l.pods().to_string(),
            "flown" 6 of!(Delivered),
            "thrown" 7 of!(Thrown),
            "Given" 6 of!(Gifts),
            "Picked" 7 of!(Picked),
            "Dropped" 8 of!(Dropped),
            "Passes" 7 of!(Passes),
            "Catches" 8 of!(Catches),
            "Knocked" 8 of!(Knocked),
            "Pod time" 9 of!(PodTime),
            "| Claims" 9 of!(Claims),
            "Laser" 6 of!(GotLaser),
            "Mace" 5 of!(GotMace),
            "Sword" 6 of!(GotSword),
            "Speed" 6 of!(GotSpeed),
            "Shield" 7 of!(GotShield),
        ],
        4 => columns![
            "Queen" 6 of!(AsQueen),
            "won" 4 of!(WonAsQueen),
            "time" 7 of!(QueenTime),
            "| Worker" 9 of!(AsWorker),
            "won" 4 of!(WonAsWorker),
            "time" 7 of!(WorkerTime),
            "| Warrior" 10 |l| wasp::seconds(l.armed()),
            "Dead" 7 of!(DeadTime),
            "| Pushing" 10 of!(PushTime),
            "Tiles" 6 of!(PushTiles),
            "Docked" 7 of!(Docked),
            "Blocks" 7 of!(Blocks),
            "Survived" 9 of!(Saved),
            "Burnt" 6 of!(Burnt),
            "Saves" 6 of!(Saves),
        ],
        _ => columns![
            "Won" 4 |l| l.won().to_string(),
            "Lost" 5 |l| l.lost().to_string(),
            "Decided" 8 |l| l.decided().to_string(),
            "| Kills" 8 |l| l.kills().to_string(),
            "Queens" 7 of!(KilledQueens),
            "Deaths" 7 |l| l.deaths().to_string(),
            "Streak" 7 of!(Streak),
            "| Pods" 7 |l| l.pods().to_string(),
            "Upgrades" 9 |l| l.upgrades().to_string(),
            "Claims" 7 of!(Claims),
            "| Pushing" 10 of!(PushTime),
            "Blocks" 7 of!(Blocks),
            "| Time" 8 |l| wasp::seconds(l.ticks),
        ],
    }
}

fn wasp_key(page: usize) -> &'static [&'static str] {
    match page {
        1 => &[
            "Won, Lost: rounds, and how: by queen kills, cargo, the freighter (ship), or on time.",
            "Decided: he killed the queen last, brought the last pod, or pushed the ship over the line.",
            "Part in: won rounds in which he did some of what won them.  Gave: his pod filled the enemy's last bay.",
        ],
        2 => &[
            "Hit: kills of 100 attacks.  Pod, Ship: victims with a pod, and at the freighter.",
            "Double: two kills within 3 s.  Streak: most kills in one life.  Shield: attacks his shield stopped.",
        ],
        3 => &["Given: pods in the enemy's bays.  Knocked: enemy throws he knocked away."],
        4 => &[
            "Queen, Worker: rounds.  Survived: blocks he was saved from.  Burnt: blocks he wasn't.",
            "Saves: own blockers he saved by killing the one who pushed.",
        ],
        _ => &["Click a pilot for everything about him."],
    }
}

fn wasp_row(l: &wasp::Line, page: usize) -> String {
    let mark = if l.left { " *L" } else { "" };
    let name: String = l.name.chars().take(NAME - mark.len()).collect();
    let mut t = format!("{:<NAME$}", name + mark);
    for (head, wide, get) in wasp_columns(page) {
        let v = get(l);
        match head.starts_with('|') {
            true => t += &format!(" |{v:>w$}", w = wide - 2),
            false => t += &format!("{v:>wide$}"),
        }
    }
    t
}

fn wasp_header(page: usize) -> String {
    let mut t = format!("{:<NAME$}", "Pilot");
    for (head, wide, _) in wasp_columns(page) {
        match head.strip_prefix("| ") {
            Some(h) => t += &format!(" |{h:>w$}", w = wide - 2),
            None => t += &format!("{head:>wide$}"),
        }
    }
    t
}

pub const WASP_KEY: &str = "*L = left before the end";

fn team_name(team: u16) -> &'static str {
    modes::wasp::game::TEAMS[usize::from(team == 1)]
}

/// "Winner: Blue, 3 rounds".
fn wasp_team(t: &wasp::Table, team: u16) -> String {
    let name = team_name(team);
    let n = t.score()[usize::from(team == 1)];
    let rounds = format!("{n} round{}", if n == 1 { "" } else { "s" });
    match t.winner {
        Some(w) if w == team => format!("Winner: {name}, {rounds}"),
        Some(_) => format!("Loser: {name}, {rounds}"),
        None => format!("{name}, {rounds}"),
    }
}

fn wasp_rows(t: &wasp::Table, page: usize, who: Option<&Who>) -> Vec<Row> {
    let is = |w: &Who, l: &wasp::Line| (l.team, &l.name) == (w.team, &w.name);
    if let Some(l) = who.and_then(|w| t.lines.iter().find(|l| is(w, l))) {
        return plain(wasp_sheet(t, l));
    }
    let mut out = plain(vec![wasp_header(page)]);
    let first = t.winner.map_or(0, |w| w.min(1));
    let sorted = t.sorted();
    for team in [first, 1 - first] {
        let his: Vec<_> = sorted.iter().filter(|l| l.team == team).collect();
        if his.is_empty() {
            continue;
        }
        out.extend(plain(vec![wasp_team(t, team)]));
        out.extend(his.iter().map(|l| Row {
            text: wasp_row(l, page),
            who: Some(Who {
                team,
                name: l.name.clone(),
            }),
        }));
        out.extend(plain(vec![wasp_row(&t.total(team), page)]));
    }
    let mut more = Vec::new();
    if page == 0 {
        if !t.rounds.is_empty() {
            more.push("Rounds ====".to_owned());
            let all = t.rounds.iter().enumerate();
            more.extend(all.map(|(i, r)| format!("{:>2}. {}", i + 1, r.text())));
        }
        more.push("Highlights ====".into());
        more.extend(t.highlights());
    }
    more.push("Key ====".into());
    more.extend(wasp_key(page).iter().map(|k| (*k).to_owned()));
    if t.lines.iter().any(|l| l.left) {
        more.push(WASP_KEY.into());
    }
    out.extend(plain(more));
    out
}

/// Everything about one pilot, beside his team and the other one: in two
/// columns.
fn wasp_sheet(t: &wasp::Table, l: &wasp::Line) -> Vec<String> {
    const HALF: usize = WASP_WIDE / 2;
    let (his, other) = (t.total(l.team), t.total(1 - l.team.min(1)));
    let mut out = vec![format!(
        "{} of {}: {} in play. Click here to go back.",
        l.name,
        team_name(l.team),
        wasp::seconds(l.ticks)
    )];
    let group = |(head, all): &(&'static str, &'static [Stat])| {
        let mut part = vec![format!(
            "{head:<32}{:>8}{:>8}{:>8}",
            "Pilot", "Team", "Enemy"
        )];
        part.extend(all.iter().map(|&s| {
            format!(
                "  {:<30}{:>8}{:>8}{:>8}",
                s.text(),
                number(l, s),
                number(&his, s),
                number(&other, s)
            )
        }));
        part.push(String::new());
        part
    };
    let mut sides = [Vec::new(), Vec::new()];
    for g in Stat::GROUPS {
        let i = usize::from(sides[1].len() < sides[0].len());
        sides[i].extend(group(g));
    }
    let [a, b] = sides;
    for i in 0..a.len().max(b.len()) {
        let at = |v: &Vec<String>| v.get(i).cloned().unwrap_or_default();
        let line = format!("{:<HALF$}{}", at(&a), at(&b));
        out.push(line.trim_end().to_owned());
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}

/// The button and its window.
#[derive(Default)]
pub struct StatsWindow {
    pub open: bool,
    pub tab: usize,
    /// Of a mode whose tabs have pages; and the pilot looked at.
    pub page: usize,
    pub who: Option<Who>,
    pub scroll: usize,
    /// Opened by a match's end: closes at this time unless pinned.
    pub auto_until: Option<f64>,
}

/// How long the match stats show by themselves after a match (seconds).
pub const AUTO_SHOW: f64 = 5.0;

impl StatsWindow {
    /// The button on a HUD `ui_w` pixels wide: its right edge 8 pixels left
    /// of the energy bar (35 % of the width, centred).
    pub fn button_rect_for(ui_w: f32) -> Rect {
        let w = LABEL.len() as f32 * BitmapFont::W + 10.0;
        let half = (ui_w as u32 / 2) as f32;
        let bar = (ui_w * 0.35) as u32 as f32;
        let left = half - (bar / 2.0).floor();
        Rect::new(left - 8.0 - w, 6.0, w, BitmapFont::H + 6.0)
    }

    /// A match was won: show its stats (Last match) for 5 seconds. If the
    /// window was open already it stays open.
    pub fn auto_show(&mut self, now: f64) {
        let was_open = self.open;
        self.open = true;
        (self.tab, self.page, self.who) = (0, 0, None);
        self.scroll = 0;
        self.auto_until = (!was_open).then_some(now + AUTO_SHOW);
    }

    /// Open it there (`dev_script`).
    pub fn show(&mut self, tab: usize, page: usize, who: Option<String>) {
        (self.open, self.tab, self.page) = (true, tab.min(2), page);
        self.who = who.and_then(|n| {
            let (team, name) = n.split_once(' ')?;
            Some(Who {
                team: team.parse().ok()?,
                name: name.to_owned(),
            })
        });
    }

    /// Keep the window open (the player clicked in it).
    pub fn pin(&mut self) {
        self.auto_until = None;
    }

    /// Close the shown match stats once their 5 seconds are over.
    pub fn update(&mut self, now: f64) {
        if self.auto_until.is_some_and(|t| now >= t) {
            self.open = false;
            self.auto_until = None;
        }
    }

    fn button_rect() -> Rect {
        Self::button_rect_for(crate::view::ui_w())
    }

    fn rows(&self, r: Source) -> Vec<Row> {
        r.rows(self.tab, self.page, self.who.as_ref())
    }

    /// Lines above the rows: the tabs, and the pages.
    fn above(r: Source) -> f32 {
        if r.pages().is_empty() {
            1.5
        } else {
            3.0
        }
    }

    /// The window's frame for `rows` rows.
    fn frame(rows: usize, r: Source) -> Rect {
        let w = (r.wide() as f32 + 2.0) * BitmapFont::W;
        let h = (rows.min(ROWS) as f32 + 1.5 + Self::above(r)) * BitmapFont::H + 8.0;
        let x = ((crate::view::ui_w() - w) / 2.0).max(4.0);
        // (Clear of the score of a Team versus match.)
        Rect::new(x, 72.0, w, h)
    }

    /// Row `n` of those shown.
    fn row_rect(f: Rect, r: Source, n: usize) -> Rect {
        let y = f.y + 8.0 + (n as f32 + Self::above(r)) * BitmapFont::H;
        Rect::new(f.x + 4.0, y, f.w - 8.0, BitmapFont::H)
    }

    fn page_rects(f: Rect, r: Source) -> Vec<Rect> {
        let below = Rect::new(f.x, f.y + 1.5 * BitmapFont::H, f.w, f.h);
        Self::tab_rects(below, r.pages())
    }

    /// The tabs' rectangles inside the frame `f`.
    fn tab_rects(f: Rect, tabs: &[&str]) -> Vec<Rect> {
        let mut x = f.x + 6.0;
        tabs.iter()
            .map(|t| {
                let w = (t.len() as f32 + 2.0) * BitmapFont::W;
                let r = Rect::new(x, f.y + 4.0, w, BitmapFont::H + 2.0);
                x += w + 8.0;
                r
            })
            .collect()
    }

    /// A click at `p` (HUD pixels): the button opens or closes the window;
    /// a tab is chosen. The window stays open otherwise (owner: until it is
    /// closed). Returns whether the click was used.
    pub fn click(&mut self, p: (f32, f32), r: Source) -> bool {
        let at = vec2(p.0, p.1);
        if Self::button_rect().contains(at) {
            self.open = !self.open;
            self.auto_until = None;
            return true;
        }
        if !self.open {
            return false;
        }
        let rows = self.rows(r);
        let f = Self::frame(rows.len(), r);
        for (i, t) in Self::tab_rects(f, r.tabs()).iter().enumerate() {
            if t.contains(at) {
                self.tab = i;
                self.scroll = 0;
                self.pin();
                return true;
            }
        }
        let page = Self::page_rects(f, r).iter().position(|p| p.contains(at));
        if let Some(i) = page {
            (self.page, self.who, self.scroll) = (i, None, 0);
            self.pin();
            return true;
        }
        let shown = rows.iter().skip(self.scroll).take(ROWS).enumerate();
        let hit = { shown }.find(|(n, _)| Self::row_rect(f, r, *n).contains(at));
        if let (Some((n, row)), false) = (hit, r.pages().is_empty()) {
            let back = self.who.is_some() && n + self.scroll == 0;
            if back || row.who.is_some() {
                self.who = row.who.clone();
                self.scroll = 0;
            }
        }
        let inside = f.contains(at);
        if inside {
            self.pin();
        }
        inside
    }

    /// The mouse wheel over the window scrolls its rows.
    pub fn wheel(&mut self, p: (f32, f32), r: Source, rows_by: i32) {
        if !self.open {
            return;
        }
        let n = self.rows(r).len();
        if Self::frame(n, r).contains(vec2(p.0, p.1)) {
            let max = n.saturating_sub(ROWS) as i32;
            self.scroll = (self.scroll as i32 + rows_by).clamp(0, max) as usize;
        }
    }

    pub fn draw(&self, r: Source, font: &BitmapFont) {
        let b = Self::button_rect();
        let (mx, my) = crate::view::ui_mouse();
        let lit = self.open || b.contains(vec2(mx, my));
        tube_frame(
            b,
            if lit {
                Color::new(0.10, 0.35, 0.12, 0.95)
            } else {
                Color::new(0.02, 0.08, 0.03, 0.85)
            },
        );
        font.draw(LABEL, b.x + 5.0, b.y + 3.0, TextColour::Green);
        if !self.open {
            return;
        }
        let text = self.rows(r);
        let f = Self::frame(text.len(), r);
        tube_frame(f, Color::new(0.02, 0.06, 0.03, 0.95));
        let on = (self.who.is_none()).then_some(self.page);
        for (names, rects, on) in [
            (r.tabs(), Self::tab_rects(f, r.tabs()), Some(self.tab)),
            (r.pages(), Self::page_rects(f, r), on),
        ] {
            for (i, (t, rect)) in names.iter().zip(rects).enumerate() {
                let label = format!("[{t}]");
                let c = if on == Some(i) {
                    TextColour::Yellow
                } else {
                    crate::ui::hover_fill(crate::ui::text_rect(rect.x, rect.y, &label));
                    TextColour::Blue
                };
                font.draw(&label, rect.x, rect.y, c);
            }
        }
        for (n, row) in text.iter().skip(self.scroll).take(ROWS).enumerate() {
            let (rect, line) = (Self::row_rect(f, r, n), &row.text);
            let back = self.who.is_some() && n + self.scroll == 0;
            if row.who.is_some() || back {
                crate::ui::hover_fill(rect);
            }
            let c = if line.starts_with("Winner") || line.starts_with("Loser") || back {
                TextColour::Yellow
            } else if line.ends_with(" ====") {
                TextColour::Pink
            } else {
                TextColour::Green
            };
            font.draw(line, f.x + 6.0, rect.y, c);
        }
        if text.len() > ROWS {
            let last = (self.scroll + ROWS).min(text.len());
            let more = format!("{}-{last} of {}", self.scroll + 1, text.len());
            let x = f.x + f.w - 8.0 - more.len() as f32 * BitmapFont::W;
            font.draw_faded(&more, x, f.y + 5.0, TextColour::Green, 0.6);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use modes::stats::Table;

    fn line(id: u16, name: &str, team: u16, k: u32) -> Line {
        Line {
            id,
            name: name.into(),
            team,
            k,
            ticks: 6000,
            ..Line::default()
        }
    }

    fn recorder() -> Recorder {
        let round = Table {
            lines: vec![
                line(0, "Ann", 0, 1),
                line(1, "Bob", 1, 3),
                line(2, "A very long pilot name indeed", 1, 0),
            ],
            ticks: 6000,
            winner: Some(1),
        };
        let mut r = Recorder::default();
        r.last_round = Some(round.clone());
        r.this_match = Some(round);
        r
    }

    #[test]
    fn button_sits_just_left_of_the_energy_bar() {
        let b = StatsWindow::button_rect_for(1024.0);
        assert_eq!(b.x + b.w, 333.0 - 8.0);
        assert!(b.y + b.h <= 24.0);
    }

    #[test]
    fn rows_show_winner_first_and_the_key() {
        let r = rows(&recorder(), 2);
        assert_eq!(r[0], HEADER);
        assert_eq!(r[1], "Winner: Freq 1");
        assert!(r[2].starts_with("| Bob "), "{}", r[2]);
        assert!(r.iter().any(|l| l == "Loser: Freq 0"));
        assert!(r.iter().any(|l| l.starts_with("| Team ")));
        assert!(r.iter().any(|l| l == "Highlights ===="));
        assert_eq!(r.last().unwrap(), KEY);
    }

    #[test]
    fn team_versus_has_its_own_columns() {
        let mut r = versus::Recorder::default();
        assert_eq!(texts(Source::Versus(&r), 0), [NO_VERSUS]);
        assert_eq!(texts(Source::Versus(&r), 1), [NO_MATCH]);
        let line = |name: &str, team, kills, gone| versus::Line {
            name: name.into(),
            team,
            kills,
            gone,
            given: 12_345,
            ..Default::default()
        };
        r.last_match = Some(versus::Table {
            lines: vec![
                line("Ann", 0, 2, true),
                line("A very long pilot", 1, 9, false),
            ],
            ticks: 76_100,
            score: [2, 9],
            winner: Some(1),
        });
        let rows = texts(Source::Versus(&r), 0);
        assert_eq!(rows[1], "Winner: Freq 1, 9 points");
        assert!(
            rows[2].starts_with("| A very long  |     9 |"),
            "{}",
            rows[2]
        );
        assert!(rows.iter().any(|l| l.starts_with("| Ann *  ")));
        assert!(rows.iter().any(|l| l == "The match took 12:41."));
        for l in rows.iter().filter(|l| l.starts_with("| ")) {
            assert_eq!(l.len(), VERSUS_HEADER.len(), "{l}");
        }
        let widest = rows.iter().map(String::len).max();
        assert_eq!(widest, Some(VERSUS_HEADER.len()));
        assert_eq!(Source::Versus(&r).tabs().len(), 2);
    }

    #[test]
    fn long_names_are_cut() {
        let r = rows(&recorder(), 2);
        let players: Vec<&String> = r.iter().filter(|l| l.starts_with("| ")).collect();
        assert!(
            players.iter().all(|l| l.len() == HEADER.len()),
            "{players:#?}"
        );
        assert!(r.iter().any(|l| l.starts_with("| A very long  |")));
    }

    #[test]
    fn empty_tabs_say_why() {
        assert_eq!(rows(&Recorder::default(), 0), [NO_STATS]);
        assert_eq!(rows(&Recorder::default(), 1), [NO_MATCH]);
        assert_eq!(rows(&Recorder::default(), 2), [NO_STATS]);
        assert_eq!(TABS, ["Last match", "This match", "Last round"]);
        assert_eq!(LABEL, "Stats for last match");
        assert_eq!(StatsWindow::default().tab, 0, "opens on Last match");
        assert!(rows(&recorder(), 1)[0] == HEADER);
    }

    #[test]
    fn after_a_match_it_shows_for_five_seconds() {
        let mut w = StatsWindow {
            tab: 2,
            scroll: 4,
            ..Default::default()
        };
        w.auto_show(100.0);
        assert!(w.open && w.tab == 0 && w.scroll == 0);
        w.update(104.9);
        assert!(w.open);
        w.update(105.0);
        assert!(!w.open, "back into the menu");
        // Clicked in those 5 seconds: it stays.
        w.auto_show(200.0);
        w.pin();
        w.update(210.0);
        assert!(w.open);
        // Already open when the match ends: stays open, on Last match.
        let mut open = StatsWindow {
            open: true,
            tab: 1,
            ..Default::default()
        };
        open.auto_show(0.0);
        open.update(9.0);
        assert!(open.open && open.tab == 0);
    }

    #[test]
    fn left_players_are_marked() {
        let mut r = recorder();
        let t = r.last_round.as_mut().unwrap();
        t.lines[0].left_fight = true;
        t.lines[1].left_arena = true;
        let text = rows(&r, 2);
        assert!(text.iter().any(|l| l.starts_with("| Ann *S ")));
        assert!(text.iter().any(|l| l.starts_with("| Bob *D ")));
    }

    fn texts(s: Source, tab: usize) -> Vec<String> {
        s.rows(tab, 0, None).into_iter().map(|r| r.text).collect()
    }

    fn wasps() -> wasp::Recorder {
        let mut t = wasp::Table::default();
        let name = |id: u16| ["Ann", "Bob"][id as usize].to_owned();
        t.line(0, 0, &name).gain(Stat::Delivered, 7);
        t.line(1, 1, &name).gain(Stat::KilledWorkers, 2);
        t.line(1, 1, &name).gain(Stat::WonQueen, 1);
        t.line(1, 1, &name).left = true;
        t.winner = Some(1);
        t.rounds.push(wasp::Round {
            winner: Some(1),
            how: wasp::How::Queen,
            by: Some("Bob".into()),
            ticks: 6_500,
        });
        let mut r = wasp::Recorder::default();
        r.last_match = Some(t);
        r
    }

    #[test]
    fn killer_wasps_table() {
        let none = wasp::Recorder::default();
        assert_eq!(texts(Source::Wasp(&none), 0), [NO_STATS]);
        assert_eq!(texts(Source::Wasp(&none), 1), [NO_MATCH]);
        let r = wasps();
        let v = texts(Source::Wasp(&r), 0);
        assert_eq!(v[1], "Winner: Blue, 1 round");
        assert!(v[2].starts_with("Bob *L "), "{v:#?}");
        assert!(v.contains(&"Loser: Orange, 0 rounds".to_owned()));
        assert!(v.contains(
            &" 1. Blue killed the queen three times (last queen kill: Bob) in 1:05".to_owned()
        ));
        assert!(v.contains(&WASP_KEY.to_owned()));
        for page in 0..WASP_PAGES.len() {
            let rows = Source::Wasp(&r).rows(0, page, None);
            let head = rows[0].text.len();
            // (All columns stand under their heads.)
            for r in rows.iter().filter(|r| r.who.is_some()) {
                assert_eq!(r.text.len(), head, "{}", r.text);
            }
            for r in &rows {
                assert!(r.text.len() <= WASP_WIDE, "{} {}", r.text.len(), r.text);
            }
        }
    }

    #[test]
    fn everything_about_a_pilot() {
        let r = wasps();
        let rows = Source::Wasp(&r).rows(0, 0, None);
        let bob = rows[2].who.clone().unwrap();
        let sheet = Source::Wasp(&r).rows(0, 0, Some(&bob));
        assert!(sheet[0].text.starts_with("Bob of Blue"));
        let all: String = sheet.iter().map(|r| r.text.clone() + "\n").collect();
        for s in Stat::ALL {
            assert!(all.contains(s.text()), "{}", s.text());
        }
        assert!(sheet.iter().all(|r| r.text.len() <= WASP_WIDE));
        // A match he wasn't in: the table.
        let gone = Who {
            team: 0,
            name: "Bob".into(),
        };
        assert_eq!(Source::Wasp(&r).rows(0, 0, Some(&gone)), rows);
    }
}
