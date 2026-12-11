//! Local shipset picker; source sheets are never modified.
use crate::art::{self, Art, Rgba, Source};
use crate::ui::{tube_frame, BitmapFont, TextColour};
use crate::view;
use macroquad::prelude::*;
use std::path::{Path, PathBuf};

const W: f32 = 510.0;
const H: f32 = 300.0;
const ROWS: usize = 15;

fn folder() -> PathBuf {
    crate::options::file_path().with_file_name("shipsets")
}

fn selection_file() -> PathBuf {
    crate::options::file_path().with_file_name("selected-shipset.txt")
}

fn folders(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<_> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && sheet_path(p).is_some())
        .collect();
    dirs.sort();
    dirs
}

fn sheet_path(dir: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.eq_ignore_ascii_case("ships.bm2")
                        || n.eq_ignore_ascii_case("ships.bmp")
                        || n.eq_ignore_ascii_case("sniper.bmp")
                })
        })
        .collect();
    candidates.sort_by_key(|p| {
        (
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bmp")),
            p.clone(),
        )
    });
    candidates.into_iter().next()
}

fn ship_count(w: u32, h: u32) -> Option<u32> {
    if w == 0 || !w.is_multiple_of(10) || w > 4096 {
        return None;
    }
    let frame = w / 10;
    match h {
        h if h == frame * 16 => Some(4),
        h if h == frame * 20 => Some(5),
        h if h == frame * 32 => Some(8),
        h if h == frame * 36 => Some(9),
        _ => None,
    }
}

struct Sheet {
    image: Rgba,
    count: u32,
    path: PathBuf,
}

impl Sheet {
    fn load(dir: &Path) -> Option<Self> {
        let path = sheet_path(dir)?;
        let mut image = art::decode_file(&path)?;
        let count = ship_count(image.width, image.height)?;
        image.black_to_transparent();
        Some(Self { image, count, path })
    }

    fn apply(self, art: &mut Art, fallback: &Rgba) {
        let frame = self.image.width / 10;
        let width = self.image.width;
        let split = (width * frame * 32 * 4) as usize;
        let mut pixels = self.image.pixels;
        if self.count < 8 {
            // Keep the normal eight-slot renderer layout. Preserve the other
            // slots from the current artwork, resampling only those slots.
            let rows = self.count * 4;
            let mut tail = Rgba::new(width, frame * (32 - rows));
            for y in 0..tail.height {
                for x in 0..width {
                    tail.put(
                        x,
                        y,
                        art.ships.get(
                            x * art.ships.width / width,
                            (rows * art.ships.height / 32) + y * art.ships.height / (frame * 32),
                        ),
                    );
                }
            }
            pixels.extend(tail.pixels);
        }
        art.nightwasp = if self.count == 9 {
            Rgba {
                width,
                height: frame * 4,
                pixels: pixels.split_off(split),
            }
        } else {
            // Legacy sets leave the ninth ship at its original appearance.
            // Resize the fallback sheet to match the shared frame size.
            let mut image = Rgba::new(width, frame * 4);
            for y in 0..image.height {
                for x in 0..width {
                    image.put(
                        x,
                        y,
                        fallback.get(
                            x * fallback.width / width,
                            y * fallback.height / image.height,
                        ),
                    );
                }
            }
            image
        };
        art.ships = Rgba {
            width,
            height: frame * 32,
            pixels,
        };
        art.ships_source = Source::File(self.path);
    }
}

#[derive(Default)]
pub struct Picker {
    pub open: bool,
    dirs: Vec<PathBuf>,
    selected: usize,
    scroll: usize,
    preview: Option<(Texture2D, u32, u32)>,
    status: String,
    hovered: Option<u32>,
    hover_since: f64,
}

