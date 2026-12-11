//! The Trench Wars counter timer digits (owner, 2026-12-10): Base Duel draws
//! its countdowns and round clock with them, tinted yellow.

use macroquad::prelude::*;

/// Distance between characters, as the Trench Wars pack places them.
pub const ADVANCE: f32 = 28.0;
/// The tint (yellow).
pub const YELLOW: Color = Color::new(1.0, 0.85, 0.2, 1.0);

/// A countdown as two digits ("10", "05"), at most "99".
pub fn countdown_text(n: u32) -> String {
    format!("{:02}", n.min(99))
}

/// The picture for a character.
fn picture(c: char) -> Option<&'static str> {
    const DIGITS: [&str; 10] = [
        "0w.png", "1w.png", "2w.png", "3w.png", "4w.png", "5w.png", "6w.png", "7w.png", "8w.png",
        "9w.png",
    ];
    match c {
        '0'..='9' => Some(DIGITS[c as usize - '0' as usize]),
        ':' => Some("colonw.png"),
        _ => None,
    }
}

/// The digit pictures, loaded once (pure black see-through).
pub struct CounterDigits {
    textures: Vec<(&'static str, Texture2D)>,
}

impl CounterDigits {
    pub fn load() -> CounterDigits {
        macro_rules! files {
            ($($f:literal),*) => {
                [$(($f, &include_bytes!(concat!("../../../assets/packs/trench/", $f))[..])),*]
            };
        }
        let files = files!(
            "0w.png",
            "1w.png",
            "2w.png",
            "3w.png",
            "4w.png",
            "5w.png",
            "6w.png",
            "7w.png",
            "8w.png",
            "9w.png",
            "colonw.png"
        );
        let textures = files
            .iter()
            .filter_map(|(name, bytes)| {
                let mut img = crate::art::decode(bytes)?;
                img.black_to_transparent();
                let t = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
                t.set_filter(FilterMode::Nearest);
                Some((*name, t))
            })
            .collect();
        CounterDigits { textures }
    }

    /// Draw `text` centred on `centre_x`, its top at `top`, `scale` times
    /// the pictures' size, in yellow.
    pub fn draw(&self, text: &str, centre_x: f32, top: f32, scale: f32) {
        let n = text.chars().count() as f32;
        let mut x = (centre_x - n * ADVANCE * scale / 2.0).round();
        for c in text.chars() {
            if let Some(t) = picture(c).and_then(|p| self.textures.iter().find(|(n, _)| *n == p)) {
                let t = &t.1;
                draw_texture_ex(
                    t,
                    x,
                    top,
                    YELLOW,
                    DrawTextureParams {
                        dest_size: Some(vec2(t.width() * scale, t.height() * scale)),
                        ..Default::default()
                    },
                );
            }
            x += ADVANCE * scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdowns_are_two_digits() {
        assert_eq!(countdown_text(10), "10");
        assert_eq!(countdown_text(5), "05");
        assert_eq!(countdown_text(150), "99");
    }

    #[test]
    fn characters_have_pictures() {
        assert_eq!(picture('3'), Some("3w.png"));
        assert_eq!(picture(':'), Some("colonw.png"));
        assert_eq!(picture('x'), None);
    }
}
