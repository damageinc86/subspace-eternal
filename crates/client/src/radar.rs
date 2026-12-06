//! The radar, following the reference clients (nullspace-rs `radar.rs`,
//! zero `Radar.cpp`):
//!
//! - Small radar in the bottom-right corner (6 px in, above the menu bar). Its box is
//!   `((width / 6) / 4) * 4` pixels square and shows, at 1:1, a window of a
//!   whole-map picture `width * 8 / MapZoomFactor` pixels across, centred on
//!   the ship and stopped at the map edges.
//! - Holding Alt shows the entire map instead, `width / 2 - 64` pixels.
//! - (Width is limited to `height * 1.7777` so very wide windows don't get
//!   a huge radar.)
//! - Above the radar, right-aligned: the clock and the map square, e.g.
//!   `3:31pm  K7` (20 x 20 squares, letters A-T across, 1-20 down).
//! - Colours: background (10, 25, 10), walls (90, 90, 90), doors
//!   (173, 173, 173), safe zone (24, 82, 24), enemy goal (8, 57, 255), own
//!   goal (33, 156, 173). Tiles above 241 count as empty.

use crate::art::Rgba;
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;
use sim::map::TileMap;

pub const CORNER_INSET: f32 = 6.0;
/// Space kept free below the radar for the menu bar (as in the owner's
/// mockup, where the radar sits above the button row).
pub const MENU_BAR_SPACE: f32 = 30.0;
/// `Radar:MapZoomFactor` (SVS uses 10; zone settings will set it later).
pub const MAP_ZOOM: u32 = 10;

const BACKGROUND: [u8; 4] = [10, 25, 10, 255];

/// The blinking square around our own dot (owner, 2026-12-01): neon green
/// at 100%, 50%, 25%, then 0%, each step held this long, over and over.
pub const BLINK_STEP_MS: u64 = 250;
const BLINK_STEPS: [f32; 4] = [1.0, 0.5, 0.25, 0.0];
const NEON: Color = Color::new(0.4, 1.0, 0.45, 1.0);

/// Opacity of the blinking square `ms` milliseconds into the loop.
pub fn you_blink_alpha(ms: u64) -> f32 {
    BLINK_STEPS[(ms / BLINK_STEP_MS % 4) as usize]
}

/// Radar colour of a tile (goals shown as enemy goals until teams exist).
pub fn tile_colour(id: u8) -> Option<[u8; 4]> {
    match id {
        0 | 242..=255 => None,
        171 => Some([24, 82, 24, 255]),
        172 => Some([8, 57, 255, 255]),
        162..=169 => Some([173, 173, 173, 255]),
        _ => Some([90, 90, 90, 255]),
    }
}

/// The whole map drawn `dim` pixels square, as the reference does: below
/// 1024 px each tile lands on pixel `tile * dim / 1024` (later tiles win);
/// from 1024 px up each pixel shows the tile under it.
pub fn map_image(map: &TileMap, dim: u32) -> Rgba {
    let mut img = Rgba::new(dim, dim);
    for y in 0..dim {
        for x in 0..dim {
            img.put(x, y, BACKGROUND);
        }
    }
    let edge = map.edge() as u32;
    let colour = |x: i64, y: i64| {
        let id = map.get(x, y);
        if map.has_native_collision() && map.is_solid(x, y) && id == 0 {
            Some([90, 90, 90, 255])
        } else {
            tile_colour(id)
        }
    };
    if dim < edge {
        for ty in 0..edge {
            let dy = ty * dim / edge;
            for tx in 0..edge {
                if let Some(c) = colour(i64::from(tx), i64::from(ty)) {
                    img.put(tx * dim / edge, dy, c);
                }
            }
        }
    } else {
        for y in 0..dim {
            for x in 0..dim {
                let (tx, ty) = (i64::from(x * edge / dim), i64::from(y * edge / dim));
                if let Some(c) = colour(tx, ty) {
                    img.put(x, y, c);
                }
            }
        }
    }
    img
}

/// Screen width used for radar sizes.
pub fn effective_width(width: u32, height: u32) -> u32 {
    width.min((height as f32 * 1.7777) as u32)
}

/// Small radar box size for a screen width.
pub fn small_dim(width: u32) -> u32 {
    ((width / 6) / 4) * 4
}

