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

impl Source<'_> {
    fn header(self) -> &'static str {
        match self {
            Source::Duel(_) => HEADER,
            Source::Versus(_) => VERSUS_HEADER,
            Source::Wasp(_) => WASP_HEADER,
        }
    }

    /// (A Team versus match has no rounds.)
    fn tabs(self) -> &'static [&'static str] {
        match self {
            Source::Duel(_) | Source::Wasp(_) => &TABS,
            Source::Versus(_) => &TABS[..2],
        }
    }

    fn rows(self, tab: usize) -> Vec<String> {
        match self {
            Source::Duel(r) => rows(r, tab),
            Source::Versus(r) => match (tab, &r.last_match, &r.this_match) {
                (0, Some(t), _) | (1, _, Some(t)) => versus_rows(t),
                (1, ..) => vec![NO_MATCH.into()],
                _ => vec![NO_VERSUS.into()],
            },
            Source::Wasp(r) => match [&r.last_match, &r.this_match, &r.last_round][tab.min(2)] {
                Some(t) => wasp_table(t),
                None if tab == 1 => vec![NO_MATCH.into()],
                None => vec![NO_STATS.into()],
            },
        }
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

pub const WASP_HEADER: &str = "| Player       | Kills | Queens | Deaths | Pods home | Thrown in | Upgrades | Claims | Pushing | Blocks |   Time ";
pub const WASP_KEY: &str = "Key: *L = left before the end";

fn wasp_row(l: &wasp::Line) -> String {
    let mark = if l.left { " *L" } else { "" };
    let name: String = format!("{}{mark}", l.name).chars().take(12).collect();
    format!(
        "| {name:<12} | {:>5} | {:>6} | {:>6} | {:>9} | {:>9} | {:>8} | {:>6} | {:>7} | {:>6} | {:>6} ",
        l.kills,
        l.queens,
        l.deaths,
        l.delivered,
        l.thrown,
        l.upgrades,
        l.claims,
        wasp::seconds(l.pushed),
        l.blocks,
        wasp::seconds(l.ticks)
    )
}

fn wasp_table(t: &wasp::Table) -> Vec<String> {
    let mut out = vec![WASP_HEADER.to_owned()];
    let first = t.winner.map_or(0, |w| w.min(1));
    let sorted = t.sorted();
    for team in [first, 1 - first] {
        if !sorted.iter().any(|l| l.team == team) {
            continue;
        }
        let name = modes::wasp::game::TEAMS[usize::from(team)];
        out.push(match t.winner {
            Some(w) if w == team => format!("Winner: {name}"),
            Some(_) => format!("Loser: {name}"),
            None => name.to_owned(),
        });
        out.extend(
            sorted
                .iter()
                .filter(|l| l.team == team)
                .map(|l| wasp_row(l)),
        );
        out.push(wasp_row(&t.total(team)));
    }
    out.push("Highlights ====".into());
    out.extend(t.highlights());
    if t.lines.iter().any(|l| l.left) {
        out.push(WASP_KEY.into());
    }
    out
}

/// The button and its window.
#[derive(Default)]
pub struct StatsWindow {
    pub open: bool,
    pub tab: usize,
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
        self.tab = 0;
        self.scroll = 0;
        self.auto_until = (!was_open).then_some(now + AUTO_SHOW);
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

    /// The window's frame for `rows` rows.
    fn frame(rows: usize, header: &str) -> Rect {
        let w = (header.len() as f32 + 2.0) * BitmapFont::W;
        let h = (rows.min(ROWS) as f32 + 3.0) * BitmapFont::H + 8.0;
        let x = ((crate::view::ui_w() - w) / 2.0).max(4.0);
        // (Clear of the score of a Team versus match.)
        Rect::new(x, 72.0, w, h)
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
        let f = Self::frame(r.rows(self.tab).len(), r.header());
        for (i, t) in Self::tab_rects(f, r.tabs()).iter().enumerate() {
            if t.contains(at) {
                self.tab = i;
                self.scroll = 0;
                self.pin();
                return true;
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
        let n = r.rows(self.tab).len();
        if Self::frame(n, r.header()).contains(vec2(p.0, p.1)) {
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
        let text = r.rows(self.tab);
        let f = Self::frame(text.len(), r.header());
        tube_frame(f, Color::new(0.02, 0.06, 0.03, 0.95));
        for (i, (t, rect)) in r
            .tabs()
            .iter()
            .zip(Self::tab_rects(f, r.tabs()))
            .enumerate()
        {
            let c = if i == self.tab {
                TextColour::Yellow
            } else {
                TextColour::Blue
            };
            let label = format!("[{t}]");
            if i != self.tab {
                crate::ui::hover_fill(crate::ui::text_rect(rect.x, rect.y, &label));
            }
            font.draw(&label, rect.x, rect.y, c);
        }
        for (n, line) in text.iter().skip(self.scroll).take(ROWS).enumerate() {
            let y = f.y + 8.0 + (n as f32 + 1.5) * BitmapFont::H;
            let c = if line.starts_with("Winner") || line.starts_with("Loser") {
                TextColour::Yellow
            } else if line.starts_with("Highlights") {
                TextColour::Pink
            } else {
                TextColour::Green
            };
            font.draw(line, f.x + 6.0, y, c);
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
        assert_eq!(Source::Versus(&r).rows(0), [NO_VERSUS]);
        assert_eq!(Source::Versus(&r).rows(1), [NO_MATCH]);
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
        let rows = Source::Versus(&r).rows(0);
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

    #[test]
    fn killer_wasps_table() {
        let mut t = wasp::Table::default();
        let name = |id: u16| ["Ann", "Bob"][id as usize].to_owned();
        t.line(0, 0, &name).delivered = 7;
        t.line(1, 1, &name).kills = 2;
        t.line(1, 1, &name).left = true;
        t.winner = Some(1);
        let mut r = wasp::Recorder::default();
        assert_eq!(Source::Wasp(&r).rows(0), [NO_STATS]);
        assert_eq!(Source::Wasp(&r).rows(1), [NO_MATCH]);
        r.last_match = Some(t);
        let v = Source::Wasp(&r).rows(0);
        assert_eq!((&v[0][..], &v[1][..]), (WASP_HEADER, "Winner: Blue"));
        assert!(v[2].starts_with("| Bob *L "), "{v:#?}");
        assert!(v
            .iter()
            .filter(|l| l.starts_with("| "))
            .all(|l| l.len() == WASP_HEADER.len()));
        assert!(v.contains(&"Loser: Orange".to_owned()) && v.contains(&WASP_KEY.to_owned()));
    }
}
