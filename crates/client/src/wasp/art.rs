//! Placeholder pictures: the game's own ships in the two teams' neon
//! colours, armour for the warriors, and the freighter, stations, cargo and
//! weapons drawn from simple shapes.

use super::{faded, ACCENT, NAME, TEAM};
use crate::art::{ship_rect, Art, Rgba};
use crate::game::Game;
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;
use modes::wasp::cargo::NOSE;
use modes::wasp::freighter::{HALF_LONG, HALF_WIDE};
use modes::wasp::game::{FreighterView, PodView, Role, View};
use modes::wasp::scan::{Layout, Upgrade};
use modes::wasp::QUEEN;
use sim::duty::{StrikeKind, BEAM_KILLS, BLADE, MACE_REACH};

/// Rings of plate around a warrior.
pub const PLATE: u32 = 4;
const TILE: f32 = 16.0;
const AMBER: Color = Color::new(1.0, 0.8, 0.25, 1.0);
const HOT: Color = Color::new(1.0, 0.2, 0.12, 1.0);

type Rgb = [f32; 3];

/// A colour ramp from dark to bright, and the accents' colour.
struct Paint {
    deep: Rgb,
    main: Rgb,
    bright: Rgb,
    accent: Rgb,
}

/// Orange with light tan; light blue with dark blue; and a ship about to
/// blow up.
const PAINT: [Paint; 3] = [
    Paint {
        deep: [110.0, 30.0, 0.0],
        main: [255.0, 110.0, 0.0],
        bright: [255.0, 165.0, 50.0],
        accent: [255.0, 226.0, 180.0],
    },
    Paint {
        deep: [0.0, 28.0, 120.0],
        main: [70.0, 205.0, 255.0],
        bright: [170.0, 240.0, 255.0],
        accent: [20.0, 95.0, 255.0],
    },
    Paint {
        deep: [90.0, 0.0, 0.0],
        main: [255.0, 45.0, 25.0],
        bright: [255.0, 120.0, 90.0],
        accent: [255.0, 150.0, 120.0],
    },
];

fn shown(px: [u8; 4]) -> bool {
    px[3] > 0 && px[0] as u32 + px[1] as u32 + px[2] as u32 > 24
}

fn brightness(px: [u8; 4]) -> f32 {
    px[0].max(px[1]).max(px[2]) as f32
}

fn colourful(px: [u8; 4]) -> f32 {
    let low = px[0].min(px[1]).min(px[2]) as f32;
    (brightness(px) - low) / (brightness(px) + 1.0)
}

/// The value `share` of the way through `v`, sorted.
fn part(v: &mut [f32], share: f32) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(((v.len().max(1) - 1) as f32 * share) as usize)
        .copied()
        .unwrap_or(1.0)
}

