//! Original bitmap typography for Map Engineering. Artwork is optional;
//! missing or unsupported glyphs fall back to the existing interface font.
use macroquad::prelude::*;
use std::path::PathBuf;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/editor_fonts.rs"));
}

// Prefer local overrides during visual tuning, then the build-time art.
// Validate decoded dimensions before accepting any candidate.
pub fn load_sheet(stem: &str, dimensions: (u32, u32)) -> Option<image::RgbaImage> {
    let decode = |bytes: &[u8]| {
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        (image.dimensions() == dimensions).then_some(image)
    };
    let external = roots().iter().find_map(|root| {
        ["png", "bmp"]
            .into_iter()
            .find_map(|ext| {
                let bytes = std::fs::read(root.join(format!("{stem}.{ext}"))).ok()?;
                decode(&bytes)
            })
            .or_else(|| {
                let bytes = std::fs::read(root.join(original_sheet_name(stem)?)).ok()?;
                decode(&bytes)
            })
    });
    external.or_else(|| {
        let filename = format!("{stem}.png");
        embedded::FILES
            .iter()
            .find(|(name, _)| *name == filename.as_str())
            .and_then(|(_, bytes)| decode(bytes))
    })
}

#[derive(Clone, Copy)]
pub enum HeadingTone {
    Silver,
    Green,
    Gold,
    Violet,
    Orange,
    Red,
}

impl HeadingTone {
    const ALL: [Self; 6] = [
        Self::Silver,
        Self::Green,
        Self::Gold,
        Self::Violet,
        Self::Orange,
        Self::Red,
    ];

    fn stem(self) -> &'static str {
        match self {
            Self::Silver => "raptor_hangar_silver",
            Self::Green => "raptor_hangar_green",
            Self::Gold => "raptor_hangar_gold",
            Self::Violet => "raptor_hangar_violet",
            Self::Orange => "raptor_hangar_orange",
            Self::Red => "raptor_hangar_red",
        }
    }
}

// Bounds in the supplied 1257 x 78 sheet, with a three-pixel gap between
// most glyphs. Some letters have internal gaps; keep those within the glyph.
const UPPER: [(u16, u16); 26] = [
    (729, 753),
    (756, 783),
    (786, 813),
    (816, 843),
    (846, 867),
    (870, 891),
    (894, 918),
    (921, 945),
    (948, 954),
    (957, 978),
    (981, 1005),
    (1008, 1029),
    (1032, 1056),
    (1059, 1092),
    (1095, 1125),
    (0, 27),
    (30, 63),
    (66, 93),
    (96, 123),
    (126, 150),
    (153, 180),
    (183, 216),
    (219, 264),
    (267, 300),
    (303, 333),
    (336, 363),
];

fn heading_glyph(c: char) -> Option<Rect> {
    let c = c.to_ascii_uppercase();
    if c.is_ascii_uppercase() {
        let i = (c as u8 - b'A') as usize;
        let (left, right) = UPPER[i];
        return Some(Rect::new(
            f32::from(left),
            if i < 15 { 0.0 } else { 39.0 },
            f32::from(right - left),
            39.0,
        ));
    }
    let (left, right): (u16, u16) = match c {
        '/' => (285, 309),
        '-' => (255, 273),
        _ => return None,
    };
    Some(Rect::new(
        f32::from(left),
        0.0,
        f32::from(right - left),
        39.0,
    ))
}

fn heading_width(text: &str) -> Option<f32> {
    text.chars().try_fold(0.0, |sum, c| {
        if c == ' ' {
            Some(sum + 15.0)
        } else {
            Some(sum + heading_glyph(c)?.w + 3.0)
        }
    })
}

// Original filenames also work at runtime in a private local art checkout.
fn original_sheet_name(stem: &str) -> Option<&'static str> {
    match stem {
        "raptor_hangar_silver" => Some("Raptor_Hangar_Silver_Large.png"),
        "raptor_hangar_green" => Some("Raptor_Hangar_Neon_Green_Large.png"),
        "raptor_hangar_gold" => Some("Raptor_Hangar_Gold_Large_Sheet.png"),
        "raptor_hangar_violet" => Some("Raptor_Hangar_Violet_Large.png"),
        "raptor_hangar_orange" => Some("Raptor_Hangar_Original_Orange_Large.png"),
        "raptor_hangar_red" => Some("Raptor_Hangar_Red_Large.png"),
        _ => None,
    }
}

fn roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(root) = std::env::var_os("SUBSPACE_EDITOR_FONT_DIR") {
        roots.push(PathBuf::from(root));
    }
    roots.push(PathBuf::from("assets/fonts"));
    roots.push(PathBuf::from("art/fonts"));
    roots.push(PathBuf::from("art"));
    if let Ok(exe) = std::env::current_exe() {
        for parent in exe.ancestors().skip(1).take(5) {
            roots.push(parent.join("assets/fonts"));
            roots.push(parent.join("art/fonts"));
            roots.push(parent.join("art"));
        }
    }
    roots
}

