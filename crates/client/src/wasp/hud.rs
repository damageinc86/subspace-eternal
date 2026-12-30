//! The bar on top: each team's queen lives, cargo and rounds, and where the
//! freighter is between the two finish lines.

use super::art::{team_name, WaspArt};
use super::{faded, TEAM};
use crate::game::Game;
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;
use modes::wasp::game::{Role, View};
use modes::wasp::QUEEN;

const TRACK: f32 = 190.0;
const SIDE: f32 = 150.0;
const GAP: f32 = 12.0;
const HIGH: f32 = 34.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub sides: [Rect; 2],
    pub track: Rect,
}

/// Where the bar is on a HUD `w` wide: centred, under the energy bar and the
/// countdown's digits.
pub fn layout(w: f32) -> Bar {
    let top = crate::counter_digits::counter_top() + 38.0;
    let mid = (w / 2.0).floor();
    let track = Rect::new(mid - TRACK / 2.0, top, TRACK, HIGH);
    Bar {
        sides: [
            Rect::new(track.x - GAP - SIDE, top, SIDE, HIGH),
            Rect::new(track.x + TRACK + GAP, top, SIDE, HIGH),
        ],
        track,
    }
}

/// How far along a line `w` long the freighter's mark is.
pub fn track_mark(along: u32, w: f32) -> f32 {
    w * along.min(1000) as f32 / 1000.0
}

pub fn draw(v: &View, art: &WaspArt, game: &Game, font: &BitmapFont) {
    let b = layout(crate::view::ui_w());
    for t in 0..2 {
        let r = b.sides[t];
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.02, 0.03, 0.06, 0.72));
        // The team's edge is the one towards the middle.
        let edge = if t == 0 { r.x + r.w - 3.0 } else { r.x };
        draw_rectangle(edge, r.y, 3.0, r.h, TEAM[t]);
        let x = r.x + if t == 0 { 6.0 } else { 10.0 };
        team_name(font, t, x, r.y + 4.0);
        // Queens left: hers and the ones to come.
        for i in 0..v.lives[t].min(5) {
            let at = (x + 62.0 + i as f32 * 17.0, r.y + 10.0);
            art.draw_picture(t, Role::Queen, QUEEN.index(), 0, at, 0.5, 1.0);
        }
        let full = v.filled[t].iter().filter(|f| **f).count();
        let text = format!("Cargo {full:02}/{:02}", v.filled[t].len());
        font.draw(&text, x, r.y + 19.0, TextColour::White);
        for i in 0..v.rounds[t].min(5) {
            let x = x + 104.0 + i as f32 * 10.0;
            draw_rectangle(x, r.y + 21.0, 7.0, 7.0, TEAM[t]);
        }
    }
    let r = b.track;
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.02, 0.03, 0.06, 0.72));
    let (left, long, y) = (r.x + 14.0, r.w - 28.0, r.y + 12.0);
    draw_rectangle(left, y - 1.0, long, 2.0, faded(WHITE, 0.45));
    draw_rectangle(left - 6.0, y - 6.0, 4.0, 12.0, TEAM[0]);
    draw_rectangle(left + long + 2.0, y - 6.0, 4.0, 12.0, TEAM[1]);
    if let Some(f) = &v.freighter {
        let x = left + track_mark(f.along, long);
        // In the colour of whoever pushes it.
        let c = match f.dock {
            [Some(_), None] => TEAM[0],
            [None, Some(_)] => TEAM[1],
            [Some(_), Some(_)] => Color::new(1.0, 0.2, 0.12, 1.0),
            _ => WHITE,
        };
        draw_rectangle(x - 7.0, y - 4.0, 14.0, 8.0, c);
        draw_rectangle(x - 5.0, y - 2.0, 10.0, 4.0, Color::new(0.1, 0.1, 0.14, 1.0));
    }
    if let Some(clock) = game.mode.round_clock() {
        let x = (r.x + r.w / 2.0 - BitmapFont::width(&clock) / 2.0).round();
        font.draw(&clock, x, r.y + 20.0, TextColour::White);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_fits_every_width() {
        for w in [640.0, 1024.0, 1280.0, 1920.0, 2560.0] {
            let b = layout(w);
            assert!(
                b.sides[0].x >= 0.0 && b.sides[1].x + b.sides[1].w <= w,
                "{w}"
            );
            assert!(b.sides[0].x + b.sides[0].w < b.track.x);
            assert!(b.track.x + b.track.w < b.sides[1].x);
            // Under the countdown's digits (34 high).
            assert!(b.track.y >= crate::counter_digits::counter_top() + 34.0);
        }
    }

    #[test]
    fn the_freighters_mark_goes_from_end_to_end() {
        let at = |a| track_mark(a, 160.0);
        assert_eq!(
            (at(0), at(500), at(1000), at(2000)),
            (0.0, 80.0, 160.0, 160.0)
        );
    }
}
