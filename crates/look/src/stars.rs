//! The parallax starfield behind the game and the hangar: two layers of
//! dim stars that move at a half and a quarter of the view's speed.

use macroquad::prelude::*;

/// Draw the stars for a view centred on `cam` (pixels) of `size` pixels,
/// in the current camera's coordinates (0,0 = top-left of the view).
pub fn draw(cam: (f32, f32), size: (f32, f32)) {
    let (sw, sh) = size;
    for (parallax, cell, bright) in [(0.5f32, 64.0f32, 0.55f32), (0.25, 96.0, 0.35)] {
        let (ox, oy) = (cam.0 * parallax, cam.1 * parallax);
        let x0 = ((ox - sw / 2.0) / cell).floor() as i64;
        let y0 = ((oy - sh / 2.0) / cell).floor() as i64;
        for cy in y0..=y0 + (sh / cell) as i64 + 1 {
            for cx in x0..=x0 + (sw / cell) as i64 + 1 {
                let h = (cx.wrapping_mul(73_856_093) ^ cy.wrapping_mul(19_349_663)) as u64;
                let h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let sx = cx as f32 * cell + (h % 64) as f32 * cell / 64.0 - ox + sw / 2.0;
                let sy = cy as f32 * cell + ((h >> 8) % 64) as f32 * cell / 64.0 - oy + sh / 2.0;
                let b = bright * (0.6 + ((h >> 16) % 40) as f32 / 100.0);
                draw_rectangle(sx.round(), sy.round(), 1.0, 1.0, Color::new(b, b, b, 1.0));
            }
        }
    }
}
