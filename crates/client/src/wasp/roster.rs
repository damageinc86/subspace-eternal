//! The window where everybody picks a role before a match (owner, 2026-12-29,
//! after Killer Queen Black's): a queen and her workers for each team. Click
//! a place and your ship and name stand there; when the roster is complete
//! the music plays and the window fades away. `.join` shows it in a match that
//! is on (owner, 2026-12-31): who is a person, and which places are bots'.

use super::art::{team_name, WaspArt};
use super::{faded, NAME, TEAM};
use crate::game::Game;
use crate::ui::{BitmapFont, TextColour};
use look::widgets;
use macroquad::prelude::*;
use modes::wasp::game::{Phase, Role, View};
use modes::wasp::{QUEEN, WORKER};

const PAD: f32 = 14.0;
/// The last ticks of the finished roster, in which it fades.
const FADE: f32 = 90.0;

pub fn shown(p: Phase) -> bool {
    matches!(p, Phase::Choosing(_) | Phase::Confirmed(_))
}

/// Whether places can still be picked.
pub fn open(p: Phase) -> bool {
    matches!(p, Phase::Choosing(_))
}

/// What a place is to somebody who wants to come into a match that is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Empty,
    Bot,
    /// A person's.
    Taken,
    /// We wait for it, or somebody else does.
    Mine,
    Waited(u16),
}

pub fn spot(v: &View, me: u16, team: usize, seat: usize) -> Spot {
    let here = |c: &&modes::wasp::join::Claim| (c.team as usize, c.seat as usize) == (team, seat);
    match (v.seats[team][seat], v.claims.iter().find(here)) {
        (Some(w), _) if !v.bots.contains(&w) => Spot::Taken,
        (_, Some(c)) if c.id == me => Spot::Mine,
        (_, Some(c)) => Spot::Waited(c.id),
        (Some(_), None) => Spot::Bot,
        (None, None) => Spot::Empty,
    }
}

pub struct Places {
    pub panel: Rect,
    /// By team; the first is the queen's.
    pub seats: [Vec<Rect>; 2],
}

impl Places {
    pub fn hit(&self, mouse: (f32, f32)) -> Option<(usize, usize)> {
        let m = vec2(mouse.0, mouse.1);
        (0..2).find_map(|t| {
            let i = self.seats[t].iter().position(|r| r.contains(m))?;
            Some((t, i))
        })
    }
}

/// The window for teams of `size`: her place on top, the workers' two in a
/// row under it.
pub fn layout(w: f32, h: f32, size: usize) -> Places {
    let rows = size.saturating_sub(1).div_ceil(2) as f32;
    let head = 58.0;
    let wide = (w - 20.0).min(620.0);
    let col = (wide - 3.0 * PAD) / 2.0;
    // Everything in the height there is.
    let unit = ((h - 40.0 - head - PAD - (rows + 1.0) * 8.0) / (1.35 + rows)).clamp(24.0, 84.0);
    let high = head + PAD + unit * 1.35 + rows * (unit + 8.0);
    let panel = Rect::new(
        ((w - wide) / 2.0).floor(),
        ((h - high) / 2.0).floor().max(4.0),
        wide,
        high,
    );
    let seats = [0, 1].map(|t| {
        let x = panel.x + PAD + t as f32 * (col + PAD);
        let y = panel.y + head;
        (0..size)
            .map(|i| {
                if i == 0 {
                    return Rect::new(x, y, col, unit * 1.35);
                }
                let (a, b) = ((i - 1) % 2, (i - 1) / 2);
                let half = (col - 8.0) / 2.0;
                Rect::new(
                    x + a as f32 * (half + 8.0),
                    y + unit * 1.35 + 8.0 + b as f32 * (unit + 8.0),
                    half,
                    unit,
                )
            })
            .collect()
    });
    Places { panel, seats }
}

