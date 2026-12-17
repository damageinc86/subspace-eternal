//! Local sound pack selection and one-shot audition in the hangar.
use crate::sound::{Sfx, Sounds};
use crate::ui::{tube_frame, BitmapFont, TextColour};
use crate::view;
use macroquad::audio::{play_sound, stop_sound, PlaySoundParams, Sound};
use macroquad::prelude::*;
use std::path::{Path, PathBuf};

const W: f32 = 510.0;
const H: f32 = 344.0;
const ROWS: usize = 18;

fn root() -> PathBuf {
    crate::options::file_path().with_file_name("soundpacks")
}

fn selection() -> PathBuf {
    crate::options::file_path().with_file_name("selected-soundpack.txt")
}

fn directories(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<_> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// None preserves the original loose sound-folder behavior on old installs.
/// An explicitly selected Default uses only the embedded sounds.
pub fn active_folders() -> Option<Vec<PathBuf>> {
    let name = std::fs::read_to_string(selection()).ok()?;
    Some(
        directories(&root())
            .into_iter()
            .filter(|p| p.file_name().is_some_and(|n| n == name.as_str()))
            .take(1)
            .collect(),
    )
}

#[derive(Default)]
pub struct Picker {
    pub open: bool,
    dirs: Vec<PathBuf>,
    selected: usize,
    scroll: usize,
    sound: usize,
    sound_scroll: usize,
    custom: Vec<bool>,
    preview: Option<Sound>,
    status: String,
}

impl Picker {
    pub fn request(&mut self) {
        let _ = std::fs::create_dir_all(root());
        self.dirs = directories(&root());
        self.selected = std::fs::read_to_string(selection())
            .ok()
            .and_then(|name| {
                self.dirs
                    .iter()
                    .position(|p| p.file_name().is_some_and(|n| n == name.as_str()))
            })
            .map_or(0, |i| i + 1);
        self.scroll = self.selected.saturating_sub(ROWS - 1);
        self.sound = 0;
        self.sound_scroll = 0;
        self.refresh();
        self.open = true;
    }

    fn folders(&self) -> Vec<PathBuf> {
        self.selected
            .checked_sub(1)
            .and_then(|i| self.dirs.get(i))
            .cloned()
            .into_iter()
            .collect()
    }

    fn stop_preview(&mut self) {
        if let Some(sound) = self.preview.take() {
            stop_sound(&sound);
        }
    }

    fn refresh(&mut self) {
        self.stop_preview();
        let folders = self.folders();
        self.custom = Sfx::ALL
            .iter()
            .map(|&s| Sounds::available(&folders, s))
            .collect();
        let count = self.custom.iter().filter(|&&v| v).count();
        self.status = format!("{count} replacement sounds. Select a sound and Play.");
    }

    fn select(&mut self, i: usize) {
        let i = i.min(self.dirs.len());
        if i == self.selected {
            return;
        }
        self.selected = i;
        self.scroll = self.scroll.min(i);
        if i >= self.scroll + ROWS {
            self.scroll = i + 1 - ROWS;
        }
        self.refresh();
    }

    fn select_sound(&mut self, i: usize) {
        self.sound = i.min(Sfx::ALL.len() - 1);
        self.sound_scroll = self.sound_scroll.min(self.sound);
        if self.sound >= self.sound_scroll + ROWS {
            self.sound_scroll = self.sound + 1 - ROWS;
        }
    }

    async fn audition(&mut self, muted: bool, volume: f32) {
        self.stop_preview();
        if muted || std::env::var("SSR_NO_SOUND").is_ok() {
            self.status = "Sound is muted.".into();
            return;
        }
        if let Some(sound) = Sounds::preview(&self.folders(), Sfx::ALL[self.sound]).await {
            play_sound(
                &sound,
                PlaySoundParams {
                    looped: false,
                    volume,
                },
            );
            self.preview = Some(sound);
        } else {
            self.status = "Could not preview this sound.".into();
        }
    }

    async fn set(&mut self, sounds: &mut Sounds, muted: bool) {
        if self.selected != 0 && !self.custom.iter().any(|&v| v) {
            self.status = "No compatible WAV or WA2 sounds in this pack.".into();
            return;
        }
        let folders = self.folders();
        let name = folders
            .first()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if let Err(e) = std::fs::write(selection(), name) {
            self.status = format!("Could not save: {e}");
            return;
        }
        self.stop_preview();
        sounds.stop_all();
        let volume = sounds.volume;
        *sounds = Sounds::load_from(muted, &folders).await;
        sounds.set_volume(volume);
        self.close();
    }

    pub fn close(&mut self) {
        self.stop_preview();
        self.open = false;
    }

    fn origin() -> (f32, f32) {
        ((view::ui_w() - W) / 2.0, (view::ui_h() - H) / 2.0)
    }

    pub async fn update(&mut self, sounds: &mut Sounds, muted: bool) {
        while get_char_pressed().is_some() {}
        if is_key_pressed(KeyCode::Escape) {
            self.close();
            return;
        }
        let (ox, oy) = Self::origin();
        let (mx, my) = view::ui_mouse();
        let (x, y) = (mx - ox, my - oy);
        let wheel = mouse_wheel().1;
        if is_key_pressed(KeyCode::Up) || (x < 240.0 && wheel > 0.0) {
            self.select(self.selected.saturating_sub(1));
        }
        if is_key_pressed(KeyCode::Down) || (x < 240.0 && wheel < 0.0) {
            self.select(self.selected + 1);
        }
        if is_key_pressed(KeyCode::PageUp) || (x >= 240.0 && wheel > 0.0) {
            self.select_sound(self.sound.saturating_sub(1));
        }
        if is_key_pressed(KeyCode::PageDown) || (x >= 240.0 && wheel < 0.0) {
            self.select_sound(self.sound + 1);
        }
        if is_key_pressed(KeyCode::Space) {
            self.audition(muted, sounds.volume).await;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            self.set(sounds, muted).await;
            return;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            if (42.0..294.0).contains(&y) {
                let row = ((y - 42.0) / 14.0) as usize;
                if (8.0..234.0).contains(&x) && self.scroll + row <= self.dirs.len() {
                    self.select(self.scroll + row);
                } else if (244.0..502.0).contains(&x) && self.sound_scroll + row < Sfx::ALL.len() {
                    self.select_sound(self.sound_scroll + row);
                }
            } else if (318.0..342.0).contains(&y) {
                if (244.0..320.0).contains(&x) {
                    self.audition(muted, sounds.volume).await;
                } else if (330.0..406.0).contains(&x) {
                    self.set(sounds, muted).await;
                } else if (412.0..502.0).contains(&x) {
                    self.close();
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
        text("-= Sound Pack Selector =-", 155.0, 7.0, TextColour::Green);
        text("Sound Packs", 10.0, 28.0, TextColour::Crimson);
        text("Sound Preview", 244.0, 28.0, TextColour::Crimson);
        draw_rectangle(ox + 238.0, oy + 25.0, 1.0, 270.0, GRAY);
        for (row, i) in (self.scroll..=self.dirs.len()).take(ROWS).enumerate() {
            let y = 42.0 + row as f32 * 14.0;
            if i == self.selected {
                draw_rectangle(
                    ox + 8.0,
                    oy + y - 1.0,
                    226.0,
                    14.0,
                    Color::from_rgba(24, 57, 16, 255),
                );
            } else {
                crate::ui::hover_fill(Rect::new(ox + 8.0, oy + y - 1.0, 226.0, 14.0));
            }
            let name: String = if i == 0 {
                "Default".into()
            } else {
                self.dirs[i - 1]
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .chars()
                    .take(27)
                    .collect()
            };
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
        for (row, (i, sfx)) in Sfx::ALL
            .iter()
            .enumerate()
            .skip(self.sound_scroll)
            .take(ROWS)
            .enumerate()
        {
            let y = 42.0 + row as f32 * 14.0;
            if i == self.sound {
                draw_rectangle(
                    ox + 244.0,
                    oy + y - 1.0,
                    258.0,
                    14.0,
                    Color::from_rgba(24, 57, 16, 255),
                );
            } else {
                crate::ui::hover_fill(Rect::new(ox + 244.0, oy + y - 1.0, 258.0, 14.0));
            }
            text(
                sfx.stem(),
                246.0,
                y,
                if i == self.sound {
                    TextColour::Yellow
                } else {
                    TextColour::Green
                },
            );
            text(
                if self.custom.get(i) == Some(&true) {
                    "Custom"
                } else {
                    "Default"
                },
                432.0,
                y,
                TextColour::White,
            );
        }
        let status: String = self.status.chars().take(61).collect();
        text(&status, 10.0, 302.0, TextColour::White);
        button("[Play]", 250.0, 324.0);
        button("[Set]", 340.0, 324.0);
        button("[Cancel]", 420.0, 324.0);
    }
}
