//! The queens' pods (owner, 2026-12-30): three hang from the border over each
//! hive, one for every life. While its turn comes the coil round the chamber
//! lights up piece by piece and she takes shape behind the lid's window; then
//! it trembles, the lid slides apart, and she flies out over the ramp. Made of
//! the same parts as station and freighter: `pod` in `scripts/make_wasp_art.py`.

use super::art::{built_in, ring, WaspArt};
use super::{faded, TEAM};
use crate::sound::Sfx;
use macroquad::prelude::*;
use modes::wasp::game::{NestState, NestView, Role};
use modes::wasp::QUEEN;

/// The chamber's middle in the picture, and how large its lid and window are.
const MIDDLE: Vec2 = vec2(40.0, 56.0);
const LID: f32 = 26.0;
const WINDOW: f32 = 12.0;
/// How much of a lid's half is still seen when it is open.
const FOLDED: f32 = 0.28;
/// Steps of the coil's light: none lit, then piece by piece.
const COIL: f32 = 11.0;

pub struct Pictures {
    /// Metal, and what glows on it.
    body: [Texture2D; 2],
    lid: [Texture2D; 2],
    coil: Texture2D,
}

/// Slow, fast, slow.
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// How many of the coil's pieces are lit.
fn lit(state: NestState) -> f32 {
    match state {
        NestState::Growing(g) => (g as f32 / 1000.0 * (COIL + 1.0)).floor().min(COIL),
        NestState::Opening(_) => COIL,
        _ => 0.0,
    }
}

/// How far the lid is open, from 0 to 1.
fn open(state: NestState) -> f32 {
    match state {
        NestState::Opening(o) => ease((o as f32 / 700.0).min(1.0)),
        NestState::Open => 1.0,
        _ => 0.0,
    }
}

/// What is heard when a pod goes from one state to the next.
pub fn news(old: NestState, new: NestState) -> Option<Sfx> {
    use NestState::*;
    match (old, new) {
        (Waiting | Open, Growing(_)) => Some(Sfx::KwGate),
        (Growing(_), Opening(_)) => Some(Sfx::KwForge),
        _ => None,
    }
}

impl Pictures {
    pub fn new() -> Pictures {
        Pictures {
            body: [
                built_in(include_bytes!("../../../../assets/wasp/pod.png")),
                built_in(include_bytes!("../../../../assets/wasp/pod-lights.png")),
            ],
            lid: [
                built_in(include_bytes!("../../../../assets/wasp/pod-lid.png")),
                built_in(include_bytes!("../../../../assets/wasp/pod-lid-lights.png")),
            ],
            coil: built_in(include_bytes!("../../../../assets/wasp/pod-coil.png")),
        }
    }

    /// The picture's upper left corner: the pod trembles before it opens.
    fn corner(n: &NestView, at: Vec2, tick: u64) -> Vec2 {
        let shake = match n.state {
            NestState::Growing(g) if g > 850 => (g - 850) as f32 / 150.0,
            NestState::Opening(o) if o < 250 => 1.0,
            _ => 0.0,
        };
        let t = tick as f32;
        let off = vec2((t * 2.1).sin(), (t * 2.9).cos() * 0.5) * 1.2 * shake;
        (at - MIDDLE + off).round()
    }

    /// How bright its lights are.
    fn glow(n: &NestView, tick: u64) -> f32 {
        let t = tick as f32;
        match n.state {
            NestState::Waiting => 0.60 + 0.15 * (t * 0.03).sin(),
            NestState::Growing(g) => 0.75 + 0.25 * (t * (0.08 + 0.3 * g as f32 / 1000.0)).sin(),
            NestState::Opening(_) => 1.0,
            NestState::Open => 0.22,
        }
    }

