//! The game's look, shared by its programs (owner, 2026-12-25: Zone Host and
//! Directory Database Host look like the game): the original's pictures and pixel
//! font, the windows' frame, lists, the starfield, and drawing at any
//! window size.

pub mod art;
pub mod panel;
pub mod repeat;
pub mod stars;
pub mod text;
pub mod view;
pub mod widgets;
pub mod window;

use macroquad::prelude::Color;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}
