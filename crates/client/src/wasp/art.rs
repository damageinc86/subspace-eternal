//! Placeholder pictures: the game's own ships in the two teams' neon
//! colours, armour for the warriors, the freighter and its docks
//! (`scripts/make_wasp_art.py`), and weapons drawn from simple shapes. The
//! upgrade stations: `station.rs`; areas of any shape: `ground.rs`.

use super::ground::heart;
use super::{faded, ACCENT, NAME, TEAM};
use crate::art::{ship_rect, Art, Effect, Rgba};
use crate::game::Game;
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;
use modes::wasp::cargo::nose;
use modes::wasp::freighter::HALF_LONG;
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

/// A picture that comes with the game.
pub fn built_in(png: &[u8]) -> Texture2D {
    texture(&crate::art::decode(png).expect("a built-in picture"))
}

/// A picture around `at`; it was drawn facing right, and is seen facing `d` (of
/// 40), or back to front.
pub fn sprite(t: &Texture2D, at: Vec2, d: f32, back: bool, c: Color) {
    draw_texture_ex(
        t,
        (at.x - t.width() / 2.0).round(),
        (at.y - t.height() / 2.0).round(),
        c,
        DrawTextureParams {
            rotation: ((d - 10.0) * 9.0).to_radians(),
            flip_x: back,
            ..Default::default()
        },
    );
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
    /// Metal, and what glows on it.
    freighter: [Texture2D; 2],
    dock: [Texture2D; 2],
    mace: [Texture2D; 2],
    link: Texture2D,
    station: super::station::Pictures,
    nugget: Texture2D,
    /// The original's exhaust pictures, and the size of one.
    exhaust: (Texture2D, (f32, f32)),
    rail: [Texture2D; 2],
    ground: super::ground::Ground,
}

/// Ticks the mace is seen swinging; the blow itself takes 20.
pub const SWING: u64 = 34;

/// Electric pixels round the mace's head on this tick: where, and how bright.
fn sparks(tick: u64) -> Vec<(f32, f32, f32)> {
    let mut out = Vec::new();
    // Every few ticks other ones.
    for k in 0..5u64 {
        let (life, own) = ((tick + k * 2) % 6, (tick + k * 2) / 6);
        let mut h = own.wrapping_mul(0x9E37_79B9).wrapping_add(k * 0x85EB_CA6B) | 1;
        let mut any = || {
            h ^= h << 13;
            h ^= h >> 7;
            h ^= h << 17;
            (h % 1000) as f32 / 1000.0
        };
        let mut way = any() * 40.0;
        let mut p = turned(way, 8.0 + 4.0 * any(), 0.0);
        let bright = 1.0 - life as f32 / 6.0;
        for i in 0..6 {
            out.push((p.x, p.y, bright * (1.0 - i as f32 * 0.12)));
            way += (any() - 0.5) * 14.0;
            p += turned(way, 1.3, 0.0);
        }
    }
    out
}

/// How much the freighter's engines burn and smoke, 0 to 1: they take their
/// time to start and to go out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Engines {
    pub flame: f32,
    pub smoke: f32,
}

impl Engines {
    /// `ticks` later, running or not.
    pub fn go(&mut self, on: bool, ticks: u64) {
        let to = |v: f32, long: f32| {
            let step = ticks as f32 / long;
            (v + if on { step } else { -step }).clamp(0.0, 1.0)
        };
        self.flame = to(self.flame, 80.0);
        self.smoke = to(self.smoke, 250.0);
    }
}

/// What a thrown nugget leaves behind, in map pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spark {
    pub x: f32,
    pub y: f32,
    pub since: u64,
}

impl Spark {
    /// How long one is seen, and how often one is left (both the original's).
    pub const TICKS: u64 = 30;
    pub const EVERY: u64 = 5;
}

