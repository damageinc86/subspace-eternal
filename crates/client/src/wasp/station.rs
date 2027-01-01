//! An upgrade station on the screen (owner, 2026-12-30): a chamber that is open
//! above and below, between two screens with the powers it gives. It shuts
//! round a worker with a pod, waits a moment for his left or right, feeds the
//! chosen power into the chamber, flashes, and opens again.

use super::art::{built_in, ring, sign, sprite, turned};
use super::{faded, ACCENT, TEAM};
use crate::sound::Sfx;
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;
use modes::wasp::game::StationView;
use modes::wasp::station::{Inside, CHOOSE, OUT, REFIT, SHUT};

/// From the middle to a screen's middle.
const SCREEN: f32 = 47.0;
/// The lid's radius, and how wide each half still is when it is open.
const LID: f32 = 27.0;
const FOLDED: f32 = 0.34;

pub struct Pictures {
    base: [Texture2D; 2],
    shell: [Texture2D; 2],
}

/// What a station does at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Nobody is in it.
    Waiting,
    /// He may still tap left or right; the share of the time that is left.
    Choosing(f32),
    /// The power flows in; how far it is.
    Working(f32),
    /// Done: the lid opens; how far.
    Opening(f32),
}

pub fn act(inside: Option<&Inside>) -> Act {
    let share = |a: u32, from: u32, to: u32| (a - from) as f32 / (to - from) as f32;
    match inside {
        None => Act::Waiting,
        Some(i) if i.age >= REFIT => Act::Opening(share(i.age.min(OUT), REFIT, OUT)),
        Some(i) if i.locked => Act::Working(share(i.age.max(SHUT), SHUT, REFIT).clamp(0.0, 1.0)),
        Some(i) => Act::Choosing(1.0 - share(i.age.min(CHOOSE), 0, CHOOSE)),
    }
}

/// What a station is heard to do.
pub fn news(old: Option<&Inside>, new: Option<&Inside>) -> Option<Sfx> {
    match (old, new) {
        (None, Some(_)) => Some(Sfx::KwGate),
        (Some(a), Some(b)) if a.age < REFIT && b.age >= REFIT => Some(Sfx::KwForge),
        _ => None,
    }
}

impl Pictures {
    pub fn new() -> Pictures {
        Pictures {
            base: [
                built_in(include_bytes!("../../../../assets/wasp/station.png")),
                built_in(include_bytes!("../../../../assets/wasp/station-lights.png")),
            ],
            shell: [
                built_in(include_bytes!("../../../../assets/wasp/shell.png")),
                built_in(include_bytes!("../../../../assets/wasp/shell-lights.png")),
            ],
        }
    }

    /// The colour of a station: its team's, or grey.
    fn colour(s: &StationView) -> Color {
        s.owner
            .map_or(Color::new(0.5, 0.53, 0.6, 1.0), |t| TEAM[t as usize % 2])
    }

    /// What lies under the ships.
    pub fn draw_under(&self, s: &StationView, at: Vec2, font: &BitmapFont, tick: u64) {
        let time = tick as f32;
        let c = Pictures::colour(s);
        let act = act(s.inside.as_ref());
        let [metal, lights] = &self.base;
        let breath = match (act, s.owner) {
            (Act::Waiting, None) => 0.45,
            (Act::Waiting, Some(_)) => 0.72 + 0.28 * (time * 0.05).sin(),
            _ => 1.0,
        };
        if s.owner.is_some() {
            for r in [36.0, 46.0, 58.0] {
                draw_circle(at.x, at.y, r, faded(c, 0.05 * breath));
            }
        }
        let d = across(s);
        sprite(metal, at, d, false, WHITE);
        sprite(lights, at, d, false, faded(c, breath));
        // A light that runs round the rim: here is something to be had.
        if s.owner.is_some() && act == Act::Waiting {
            for k in 0..2 {
                let a = (time * 0.9 + k as f32 * 180.0) % 360.0;
                for i in 0..5 {
                    let p = at + turned((a - i as f32 * 7.0) / 9.0, 26.0, 0.0);
                    let fade = 0.8 - i as f32 * 0.16;
                    draw_circle(
                        p.x,
                        p.y,
                        2.2 - i as f32 * 0.3,
                        faded(s.owner.map_or(WHITE, |t| ACCENT[t as usize % 2]), fade),
                    );
                }
            }
        }
        for k in 0..2 {
            let side = if k == 0 { -1.0 } else { 1.0 };
            let screen = at + turned(d, side * SCREEN, 0.0);
            let mine = s.inside.is_some_and(|i| i.pick as usize == k);
            self.screen(s, k, screen, mine, act, time);
            // Its name, outside.
            let name = s.sides[k].name().to_uppercase();
            // Under it, or beside it when the screens are one above the other.
            let (x, y) = if d == 10.0 {
                (screen.x - BitmapFont::width(&name) / 2.0, screen.y + 20.0)
            } else {
                (screen.x + 22.0, screen.y - 6.0)
            };
            let c = if mine {
                TextColour::Yellow
            } else {
                TextColour::White
            };
            let dim = if s.owner.is_some() { 1.0 } else { 0.6 };
            font.draw_faded(&name, x.round(), y.round(), c, dim);
        }
        if s.inside.is_none() {
            self.lid(at, d, c, 0.0, breath);
        }
    }