/// Size of the whole-map picture the small radar looks into.
pub fn zoomed_dim(width: u32, map_zoom: u32) -> u32 {
    width * 8 / map_zoom.max(1)
}

/// Size of the full map shown while Alt is held.
pub fn full_dim(width: u32) -> u32 {
    (width / 2).saturating_sub(64)
}

/// Top-left corner (in the zoomed picture) of the small radar's window, for
/// a ship at pixel position `(px, py)`.
#[cfg(test)]
pub fn window_origin(px: i64, py: i64, view: u32, zoomed: u32) -> (u32, u32) {
    window_origin_for(px, py, view, zoomed, 16384)
}

fn window_origin_for(px: i64, py: i64, view: u32, zoomed: u32, world: i64) -> (u32, u32) {
    let max = zoomed.saturating_sub(view) as i64;
    let at = |p: i64| {
        (p.clamp(0, world - 1) * i64::from(zoomed) / world - (view / 2) as i64).clamp(0, max) as u32
    };
    (at(px), at(py))
}

/// Map square name ("A1" to "T20") for a pixel position.
#[cfg(test)]
pub fn map_square(px: i64, py: i64) -> String {
    map_square_for(px, py, 16384)
}

fn map_square_for(px: i64, py: i64, world: i64) -> String {
    let col = (px.clamp(0, world - 1) * 20 / world) as u8;
    let row = py.clamp(0, world - 1) * 20 / world + 1;
    format!("{}{}", (b'A' + col) as char, row)
}

pub struct Radar {
    /// Window size and the Radar size / Radar zoom settings (percent) the
    /// pictures were built for.
    built_for: (u32, u32, u32, u32),
    world_pixels: i64,
    small: Option<(Texture2D, u32, u32)>,
    full: Option<(Texture2D, u32)>,
}

fn texture(img: &Rgba) -> Texture2D {
    let t = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
    t.set_filter(FilterMode::Nearest);
    t
}

impl Radar {
    pub fn new() -> Self {
        Self {
            built_for: (0, 0, 0, 0),
            world_pixels: 16384,
            small: None,
            full: None,
        }
    }

    /// Size of the small radar box (for laying out chat beside it).
    pub fn small_box(&self) -> f32 {
        self.small.as_ref().map_or(0.0, |s| s.1 as f32)
    }

    /// Rebuild the pictures when the window size or the radar settings
    /// change. `size_pct` scales the small radar's box, `zoom_pct` how
    /// close it shows the map (Settings > HUD; 100 = the original).
    /// Another map: build the pictures again on the next update.
    pub fn forget(&mut self) {
        self.built_for = (0, 0, 0, 0);
    }

    pub fn update(&mut self, map: &TileMap, size_pct: u32, zoom_pct: u32) {
        let size = (crate::view::ui_w() as u32, crate::view::ui_h() as u32);
        let key = (size.0, size.1, size_pct, zoom_pct);
        let world_pixels = map.edge() * 16;
        if key == self.built_for && self.world_pixels == world_pixels {
            return;
        }
        self.built_for = key;
        self.world_pixels = world_pixels;
        if size.0 <= 128 || size.1 <= 128 {
            self.small = None;
            self.full = None;
            return;
        }
        let w = effective_width(size.0, size.1);
        // The zoomed picture uses the real width, as the reference does.
        let zoomed = (zoomed_dim(size.0, MAP_ZOOM) * zoom_pct / 100).clamp(16, 8192);
        let small = (small_dim(w) * size_pct / 100 / 4 * 4).clamp(16, zoomed);
        self.small = Some((texture(&map_image(map, zoomed)), small, zoomed));
        let full = full_dim(w);
        self.full = Some((texture(&map_image(map, full)), full));
    }

