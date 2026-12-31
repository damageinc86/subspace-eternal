//! The stat box: Continuum's player roster in the top-left corner. F2
//! cycles its views (Names, Points, Point Sort, Team Sort, Full,
//! Frequency, hidden), PgUp/PgDn move the selection tick. Layout and
//! rules after the nullspace-rs client's `statbox.rs` (read for facts):
//! names cut to 12 letters, your own team in yellow, others white; Team
//! Sort heads each team with its frequency, a dashed line and its count.

use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;

const NAME_LEN: usize = 12;
const SQUAD_LEN: usize = 10;
/// Rows shown at once (nullspace-rs: a sliding view of 20).
/// Rows shown by default ("Stat box lines" in Settings > Game screen).
pub const ROWS: usize = 20;

/// The stat box views, in F2 order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum View {
    Names,
    Points,
    PointSort,
    /// Players grouped by frequency (owner, 2026-12-02: the default; F2
    /// cycles on from here).
    #[default]
    TeamSort,
    Full,
    Frequency,
    Hidden,
}

/// Continuum's rating R and average Ave (nullspace `StatBox.cpp`): from
/// points for kills only.
fn rating(p: &RosterPlayer) -> (i64, f32) {
    let (wins, losses) = (i64::from(p.wins), i64::from(p.losses));
    let r = (p.kill_points + (wins - losses) * 10) * 10 / (wins + 100);
    let average = if wins > 0 {
        p.kill_points as f32 / wins as f32
    } else {
        0.0
    };
    (r.max(0), average)
}

/// What the roster knows about a player.
#[derive(Clone, Debug, Default)]
pub struct RosterPlayer {
    /// The player's id in the world.
    pub id: u16,
    pub name: String,
    pub squad: String,
    pub freq: u16,
    pub points: i64,
    /// The part of them from kills.
    pub kill_points: i64,
    pub wins: u32,
    pub losses: u32,
    pub flags: u32,
    pub me: bool,
    /// Watching (in spectator mode): a green "S" beside the name.
    pub spectating: bool,
    /// Rides on you.
    pub rider: bool,
    /// Has a King of the Hill crown.
    pub crown: bool,
}

/// The mark beside a roster name (`spectate.bm2` frame, as Continuum picks
/// it): 0 the red tick, 1 a spectator's "S", 3 somebody riding on you, 5 a
/// crown, 7 a spectator with one, 9 a rider with one; one more when ticked.
pub fn mark(ticked: bool, p: &RosterPlayer) -> Option<u32> {
    let rider = p.rider && !p.spectating;
    let kind = 3 * u32::from(p.crown) + 2 * u32::from(rider);
    // (The sheet ends with a ticked rider with a crown.)
    let kind = (kind + u32::from(p.spectating)).min(5);
    (u32::from(ticked) + 2 * kind).checked_sub(1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    /// Your own team (yellow).
    Own,
    Other,
    /// Team headings (red).
    Heading,
}

/// One row of the box: its text (the font is fixed width, so columns are
/// spaces) and the player it is about, if any.
#[derive(Clone, Debug)]
pub struct Line {
    text: String,
    pub colour: Colour,
    pub player: Option<usize>,
}

#[cfg(test)]
impl Line {
    pub fn text(&self) -> String {
        self.text.clone()
    }
}

#[derive(Default)]
pub struct Statbox {
    pub view: View,
    /// The ticked player, by name (so the tick stays on them while others
    /// come and go); `None` = the top player.
    pub selected_name: Option<String>,
    /// Rows shown (0: [`ROWS`]); Settings > Game screen > Stat box lines.
    pub rows: usize,
}

impl View {
    /// In F2's order (Settings > Game screen > Stat box, by its place).
    pub const ALL: [View; 7] = [
        View::Names,
        View::Points,
        View::PointSort,
        View::TeamSort,
        View::Full,
        View::Frequency,
        View::Hidden,
    ];

    pub fn label(self) -> &'static str {
        match self {
            View::Names => "Names",
            View::Points => "Points",
            View::PointSort => "Point Sort",
            View::TeamSort => "Team Sort",
            View::Full => "Full",
            View::Frequency => "Frequency",
            View::Hidden => "Hidden",
        }
    }

    pub fn index(self) -> usize {
        View::ALL.iter().position(|v| *v == self).unwrap_or(3)
    }
}