impl Picker {
    /// Arena-local Sniper sheet. Does not modify the global selection file.
    pub fn apply_sniper(art: &mut Art, fallback: &Rgba) -> bool {
        let sheet = folders(&folder())
            .into_iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("Sniper"))
            })
            .and_then(|p| Sheet::load(&p))
            .filter(|s| s.count == 4 || s.count == 5);
        if let Some(sheet) = sheet {
            sheet.apply(art, fallback);
            true
        } else {
            false
        }
    }

    pub fn restore(art: &mut Art, fallback: &Rgba) {
        if let Ok(name) = std::fs::read_to_string(selection_file()) {
            if let Some(dir) = folders(&folder())
                .into_iter()
                .find(|p| p.file_name().is_some_and(|n| n == name.as_str()))
            {
                if let Some(sheet) = Sheet::load(&dir) {
                    sheet.apply(art, fallback);
                }
            }
        }
    }

    pub fn request(&mut self) {
        let _ = std::fs::create_dir_all(folder());
        self.dirs = folders(&folder());
        self.selected = std::fs::read_to_string(selection_file())
            .ok()
            .and_then(|name| {
                self.dirs
                    .iter()
                    .position(|p| p.file_name().is_some_and(|n| n == name.as_str()))
            })
            .unwrap_or(0);
        self.scroll = self.selected.saturating_sub(ROWS - 1);
        self.refresh();
        self.open = true;
    }

    fn refresh(&mut self) {
        self.preview = self
            .dirs
            .get(self.selected)
            .and_then(|p| Sheet::load(p))
            .map(|s| (crate::texture(&s.image), s.image.width / 10, s.count));
        self.status = if self.dirs.is_empty() {
            "Add folders containing ships.bmp or ships.bm2.".into()
        } else if self.preview.is_none() {
            "Invalid sheet: expected 10 columns, 16/20/32/36 rows.".into()
        } else {
            "Hover a ship to rotate. Select Set to apply.".into()
        };
        self.hovered = None;
    }

    fn select(&mut self, index: usize) {
        self.selected = index.min(self.dirs.len().saturating_sub(1));
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + ROWS {
            self.scroll = self.selected + 1 - ROWS;
        }
        self.refresh();
    }

    fn set(&mut self, art: &mut Art, fallback: &Rgba) -> bool {
        let Some(dir) = self.dirs.get(self.selected) else {
            return false;
        };
        let Some(sheet) = Sheet::load(dir) else {
            self.status = "Could not load shipset.".into();
            return false;
        };
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if let Err(e) = std::fs::write(selection_file(), name) {
            self.status = format!("Could not save: {e}");
            return false;
        }
        sheet.apply(art, fallback);
        self.close();
        true
    }

    pub fn close(&mut self) {
        self.open = false;
        self.preview = None;
    }

    fn origin() -> (f32, f32) {
        ((view::ui_w() - W) / 2.0, (view::ui_h() - H) / 2.0)
    }

    fn cell(i: u32) -> (f32, f32) {
        (240.0 + (i % 3) as f32 * 87.0, 42.0 + (i / 3) as f32 * 72.0)
    }

    pub fn update(&mut self, art: &mut Art, fallback: &Rgba) -> bool {
        while get_char_pressed().is_some() {}
        if is_key_pressed(KeyCode::Escape) {
            self.close();
            return false;
        }
        if is_key_pressed(KeyCode::Up) || mouse_wheel().1 > 0.0 {
            self.select(self.selected.saturating_sub(1));
        }
        if is_key_pressed(KeyCode::Down) || mouse_wheel().1 < 0.0 {
            self.select(self.selected + 1);
        }
        let (ox, oy) = Self::origin();
        let (mx, my) = view::ui_mouse();
        let (x, y) = (mx - ox, my - oy);
        let hovered = self.preview.as_ref().and_then(|(_, _, count)| {
            (0..*count).find(|&i| {
                let (cx, cy) = Self::cell(i);
                (cx..cx + 84.0).contains(&x) && (cy..cy + 62.0).contains(&y)
            })
        });
        if self.hovered != hovered {
            self.hovered = hovered;
            self.hover_since = get_time();
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            return self.set(art, fallback);
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            if (8.0..228.0).contains(&x) && (42.0..252.0).contains(&y) {
                let index = self.scroll + ((y - 42.0) / 14.0) as usize;
                if index < self.dirs.len() {
                    self.select(index);
                }
            } else if (274.0..296.0).contains(&y) {
                if (340.0..407.0).contains(&x) {
                    return self.set(art, fallback);
                }
                if (412.0..502.0).contains(&x) {
                    self.close();
                }
            }
        }
        false
    }

    pub fn draw(&self, font: &BitmapFont) {
        if !self.open {
            return;
        }
        let (ox, oy) = Self::origin();
        let text = |s: &str, x: f32, y: f32, c: TextColour| font.draw(s, ox + x, oy + y, c);
        tube_frame(Rect::new(ox, oy, W, H), Color::from_rgba(10, 25, 10, 255));
        text("-= Shipset Selector =-", 167.0, 7.0, TextColour::Green);
        text("Shipsets", 10.0, 28.0, TextColour::Crimson);
        text("Ship Preview", 240.0, 28.0, TextColour::Crimson);
        draw_rectangle(ox + 232.0, oy + 25.0, 1.0, 228.0, GRAY);
        for (row, (i, path)) in self
            .dirs
            .iter()
            .enumerate()
            .skip(self.scroll)
            .take(ROWS)
            .enumerate()
        {
            let y = 42.0 + row as f32 * 14.0;
            if i == self.selected {
                draw_rectangle(
                    ox + 8.0,
                    oy + y - 1.0,
                    220.0,
                    14.0,
                    Color::from_rgba(24, 57, 16, 255),
                );
            }
            let name: String = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .chars()
                .take(27)
                .collect();
            text(
                &name,
                10.0,
                y,
                if i == self.selected {
                    TextColour::Yellow
                } else {
                    TextColour::Green
                },
            );
        }
        if let Some((tex, frame, count)) = &self.preview {
            let names = [
                "Warbird",
                "Javelin",
                "Spider",
                "Leviathan",
                "Terrier",
                "Weasel",
                "Lancaster",
                "Shark",
                "Nightwasp",
            ];
            for i in 0..*count {
                let (cx, cy) = Self::cell(i);
                let dir = if self.hovered == Some(i) {
                    ((get_time() - self.hover_since) * 24.0) as u32 % art::DIRECTIONS
                } else {
                    0
                };
                let (x, y, w, h) = art::ship_rect(*frame, i, dir);
                let size = (*frame as f32).min(48.0);
                draw_texture_ex(
                    tex,
                    ox + cx + (84.0 - size) / 2.0,
                    oy + cy + (48.0 - size) / 2.0,
                    WHITE,
                    DrawTextureParams {
                        source: Some(Rect::new(x as f32, y as f32, w as f32, h as f32)),
                        dest_size: Some(vec2(size, size)),
                        ..Default::default()
                    },
                );
                let name = if *count == 5 && i == 4 {
                    "Ship 5"
                } else {
                    names[i as usize]
                };
                text(
                    name,
                    cx + (84.0 - name.len() as f32 * 8.0) / 2.0,
                    cy + 49.0,
                    TextColour::Green,
                );
            }
        }
        let status: String = self.status.chars().take(61).collect();
        text(&status, 10.0, 260.0, TextColour::White);
        text("[Set]", 350.0, 281.0, TextColour::Yellow);
        text("[Cancel]", 420.0, 281.0, TextColour::Yellow);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_strip_sheet_keeps_every_original_pixel() {
        let mut art = Art::load_from(&[], &[]);
        let fallback = art.nightwasp.clone();
        let mut image = Rgba::new(320, 640);
        for i in 0..5 {
            image.put(0, i * 128, [i as u8 + 1, 20, 30, 255]);
        }
        let original = image.pixels.clone();
        Sheet {
            image,
            count: 5,
            path: PathBuf::from("sniper.bmp"),
        }
        .apply(&mut art, &fallback);
        assert_eq!((art.ships.width, art.ships.height), (320, 1024));
        assert_eq!(&art.ships.pixels[..original.len()], original.as_slice());
        assert_eq!((art.nightwasp.width, art.nightwasp.height), (320, 128));
    }

    #[test]
    fn legacy_and_extended_sheet_geometry() {
        assert_eq!(ship_count(320, 512), Some(4));
        assert_eq!(ship_count(320, 640), Some(5));
        assert_eq!(ship_count(360, 1152), Some(8));
        assert_eq!(ship_count(360, 1296), Some(9));
        assert_eq!(ship_count(400, 1280), Some(8));
        assert_eq!(ship_count(361, 1152), None);
        assert_eq!(ship_count(360, 1200), None);
        assert_eq!(ship_count(0, 0), None);
    }
}