/// `joining`: opened by `.join` in a match that is on.
pub fn draw(v: &View, art: &WaspArt, game: &Game, font: &BitmapFont, joining: bool) {
    let l = layout(crate::view::ui_w(), crate::view::ui_h(), v.seats[0].len());
    let a = match v.phase {
        Phase::Confirmed(t) => (t as f32 / FADE).min(1.0),
        _ => 1.0,
    };
    let r = l.panel;
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.02, 0.03, 0.07, 0.93 * a));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 3.0, faded(WHITE, 0.35 * a));
    let centre = |text: &str, y: f32, c: TextColour| {
        let x = (r.x + r.w / 2.0 - BitmapFont::width(text) / 2.0).round();
        font.draw_faded(text, x, y, c, a);
    };
    centre("K I L L E R   W A S P", r.y + 10.0, TextColour::Yellow);
    match v.phase {
        _ if joining => {
            let text = "Click a bot's place, or an empty one. (Click outside to close.)";
            centre(text, r.y + 26.0, TextColour::White);
        }
        Phase::Choosing(t) => {
            let mine = v.seats.iter().flatten().any(|s| *s == Some(game.me));
            let text = if game.spectating() {
                format!(
                    "Click a role to play, or just watch. {:02}",
                    t.div_ceil(100)
                )
            } else if mine {
                format!("Waiting for the others... {:02}", t.div_ceil(100))
            } else {
                format!("Click your role. {:02}", t.div_ceil(100))
            };
            centre(&text, r.y + 26.0, TextColour::White);
        }
        _ => centre("The roster is complete!", r.y + 26.0, TextColour::Green),
    }
    let mouse = crate::view::ui_mouse();
    for t in 0..2 {
        if a >= 1.0 {
            let first = l.seats[t][0];
            let x = first.x + first.w / 2.0 - BitmapFont::width(NAME[t]) / 2.0;
            team_name(font, t, x.round(), r.y + 42.0);
        }
        for (i, seat) in l.seats[t].iter().enumerate() {
            let who = v.seats[t][i];
            let spot = spot(v, game.me, t, i);
            let mine = who == Some(game.me) || joining && spot == Spot::Mine;
            let free = if joining {
                matches!(spot, Spot::Empty | Spot::Bot | Spot::Mine)
            } else {
                open(v.phase) && (who.is_none() || mine)
            };
            let lit = free && widgets::hovered(*seat, mouse);
            // People stand out against bots, who can be relieved.
            let solid = who.is_some() && (!joining || spot == Spot::Taken);
            let fill = match (solid, lit) {
                (true, _) => 0.26,
                (false, true) => 0.18,
                _ => 0.06,
            };
            draw_rectangle(seat.x, seat.y, seat.w, seat.h, faded(TEAM[t], fill * a));
            let edge = if mine || lit { 3.0 } else { 1.0 };
            let c = if mine { WHITE } else { TEAM[t] };
            draw_rectangle_lines(seat.x, seat.y, seat.w, seat.h, edge, faded(c, a));
            let (role, ship, name) = if i == 0 {
                (Role::Queen, QUEEN.index(), "Queen")
            } else {
                (Role::Worker, WORKER.index(), "Worker")
            };
            // Taken places turn slowly in full colour, open ones wait dimly.
            let (turn, bright) = if solid {
                ((game.tick / 6 % 40) as u32, 1.0)
            } else {
                (0, if lit { 0.75 } else { 0.32 })
            };
            let scale = (((seat.h - 26.0) / 36.0).max(0.5) * 2.0).floor() / 2.0;
            let at = (seat.x + seat.w / 2.0, seat.y + (seat.h - 14.0) / 2.0);
            art.draw_picture(t, role, ship, turn, at, scale, bright * a);
            let label = match who {
                Some(id) => game.player_name(id).to_string(),
                None => name.to_owned(),
            };
            let label = match (joining, spot) {
                (false, _) => label,
                (_, Spot::Taken) => format!("{label} (taken)"),
                (_, Spot::Bot) => format!("Bot: {label}"),
                (_, Spot::Empty) => format!("{name} (free)"),
                (_, Spot::Mine) => format!("Yours after {label}"),
                (_, Spot::Waited(id)) => format!("{} waits", game.player_name(id)),
            };
            let label = crate::ui::fit_text(&label, seat.w - 8.0);
            let x = seat.x + (seat.w - BitmapFont::width(label)) / 2.0;
            let c = if mine {
                TextColour::Green
            } else {
                TextColour::White
            };
            font.draw_faded(label, x.round(), seat.y + seat.h - 15.0, c, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_may_be_relieved() {
        use modes::wasp::join::Claim;
        let claim = |id, team, seat| Claim { id, team, seat };
        let v = View {
            seats: [vec![Some(1), Some(2), None], vec![Some(3), Some(4), None]],
            bots: vec![2, 3, 4],
            claims: vec![claim(8, 1, 0), claim(9, 1, 1)],
            ..View::default()
        };
        let is = |t, s| spot(&v, 9, t, s);
        assert_eq!(
            [is(0, 0), is(0, 1), is(0, 2)],
            [Spot::Taken, Spot::Bot, Spot::Empty]
        );
        assert_eq!([is(1, 0), is(1, 1)], [Spot::Waited(8), Spot::Mine]);
    }

    #[test]
    fn every_place_fits_and_is_hit() {
        for (w, h) in [(640.0, 480.0), (1024.0, 768.0), (1920.0, 1080.0)] {
            for size in [2, 5, 10] {
                let l = layout(w, h, size);
                assert!(l.panel.x >= 0.0 && l.panel.x + l.panel.w <= w);
                assert!(l.panel.y >= 0.0 && l.panel.y + l.panel.h <= h, "{w} {size}");
                for t in 0..2 {
                    assert_eq!(l.seats[t].len(), size);
                    for (i, r) in l.seats[t].iter().enumerate() {
                        assert!(l.panel.contains(r.point()));
                        assert!(l.panel.contains(r.point() + r.size() - 1.0));
                        let mid = r.center();
                        assert_eq!(l.hit((mid.x, mid.y)), Some((t, i)));
                    }
                }
                assert_eq!(l.hit((l.panel.x + 1.0, l.panel.y + 1.0)), None);
            }
        }
    }
}
