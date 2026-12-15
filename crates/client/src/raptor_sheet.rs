//! The Raptor Hangar gold character sheet (owner, 2026-12-15): Base Duel's
//! winner announcements are drawn letter by letter from
//! `assets/fonts/raptor_hangar_gold_large_sheet.png`.

use macroquad::prelude::*;

/// Height of one row of the sheet (pixels).
pub const ROW_H: u32 = 39;
/// Gap between letters (the sheet's own gap, pixels).
pub const GAP: u32 = 3;
/// Width of a space (pixels).
pub const SPACE: u32 = 15;
/// How many times the sheet's size the announcements are drawn: two
/// thirds, so each 3-pixel block of the sheet is exactly 2 screen pixels
/// (owner, 2026-12-15: centred, much smaller than the screen's width).
pub const SCALE: f32 = 2.0 / 3.0;

/// Where each character sits on the sheet: (character, left, width, row).
/// Row 0 holds `!` to `O`, row 1 `P` to `~`.
const GLYPHS: [(char, u32, u32, u32); 94] = [
    ('!', 12, 6, 0),
    ('"', 21, 15, 0),
    ('#', 39, 27, 0),
    ('$', 69, 18, 0),
    ('%', 90, 30, 0),
    ('&', 123, 27, 0),
    ('\'', 153, 6, 0),
    ('(', 162, 12, 0),
    (')', 177, 12, 0),
    ('*', 192, 24, 0),
    ('+', 219, 24, 0),
    (',', 246, 6, 0),
    ('-', 255, 18, 0),
    ('.', 276, 6, 0),
    ('/', 285, 24, 0),
    ('0', 312, 24, 0),
    ('1', 339, 12, 0),
    ('2', 354, 24, 0),
    ('3', 381, 24, 0),
    ('4', 408, 24, 0),
    ('5', 435, 24, 0),
    ('6', 462, 27, 0),
    ('7', 492, 27, 0),
    ('8', 522, 27, 0),
    ('9', 552, 27, 0),
    (':', 582, 6, 0),
    (';', 591, 6, 0),
    ('<', 600, 21, 0),
    ('=', 624, 21, 0),
    ('>', 648, 21, 0),
    ('?', 672, 24, 0),
    ('@', 699, 27, 0),
    ('A', 729, 24, 0),
    ('B', 756, 27, 0),
    ('C', 786, 27, 0),
    ('D', 816, 27, 0),
    ('E', 846, 21, 0),
    ('F', 870, 21, 0),
    ('G', 894, 24, 0),
    ('H', 921, 24, 0),
    ('I', 948, 6, 0),
    ('J', 957, 21, 0),
    ('K', 981, 24, 0),
    ('L', 1008, 21, 0),
    ('M', 1032, 33, 0),
    ('N', 1068, 24, 0),
    ('O', 1095, 30, 0),
    ('P', 0, 27, 1),
    ('Q', 30, 33, 1),
    ('R', 66, 27, 1),
    ('S', 96, 27, 1),
    ('T', 126, 24, 1),
    ('U', 153, 27, 1),
    ('V', 183, 33, 1),
    ('W', 219, 45, 1),
    ('X', 267, 33, 1),
    ('Y', 303, 30, 1),
    ('Z', 336, 27, 1),
    ('[', 366, 12, 1),
    ('\\', 381, 30, 1),
    (']', 414, 12, 1),
    ('^', 429, 18, 1),
    ('_', 450, 30, 1),
    ('`', 483, 9, 1),
    ('a', 495, 21, 1),
    ('b', 519, 24, 1),
    ('c', 546, 21, 1),
    ('d', 570, 24, 1),
    ('e', 597, 24, 1),
    ('f', 624, 18, 1),
    ('g', 645, 27, 1),
    ('h', 675, 24, 1),
    ('i', 702, 6, 1),
    ('j', 711, 18, 1),
    ('k', 732, 21, 1),
    ('l', 756, 6, 1),
    ('m', 765, 42, 1),
    ('n', 810, 24, 1),
    ('o', 837, 27, 1),
    ('p', 867, 24, 1),
    ('q', 894, 24, 1),
    ('r', 921, 21, 1),
    ('s', 945, 21, 1),
    ('t', 969, 18, 1),
    ('u', 990, 24, 1),
    ('v', 1017, 27, 1),
    ('w', 1047, 42, 1),
    ('x', 1092, 33, 1),
    ('y', 1128, 24, 1),
    ('z', 1155, 21, 1),
    ('{', 1179, 15, 1),
    ('|', 1197, 6, 1),
    ('}', 1206, 15, 1),
    ('~', 1224, 30, 1),
];

