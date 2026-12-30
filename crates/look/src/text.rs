//! The original pixel font, and fitting text into windows.

use crate::art::{self, Rgba};
use macroquad::prelude::*;

/// DOS-style text caret, visible for half of each second of UI time.
pub fn cursor_on() -> bool {
    ((get_time() * 2.0) as u64).is_multiple_of(2)
}

/// Show the end of a text field and reserve one cell for its blinking caret.
pub fn input_tail(text: &str, room: usize, cursor: bool, blink: bool) -> String {
    let shown = room.saturating_sub(usize::from(cursor));
    let mut result: String = text
        .chars()
        .skip(text.chars().count().saturating_sub(shown))
        .collect();
    if cursor && blink && room > 0 {
        result.push('_');
    }
    result
}

/// Colours of the original `tallfont` (one band each).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextColour {
    White = 0,
    Green = 1,
    Blue = 2,
    /// The deep red band (headings in Settings).
    Crimson = 3,
    Yellow = 4,
    Red = 6,
    /// The pink band (headings in the F1 help pages).
    Pink = 7,
}

/// The original Continuum 8 x 12 pixel font (`tallfont.bm2`).
pub struct BitmapFont {
    texture: Texture2D,
}

impl BitmapFont {
    pub const W: f32 = 8.0;
    pub const H: f32 = 12.0;

    pub fn width(text: &str) -> f32 {
        text.chars().count() as f32 * Self::W
    }

    pub fn columns(width: f32) -> usize {
        (width / Self::W) as usize
    }

    pub fn new(image: &Rgba) -> Self {
        let texture = Texture2D::from_rgba8(image.width as u16, image.height as u16, &image.pixels);
        texture.set_filter(FilterMode::Nearest);
        Self { texture }
    }

    /// Draw `text` with its top-left corner at (x, y).
    pub fn draw(&self, text: &str, x: f32, y: f32, colour: TextColour) {
        self.draw_faded(text, x, y, colour, 1.0);
    }

    /// The same, see-through (`alpha` 0.0-1.0).
    pub fn draw_faded(&self, text: &str, x: f32, y: f32, colour: TextColour, alpha: f32) {
        let band = colour as u32 * 2;
        for (i, ch) in text.chars().enumerate() {
            let c = ch as u32;
            if !(33..128).contains(&c) {
                continue;
            }
            let n = c - 32;
            let (col, row) = (n % 48, band + n / 48);
            draw_texture_ex(
                &self.texture,
                (x + i as f32 * Self::W).round(),
                y.round(),
                Color::new(1.0, 1.0, 1.0, alpha),
                DrawTextureParams {
                    source: Some(Rect::new(
                        col as f32 * Self::W,
                        row as f32 * Self::H,
                        Self::W,
                        Self::H,
                    )),
                    ..Default::default()
                },
            );
        }
    }
}

/// The part of a single-row label that fits in the available pixels.
pub fn fit_text(text: &str, width: f32) -> &str {
    let end = text
        .char_indices()
        .nth(BitmapFont::columns(width))
        .map_or(text.len(), |(i, _)| i);
    &text[..end]
}

/// Wrap text at word boundaries, splitting long names and paths when needed.
pub fn wrap_text(text: &str, columns: usize) -> Vec<String> {
    let columns = columns.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut rest = paragraph.trim_end();
        while let Some((limit, next)) = rest.char_indices().nth(columns) {
            let end = if next.is_whitespace() {
                limit
            } else {
                rest[..limit]
                    .rfind(char::is_whitespace)
                    .filter(|&i| !rest[..i].trim().is_empty())
                    .unwrap_or(limit)
            };
            lines.push(rest[..end].trim_end().to_owned());
            rest = rest[end..].trim_start();
        }
        lines.push(rest.to_owned());
    }
    lines
}

/// Decode the built-in text font.
pub fn tallfont() -> Rgba {
    let mut img = art::decode(include_bytes!("../../../assets/graphics/tallfont.bm2"))
        .expect("built-in font");
    img.black_to_transparent();
    img
}