/// (`along`, `across`) from a point, seen in direction `d` (of 40).
pub fn turned(d: f32, along: f32, across: f32) -> Vec2 {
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
pub fn ring(at: Vec2, r: f32, thick: f32, from: f32, to: f32, c: Color) {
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

/// The sign of an upgrade, about 2 x `s` wide.
pub fn sign(u: Upgrade, x: f32, y: f32, s: f32, c: Color) {
    let at = vec2(x, y);
    match u {
        Upgrade::Laser => {
            // A beam that ends in a burst.
            draw_line(x - s, y, x + s * 0.45, y, 3.0, c);
            draw_line(x - s, y, x + s * 0.45, y, 1.0, faded(WHITE, c.a));
            for i in 0..8 {
                let far = if i % 2 == 0 { 0.62 } else { 0.42 };
                let p = vec2(x + s * 0.45, y);
                let q = p + turned(i as f32 * 5.0, s * far, 0.0);
                draw_line(p.x, p.y, q.x, q.y, 1.5, c);
            }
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
            freighter: [
                built_in(include_bytes!("../../../../assets/wasp/freighter.png")),
                built_in(include_bytes!(
                    "../../../../assets/wasp/freighter-lights.png"
                )),
            ],
            dock: [
                built_in(include_bytes!("../../../../assets/wasp/dock.png")),
                built_in(include_bytes!("../../../../assets/wasp/dock-lights.png")),
            ],
            mace: [
                built_in(include_bytes!("../../../../assets/wasp/mace.png")),
                built_in(include_bytes!("../../../../assets/wasp/mace-lights.png")),
            ],
            link: built_in(include_bytes!("../../../../assets/wasp/link.png")),
            station: super::station::Pictures::new(),
            exhaust: {
                let sheet = art.effect(Effect::Exhaust);
                let (w, h) = sheet.frame_size();
                (texture(&sheet.image), (w as f32, h as f32))
            },
            nugget: built_in(include_bytes!("../../../../assets/wasp/nugget.png")),
            rail: [
                built_in(include_bytes!("../../../../assets/wasp/rail.png")),
                built_in(include_bytes!("../../../../assets/wasp/rail-lights.png")),
            ],
            ground: super::ground::Ground::new(),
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
    #[allow(clippy::too_many_arguments)]
    pub fn draw_under(
        &self,
        v: &View,
        l: &Layout,
        font: &BitmapFont,
        cam: (f32, f32),
        game: &Game,
        sparks: &[Spark],
        engines: &[Engines; 2],
    ) {
        let tick = game.tick;
        let to = |x: f32, y: f32| crate::to_screen(cam, x, y);
        let (sw, sh) = (crate::view::world_w(), crate::view::world_h());
        let near = |x: f32, y: f32| x > -400.0 && y > -400.0 && x < sw + 400.0 && y < sh + 400.0;
        // The tiles of an area that are on the screen, with where they are.
        // (Clouds reach over their tiles.)
        let reach = 3.0 * TILE;
        let seen = |tiles: &[(i64, i64)]| -> Vec<((i64, i64), Vec2)> {
            tiles
                .iter()
                .map(|&t| (t, Vec2::from(to(t.0 as f32 * TILE, t.1 as f32 * TILE))))
                .filter(|(_, p)| {
                    p.x > -reach && p.y > -reach && p.x < sw + reach && p.y < sh + reach
                })
                .collect()
        };
        let time = tick as f32;
        for t in 0..2 {
            for (_, p) in seen(&l.bases[t]) {
                draw_rectangle(p.x, p.y, TILE, TILE, faded(TEAM[t], 0.05));
            }
        }
        let ground = &self.ground;
        for f in &l.fields {
            for (t, p) in seen(&f.tiles) {
                draw_rectangle(p.x, p.y, TILE, TILE, faded(AMBER, 0.03));
                ground.field.lay(&f.tiles, t, p, faded(AMBER, 0.5));
            }
        }
        ground.molasses(&seen(&l.molasses), tick);
        self.track(l, &to, (sw, sh), tick);
        for t in 0..2 {
            for (at, p) in seen(&l.finish[t]) {
                let [metal, lights] = &ground.finish;
                metal.lay(&l.finish[t], at, p, WHITE);
                // A chequered line: the team's colour and white, and a light
                // that runs along it.
                let odd = (at.0 + at.1) % 2 == 0;
                let wave = (time * 0.012 - (at.0 + at.1) as f32 * 0.09).rem_euclid(1.0);
                let a = 0.62 + 0.38 * (1.0 - wave * 2.5).max(0.0);
                let c = if odd { TEAM[t] } else { WHITE };
                lights.lay(
                    &l.finish[t],
                    at,
                    p,
                    faded(c, if odd { a } else { a * 0.75 }),
                );
            }
            for (i, bay) in l.bays[t].iter().enumerate() {
                let full = v.filled[t].get(i).copied().unwrap_or(false);
                let tiles = seen(bay);
                let breath = if full {
                    1.0
                } else {
                    0.78 + 0.22 * (time * 0.04 + i as f32 * 0.8).sin()
                };
                for &(at, p) in &tiles {
                    ground.bay[0].lay(bay, at, p, WHITE);
                    if full {
                        let glow = 0.20 + 0.06 * (time * 0.07 + i as f32).sin();
                        draw_rectangle(p.x + 1.0, p.y + 1.0, 14.0, 14.0, faded(TEAM[t], glow));
                    }
                    ground.bay[1].lay(bay, at, p, faded(TEAM[t], breath));
                }
                if let Some(m) = heart(bay).filter(|_| full && !tiles.is_empty()) {
                    let (x, y) = to(m.x, m.y);
                    self.ball(x, y, (tick + i as u64 * 37) / 10 % 10, 0);
                }
            }
        }
        for st in &v.stations {
            let (x, y) = to(st.x as f32 / 1000.0, st.y as f32 / 1000.0);
            if near(x, y) {
                self.station.draw_under(st, vec2(x, y), font, tick);
            }
        }
        if let Some(f) = &v.freighter {
            let (x, y) = to(f.x as f32 / 1000.0, f.y as f32 / 1000.0);
            if near(x, y) {
                self.freighter(f, engines, vec2(x, y), tick);
            }
        }
        for s in sparks {
            let (x, y) = to(s.x, s.y);
            let age = tick.saturating_sub(s.since);
            if near(x, y) && age < Spark::TICKS {
                self.ball(x, y, age * 10 / Spark::TICKS, 2);
            }
        }
        for (i, p) in v.pods.iter().enumerate() {
            let (x, y, row) = match *p {
                PodView::Lying(x, y) => (x, y, 0),
                // Dim while nobody can catch it, like the original's ball.
                PodView::Flying(x, y, loose) => (x, y, u8::from(loose)),
                PodView::Carried(_) => continue,
            };
            let (x, y) = to(x as f32 / 1000.0, y as f32 / 1000.0);
            if near(x, y) {
                self.ball(x, y, (tick + i as u64 * 37) / 10 % 10, row);
            }
        }
    }

    /// A nugget, in size and speed the original's powerball: 16 x 16 pixels,
    /// 10 pictures a second. Rows as in `powerb.bm2`: as ever, just thrown,
    /// and the sparks it leaves.
    fn ball(&self, x: f32, y: f32, frame: u64, row: u8) {
        draw_texture_ex(
            &self.nugget,
            (x - 8.0).round(),
            (y - 8.0).round(),
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(
                    frame as f32 * 16.0,
                    f32::from(row) * 16.0,
                    16.0,
                    16.0,
                )),
                ..Default::default()
            },
        );
    }

    /// The freighter's rails, along any way.
    fn track(
        &self,
        l: &Layout,
        to: &dyn Fn(f32, f32) -> (f32, f32),
        (w, h): (f32, f32),
        tick: u64,
    ) {
        let [metal, lights] = &self.rail;
        let mut along = 0;
        for (i, &(tx, ty)) in l.track.tiles.iter().enumerate() {
            let long = match l.track.tiles.get(i + 1) {
                Some(n) if n.0 != tx && n.1 != ty => 22_627,
                _ => sim::UNITS_PER_TILE,
            };
            let (x, y) = to(tx as f32 * TILE + 8.0, ty as f32 * TILE + 8.0);
            if x > -TILE && y > -TILE && x < w + TILE && y < h + TILE {
                let d = f32::from(l.track.facing(along));
                // Across corners the pieces are further apart.
                let size = vec2(long as f32 / 1000.0 + 0.6, metal.height());
                let wave = (tick as f32 * 0.008 + i as f32 / 9.0).rem_euclid(1.0);
                let a = 0.15 + 0.55 * (1.0 - (wave * 2.0 - 1.0).abs() * 3.0).max(0.0);
                for (t, c) in [(metal, WHITE), (lights, Color::new(0.75, 0.85, 1.0, a))] {
                    draw_texture_ex(
                        t,
                        x - size.x / 2.0,
                        y - size.y / 2.0,
                        c,
                        DrawTextureParams {
                            dest_size: Some(size),
                            rotation: ((d - 10.0) * 9.0).to_radians(),
                            ..Default::default()
                        },
                    );
                }
            }
            along += long;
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

    /// The two engines that burn when team `t` pushes: the original's exhaust
    /// pictures, four times as slow as a ship's, then faint grey smoke from
    /// the very ends (owner, 2026-12-30). Blue's are the original's blue ones.
    fn engines(&self, at: Vec2, d: f32, t: usize, e: &Engines, tick: u64) {
        // Team 0 goes back along the track.
        let behind = if t == 0 { 1.0 } else { -1.0 };
        const LIFE: u64 = 88;
        const SMOKE: u64 = 300;
        for (n, side) in [-34.0f32, 34.0].into_iter().enumerate() {
            let n = n as u64;
            // Smoke first, it lies under the flames.
            for k in 0..7u64 {
                let now = tick + n * 23 + k * SMOKE / 7;
                let (age, which) = ((now % SMOKE) as f32 / SMOKE as f32, now / SMOKE + k + n);
                let sway = (which as f32 * 2.4).sin() * 9.0 * age;
                let p = at + turned(d, behind * (112.0 + 74.0 * age), side + sway);
                let a = e.smoke * 0.34 * (age * 6.0).min(1.0) * (1.0 - age).powf(1.3);
                let grey = Color::new(0.62, 0.63, 0.66, a);
                self.ground.wisp(p, 18.0 + 40.0 * age, which, grey);
            }
            for lane in [-4.0f32, 4.0] {
                for k in 0..4u64 {
                    let now = tick + n * 11 + k * LIFE / 4 + if lane > 0.0 { LIFE / 8 } else { 0 };
                    let age = (now % LIFE) as f32 / LIFE as f32;
                    // It is pushed out and slows down, as a ship's.
                    let far = 100.0 + 24.0 * (1.0 - (1.0 - age).powi(2));
                    let p = at + turned(d, behind * far, side + lane * (0.5 + 0.5 * age));
                    // (The later pictures are smoke: ours is above.)
                    let frame = 1.0 + (age * 9.0).floor();
                    let (w, h) = self.exhaust.1;
                    let a = e.flame * ((1.0 - age) * 2.5).min(1.0);
                    draw_texture_ex(
                        &self.exhaust.0,
                        (p.x - w / 2.0).round(),
                        (p.y - h / 2.0).round(),
                        faded(WHITE, a),
                        DrawTextureParams {
                            source: Some(Rect::new(frame * w, t as f32 * h, w, h)),
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }

    fn freighter(&self, f: &FreighterView, engines: &[Engines; 2], at: Vec2, tick: u64) {
        let d = f32::from(f.facing);
        let long = HALF_LONG as f32 / 1000.0;
        // Who pushes, if nobody blocks him; team 0 goes back along the track.
        let pushed = match f.dock {
            [Some(_), None] if f.heat[0] == 0 => Some((0, -1.0)),
            [None, Some(_)] if f.heat[1] == 0 => Some((1, 1.0)),
            _ => None,
        };
        let time = tick as f32;
        for (t, e) in engines.iter().enumerate() {
            self.engines(at, d, t, e, tick);
        }
        for t in 0..2 {
            // Team 1's dock is behind on the way to freq 1's finish line.
            let end = if t == 1 { -1.0 } else { 1.0 };
            let dock = at + turned(d, end * (long + TILE), 0.0);
            let heat = f.heat[t] as f32 / 1000.0;
            if heat > 0.0 {
                let beat = 0.75 + 0.25 * (time * (0.08 + 0.3 * heat)).sin();
                for i in 1..=4 {
                    let r = 25.0 + i as f32 * 5.0;
                    draw_circle(dock.x, dock.y, r, faded(HOT, 0.2 * heat * beat));
                }
            }
            let [metal, lights] = &self.dock;
            sprite(metal, dock, d, end < 0.0, WHITE);
            // The coil in the team's colour, glowing red with the blocker's
            // heat.
            let c = TEAM[t];
            let hot = heat.min(0.25) * 4.0;
            let breath = if f.dock[t].is_some() {
                1.0
            } else {
                0.62 + 0.16 * (time * 0.05).sin()
            };
            let c = Color::new(
                c.r + (HOT.r - c.r) * hot,
                c.g + (HOT.g - c.g) * hot,
                c.b + (HOT.b - c.b) * hot,
                breath.max(heat),
            );
            sprite(lights, dock, d, end < 0.0, c);
            if f.dock[t].is_none() {
                // Here is the way in.
                for i in 0..3 {
                    let a = ((time * 0.02 + i as f32 / 3.0).fract() - 0.5).abs() * -2.0 + 1.0;
                    let from = 46.0 - 14.0 * (time * 0.02 + i as f32 / 3.0).fract();
                    let tip = dock + turned(d, end * from, 0.0);
                    for side in [-6.0, 6.0] {
                        let back = dock + turned(d, end * (from + 5.0), side);
                        draw_line(tip.x, tip.y, back.x, back.y, 2.0, faded(TEAM[t], 0.7 * a));
                    }
                }
            }
        }
        let [metal, lights] = &self.freighter;
        sprite(metal, at, d, false, WHITE);
        sprite(lights, at, d, false, Color::new(1.0, 0.86, 0.5, 0.95));
        // Lights run slowly along both walls the way it goes; at rest they
        // glimmer.
        for i in 0..12 {
            let along = -82.5 + i as f32 * 15.0;
            let (c, a) = match pushed {
                Some((t, ahead)) => {
                    let wave = (time * 0.005 - ahead * i as f32 / 6.0).rem_euclid(1.0);
                    (TEAM[t], (1.0 - wave * 1.6).max(0.12))
                }
                None if f.heat != [0, 0] => (HOT, 0.5 + 0.5 * (time * 0.025).sin()),
                None => (WHITE, 0.16 + 0.1 * (time * 0.008 + i as f32).sin()),
            };
            for side in [-31.3, 31.3] {
                let p = at + turned(d, along, side);
                draw_circle(p.x, p.y, 3.4, faded(c, 0.3 * a));
                draw_circle(p.x, p.y, 1.5, faded(c, a));
            }
        }
        // The dish on the bridge turns.
        let arm = turned(time * 0.07, 6.5, 0.0);
        let (a, b) = (at + arm, at - arm);
        draw_line(
            a.x + 1.0,
            a.y + 1.5,
            b.x + 1.0,
            b.y + 1.5,
            2.5,
            faded(BLACK, 0.4),
        );
        draw_line(a.x, a.y, b.x, b.y, 2.0, Color::new(0.85, 0.88, 0.95, 1.0));
        draw_circle(at.x, at.y, 1.5, WHITE);
    }

    /// See [`super::Screen::draw_ship`].
    pub fn draw_ship(
        &self,
        v: &View,
        game: &Game,
        id: u16,
        (x, y): (f32, f32),
        swing: Option<u64>,
    ) -> bool {
        let p = &game.world.players[id as usize];
        let team = p.frequency as usize;
        if team > 1 {
            return false;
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
                    // Where it kills, while it does. (The swing: `swing`.)
                    let done = s.age as f32 / s.long.max(1) as f32;
                    let r = game.world.ships[p.kind.index()].radius as f32 + MACE_REACH as f32;
                    draw_circle(x, y, r, faded(TEAM[team], 0.10 * (1.0 - done)));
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
        // His pod, where the original has the ball: under the ship's nose.
        if v.pods.contains(&PodView::Carried(id)) {
            let far = nose(game.world.ships[p.kind.index()].radius_pixels());
            let p = at + turned(d, far as f32, 0.0);
            self.ball(p.x, p.y, game.tick / 10 % 10, 0);
        }
        self.draw_picture(team, role, p.kind.index(), heading, (x, y), 1.0, 1.0);
        if heat > 0.0 {
            self.draw_picture(2, role, p.kind.index(), heading, (x, y), 1.0, heat.sqrt());
        }
        if let Role::Warrior(u) = role {
            let swing = swing.filter(|&s| u == Upgrade::Mace && s < SWING);
            self.mount(u, team, at, d, strike, swing.is_some());
            if let Some(age) = swing {
                let r = game.world.ships[p.kind.index()].radius as f32 + MACE_REACH as f32;
                self.swing(at, r, d, age, team, game.tick);
            }
        }
        // Inside a station: its lid is above him.
        if let Some((s, i)) = v
            .stations
            .iter()
            .find_map(|s| Some((s, s.inside.filter(|i| i.player == id)?)))
        {
            self.station.draw_over(s, &i, at, game.tick);
            return true;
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
    /// The mace goes round on its chain, `age` ticks into the swing. It takes
    /// longer than the blow itself, so that it can be seen (owner,
    /// 2026-12-30); what it hits is the rules' alone.
    fn swing(&self, at: Vec2, r: f32, d: f32, age: u64, team: usize, tick: u64) {
        let t = age as f32 / SWING as f32;
        // One and a half times round, from the nose; out at first, and in
        // again at the end.
        let turn = |t: f32| d + 60.0 * t;
        let out = |t: f32| (t * 7.0).min((1.0 - t) * 6.0).clamp(0.0, 1.0);
        let far = (r - 12.0) * out(t);
        // What it leaves in the air.
        for i in 0..9 {
            let (a, b) = (t - i as f32 * 0.02, t - (i + 1) as f32 * 0.02);
            if b > 0.0 {
                let (p, q) = (
                    at + turned(turn(a), (r - 12.0) * out(a), 0.0),
                    at + turned(turn(b), (r - 12.0) * out(b), 0.0),
                );
                let k = 1.0 - i as f32 / 9.0;
                draw_line(p.x, p.y, q.x, q.y, 9.0 * k, faded(TEAM[team], 0.22 * k));
            }
        }
        let way = turn(t);
        let mut along = 8.0;
        while along < far - 10.0 {
            sprite(&self.link, at + turned(way, along, 0.0), way, false, WHITE);
            along += 5.5;
        }
        let head = at + turned(way, far, 0.0);
        let [metal, lights] = &self.mace;
        draw_circle(head.x, head.y, 15.0, faded(TEAM[team], 0.12));
        sprite(metal, head, way, false, WHITE);
        sprite(lights, head, way, false, TEAM[team]);
        // Tiny sparks: little crooked rows of single pixels that jump off it.
        for (x, y, a) in sparks(tick) {
            let c = if a > 0.75 { WHITE } else { ACCENT[0] };
            let c = if team == 1 && a <= 0.75 {
                Color::new(0.55, 0.85, 1.0, 1.0)
            } else {
                c
            };
            let (x, y) = ((head.x + x).floor(), (head.y + y).floor());
            draw_rectangle(x, y, 1.0, 1.0, faded(c, a));
        }
    }

    fn mount(
        &self,
        u: Upgrade,
        team: usize,
        at: Vec2,
        d: f32,
        strike: Option<&sim::duty::Strike>,
        swinging: bool,
    ) {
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
                // At rest the head lies on it.
                if !swinging {
                    let size = 17.0;
                    for (t, c) in [(&self.mace[0], WHITE), (&self.mace[1], TEAM[team])] {
                        draw_texture_ex(
                            t,
                            at.x - size / 2.0,
                            at.y - size / 2.0,
                            c,
                            DrawTextureParams {
                                dest_size: Some(Vec2::splat(size)),
                                rotation: ((d - 10.0) * 9.0).to_radians(),
                                ..Default::default()
                            },
                        );
                    }
                }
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