/// Top of the announcement, given the bottom of the countdown digits: 24
/// pixels under it (owner, 2026-12-15).
pub fn announcement_top(countdown_bottom: f32) -> f32 {
    countdown_bottom + 24.0
}

/// The sheet position of `c`: (left, width, row).
pub fn glyph(c: char) -> Option<(u32, u32, u32)> {
    GLYPHS
        .iter()
        .find(|g| g.0 == c)
        .map(|&(_, x, w, row)| (x, w, row))
}

/// Width of `text` in sheet pixels (letters, spaces and gaps).
pub fn text_width(text: &str) -> u32 {
    let widths: Vec<u32> = text
        .chars()
        .filter_map(|c| {
            if c == ' ' {
                Some(SPACE)
            } else {
                glyph(c).map(|g| g.1)
            }
        })
        .collect();
    let gaps = widths.len().saturating_sub(1) as u32 * GAP;
    widths.iter().sum::<u32>() + gaps
}

/// The sheet as a texture (pure black see-through).
pub struct RaptorSheet {
    texture: Texture2D,
}

impl RaptorSheet {
    pub fn load() -> RaptorSheet {
        let mut img = crate::art::decode(include_bytes!(
            "../../../assets/fonts/raptor_hangar_gold_large_sheet.png"
        ))
        .expect("built-in sheet is valid");
        img.black_to_transparent();
        let texture = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
        texture.set_filter(FilterMode::Nearest);
        RaptorSheet { texture }
    }

    /// Draw `text` centred on `centre_x`, its top at `top`, `scale` times
    /// the sheet's size. Characters the sheet lacks are left out.
    pub fn draw(&self, text: &str, centre_x: f32, top: f32, scale: f32) {
        let mut x = (centre_x - text_width(text) as f32 * scale / 2.0).round();
        for c in text.chars() {
            if c == ' ' {
                x += (SPACE + GAP) as f32 * scale;
                continue;
            }
            let Some((left, w, row)) = glyph(c) else {
                continue;
            };
            draw_texture_ex(
                &self.texture,
                x,
                top,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(
                        left as f32,
                        (row * ROW_H) as f32,
                        w as f32,
                        ROW_H as f32,
                    )),
                    dest_size: Some(vec2(w as f32 * scale, ROW_H as f32 * scale)),
                    ..Default::default()
                },
            );
            x += (w + GAP) as f32 * scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_printable_character_is_on_the_sheet_in_order() {
        let mut last = None;
        for c in '!'..='~' {
            let (x, w, row) = glyph(c).unwrap_or_else(|| panic!("{c:?} missing"));
            assert!(w > 0 && x + w <= 1257, "{c:?}");
            assert_eq!(row, if c < 'P' { 0 } else { 1 }, "{c:?}");
            if let Some((lx, lrow)) = last {
                if lrow == row {
                    assert!(x > lx, "{c:?} out of order");
                }
            }
            last = Some((x, row));
        }
        assert_eq!(glyph(' '), None);
        assert_eq!(glyph('é'), None);
    }

    #[test]
    fn letters_sit_where_the_sheet_draws_them() {
        assert_eq!(glyph('!'), Some((12, 6, 0)));
        assert_eq!(glyph('M'), Some((1032, 33, 0)));
        assert_eq!(glyph('P'), Some((0, 27, 1)));
        assert_eq!(glyph('~'), Some((1224, 30, 1)));
    }

    #[test]
    fn sheet_blocks_stay_whole_pixels() {
        // The sheet is drawn in 3-pixel blocks; each must land on whole
        // screen pixels so the letters stay crisp.
        assert_eq!(3.0 * SCALE, (3.0 * SCALE).round());
        const { assert!(SCALE < 1.0, "smaller than the sheet (owner, 2026-12-15)") };
    }

    #[test]
    fn announcement_fits_well_inside_the_screen() {
        let w = text_width("Frequency 0 Wins the Match!") as f32 * SCALE;
        assert!(w < 1024.0 / 2.0, "{w}");
    }

    #[test]
    fn announcement_sits_24_pixels_under_the_countdown() {
        assert_eq!(announcement_top(300.0), 324.0);
    }

    #[test]
    fn width_counts_letters_spaces_and_gaps() {
        assert_eq!(text_width(""), 0);
        assert_eq!(text_width("!"), 6);
        assert_eq!(text_width("!!"), 6 + GAP + 6);
        assert_eq!(text_width("! !"), 6 + GAP + SPACE + GAP + 6);
        // A character the sheet lacks takes no room.
        assert_eq!(text_width("!é!"), 6 + GAP + 6);
    }
}