impl Statbox {
    /// F2: the next view.
    pub fn next_view(&mut self) {
        self.view = match self.view {
            View::Names => View::Points,
            View::Points => View::PointSort,
            View::PointSort => View::TeamSort,
            View::TeamSort => View::Full,
            View::Full => View::Frequency,
            View::Frequency => View::Hidden,
            View::Hidden => View::Names,
        };
    }

    /// The row the tick is on, in the list as shown: the ticked player's
    /// row, or the first player's if they are gone.
    pub fn selected_row(&self, players: &[RosterPlayer]) -> Option<usize> {
        let my_freq = players.iter().find(|p| p.me).map_or(0, |p| p.freq);
        let rows = lines(self.view, players, my_freq);
        let named = self.selected_name.as_ref().and_then(|n| {
            rows.iter()
                .position(|l| l.player.is_some_and(|i| &players[i].name == n))
        });
        named.or_else(|| rows.iter().position(|l| l.player.is_some()))
    }

    /// The id of the ticked player (F7 attaches to them).
    pub fn selected_id(&self, players: &[RosterPlayer]) -> Option<u16> {
        let my_freq = players.iter().find(|p| p.me).map_or(0, |p| p.freq);
        let row = self.selected_row(players)?;
        let i = lines(self.view, players, my_freq).get(row)?.player?;
        Some(players[i].id)
    }

    /// PgUp / PgDn: move the tick one player up or down the list as shown
    /// (headings are skipped), and bring a hidden box back.
    pub fn move_selected(&mut self, down: bool, players: &[RosterPlayer]) {
        if self.view == View::Hidden {
            self.view = View::TeamSort;
            return;
        }
        let my_freq = players.iter().find(|p| p.me).map_or(0, |p| p.freq);
        let rows = lines(self.view, players, my_freq);
        let Some(at) = self.selected_row(players) else {
            return;
        };
        let next = if down {
            (at + 1..rows.len()).find(|&r| rows[r].player.is_some())
        } else {
            (0..at).rev().find(|&r| rows[r].player.is_some())
        };
        let row = next.unwrap_or(at);
        if let Some(i) = rows[row].player {
            self.selected_name = Some(players[i].name.clone());
        }
    }

    /// Draw in the top-left corner (HUD pixels).
    pub fn draw(
        &self,
        players: &[RosterPlayer],
        font: &BitmapFont,
        tick: &Texture2D,
        banner: Option<&Texture2D>,
    ) {
        if self.view == View::Hidden || players.is_empty() {
            return;
        }
        let my_freq = players.iter().find(|p| p.me).map_or(0, |p| p.freq);
        let rows = lines(self.view, players, my_freq);
        let (left, right) = heading(self.view, players.len());
        let width_chars = rows
            .iter()
            .map(|l| l.text.len())
            .chain([left.len() + 1 + right.len()])
            .max()
            .unwrap_or(10);
        let (x0, y0) = (2.0, 2.0);
        let banner_space = if banner.is_some() && self.view != View::Frequency {
            16.0
        } else {
            0.0
        };
        let text_x = x0 + 13.0;
        let banner_x = text_x + NAME_LEN as f32 * BitmapFont::W;
        let w = 13.0 + banner_space + width_chars as f32 * BitmapFont::W + 4.0;
        let r = if self.rows == 0 { ROWS } else { self.rows };
        let shown = rows.len().min(r);
        let h = 4.0 + (shown as f32 + 1.0) * BitmapFont::H + 6.0;
        draw_rectangle(x0, y0, w, h, Color::new(0.0, 0.0, 0.0, 0.85));
        let border = Color::new(0.52, 0.52, 0.56, 1.0);
        draw_rectangle_lines(x0, y0, w, h, 1.0, border);
        font.draw(&left, text_x, y0 + 3.0, TextColour::Green);
        let rx = x0 + w - 4.0 - right.len() as f32 * BitmapFont::W;
        font.draw(&right, rx, y0 + 3.0, TextColour::Green);
        let line_y = y0 + 3.0 + BitmapFont::H + 2.0;
        draw_rectangle(x0 + 1.0, line_y, w - 2.0, 1.0, border);
        // Keep the ticked row in view.
        let sel_row = self.selected_row(players).unwrap_or(0);
        let top = sel_row
            .saturating_sub(r - 1)
            .min(rows.len().saturating_sub(r));
        for (n, l) in rows.iter().skip(top).take(r).enumerate() {
            let y = line_y + 3.0 + n as f32 * BitmapFont::H;
            let c = match l.colour {
                Colour::Own => TextColour::Yellow,
                Colour::Other => TextColour::White,
                Colour::Heading => TextColour::Crimson,
            };
            if banner_space > 0.0 && l.player.is_some() {
                let name = cut(&l.text, NAME_LEN);
                let rest: String = l.text.chars().skip(NAME_LEN).collect();
                font.draw(&name, text_x, y, c);
                font.draw(&rest, banner_x + banner_space, y, c);
            } else {
                font.draw(&l.text, text_x, y, c);
            }
            let Some(k) = l.player else { continue };
            if let Some(tex) = banner.filter(|_| players[k].me) {
                draw_texture(tex, banner_x + 2.0, y + 2.0, WHITE);
            }
            if let Some(frame) = mark(top + n == sel_row, &players[k]) {
                // The roster's red tick, spectator and crown marks
                // (spectate.bm2).
                draw_texture_ex(
                    tick,
                    x0 + 3.0,
                    y + 2.0,
                    WHITE,
                    DrawTextureParams {
                        source: Some(Rect::new(frame as f32 * 8.0, 0.0, 8.0, 8.0)),
                        ..Default::default()
                    },
                );
            }
        }
    }
}