    /// One of the two screens with its power.
    fn screen(&self, s: &StationView, k: usize, at: Vec2, mine: bool, act: Act, time: f32) {
        let c = Pictures::colour(s);
        let icon = |size: f32, c: Color| sign(s.sides[k], at.x, at.y, size, c);
        match act {
            Act::Waiting => {
                let a = if s.owner.is_some() { 0.85 } else { 0.5 };
                draw_circle(at.x, at.y, 12.5, faded(c, 0.10));
                icon(8.0, faded(c, a));
            }
            Act::Choosing(left) => {
                if mine {
                    let beat = 0.5 + 0.5 * (time * 0.45).sin();
                    draw_circle(at.x, at.y, 13.0, faded(c, 0.30 + 0.25 * beat));
                    ring(at, 17.5 + 1.5 * beat, 2.0, 0.0, 360.0, faded(WHITE, 0.9));
                    icon(9.5, WHITE);
                } else {
                    draw_circle(at.x, at.y, 12.5, faded(c, 0.08));
                    icon(8.0, faded(c, 0.55));
                    // An arrow: he can still go here.
                    let way = if k == 0 { -1.0 } else { 1.0 };
                    let from = turned(across(s), way * (20.0 + 3.0 * (time * 0.3).sin()), 0.0);
                    let (p, tip) = (at + from, turned(across(s), way * 6.0, 0.0));
                    let wing = turned(across(s), 0.0, 5.0);
                    let a = 0.4 + 0.6 * left;
                    draw_triangle(p + tip, p + wing, p - wing, faded(WHITE, a));
                }
            }
            Act::Working(done) | Act::Opening(done) if mine => {
                // The chosen power blazes: rays that turn, rings that go out.
                let last = matches!(act, Act::Opening(_));
                let a = if last { 1.0 - done } else { 1.0 };
                let strong = if last { 1.0 } else { 0.45 + 0.55 * done };
                for (r, share) in [(30.0, 0.10), (24.0, 0.16), (18.0, 0.28)] {
                    draw_circle(
                        at.x,
                        at.y,
                        r * (0.8 + 0.2 * strong),
                        faded(c, share * strong * a),
                    );
                }
                for i in 0..8 {
                    let turn = i as f32 * 5.0 + time * 0.10;
                    let far =
                        15.0 + 13.0 * strong * (0.75 + 0.25 * (time * 0.21 + i as f32 * 2.4).sin());
                    let (p, q) = (at + turned(turn, far, 0.0), turned(turn, 11.0, 2.6));
                    let q2 = turned(turn, 11.0, -2.6);
                    draw_triangle(p, at + q, at + q2, faded(WHITE, 0.5 * strong * a));
                }
                for i in 0..2 {
                    let out = (time * 0.022 + i as f32 * 0.5).fract();
                    ring(
                        at,
                        13.0 + 17.0 * out,
                        1.5,
                        0.0,
                        360.0,
                        faded(c, (1.0 - out) * strong * a),
                    );
                }
                draw_circle(at.x, at.y, 12.5, faded(c, 0.65 * a));
                let size = 9.5 + 1.5 * strong * (time * 0.35).sin().abs();
                icon(size + 1.2, faded(BLACK, 0.35 * a));
                icon(size, faded(WHITE, 0.4 + 0.6 * a));
            }
            _ => {
                draw_circle(at.x, at.y, 12.5, faded(BLACK, 0.35));
                icon(8.0, faded(c, 0.22));
            }
        }
    }

