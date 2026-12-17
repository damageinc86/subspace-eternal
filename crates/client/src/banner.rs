//! Local banner picker. Source files are never modified.
use crate::ui::{tube_frame, BitmapFont, TextColour};
use crate::view;
use macroquad::prelude::*;
use std::path::{Path, PathBuf};

const WIDTH: u32 = 12;
const HEIGHT: u32 = 8;
const ROWS: usize = 12;
const W: f32 = 440.0;
const H: f32 = 270.0;
const RESTRICTED: &str = "You must be in spectator mode to set a banner";

fn folder() -> PathBuf {
    crate::options::file_path().with_file_name("banners")
}

fn valid_image(path: &Path) -> Option<Vec<u8>> {
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    if reader.into_dimensions().ok()? != (WIDTH, HEIGHT) {
        return None;
    }
    let image = image::open(path).ok()?.to_rgba8();
    Some(image.into_raw())
}

#[derive(Default)]
pub struct Picker {
    pub open: bool,
    files: Vec<PathBuf>,
    selected: usize,
    scroll: usize,
    preview: Option<Texture2D>,
    pub active: Option<Texture2D>,
    status: String,
}

fn texture(pixels: &[u8]) -> Texture2D {
    let tex = Texture2D::from_rgba8(WIDTH as u16, HEIGHT as u16, pixels);
    tex.set_filter(FilterMode::Nearest);
    tex
}

impl Picker {
    pub fn load() -> Self {
        let path = crate::options::file_path().with_file_name("selected-banner.rgba");
        let active = std::fs::read(path)
            .ok()
            .filter(|p| p.len() == (WIDTH * HEIGHT * 4) as usize)
            .map(|p| texture(&p));
        Self {
            active,
            ..Default::default()
        }
    }

    pub fn request(&mut self, allowed: bool) -> Result<(), &'static str> {
        if !allowed {
            return Err(RESTRICTED);
        }
        let dir = folder();
        let _ = std::fs::create_dir_all(&dir);
        self.files = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("bmp") || e.eq_ignore_ascii_case("png"))
                    && valid_image(p).is_some()
            })
            .collect();
        self.files.sort();
        self.selected = 0;
        self.scroll = 0;
        self.status = if self.files.is_empty() {
            "No 12 x 8 BMP or PNG banners found.".into()
        } else {
            "Choose a banner, then Set.".into()
        };
        self.refresh();
        self.open = true;
        Ok(())
    }

    fn refresh(&mut self) {
        self.preview = self
            .files
            .get(self.selected)
            .and_then(|p| valid_image(p))
            .map(|p| texture(&p));
    }

    fn select(&mut self, index: usize) {
        self.selected = index.min(self.files.len().saturating_sub(1));
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + ROWS {
            self.scroll = self.selected + 1 - ROWS;
        }
        self.refresh();
    }

    fn set(&mut self) {
        if let Some(pixels) = self.files.get(self.selected).and_then(|p| valid_image(p)) {
            let path = crate::options::file_path().with_file_name("selected-banner.rgba");
            match std::fs::write(path, &pixels) {
                Ok(()) => {
                    self.active = Some(texture(&pixels));
                    self.open = false;
                }
                Err(err) => self.status = format!("Could not save: {err}"),
            }
        }
    }

    fn remove(&mut self) {
        let path = crate::options::file_path().with_file_name("selected-banner.rgba");
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                self.status = format!("Could not remove: {err}");
                return;
            }
        }
        self.active = None;
        self.open = false;
    }

    fn origin() -> (f32, f32) {
        ((view::ui_w() - W) / 2.0, (view::ui_h() - H) / 2.0)
    }

    pub fn update(&mut self, allowed: bool) {
        if !self.open {
            return;
        }
        while get_char_pressed().is_some() {}
        if !allowed || is_key_pressed(KeyCode::Escape) {
            self.open = false;
            return;
        }
        if is_key_pressed(KeyCode::Up) || mouse_wheel().1 > 0.0 {
            self.select(self.selected.saturating_sub(1));
        }
        if is_key_pressed(KeyCode::Down) || mouse_wheel().1 < 0.0 {
            self.select(self.selected + 1);
        }
        if is_key_pressed(KeyCode::Enter) {
            self.set();
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            let (ox, oy) = Self::origin();
            let (mx, my) = view::ui_mouse();
            let (x, y) = (mx - ox, my - oy);
            if (10.0..275.0).contains(&x) && (42.0..210.0).contains(&y) {
                let i = self.scroll + ((y - 42.0) / 14.0) as usize;
                if i < self.files.len() {
                    self.select(i);
                }
            } else if (244.0..264.0).contains(&y) {
                if (10.0..145.0).contains(&x) {
                    self.remove();
                } else if (275.0..335.0).contains(&x) {
                    self.set();
                } else if (350.0..430.0).contains(&x) {
                    self.open = false;
                }
            }
        }
    }

    pub fn draw(&self, font: &BitmapFont) {
        if !self.open {
            return;
        }
        let (ox, oy) = Self::origin();
        let text = |s: &str, x: f32, y: f32, c: TextColour| font.draw(s, ox + x, oy + y, c);
        // Buttons light up under the mouse (owner, 2026-12-16).
        let button = |s: &str, x: f32, y: f32| {
            crate::ui::hover_fill(crate::ui::text_rect(ox + x, oy + y, s));
            font.draw(s, ox + x, oy + y, TextColour::Yellow);
        };
        tube_frame(Rect::new(ox, oy, W, H), Color::from_rgba(10, 25, 10, 255));
        text("-= Set Banner =-", 156.0, 7.0, TextColour::Green);
        text("Banners", 10.0, 28.0, TextColour::Crimson);
        text("Preview (2x)", 300.0, 28.0, TextColour::Crimson);
        draw_rectangle(ox + 284.0, oy + 25.0, 1.0, 190.0, GRAY);
        for (row, (i, path)) in self
            .files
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
                    267.0,
                    14.0,
                    Color::from_rgba(24, 57, 16, 255),
                );
            } else {
                crate::ui::hover_fill(Rect::new(ox + 8.0, oy + y - 1.0, 267.0, 14.0));
            }
            let name: String = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .chars()
                .take(32)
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
        if let Some(tex) = &self.preview {
            draw_texture_ex(
                tex,
                ox + 340.0,
                oy + 70.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(24.0, 16.0)),
                    ..Default::default()
                },
            );
        }
        let status: String = self.status.chars().take(52).collect();
        text(&status, 10.0, 220.0, TextColour::White);
        button("[Remove Banner]", 10.0, 248.0);
        button("[Set]", 285.0, 248.0);
        button("[Cancel]", 350.0, 248.0);
    }
}
