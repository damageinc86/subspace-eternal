//! The display at the top right (owner, 2026-12-09): `disp.bm2` under the
//! energy number, with LED digits in its slots. Blue: our frequency (0001);
//! green, left pair: the flags we carry; green, right pair: the flags our
//! frequency carries; red: our bounty (0034).

use crate::art::{Art, Effect};
use crate::game::{led_digits, Game};
use macroquad::prelude::*;

/// One row of digits on the display: which LED colour, where its first
/// digit's top-left pixel is inside `disp.bm2`, how many digits, and
/// which of [`Game::display_numbers`] it shows. Digits are 7 pixels apart,
/// over the dark "8"s printed in the picture.
pub struct Slot {
    pub led: Effect,
    pub x: u32,
    pub y: u32,
    pub digits: u32,
    pub value: usize,
}

pub const SLOTS: [Slot; 4] = [
    Slot {
        led: Effect::LedBlue,
        x: 44,
        y: 28,
        digits: 4,
        value: 0,
    },
    Slot {
        led: Effect::LedGreen,
        x: 37,
        y: 40,
        digits: 2,
        value: 1,
    },
    Slot {
        led: Effect::LedGreen,
        x: 58,
        y: 40,
        digits: 2,
        value: 2,
    },
    Slot {
        led: Effect::LedRed,
        x: 44,
        y: 52,
        digits: 4,
        value: 3,
    },
];

/// Digit spacing on the display (each LED digit is 7 x 10).
pub const STEP: u32 = 7;

/// The display's top-left corner on the HUD: flush right, under the
/// energy number.
pub fn origin(art: &Art, ui_w: f32) -> (f32, f32) {
    let (dw, _) = art.effect(Effect::Disp).frame_size();
    let (_, eh) = art.effect(Effect::EnergyFont).frame_size();
    (ui_w - dw as f32, eh as f32)
}

pub fn draw(game: &Game, art: &Art, effects: &[Texture2D]) {
    let tex = |e: Effect| &effects[Effect::ALL.iter().position(|x| *x == e).unwrap()];
    let (ox, oy) = origin(art, crate::view::ui_w());
    let disp = art.effect(Effect::Disp);
    crate::draw_sub(tex(Effect::Disp), ox, oy, disp.frame_rect(0));
    let numbers = game.display_numbers();
    for s in &SLOTS {
        let sheet = art.effect(s.led);
        for (i, d) in led_digits(numbers[s.value], s.digits)
            .into_iter()
            .enumerate()
        {
            let x = ox + (s.x + i as u32 * STEP) as f32;
            crate::draw_sub(tex(s.led), x, oy + s.y as f32, sheet.frame_rect(d));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_lands_on_the_pictures_dark_eights() {
        // The picture leaves black holes where an "8"'s segments go; the
        // pixels of an LED "8" fall on them (a few holes in the original
        // art are painted over, so up to 4 misses per digit; one pixel
        // off misses far more).
        let art = Art::load_from(&[], &[]);
        let disp = &art.effect(Effect::Disp).image;
        let led = art.effect(Effect::LedRed);
        let (fx, fy, fw, fh) = led.frame_rect(8);
        for s in &SLOTS {
            for i in 0..s.digits {
                let misses = (0..fh)
                    .flat_map(|y| (0..fw).map(move |x| (x, y)))
                    .filter(|&(x, y)| led.image.get(fx + x, fy + y)[3] > 0)
                    .filter(|&(x, y)| disp.get(s.x + i * STEP + x, s.y + y)[3] > 0)
                    .count();
                assert!(
                    misses <= 4,
                    "slot at {},{} digit {i}: {misses} misses",
                    s.x,
                    s.y
                );
            }
        }
    }

    #[test]
    fn the_display_sits_under_the_energy_number_flush_right() {
        let art = Art::load_from(&[], &[]);
        assert_eq!(origin(&art, 1024.0), (1024.0 - 84.0, 24.0));
    }
}