/// `rows` rows of a ship sheet from row `top` in paint `p`: light and dark
/// stay; the ship's most colourful parts take the accent colour.
fn recolour(img: &Rgba, top: u32, rows: u32, p: usize) -> Rgba {
    let frame = img.width / 10;
    let mut out = Rgba::new(img.width, rows * frame);
    let paint = &PAINT[p];
    // One ship (4 rows) at a time, so that it looks the same turned.
    for ship in 0..rows.div_ceil(4) {
        let ys = ship * 4 * frame..((ship + 1) * 4).min(rows) * frame;
        let px: Vec<_> = ys
            .flat_map(|y| (0..img.width).map(move |x| (x, y)))
            .map(|(x, y)| (x, y, img.get(x, y + top * frame)))
            .filter(|p| shown(p.2))
            .collect();
        let full = part(
            &mut px.iter().map(|p| brightness(p.2)).collect::<Vec<_>>(),
            0.97,
        );
        let odd = part(
            &mut px.iter().map(|p| colourful(p.2)).collect::<Vec<_>>(),
            0.72,
        );
        for (x, y, c) in px {
            let v = (brightness(c) / full.max(1.0)).clamp(0.0, 1.0);
            let mix = |a: f32, b: f32, t: f32| a + (b - a) * t.clamp(0.0, 1.0);
            let rgb: Vec<u8> = (0..3)
                .map(|i| {
                    let c = if colourful(c) > odd {
                        paint.accent[i] * v * 0.95 + 12.0
                    } else if v < 0.25 {
                        mix(0.0, paint.deep[i], v / 0.25)
                    } else if v < 0.62 {
                        mix(paint.deep[i], paint.main[i], (v - 0.25) / 0.37)
                    } else {
                        mix(paint.main[i], paint.bright[i], (v - 0.62) / 0.38)
                    };
                    c.clamp(0.0, 255.0) as u8
                })
                .collect();
            out.put(x, y, [rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    out
}

/// Four rings of plate round every picture of a (recoloured) sheet: a dark
/// seam, then main, accent and deep colour. Pictures grow by [`PLATE`] on
/// every side.
fn armour(img: &Rgba, p: usize) -> Rgba {
    let (frame, rows) = (img.width / 10, img.height / (img.width / 10));
    let big = frame + 2 * PLATE;
    let mut out = Rgba::new(big * 10, big * rows);
    let paint = &PAINT[p];
    let rings: [Rgb; 4] = [[12.0, 12.0, 16.0], paint.main, paint.accent, paint.deep];
    for i in 0..10 * rows {
        let (fx, fy) = (i % 10, i / 10);
        let at = |x: u32, y: u32| (y * big + x) as usize;
        let mut full = vec![false; (big * big) as usize];
        for y in 0..frame {
            for x in 0..frame {
                let c = img.get(fx * frame + x, fy * frame + y);
                if c[3] > 0 {
                    full[at(x + PLATE, y + PLATE)] = true;
                    out.put(fx * big + x + PLATE, fy * big + y + PLATE, c);
                }
            }
        }
        for ring in rings {
            let before = full.clone();
            for y in 0..big {
                for x in 0..big {
                    let beside = (x > 0 && before[at(x - 1, y)])
                        || (x + 1 < big && before[at(x + 1, y)])
                        || (y > 0 && before[at(x, y - 1)])
                        || (y + 1 < big && before[at(x, y + 1)]);
                    if before[at(x, y)] || !beside {
                        continue;
                    }
                    full[at(x, y)] = true;
                    // Lit from the top left.
                    let light = (1.12 - (x + y) as f32 / big as f32 * 0.42).clamp(0.55, 1.1);
                    let c = ring.map(|c| (c * light).min(255.0) as u8);
                    out.put(fx * big + x, fy * big + y, [c[0], c[1], c[2], 255]);
                }
            }
        }
    }
    out
}

fn texture(img: &Rgba) -> Texture2D {
    let t = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
    t.set_filter(FilterMode::Nearest);
    t
}

/// The recoloured ships; teams 0 and 1, then the hot one.
struct Fleet {
    ships: Texture2D,
    queen: Texture2D,
    armoured: Texture2D,
}

pub struct WaspArt {
    fleets: Vec<Fleet>,
    frame: u32,
    queen_frame: u32,
}

/// (`along`, `across`) from a point, seen in direction `d` (of 40).
fn turned(d: f32, along: f32, across: f32) -> Vec2 {
    let a = (d * 9.0).to_radians();
    vec2(
        a.sin() * along + a.cos() * across,
        -a.cos() * along + a.sin() * across,
    )
}

/// A turned rectangle around `at`, from `a` to `b` (along, across).
fn slab(at: Vec2, d: f32, a: (f32, f32), b: (f32, f32), c: Color) {
    let p = |x: f32, y: f32| at + turned(d, x, y);
    draw_triangle(p(a.0, a.1), p(b.0, a.1), p(b.0, b.1), c);
    draw_triangle(p(a.0, a.1), p(b.0, b.1), p(a.0, b.1), c);
}

/// Part of a ring: `from`..`to` degrees clockwise from the top.
fn ring(at: Vec2, r: f32, thick: f32, from: f32, to: f32, c: Color) {
    let n = (((to - from) / 9.0).ceil() as usize).max(1);
    let p = |i: usize, r: f32| {
        let a = (from + (to - from) * i as f32 / n as f32).to_radians();
        at + vec2(a.sin(), -a.cos()) * r
    };
    for i in 0..n {
        let (a, b) = (p(i, r - thick / 2.0), p(i, r + thick / 2.0));
        let (c1, d) = (p(i + 1, r - thick / 2.0), p(i + 1, r + thick / 2.0));
        draw_triangle(a, b, d, c);
        draw_triangle(a, d, c1, c);
    }
}

/// A pod of cargo.
fn pod(x: f32, y: f32, size: f32, a: f32) {
    draw_circle(x, y, size * 1.7, faded(AMBER, 0.10 * a));
    draw_poly(
        x,
        y,
        6,
        size,
        0.0,
        faded(Color::new(0.35, 0.22, 0.02, 1.0), a),
    );
    draw_poly(x, y, 6, size - 1.5, 0.0, faded(AMBER, a));
    draw_poly(x, y, 6, size * 0.45, 0.0, faded(WHITE, 0.75 * a));
}

/// One tile of molasses: a thick brown floor with slow waves of light, bubbles
/// that swell and burst, and a wobbling edge.
fn goo(all: &[(i64, i64)], (tx, ty): (i64, i64), (x, y): (f32, f32), tick: u64) {
    let time = tick as f32 / 100.0;
    let (fx, fy) = (tx as f32, ty as f32);
    let dark = Color::new(0.17, 0.085, 0.03, 0.88);
    let light = Color::new(0.55, 0.29, 0.09, 1.0);
    draw_rectangle(x, y, TILE, TILE, dark);
    // Two slow waves, in small squares.
    for i in 0..16 {
        let (cx, cy) = ((i % 4) as f32 * 4.0, (i / 4) as f32 * 4.0);
        let (wx, wy) = (fx + cx / TILE, fy + cy / TILE);
        let wave =
            (wx * 0.55 + wy * 1.1 + time * 0.8).sin() + (wy * 0.9 - wx * 0.35 - time * 0.5).sin();
        if wave > 0.35 {
            let c = faded(light, (wave - 0.35) * 0.2);
            draw_rectangle(x + cx, y + cy, 4.0, 4.0, c);
        }
    }
    // A bubble on some tiles, each at its own pace.
    let odd = (tx * 73 + ty * 151).rem_euclid(97) as f32;
    if odd < 26.0 {
        let age = (time * (0.22 + odd * 0.006) + odd * 0.37).fract();
        let (bx, by) = (x + 4.0 + odd % 9.0, y + 4.0 + (odd * 3.0) % 9.0);
        if age < 0.85 {
            let r = 1.5 + 6.0 * age;
            draw_circle(bx, by, r, faded(light, 0.55));
            draw_circle(bx, by, r - 1.0, faded(dark, 0.8));
            draw_circle(bx - r * 0.35, by - r * 0.35, 1.2, faded(WHITE, 0.6));
        } else {
            let a = (1.0 - age) / 0.15;
            ring(
                vec2(bx, by),
                7.0 + 4.0 * (1.0 - a),
                1.5,
                0.0,
                360.0,
                faded(light, 0.7 * a),
            );
        }
    }
    // The edge hangs over by a few wobbling drops.
    for (dx, dy) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
        if modes::wasp::has(all, (tx + dx, ty + dy)) {
            continue;
        }
        for i in 0..2 {
            let along = 4.0 + i as f32 * 8.0;
            let r = 5.0 + 1.6 * (time * 1.3 + fx * 1.9 + fy * 2.3 + i as f32 * 2.0).sin();
            let (cx, cy) = match (dx, dy) {
                (0, -1) => (x + along, y),
                (0, _) => (x + along, y + TILE),
                (-1, _) => (x, y + along),
                _ => (x + TILE, y + along),
            };
            draw_circle(cx, cy, r, dark);
            draw_circle(cx, cy, r * 0.5, faded(light, 0.25));
        }
    }
}

/// The sign of an upgrade, about 2 x `s` wide.
pub fn sign(u: Upgrade, x: f32, y: f32, s: f32, c: Color) {
    let at = vec2(x, y);
    match u {
        Upgrade::Laser => {
            draw_line(x - s, y, x + s * 0.2, y, 2.0, c);
            draw_line(x + s * 0.5, y, x + s, y, 2.0, WHITE);
        }
        Upgrade::Mace => {
            ring(at, s * 0.6, 2.0, 0.0, 360.0, c);
            for i in 0..8 {
                let d = i as f32 * 5.0;
                let (a, b) = (at + turned(d, s * 0.6, 0.0), at + turned(d, s, 0.0));
                draw_line(a.x, a.y, b.x, b.y, 2.0, c);
            }
        }
        Upgrade::Sword => {
            draw_line(x - s * 0.5, y + s * 0.5, x + s, y - s, 3.0, c);
            draw_line(x - s * 0.5, y + s * 0.5, x + s, y - s, 1.0, WHITE);
            draw_line(x - s, y, x, y + s, 2.0, c);
        }
        Upgrade::Speed => {
            for i in 0..3 {
                let x = x - s + i as f32 * s * 0.7;
                draw_line(x, y - s * 0.7, x + s * 0.6, y, 2.0, c);
                draw_line(x, y + s * 0.7, x + s * 0.6, y, 2.0, c);
            }
        }
        Upgrade::Shield => {
            ring(at + vec2(0.0, s * 0.5), s, 3.0, -60.0, 60.0, c);
            draw_circle(x, y + s * 0.5, s * 0.3, c);
        }
    }
}

/// The rectangle around some tiles, in map pixels.
fn bounds(tiles: &[(i64, i64)]) -> Rect {
    let (mut a, mut b) = ((i64::MAX, i64::MAX), (i64::MIN, i64::MIN));
    for &(x, y) in tiles {
        a = (a.0.min(x), a.1.min(y));
        b = (b.0.max(x + 1), b.1.max(y + 1));
    }
    if tiles.is_empty() {
        return Rect::default();
    }
    Rect::new(
        a.0 as f32 * TILE,
        a.1 as f32 * TILE,
        (b.0 - a.0) as f32 * TILE,
        (b.1 - a.1) as f32 * TILE,
    )
}

impl WaspArt {
    pub fn new(art: &Art) -> WaspArt {
        let lancaster = sim::settings::ShipKind::Lancaster.index() as u32;
        let frame = art.ship_frame();
        WaspArt {
            fleets: (0..PAINT.len())
                .map(|p| Fleet {
                    ships: texture(&recolour(&art.ships, 0, art.ships.height / frame, p)),
                    queen: texture(&recolour(&art.nightwasp, 0, 4, p)),
                    armoured: texture(&armour(&recolour(&art.ships, lancaster * 4, 4, p), p)),
                })
                .collect(),
            frame,
            queen_frame: art.nightwasp.width / 10,
        }
    }

    /// A ship's picture: `paint` 0 or 1 (the team) or 2 (hot).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_picture(
        &self,
        paint: usize,
        role: Role,
        ship: usize,
        direction: u32,
        (x, y): (f32, f32),
        scale: f32,
        alpha: f32,
    ) {
        let f = &self.fleets[paint];
        let (tex, frame, row) = match role {
            Role::Warrior(_) => (&f.armoured, self.frame + 2 * PLATE, 0),
            _ if ship == QUEEN.index() => (&f.queen, self.queen_frame, 0),
            _ => (&f.ships, self.frame, ship as u32),
        };
        let (sx, sy, w, h) = ship_rect(frame, row, direction);
        let size = frame as f32 * scale;
        draw_texture_ex(
            tex,
            (x - size / 2.0).round(),
            (y - size / 2.0).round(),
            faded(WHITE, alpha),
            DrawTextureParams {
                source: Some(Rect::new(sx as f32, sy as f32, w as f32, h as f32)),
                dest_size: Some(vec2(size, size)),
                ..Default::default()
            },
        );
    }

    /// Everything on the ground: track, finish lines, bays, stations, cargo
    /// and the freighter.
    pub fn draw_under(&self, v: &View, l: &Layout, font: &BitmapFont, cam: (f32, f32), tick: u64) {
        let to = |x: f32, y: f32| crate::to_screen(cam, x, y);
        let (sw, sh) = (crate::view::world_w(), crate::view::world_h());
        let near = |x: f32, y: f32| x > -400.0 && y > -400.0 && x < sw + 400.0 && y < sh + 400.0;
        let tile = |(tx, ty): (i64, i64)| to(tx as f32 * TILE, ty as f32 * TILE);
        for f in &l.fields {
            for &t in &f.tiles {
                let (x, y) = tile(t);
                if near(x, y) {
                    draw_rectangle(x, y, TILE, TILE, faded(AMBER, 0.035));
                }
            }
        }
        for &t in &l.molasses {
            let (x, y) = tile(t);
            if near(x, y) {
                goo(&l.molasses, t, (x, y), tick);
            }
        }
        for t in 0..2 {
            for &b in &l.bases[t] {
                let (x, y) = tile(b);
                if near(x, y) {
                    draw_rectangle(x, y, TILE, TILE, faded(TEAM[t], 0.05));
                }
            }
            for &(tx, ty) in &l.finish[t] {
                let (x, y) = tile((tx, ty));
                if near(x, y) {
                    let c = if (tx + ty) % 2 == 0 { TEAM[t] } else { WHITE };
                    draw_rectangle(x, y, TILE, TILE, faded(c, 0.4));
                }
            }
        }
        for (i, &t) in l.track.tiles.iter().enumerate() {
            let (x, y) = tile(t);
            if i % 2 == 0 && near(x, y) {
                let c = faded(WHITE, 0.28);
                let d = f32::from(l.track.facing(i as i64 * sim::UNITS_PER_TILE));
                let at = vec2(x + 8.0, y + 8.0);
                slab(at, d, (-6.0, -1.5), (6.0, 1.5), c);
            }
        }
        for t in 0..2 {
            for (i, bay) in l.bays[t].iter().enumerate() {
                let r = bounds(bay);
                let (x, y) = to(r.x, r.y);
                if !near(x, y) {
                    continue;
                }
                let full = v.filled[t].get(i).copied().unwrap_or(false);
                draw_rectangle(
                    x,
                    y,
                    r.w,
                    r.h,
                    faded(TEAM[t], if full { 0.3 } else { 0.08 }),
                );
                draw_rectangle_lines(x + 1.0, y + 1.0, r.w - 2.0, r.h - 2.0, 2.0, TEAM[t]);
                if full {
                    pod(x + r.w / 2.0, y + r.h / 2.0, 9.0, 1.0);
                }
            }
        }
        for (s, st) in l.stations.iter().zip(&v.stations) {
            let c = st.owner.map_or(GRAY, |t| TEAM[t as usize % 2]);
            for (u, tiles) in &s.sides {
                let r = bounds(tiles);
                let (x, y) = to(r.x, r.y);
                if !near(x, y) {
                    continue;
                }
                let lit = if st.owner.is_some() { 0.22 } else { 0.10 };
                draw_rectangle(x, y, r.w, r.h, Color::new(0.05, 0.06, 0.1, 0.8));
                draw_rectangle(x, y, r.w, r.h, faded(c, lit));
                draw_rectangle_lines(x, y, r.w, r.h, 2.0, c);
                let (mx, my) = ((x + r.w / 2.0).round(), (y + r.h / 2.0).round());
                sign(*u, mx, my - 6.0, 9.0, c);
                let name = u.name().to_uppercase();
                font.draw(
                    &name,
                    (mx - BitmapFont::width(&name) / 2.0).round(),
                    my + 8.0,
                    TextColour::White,
                );
            }
        }
        if let Some(f) = &v.freighter {
            let (x, y) = to(f.x as f32 / 1000.0, f.y as f32 / 1000.0);
            if near(x, y) {
                self.freighter(f, vec2(x, y), tick);
            }
        }
        for p in &v.pods {
            if let PodView::Lying(x, y) | PodView::Flying(x, y) = *p {
                let (x, y) = to(x as f32 / 1000.0, y as f32 / 1000.0);
                if near(x, y) {
                    pod(x, y, 7.0, 1.0);
                }
            }
        }
    }

    /// The lasers: a white core in a glow of the team's colour, thick while it
    /// kills, then fading.
    pub fn draw_beams(&self, game: &Game, cam: (f32, f32)) {
        for p in &game.world.players {
            let strike = game.world.duty(p.id).and_then(|d| d.strike.as_ref());
            let Some((s, [a, b])) = strike.and_then(|s| Some((s, s.beam?))) else {
                continue;
            };
            let to = |(x, y): (i64, i64)| {
                let (x, y) = crate::to_screen(cam, x as f32 / 1000.0, y as f32 / 1000.0);
                vec2(x, y)
            };
            let (a, b) = (to(a), to(b));
            let c = TEAM[p.frequency as usize % 2];
            let rest = (s.long - BEAM_KILLS.min(s.long)).max(1) as f32;
            let left = match s.age.checked_sub(BEAM_KILLS) {
                None => 1.0,
                Some(late) => (1.0 - late as f32 / rest).clamp(0.0, 1.0),
            };
            let beat = 1.0 + 0.12 * (game.tick as f32 * 1.7).sin();
            for (wide, alpha) in [(34.0, 0.10), (22.0, 0.20), (13.0, 0.55)] {
                draw_line(
                    a.x,
                    a.y,
                    b.x,
                    b.y,
                    wide * left * beat,
                    faded(c, alpha * left),
                );
            }
            draw_line(
                a.x,
                a.y,
                b.x,
                b.y,
                6.0 * left * beat,
                faded(WHITE, left.sqrt()),
            );
            // Where it burns into the wall.
            for (r, alpha) in [(26.0, 0.25), (14.0, 0.5)] {
                draw_circle(b.x, b.y, r * left * beat, faded(c, alpha * left));
            }
            draw_circle(b.x, b.y, 6.0 * left, faded(WHITE, left));
        }
    }

    fn freighter(&self, f: &FreighterView, at: Vec2, tick: u64) {
        let d = f32::from(f.facing);
        let (long, wide) = (HALF_LONG as f32 / 1000.0, HALF_WIDE as f32 / 1000.0);
        let grey = |v: f32| Color::new(v * 0.92, v * 0.97, v * 1.1, 1.0);
        slab(at, d, (-long, -wide), (long, wide), grey(0.16));
        slab(
            at,
            d,
            (-long + 3.0, -wide + 3.0),
            (long - 3.0, wide - 3.0),
            grey(0.36),
        );
        slab(at, d, (-long + 3.0, -4.0), (long - 3.0, 4.0), grey(0.24));
        // Containers on both sides of the spine.
        for i in 0..6 {
            let a = -long + 14.0 + i as f32 * 33.0;
            for (lo, hi) in [(-wide + 7.0, -7.0), (7.0, wide - 7.0)] {
                let v = 0.46 + 0.07 * ((i + (lo > 0.0) as usize) % 3) as f32;
                slab(at, d, (a, lo), (a + 27.0, hi), grey(v));
                slab(at, d, (a + 12.0, lo), (a + 15.0, hi), grey(v * 0.6));
            }
        }
        for t in 0..2 {
            // Team 1's dock is behind on the way to freq 1's finish line.
            let end = if t == 1 { -1.0 } else { 1.0 };
            let dock = at + turned(d, end * (long + TILE), 0.0);
            let heat = f.heat[t] as f32 / 1000.0;
            let arm = |a: f32| (end * long, a);
            slab(at, d, arm(-8.0), (end * (long - 12.0), 8.0), TEAM[t]);
            draw_circle(dock.x, dock.y, 25.0, Color::new(0.03, 0.03, 0.05, 0.75));
            // The coil: a ring of bars in the team's colour, glowing red
            // with the blocker's heat.
            let c = TEAM[t];
            let c = Color::new(
                c.r + (HOT.r - c.r) * heat.min(0.25) * 4.0,
                c.g + (HOT.g - c.g) * heat.min(0.25) * 4.0,
                c.b + (HOT.b - c.b) * heat.min(0.25) * 4.0,
                (0.55 + 0.45 * heat).min(1.0),
            );
            if heat > 0.0 {
                let beat = 0.75 + 0.25 * (tick as f32 * (0.08 + 0.3 * heat)).sin();
                for i in 1..=3 {
                    let r = 25.0 + i as f32 * 5.0;
                    draw_circle(dock.x, dock.y, r, faded(HOT, 0.16 * heat * beat));
                }
            }
            for i in 0..16 {
                let a = i as f32 * 22.5;
                ring(dock, 25.0, 4.0, a, a + 15.0, c);
            }
            // An arrow to where this team wants to go.
            let tip = at + turned(d, -end * (long - 4.0), 0.0);
            draw_circle(tip.x, tip.y, 2.0, faded(TEAM[t], 0.8));
        }
    }

    /// See [`super::Screen::draw_ship`].
    pub fn draw_ship(&self, v: &View, game: &Game, id: u16, x: f32, y: f32) -> bool {
        let p = &game.world.players[id as usize];
        let team = p.frequency as usize;
        if team > 1 {
            return false;
        }
        // Inside a station: only its doors and how far it is.
        if let Some((_, done)) = v
            .stations
            .iter()
            .filter_map(|s| s.inside)
            .find(|i| i.0 == id)
        {
            let r = Rect::new(x - 22.0, y - 22.0, 44.0, 44.0);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.08, 0.09, 0.13, 0.95));
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, TEAM[team]);
            let turn = game.tick as f32 * 6.0;
            ring(vec2(x, y - 4.0), 11.0, 4.0, turn, turn + 250.0, TEAM[team]);
            draw_rectangle(r.x + 5.0, r.y + 34.0, 34.0, 5.0, BLACK);
            let long = 34.0 * done as f32 / 1000.0;
            draw_rectangle(r.x + 5.0, r.y + 34.0, long, 5.0, TEAM[team]);
            return true;
        }
        let role = v.roles.get(id as usize).copied().unwrap_or_default();
        let heading = p.ship.direction();
        let d = heading as f32;
        let duty = game.world.duty(id);
        let heat = v
            .freighter
            .iter()
            .flat_map(|f| (0..2).filter(|&t| f.dock[t] == Some(id)).map(|t| f.heat[t]))
            .max()
            .unwrap_or(0) as f32
            / 1000.0;
        // Shaking from 70% of the heat on.
        let (mut x, mut y) = (x, y);
        if heat > 0.7 {
            let far = (heat - 0.7) * 12.0;
            x += (game.tick as f32 * 2.9).sin() * far;
            y += (game.tick as f32 * 3.7).cos() * far;
        }
        let at = vec2(x, y);
        let strike = duty.and_then(|d| d.strike.as_ref());
        // A soft glow in the team's colour.
        draw_circle(x, y, 26.0, faded(TEAM[team], 0.06));
        draw_circle(x, y, 20.0, faded(TEAM[team], 0.07));
        if let Some(s) = strike {
            match s.kind {
                StrikeKind::Dash => {
                    for i in 1..=4 {
                        let back = at + turned(f32::from(s.direction), -11.0 * i as f32, 0.0);
                        let a = 0.42 - 0.08 * i as f32;
                        let pic = (back.x, back.y);
                        self.draw_picture(team, role, p.kind.index(), heading, pic, 1.0, a);
                    }
                }
                StrikeKind::Mace => {
                    let done = s.age as f32 / s.long.max(1) as f32;
                    let r = game.world.ships[p.kind.index()].radius as f32 + MACE_REACH as f32;
                    draw_circle(x, y, r, faded(TEAM[team], 0.10 * (1.0 - done)));
                    let a = done * 540.0;
                    ring(at, r - 4.0, 5.0, a - 130.0, a, faded(TEAM[team], 0.5));
                    let ball = at + turned(a / 9.0, r - 5.0, 0.0);
                    draw_line(x, y, ball.x, ball.y, 2.0, GRAY);
                    draw_circle(ball.x, ball.y, 7.0, ACCENT[team]);
                    draw_poly(ball.x, ball.y, 5, 8.0, a, faded(TEAM[team], 0.8));
                }
                StrikeKind::Laser => {
                    // (The beam itself: `draw_beams`.)
                    let a = 1.0 - s.age as f32 / s.long.max(1) as f32;
                    let nose = at + turned(f32::from(s.direction), 18.0, 0.0);
                    draw_circle(nose.x, nose.y, 14.0 * a, faded(TEAM[team], 0.5 * a));
                }
                StrikeKind::Sword => {
                    // The trail of the last few ticks.
                    let ticks = StrikeKind::Sword.ticks();
                    let now = s.age * ticks / s.long.max(1);
                    let tip = |age: u32| {
                        let (long, deg) = sim::duty::blade(age);
                        let far = BLADE as f32 * long as f32 / 1000.0;
                        at + turned(d + deg as f32 / 9.0, far, 0.0)
                    };
                    for i in 0..10 {
                        if now > i && now - i > 8 {
                            let a = 0.4 * (1.0 - i as f32 / 10.0);
                            draw_triangle(at, tip(now - i), tip(now - i - 1), faded(TEAM[team], a));
                        }
                    }
                }
            }
        }
        self.draw_picture(team, role, p.kind.index(), heading, (x, y), 1.0, 1.0);
        // His pod, held in front of the nose like a ball.
        if v.pods.contains(&PodView::Carried(id)) {
            let p = at + turned(d, NOSE as f32, 0.0);
            pod(p.x, p.y, 7.0, 1.0);
        }
        if heat > 0.0 {
            self.draw_picture(2, role, p.kind.index(), heading, (x, y), 1.0, heat.sqrt());
        }
        if let Role::Warrior(u) = role {
            self.mount(u, team, at, d, strike);
        }
        let gear = v.gear.get(id as usize).copied().unwrap_or_default();
        if gear.speed {
            // Two bright nozzles.
            for side in [-6.0, 6.0] {
                let n = at + turned(d, -17.0, side);
                draw_circle(n.x, n.y, 2.5, ACCENT[team]);
            }
        }
        if let Some(duty) = duty {
            if duty.shield > 0 {
                let strong = f32::from(duty.shield) / 4.0;
                let a = if duty.open > 0 {
                    0.12
                } else {
                    0.3 + 0.6 * strong
                };
                let (from, to) = (d * 9.0 - 60.0, d * 9.0 + 60.0);
                ring(
                    at,
                    27.0,
                    2.0 + 2.0 * strong,
                    from,
                    to,
                    faded(ACCENT[team], a),
                );
                ring(at, 27.0, 1.0, from, to, faded(WHITE, a));
            }
            if duty.protected {
                let a = 0.25 + 0.12 * (game.tick as f32 * 0.08).sin();
                ring(at, 25.0, 1.5, 0.0, 360.0, faded(WHITE, a));
            }
        }
        true
    }

    /// The weapon on top of a warrior's hull, always to be seen.
    fn mount(&self, u: Upgrade, team: usize, at: Vec2, d: f32, strike: Option<&sim::duty::Strike>) {
        let (c, dark) = (TEAM[team], Color::new(0.06, 0.07, 0.1, 1.0));
        match u {
            Upgrade::Laser => {
                slab(at, d, (-6.0, -2.5), (17.0, 2.5), dark);
                slab(at, d, (-5.0, -1.0), (19.0, 1.0), c);
                let tip = at + turned(d, 19.0, 0.0);
                draw_circle(tip.x, tip.y, 1.5, WHITE);
            }
            Upgrade::Mace => {
                slab(at, d, (-5.5, -5.5), (5.5, 5.5), dark);
                slab(at, d, (-4.0, -4.0), (4.0, 4.0), c);
                slab(at, d, (-1.5, -1.5), (1.5, 1.5), WHITE);
            }
            _ => {
                if let Some(s) = strike.filter(|s| s.kind == StrikeKind::Sword) {
                    let (long, deg) = s.blade();
                    if long > 40 {
                        let far = BLADE as f32 * long as f32 / 1000.0;
                        let b = d + deg as f32 / 9.0;
                        slab(at, b, (0.0, -6.0), (far + 3.0, 6.0), faded(c, 0.18));
                        slab(at, b, (0.0, -2.5), (far, 2.5), c);
                        slab(at, b, (0.0, -1.0), (far, 1.0), WHITE);
                    }
                }
                draw_circle(at.x, at.y, 6.0, c);
                draw_circle(at.x, at.y, 5.0, dark);
                draw_circle(at.x, at.y, 3.5, c);
                draw_circle(at.x, at.y, 1.5, WHITE);
            }
        }
    }
}