    /// Draw the radar (full map while `full`), the ship's dot, and the clock
    /// and map square above it. `clock` is e.g. "3:31pm".
    /// `marks` are extra dots in world pixels with their colour (greens).
    /// `fade` (0.0-0.9, Settings > Video > Big radar fade) makes the big
    /// radar see-through.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        font: &BitmapFont,
        ship_px: (i64, i64),
        full: bool,
        fade: f32,
        labels: &Font,
        clock: &str,
        marks: &[((i64, i64), Color)],
    ) {
        let (bx, by) = (
            crate::view::ui_w() - CORNER_INSET,
            crate::view::ui_h() - CORNER_INSET - MENU_BAR_SPACE,
        );
        // Where a world pixel lands: (x0 - ox + px * s, y0 - oy + py * s).
        let (top_left, (ox, oy, s)) = if full {
            let Some((tex, dim)) = &self.full else { return };
            let (x0, y0) = (bx - *dim as f32, by - *dim as f32);
            draw_texture(tex, x0, y0, Color::new(1.0, 1.0, 1.0, 1.0 - fade));
            draw_sectors(
                labels,
                x0,
                y0,
                *dim as f32,
                map_square_for(ship_px.0, ship_px.1, self.world_pixels),
            );
            ((x0, y0), (0.0, 0.0, *dim as f32 / self.world_pixels as f32))
        } else {
            let Some((tex, view, zoomed)) = &self.small else {
                return;
            };
            let (ox, oy) =
                window_origin_for(ship_px.0, ship_px.1, *view, *zoomed, self.world_pixels);
            let (x0, y0) = (bx - *view as f32, by - *view as f32);
            draw_texture_ex(
                tex,
                x0,
                y0,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(ox as f32, oy as f32, *view as f32, *view as f32)),
                    ..Default::default()
                },
            );
            (
                (x0, y0),
                (
                    ox as f32,
                    oy as f32,
                    *zoomed as f32 / self.world_pixels as f32,
                ),
            )
        };
        let place = |px: i64, py: i64| {
            (
                top_left.0 + px as f32 * s - ox,
                top_left.1 + py as f32 * s - oy,
            )
        };
        let inside = |(x, y): (f32, f32)| x >= top_left.0 && x < bx && y >= top_left.1 && y < by;
        let dot = place(ship_px.0, ship_px.1);
        // 1-pixel border around the radar.
        draw_rectangle_lines(
            top_left.0 - 1.0,
            top_left.1 - 1.0,
            bx - top_left.0 + 2.0,
            by - top_left.1 + 2.0,
            1.0,
            GRAY,
        );
        // Marks (greens): 2 x 2 dots, as the reference.
        for &((px, py), colour) in marks {
            let p = place(px, py);
            if inside(p) {
                draw_rectangle(p.0.floor() - 1.0, p.1.floor() - 1.0, 2.0, 2.0, colour);
            }
        }
        // Our ship: a 2 x 2 dot, inside a blinking neon-green square
        // outline (owner, 2026-12-01).
        let (dx, dy) = (dot.0.floor(), dot.1.floor());
        let a = you_blink_alpha((get_time() * 1000.0) as u64);
        if a > 0.0 {
            let c = Color { a, ..NEON };
            // Four 1-pixel bars: an 8 x 8 square centred on the dot.
            draw_rectangle(dx - 4.0, dy - 4.0, 8.0, 1.0, c);
            draw_rectangle(dx - 4.0, dy + 3.0, 8.0, 1.0, c);
            draw_rectangle(dx - 4.0, dy - 3.0, 1.0, 6.0, c);
            draw_rectangle(dx + 3.0, dy - 3.0, 1.0, 6.0, c);
        }
        draw_rectangle(dx - 1.0, dy - 1.0, 2.0, 2.0, YELLOW);
        // Clock and map square, right-aligned above the radar.
        let label = format!(
            "{clock}  {}",
            map_square_for(ship_px.0, ship_px.1, self.world_pixels)
        );
        let x = crate::view::ui_w() - 5.0 - label.len() as f32 * BitmapFont::W;
        font.draw(&label, x, top_left.1 - 16.0, TextColour::White);
    }
}