// The uploaded Raptor PNGs originated as WebP sheets. Their black backing
// includes near-black compression noise. Remove only that low-intensity
// range, leaving the original visible RGB shading and existing alpha intact.
fn clear_heading_background(image: &mut image::RgbaImage) {
    for pixel in image.pixels_mut() {
        if pixel.0[..3].iter().all(|&channel| channel <= 12) {
            pixel.0[3] = 0;
        }
    }
}

pub struct Headings {
    sheets: [Option<Texture2D>; 6],
}

impl Headings {
    pub fn load() -> Self {
        let sheets = HeadingTone::ALL.map(|tone| {
            let mut image = load_sheet(tone.stem(), (1257, 78))?;
            clear_heading_background(&mut image);
            let texture = Texture2D::from_rgba8(1257, 78, image.as_raw());
            texture.set_filter(FilterMode::Nearest);
            Some(texture)
        });
        Self { sheets }
    }

    pub fn loaded_count(&self) -> usize {
        self.sheets.iter().flatten().count()
    }

    /// The sheets were enlarged by 3x. Use whole native-pixel scales only.
    /// The caller supplies a bounded rectangle so headings cannot overlap controls.
    pub fn draw(&self, text: &str, rect: Rect, tone: HeadingTone) -> bool {
        let Some(texture) = self.sheets[tone as usize]
            .as_ref()
            .or(self.sheets[HeadingTone::Silver as usize].as_ref())
        else {
            return false;
        };
        let Some(width) = heading_width(text) else {
            return false;
        };
        if width <= 0.0 {
            return false;
        }
        let native_scale = (rect.w * 3.0 / width).min(rect.h / 13.0).floor();
        if native_scale < 1.0 {
            return false;
        }
        let scale = native_scale.min(3.0) / 3.0;
        let mut x = rect.x.round();
        let y = (rect.y + (rect.h - 39.0 * scale) * 0.5).round();
        for c in text.chars() {
            if c == ' ' {
                x += 15.0 * scale;
            } else if let Some(source) = heading_glyph(c) {
                draw_texture_ex(
                    texture,
                    x.round(),
                    y,
                    WHITE,
                    DrawTextureParams {
                        source: Some(source),
                        dest_size: Some(vec2(source.w * scale, source.h * scale)),
                        ..Default::default()
                    },
                );
                x += (source.w + 3.0) * scale;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_font_artwork_decodes_with_expected_dimensions() {
        let mut expected = vec![
            ("shrtfont".to_owned(), (384, 128)),
            ("hugefont".to_owned(), (768, 384)),
        ];
        expected.extend(
            HeadingTone::ALL
                .iter()
                .map(|tone| (tone.stem().to_owned(), (1257, 78))),
        );
        let required = std::env::var("REQUIRE_EDITOR_BITMAP_FONTS").as_deref() == Ok("true");
        for (stem, dimensions) in expected {
            let filename = format!("{stem}.png");
            let bytes = embedded::FILES.iter().find(|(name, _)| *name == filename);
            let Some((_, bytes)) = bytes else {
                assert!(!required, "Missing embedded editor font: {filename}");
                continue;
            };
            let image = image::load_from_memory(bytes)
                .unwrap_or_else(|error| panic!("{filename}: {error}"))
                .to_rgba8();
            assert_eq!(image.dimensions(), dimensions, "{filename}");
            assert!(
                image.pixels().any(|pixel| pixel.0[..3] != [0, 0, 0]),
                "{filename} contains no visible ink"
            );
        }
    }

    #[test]
    fn heading_background_removal_preserves_visible_shading() {
        let mut image = image::RgbaImage::from_raw(
            4,
            1,
            vec![0, 0, 0, 255, 5, 12, 4, 255, 13, 6, 3, 255, 90, 70, 20, 128],
        )
        .unwrap();
        clear_heading_background(&mut image);
        assert_eq!(image.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(image.get_pixel(1, 0).0, [5, 12, 4, 0]);
        assert_eq!(image.get_pixel(2, 0).0, [13, 6, 3, 255]);
        assert_eq!(image.get_pixel(3, 0).0, [90, 70, 20, 128]);
    }

    #[test]
    fn uppercase_bounds_are_variable_and_stay_in_the_sheet() {
        for c in 'A'..='Z' {
            let r = heading_glyph(c).unwrap();
            assert!(r.x >= 0.0 && r.x + r.w <= 1257.0);
            assert!(r.y >= 0.0 && r.y + r.h <= 78.0);
        }
        assert!(heading_width("WWW").unwrap() > heading_width("III").unwrap());
        assert_eq!(heading_width("MAP"), heading_width("map"));
        assert!(heading_width("MAP 123").is_none());
    }
}