/// The heading: the number of players on the left, the view's name (or
/// column names) on the right.
fn heading(view: View, count: usize) -> (String, String) {
    let right = match view {
        View::Points => "Points".into(),
        View::PointSort => "Point Sort".into(),
        View::TeamSort => "Team Sort".into(),
        View::Full => format!(
            "{:<w$} {:>4} {:>4} {:>4} {:>4}",
            "Squad",
            "W",
            "L",
            "R",
            "Ave",
            w = SQUAD_LEN
        ),
        View::Frequency => "Points  Win Lose Flag".into(),
        _ => String::new(),
    };
    let left = if view == View::Frequency {
        "Freq".into()
    } else {
        count.to_string()
    };
    (left, right)
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Player order for a view (indices into `players`).
pub fn sorted(view: View, players: &[RosterPlayer]) -> Vec<usize> {
    let mut v: Vec<usize> = (0..players.len()).collect();
    let name = |i: &usize| players[*i].name.to_lowercase();
    match view {
        View::PointSort => v.sort_by(|a, b| {
            players[*b]
                .points
                .cmp(&players[*a].points)
                .then(name(a).cmp(&name(b)))
        }),
        View::TeamSort | View::Frequency => v.sort_by(|a, b| {
            players[*a]
                .freq
                .cmp(&players[*b].freq)
                .then(players[*b].points.cmp(&players[*a].points))
                .then(name(a).cmp(&name(b)))
        }),
        _ => v.sort_by_key(name),
    }
    v
}

/// The rows of the box for a view.
pub fn lines(view: View, players: &[RosterPlayer], my_freq: u16) -> Vec<Line> {
    let colour = |p: &RosterPlayer| {
        if p.freq == my_freq {
            Colour::Own
        } else {
            Colour::Other
        }
    };
    let order = sorted(view, players);
    let points_w = players
        .iter()
        .map(|p| p.points.to_string().len())
        .max()
        .unwrap_or(1);
    let row = |i: usize, text: String| Line {
        text,
        colour: colour(&players[i]),
        player: Some(i),
    };
    match view {
        View::Hidden => Vec::new(),
        View::Names => order
            .into_iter()
            .map(|i| row(i, format!("{:<NAME_LEN$}", cut(&players[i].name, NAME_LEN))))
            .collect(),
        View::Points | View::PointSort => order
            .into_iter()
            .map(|i| {
                let p = &players[i];
                row(
                    i,
                    format!(
                        "{:<NAME_LEN$}  {:>points_w$}",
                        cut(&p.name, NAME_LEN),
                        p.points
                    ),
                )
            })
            .collect(),
        View::TeamSort => {
            let mut out = Vec::new();
            let mut last = None;
            for i in order {
                let p = &players[i];
                if last != Some(p.freq) {
                    last = Some(p.freq);
                    let count = players.iter().filter(|q| q.freq == p.freq).count();
                    let freq = if p.freq < 100 {
                        format!("{:04}", p.freq)
                    } else {
                        "----".into()
                    };
                    out.push(Line {
                        text: format!("{freq}-------------{count:>3}"),
                        colour: Colour::Heading,
                        player: None,
                    });
                }
                let text = format!("{:<NAME_LEN$}{:>8}", cut(&p.name, NAME_LEN), p.points);
                out.push(row(i, text));
            }
            out
        }
        View::Full => order
            .into_iter()
            .map(|i| {
                let p = &players[i];
                let (rating, average) = rating(p);
                row(
                    i,
                    format!(
                        "{:<NAME_LEN$} {:<SQUAD_LEN$} {:>4} {:>4} {:>4} {:>4.1}",
                        cut(&p.name, NAME_LEN),
                        cut(&p.squad, SQUAD_LEN),
                        p.wins,
                        p.losses,
                        rating,
                        average
                    ),
                )
            })
            .collect(),
        View::Frequency => {
            let mut out: Vec<Line> = Vec::new();
            let mut freqs: Vec<u16> = order.iter().map(|&i| players[i].freq).collect();
            freqs.dedup();
            for f in freqs {
                let team = players.iter().filter(|p| p.freq == f);
                let (pts, w, l, fl) = team.fold((0i64, 0u32, 0u32, 0u32), |a, p| {
                    (a.0 + p.points, a.1 + p.wins, a.2 + p.losses, a.3 + p.flags)
                });
                let first = players.iter().position(|p| p.freq == f);
                out.push(Line {
                    text: format!("{f:<6}{pts:>8}{w:>5}{l:>5}{fl:>5}"),
                    colour: if f == my_freq {
                        Colour::Own
                    } else {
                        Colour::Other
                    },
                    player: first,
                });
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn spectators_are_marked() {
        let who = |spectating, rider, crown| RosterPlayer {
            spectating,
            rider,
            crown,
            ..Default::default()
        };
        let both = |p| (mark(false, &p), mark(true, &p));
        assert_eq!(both(who(false, false, false)), (None, Some(0)), "the tick");
        assert_eq!(both(who(true, false, false)), (Some(1), Some(2)), "an S");
        assert_eq!(both(who(false, true, false)), (Some(3), Some(4)), "a rider");
        assert_eq!(both(who(true, true, false)), (Some(1), Some(2)));
        assert_eq!(both(who(false, false, true)), (Some(5), Some(6)), "a crown");
        assert_eq!(both(who(false, true, true)), (Some(9), Some(10)));
    }

    use super::*;

    fn p(name: &str, freq: u16, points: i64) -> RosterPlayer {
        RosterPlayer {
            name: name.into(),
            freq,
            points,
            ..Default::default()
        }
    }

    #[test]
    fn rating_and_average_come_from_kills() {
        let of = |kill_points, wins, losses| {
            rating(&RosterPlayer {
                points: 9999,
                kill_points,
                wins,
                losses,
                ..Default::default()
            })
        };
        assert_eq!(of(0, 0, 0), (0, 0.0));
        assert_eq!(of(300, 20, 5), (37, 15.0)); // (300 + 150) * 10 / 120
        assert_eq!(of(0, 0, 30), (0, 0.0), "never below 0");
    }

    #[test]
    fn pgdn_walks_down_the_list_as_shown() {
        // The game's own order is not the order shown (sorted by name).
        let players = vec![
            p("Zed", 1, 0),
            p("Amy", 0, 5),
            p("Moe", 1, 9),
            p("Bob", 0, 1),
        ];
        let mut s = Statbox::default();
        let shown = |s: &Statbox| s.selected_name.clone();
        s.move_selected(true, &players);
        assert_eq!(
            shown(&s).as_deref(),
            Some("Bob"),
            "first PgDn from the top row (Amy)"
        );
        s.move_selected(true, &players);
        assert_eq!(shown(&s).as_deref(), Some("Moe"));
        s.move_selected(true, &players);
        assert_eq!(shown(&s).as_deref(), Some("Zed"));
        s.move_selected(true, &players);
        assert_eq!(shown(&s).as_deref(), Some("Zed"), "stops at the bottom");
        s.move_selected(false, &players);
        assert_eq!(shown(&s).as_deref(), Some("Moe"));
        // Point Sort: the same keys follow the points order.
        s.view = View::PointSort;
        s.move_selected(false, &players);
        assert_eq!(
            shown(&s).as_deref(),
            Some("Moe"),
            "Moe is already top in points"
        );
        s.move_selected(true, &players);
        assert_eq!(shown(&s).as_deref(), Some("Amy"));
    }

    #[test]
    fn tick_follows_the_player_when_others_leave() {
        let mut players = vec![p("Amy", 0, 0), p("Bob", 0, 0), p("Cal", 0, 0)];
        let mut s = Statbox {
            view: View::Names,
            ..Default::default()
        };
        s.move_selected(true, &players);
        s.move_selected(true, &players);
        assert_eq!(s.selected_row(&players), Some(2)); // Cal
        players.remove(0); // Amy leaves
        assert_eq!(s.selected_row(&players), Some(1), "still Cal");
    }

    #[test]
    fn team_sort_skips_headings() {
        let players = vec![p("Amy", 0, 0), p("Bob", 1, 0)];
        let mut s = Statbox {
            view: View::TeamSort,
            ..Default::default()
        };
        s.move_selected(true, &players);
        assert_eq!(s.selected_name.as_deref(), Some("Bob"));
        assert_eq!(
            s.selected_row(&players),
            Some(3),
            "heading, Amy, heading, Bob"
        );
    }

    #[test]
    fn team_sort_is_default_then_continuums_cycle() {
        let mut s = Statbox::default();
        assert_eq!(s.view, View::TeamSort, "owner 2026-12-02: the default");
        let order = [
            View::Full,
            View::Frequency,
            View::Hidden,
            View::Names,
            View::Points,
            View::PointSort,
            View::TeamSort,
        ];
        for v in order {
            s.next_view();
            assert_eq!(s.view, v);
        }
    }

    #[test]
    fn hidden_box_comes_back_as_team_sort() {
        let players = vec![p("Amy", 0, 0)];
        let mut s = Statbox {
            view: View::Hidden,
            ..Default::default()
        };
        s.move_selected(true, &players);
        assert_eq!(s.view, View::TeamSort);
    }

    #[test]
    fn point_sort_puts_the_highest_first() {
        let players = vec![p("a", 0, 5), p("b", 0, 50), p("c", 1, 20)];
        let order: Vec<&str> = sorted(View::PointSort, &players)
            .iter()
            .map(|&i| players[i].name.as_str())
            .collect();
        assert_eq!(order, ["b", "c", "a"]);
        let names: Vec<&str> = sorted(View::Names, &players)
            .iter()
            .map(|&i| players[i].name.as_str())
            .collect();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[test]
    fn team_sort_heads_each_team() {
        let players = vec![p("zed", 2, 10), p("amy", 1, 30), p("bob", 1, 5)];
        let lines = lines(View::TeamSort, &players, 1);
        let text: Vec<String> = lines.iter().map(|l| l.text()).collect();
        assert_eq!(text[0], "0001-------------  2");
        assert!(text[1].starts_with("amy") && text[1].ends_with("30"));
        assert!(text[2].starts_with("bob"));
        assert_eq!(text[3], "0002-------------  1");
        // Your own team in yellow, others white; team heads red.
        assert_eq!(lines[1].colour, Colour::Own);
        assert_eq!(lines[4].colour, Colour::Other);
        assert_eq!(lines[0].colour, Colour::Heading);
    }

    #[test]
    fn frequency_view_adds_up_each_team() {
        let players = vec![p("a", 0, 5), p("b", 0, 7), p("c", 3, 20)];
        let text: Vec<String> = lines(View::Frequency, &players, 0)
            .iter()
            .map(|l| l.text())
            .collect();
        assert!(text[0].starts_with('0') && text[0].contains("12"));
        assert!(text[1].starts_with('3') && text[1].contains("20"));
    }

    #[test]
    fn names_are_cut_to_twelve_letters() {
        let players = vec![p("masterofpuppetz", 0, 1)];
        let t = lines(View::Names, &players, 0)[0].text();
        assert_eq!(t.trim_end(), "masterofpupp");
    }
}