/// The 20 x 20 map squares on the big radar (owner, 2026-11-29): each
/// square's name ("N10") in its middle, in a thin font, barely visible;
/// the ship's own square faintly lit in neon green. (The crosses where
/// squares meet were taken out again: too busy.)
fn draw_sectors(font: &Font, x0: f32, y0: f32, dim: f32, here: String) {
    const SIZE: u16 = 13;
    const FAINT: Color = Color::new(90.0 / 255.0, 160.0 / 255.0, 90.0 / 255.0, 0.18);
    const LIT: Color = Color::new(80.0 / 255.0, 1.0, 80.0 / 255.0, 0.45);
    let cell = dim / 20.0;
    // Names only when they fit in a square with room to spare.
    if cell < 30.0 {
        return;
    }
    for j in 0..20 {
        for i in 0..20 {
            let name = format!("{}{}", (b'A' + i as u8) as char, j + 1);
            let d = measure_text(&name, Some(font), SIZE, 1.0);
            let x = (x0 + (i as f32 + 0.5) * cell - d.width / 2.0).round();
            let y = (y0 + (j as f32 + 0.5) * cell - d.height / 2.0 + d.offset_y).round();
            draw_text_ex(
                &name,
                x,
                y,
                TextParams {
                    font: Some(font),
                    font_size: SIZE,
                    color: if name == here { LIT } else { FAINT },
                    ..Default::default()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn you_blink_steps_down_and_repeats() {
        let at = |ms| super::you_blink_alpha(ms);
        assert_eq!(at(0), 1.0);
        assert_eq!(at(super::BLINK_STEP_MS), 0.5);
        assert_eq!(at(2 * super::BLINK_STEP_MS), 0.25);
        assert_eq!(at(3 * super::BLINK_STEP_MS), 0.0);
        assert_eq!(at(4 * super::BLINK_STEP_MS), 1.0, "the loop repeats");
        assert_eq!(
            at(super::BLINK_STEP_MS - 1),
            1.0,
            "a step holds until the next"
        );
    }

    use super::*;

    #[test]
    fn sizes_follow_reference_formulas() {
        // 1280 x 720 window, SVS MapZoomFactor 10.
        assert_eq!(small_dim(effective_width(1280, 720)), 212);
        assert_eq!(zoomed_dim(1280, 10), 1024);
        assert_eq!(full_dim(effective_width(1280, 720)), 575);
        // A very wide window is limited to 16:9 for radar sizes.
        assert_eq!(effective_width(3000, 720), 1279);
    }

    #[test]
    fn window_follows_ship_and_stops_at_edges() {
        // Middle of the map: centred.
        assert_eq!(window_origin(8192, 8192, 212, 1024), (512 - 106, 512 - 106));
        // Corners: clamped.
        assert_eq!(window_origin(0, 0, 212, 1024), (0, 0));
        assert_eq!(
            window_origin(16383, 16383, 212, 1024),
            (1024 - 212, 1024 - 212)
        );
    }

    #[test]
    fn map_squares() {
        assert_eq!(map_square(0, 0), "A1");
        assert_eq!(map_square(16383, 16383), "T20");
        assert_eq!(map_square(8192, 8192), "K11");
    }

    #[test]
    fn small_arena_radar_uses_local_coordinates_and_native_obstacles() {
        use sim::map::NativeCollision;
        let mut map = TileMap::empty();
        map.set_native_edge(512).unwrap();
        map.set(511, 0, 1);
        map.set_native_collision(256, 256, NativeCollision::SOLID)
            .unwrap();
        let image = map_image(&map, 512);
        assert_eq!(image.get(511, 0), [90, 90, 90, 255]);
        assert_eq!(image.get(256, 256), [90, 90, 90, 255]);
        assert_eq!(map_square_for(4096, 4096, 8192), "K11");
        assert_eq!(map_square_for(8191, 8191, 8192), "T20");
        assert_eq!(window_origin_for(4096, 4096, 212, 1024, 8192), (406, 406));
    }

    #[test]
    fn colours_and_map_image() {
        assert_eq!(tile_colour(0), None);
        assert_eq!(tile_colour(250), None);
        assert_eq!(tile_colour(171), Some([24, 82, 24, 255]));
        assert_eq!(tile_colour(165), Some([173, 173, 173, 255]));
        assert_eq!(tile_colour(1), Some([90, 90, 90, 255]));
        let mut map = TileMap::empty();
        map.set(1023, 0, 1);
        let small = map_image(&map, 512);
        assert_eq!(small.get(511, 0), [90, 90, 90, 255]);
        assert_eq!(small.get(0, 0), BACKGROUND);
        let big = map_image(&map, 2048);
        assert_eq!(
            (big.get(2047, 0), big.get(2046, 1)),
            ([90, 90, 90, 255], [90, 90, 90, 255])
        );
    }
}