    /// Both halves of the lid, `shut` from 0 to 1.
    fn lid(&self, at: Vec2, d: f32, c: Color, shut: f32, glow: f32) {
        // Slow, fast, slow.
        let shut = shut * shut * (3.0 - 2.0 * shut);
        let wide = FOLDED + (1.0 - FOLDED) * shut;
        for back in [false, true] {
            let side = if back { 1.0 } else { -1.0 };
            for (t, tint) in [(&self.shell[0], WHITE), (&self.shell[1], faded(c, glow))] {
                let w = t.width() * wide;
                // The outer edge stays where it is.
                let mid = at + turned(d, side * (LID + 1.0 - w / 2.0), 0.0);
                draw_texture_ex(
                    t,
                    mid.x - w / 2.0,
                    mid.y - t.height() / 2.0,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2(w, t.height())),
                        rotation: ((d - 10.0) * 9.0).to_radians(),
                        flip_x: back,
                        ..Default::default()
                    },
                );
            }
        }
    }

    /// Over the ship inside: the lid, the light through its seams, the time to
    /// choose, the stream of power, the flash.
    pub fn draw_over(&self, s: &StationView, i: &Inside, at: Vec2, tick: u64) {
        let (time, c, d) = (tick as f32, Pictures::colour(s), across(s));
        let act = act(Some(i));
        let shut = i.shut() as f32 / 1000.0;
        let power = match act {
            Act::Working(done) => done,
            Act::Opening(done) => 1.0 - done,
            _ => 0.0,
        };
        // Light inside, over the ship: he changes behind it.
        let inside = (power * 1.5).min(1.0)
            * if matches!(act, Act::Opening(_)) {
                1.0
            } else {
                shut
            };
        for (r, a) in [(25.0, 0.35), (19.0, 0.5), (12.0, 0.7)] {
            draw_circle(at.x, at.y, r, faded(c, a * inside));
        }
        draw_circle(at.x, at.y, 15.0 * inside, faded(WHITE, 0.8 * inside));
        self.lid(at, d, c, shut, 0.7 + 0.3 * (time * 0.4).sin());
        // It shines through the seam, more and more.
        if shut >= 1.0 {
            let beat = 0.7 + 0.3 * (time * (0.2 + 0.5 * power)).sin();
            let seam = turned(d, 0.0, 25.0);
            let (a, b) = (at + seam, at - seam);
            draw_line(a.x, a.y, b.x, b.y, 3.0 + 9.0 * power, faded(c, 0.35 * beat));
            draw_line(
                a.x,
                a.y,
                b.x,
                b.y,
                1.5 + 3.0 * power,
                faded(WHITE, (0.4 + power) * beat),
            );
            for (r, share) in [(32.0, 0.12), (40.0, 0.08), (50.0, 0.05)] {
                draw_circle(at.x, at.y, r, faded(c, share * power * beat));
            }
        }
        let way = if i.pick == 0 { -1.0 } else { 1.0 };
        match act {
            Act::Choosing(left) => {
                // The time that is left runs out round the lid.
                ring(at, 31.0, 5.0, 0.0, 360.0, faded(BLACK, 0.45));
                let c = if left < 0.35 {
                    Color::new(1.0, 0.25, 0.15, 1.0)
                } else {
                    WHITE
                };
                ring(at, 31.0, 3.0, 0.0, 360.0 * left, c);
            }
            Act::Working(done) => {
                // Beads of light from the screen into the chamber.
                for k in 0..7 {
                    let on = (time * (0.018 + 0.02 * done) + k as f32 / 7.0).fract();
                    let sway = (on * 9.0 + k as f32 * 2.1 + time * 0.1).sin() * 5.0 * (1.0 - on);
                    let p = at + turned(d, way * (SCREEN - 12.0 - on * 16.0), sway);
                    draw_circle(p.x, p.y, 4.0, faded(c, 0.35));
                    draw_circle(p.x, p.y, 1.8, faded(WHITE, 0.9));
                }
                // How far it is.
                ring(at, 31.0, 5.0, 0.0, 360.0, faded(BLACK, 0.45));
                ring(at, 31.0, 3.0, 0.0, 360.0 * done, c);
            }
            Act::Opening(done) => {
                let a = 1.0 - done;
                draw_circle(at.x, at.y, 20.0 + 40.0 * done, faded(WHITE, 0.55 * a * a));
                ring(
                    at,
                    28.0 + 44.0 * done,
                    4.0 * a + 0.5,
                    0.0,
                    360.0,
                    faded(c, a),
                );
                for k in 0..12 {
                    let far = 26.0 + 42.0 * done * (0.7 + 0.3 * (k as f32 * 2.7).sin());
                    let p = at + turned(k as f32 * 40.0 / 12.0 + 0.7, far, 0.0);
                    draw_circle(p.x, p.y, 2.2 * a, faded(WHITE, a));
                }
            }
            Act::Waiting => {}
        }
    }
}

/// The direction from the left screen to the right one.
fn across(s: &StationView) -> f32 {
    f32::from(s.across)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(age: u32, locked: bool) -> Inside {
        Inside {
            age,
            locked,
            ..Default::default()
        }
    }

    #[test]
    fn it_waits_lets_choose_works_and_opens() {
        assert_eq!(act(None), Act::Waiting);
        assert_eq!(act(Some(&inside(0, false))), Act::Choosing(1.0));
        assert!(matches!(act(Some(&inside(60, false))), Act::Choosing(l) if l < 0.5));
        // Settled with Ctrl before the lid is even shut.
        assert_eq!(act(Some(&inside(5, true))), Act::Working(0.0));
        assert_eq!(act(Some(&inside(REFIT, true))), Act::Opening(0.0));
        assert_eq!(act(Some(&inside(OUT + 9, true))), Act::Opening(1.0));
    }

    #[test]
    fn it_is_heard_shutting_and_done() {
        let (a, b) = (inside(REFIT - 1, true), inside(REFIT, true));
        assert_eq!(news(None, Some(&inside(1, false))), Some(Sfx::KwGate));
        assert_eq!(news(Some(&a), Some(&b)), Some(Sfx::KwForge));
        assert_eq!(news(Some(&b), Some(&inside(REFIT + 1, true))), None);
        assert_eq!(news(Some(&b), None), None);
    }
}