/// "ORANGE" or "BLUE" in the nearest colour the pixel font has.
pub fn team_name(font: &BitmapFont, team: usize, x: f32, y: f32) {
    let c = [TextColour::Yellow, TextColour::Blue][team];
    font.draw(NAME[team], x, y, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ship_takes_only_its_teams_colours_and_stays_see_through() {
        let art = Art::load(&[]);
        for (p, warm) in [(0, true), (1, false)] {
            let out = recolour(&art.ships, 0, 32, p);
            assert_eq!((out.width, out.height), (art.ships.width, art.ships.height));
            let mut seen = 0;
            for y in 0..out.height {
                for x in 0..out.width {
                    let (a, b) = (art.ships.get(x, y), out.get(x, y));
                    assert_eq!(b[3] > 0, shown(a), "{x},{y}");
                    if b[3] > 0 {
                        assert_eq!(b[0] >= b[2], warm || b[0] == b[2], "{b:?}");
                        seen += 1;
                    }
                }
            }
            assert!(seen > 10_000);
        }
    }

    #[test]
    fn armour_is_four_pixels_thick_in_every_direction() {
        let art = Art::load(&[]);
        let plain = recolour(&art.ships, 24, 4, 0);
        let big = armour(&plain, 0);
        let (f, g) = (plain.width / 10, big.width / 10);
        assert_eq!(g, f + 8);
        let edge = |img: &Rgba, frame: u32, i: u32| {
            let (ox, oy) = (i % 10 * frame, i / 10 * frame);
            let on = |x: u32, y: u32| img.get(ox + x, oy + y)[3] > 0;
            let xs: Vec<u32> = (0..frame)
                .filter(|&x| (0..frame).any(|y| on(x, y)))
                .collect();
            let ys: Vec<u32> = (0..frame)
                .filter(|&y| (0..frame).any(|x| on(x, y)))
                .collect();
            (xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1])
        };
        for i in 0..40 {
            let (a, b) = (edge(&plain, f, i), edge(&big, g, i));
            assert_eq!(b, (a.0, a.1, a.2 + 8, a.3 + 8), "direction {i}");
        }
    }

    #[test]
    fn directions_turn_clockwise_from_the_top() {
        let near = |a: Vec2, b: Vec2| (a - b).length() < 0.01;
        assert!(near(turned(0.0, 5.0, 0.0), vec2(0.0, -5.0)));
        assert!(near(turned(10.0, 5.0, 0.0), vec2(5.0, 0.0)));
        assert!(near(turned(0.0, 0.0, 5.0), vec2(5.0, 0.0)));
    }
}