    /// Under the ships: the pod, and what grows in it. `alive`: her ship is
    /// there already, and is drawn by itself once the lid opens.
    pub fn draw_under(
        &self,
        art: &WaspArt,
        n: &NestView,
        team: usize,
        at: Vec2,
        alive: bool,
        tick: u64,
    ) {
        let (c, t) = (TEAM[team], tick as f32);
        let o = Pictures::corner(n, at, tick);
        let (mid, glow) = (o + MIDDLE, Pictures::glow(n, tick));
        if n.state != NestState::Open {
            for r in [40.0, 52.0] {
                draw_circle(mid.x, mid.y, r, faded(c, 0.05 * glow));
            }
        }
        draw_texture(&self.body[0], o.x, o.y, WHITE);
        draw_texture(&self.body[1], o.x, o.y, faded(c, glow));
        // The coil fills up; the newest pieces flicker.
        let steps = lit(n.state);
        let coil = |row: f32, a: f32| {
            draw_texture_ex(
                &self.coil,
                o.x,
                o.y + MIDDLE.y - 40.0,
                faded(c, a),
                DrawTextureParams {
                    source: Some(Rect::new(0.0, 80.0 * row, 80.0, 80.0)),
                    ..Default::default()
                },
            );
        };
        if steps > 0.0 {
            coil((steps - 1.0).max(0.0), 1.0);
            coil(steps, 0.5 + 0.5 * (t * 0.6).sin());
        }
        // The light in the chamber, and she in it.
        let queen = |scale: f32, alpha: f32| {
            let (role, ship) = (Role::Queen, QUEEN.index());
            art.draw_picture(team, role, ship, 20, (mid.x, mid.y), scale, alpha);
        };
        let window = |a: f32| {
            for (r, share) in [(WINDOW, 0.30), (WINDOW * 0.75, 0.30), (WINDOW * 0.45, 0.35)] {
                draw_circle(mid.x, mid.y, r, faded(c, share * a));
            }
        };
        match n.state {
            // Asleep, hardly to be seen.
            NestState::Waiting => {
                window(0.35 + 0.15 * (t * 0.03).sin());
                queen(0.42, 0.35);
            }
            NestState::Growing(g) => {
                let g = g as f32 / 1000.0;
                window(0.4 + 0.6 * g);
                queen(0.42 + 0.20 * ease(g), 0.35 + 0.65 * g);
                // A band of light runs over her and builds her.
                let y = (t * (0.06 + 0.08 * g)).sin() * (WINDOW - 2.0);
                let w = (WINDOW * WINDOW - y * y).max(0.0).sqrt() - 0.5;
                let y = mid.y + y;
                draw_line(mid.x - w, y, mid.x + w, y, 4.0, faded(c, 0.45));
                draw_line(mid.x - w, y, mid.x + w, y, 1.0, faded(WHITE, 0.8));
            }
            NestState::Opening(o) => {
                let out = o as f32 / 1000.0;
                for (r, a) in [(25.0, 0.30), (18.0, 0.35), (11.0, 0.45)] {
                    draw_circle(mid.x, mid.y, r, faded(c, a * (1.0 - out)));
                }
                if !alive {
                    queen(0.62 + 0.38 * ease(out), 1.0);
                }
            }
            NestState::Open => {}
        }
    }

    /// Over the ships: the lid, its light, and the burst when it opens.
    pub fn draw_over(&self, art: &WaspArt, n: &NestView, team: usize, at: Vec2, tick: u64) {
        let (c, t) = (TEAM[team], tick as f32);
        let o = Pictures::corner(n, at, tick);
        let (mid, glow, open) = (o + MIDDLE, Pictures::glow(n, tick), open(n.state));
        let wide = 1.0 - (1.0 - FOLDED) * open;
        for right in [false, true] {
            for (tex, tint) in [(&self.lid[0], WHITE), (&self.lid[1], faded(c, glow))] {
                let w = LID * wide;
                // The outer edge stays where it is.
                let x = if right { mid.x + LID - w } else { mid.x - LID };
                draw_texture_ex(
                    tex,
                    x,
                    mid.y - LID,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2(w, 2.0 * LID)),
                        flip_x: right,
                        ..Default::default()
                    },
                );
            }
        }
        match n.state {
            NestState::Growing(g) if g > 500 => {
                // It shines through the seam, more and more.
                let a = (g - 500) as f32 / 500.0 * (0.7 + 0.3 * (t * 0.5).sin());
                for (from, to) in [(-LID, -WINDOW - 2.0), (WINDOW + 2.0, LID)] {
                    let (y0, y1) = (mid.y + from, mid.y + to);
                    draw_line(mid.x, y0, mid.x, y1, 2.0 + 5.0 * a, faded(c, 0.4 * a));
                    draw_line(mid.x, y0, mid.x, y1, 1.5, faded(WHITE, a));
                }
            }
            NestState::Opening(x) => {
                let out = x as f32 / 1000.0;
                let burst = (1.0 - out) * (out * 9.0).min(1.0);
                draw_circle(
                    mid.x,
                    mid.y,
                    24.0,
                    faded(WHITE, 0.55 * burst * (1.0 - open)),
                );
                ring(
                    mid,
                    26.0 + 34.0 * out,
                    3.0,
                    0.0,
                    360.0,
                    faded(c, 0.7 * (1.0 - out)),
                );
                // Steam, out of the ramp and off both sides.
                let mouth = o + vec2(MIDDLE.x, MIDDLE.y + 42.0);
                for k in 0..10u64 {
                    let side = if k % 2 == 0 { -1.0 } else { 1.0 };
                    let far = 12.0 + (24.0 + 4.0 * k as f32) * out.sqrt();
                    let p = mouth + vec2(side * far, -8.0 + 3.0 * k as f32 * out);
                    let grey = Color::new(0.72, 0.74, 0.78, 0.5 * burst);
                    art.wisp(p, 20.0 + 26.0 * out, k, grey);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NestState::*;

    #[test]
    fn the_coil_fills_and_the_lid_opens_last() {
        assert_eq!(
            (lit(Waiting), lit(Growing(0)), lit(Growing(500))),
            (0.0, 0.0, 6.0)
        );
        assert_eq!(
            (lit(Growing(999)), lit(Opening(0)), lit(Open)),
            (11.0, 11.0, 0.0)
        );
        assert_eq!((open(Growing(1000)), open(Opening(0))), (0.0, 0.0));
        assert_eq!((open(Opening(700)), open(Open)), (1.0, 1.0));
    }

    #[test]
    fn a_pod_is_heard_starting_and_opening() {
        assert_eq!(news(Waiting, Growing(0)), Some(Sfx::KwGate));
        assert_eq!(news(Growing(0), Growing(5)), None);
        assert_eq!(news(Growing(999), Opening(0)), Some(Sfx::KwForge));
        assert_eq!(news(Opening(990), Open), None);
        assert_eq!(news(Open, Waiting), None);
    }
}
