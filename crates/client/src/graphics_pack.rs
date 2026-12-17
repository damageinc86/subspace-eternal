//! Hangar-only replacement of existing object and effect sheets.
use crate::art::{self, Art, Effect, Object, Sheet};
use crate::ui::{tube_frame, BitmapFont, TextColour};
use crate::view;
use macroquad::prelude::*;
use std::path::{Path, PathBuf};

const W: f32 = 620.0;
const H: f32 = 344.0;
const ROWS: usize = 18;
const PAGE: usize = 12;

fn root() -> PathBuf {
    crate::options::file_path().with_file_name("graphicpacks")
}

fn selection() -> PathBuf {
    crate::options::file_path().with_file_name("selected-graphicpack.txt")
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

fn replacement(dir: &Path, name: &str, base: &Sheet, transparent: bool) -> Option<Sheet> {
    let bmp = name.replace(".bm2", ".bmp");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(name) || n.eq_ignore_ascii_case(&bmp))
        })
        .collect();
    paths.sort();
    for path in paths {
        let Some(mut image) = art::decode_file(&path) else {
            continue;
        };
        if image.width != base.image.width || image.height != base.image.height {
            continue;
        }
        if transparent {
            image.black_to_transparent();
        }
        return Some(Sheet {
            image,
            columns: base.columns,
            rows: base.rows,
        });
    }
    None
}

struct Pack {
    objects: Vec<Sheet>,
    effects: Vec<Sheet>,
    changed: usize,
}

fn copy(sheet: &Sheet) -> Sheet {
    Sheet {
        image: sheet.image.clone(),
        columns: sheet.columns,
        rows: sheet.rows,
    }
}

impl Pack {
    fn load(dir: Option<&Path>, base: &Art) -> Self {
        let mut changed = 0;
        let mut choose = |name, sheet: &Sheet, transparent| {
            if let Some(s) = dir.and_then(|d| replacement(d, name, sheet, transparent)) {
                changed += 1;
                s
            } else {
                copy(sheet)
            }
        };
        let effects = Effect::ALL
            .iter()
            .map(|&e| {
                choose(
                    e.spec().0,
                    base.effect(e),
                    e != Effect::Gradient && e != Effect::Colors,
                )
            })
            .collect();
        let objects = Object::ALL
            .iter()
            .map(|&o| choose(o.spec().0, base.object(o), true))
            .collect();
        Self {
            objects,
            effects,
            changed,
        }
    }

    fn apply(self, art: &mut Art) {
        art.objects = self.objects;
        art.effects = self.effects;
    }
}

struct Preview {
    name: &'static str,
    texture: Texture2D,
    frame: (u32, u32),
    cols: u32,
    frames: u32,
}

impl Preview {
    fn new(name: &'static str, s: &Sheet) -> Self {
        Self {
            name,
            texture: crate::texture(&s.image),
            frame: s.frame_size(),
            cols: s.columns,
            frames: s.frames(),
        }
    }

    fn draw(&self, x: f32, y: f32) {
        let i = (get_time() * 12.0) as u32 % self.frames.max(1);
        let (w, h) = self.frame;
        let scale = (42.0 / w.max(h).max(1) as f32).min(2.0);
        let size = vec2(w as f32, h as f32) * scale;
        draw_texture_ex(
            &self.texture,
            x + (116.0 - size.x) / 2.0,
            y + (43.0 - size.y) / 2.0,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(
                    (i % self.cols * w) as f32,
                    (i / self.cols * h) as f32,
                    w as f32,
                    h as f32,
                )),
                dest_size: Some(size),
                ..Default::default()
            },
        );
    }
}

#[derive(Default)]
pub struct Picker {
    pub open: bool,
    dirs: Vec<PathBuf>,
    selected: usize,
    scroll: usize,
    page: usize,
    previews: Vec<Preview>,
    status: String,
}

impl Picker {
    pub fn restore(art: &mut Art, base: &Art) {
        if let Ok(name) = std::fs::read_to_string(selection()) {
            let dir = directories(&root())
                .into_iter()
                .find(|p| p.file_name().is_some_and(|n| n == name.as_str()));
            if let Some(dir) = dir {
                Pack::load(Some(&dir), base).apply(art);
            }
        }
    }

    pub fn request(&mut self, base: &Art) {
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
        self.refresh(base);
        self.open = true;
    }

    fn dir(&self) -> Option<&Path> {
        self.selected
            .checked_sub(1)
            .and_then(|i| self.dirs.get(i))
            .map(PathBuf::as_path)
    }

    fn refresh(&mut self, base: &Art) {
        let pack = Pack::load(self.dir(), base);
        self.status = format!(
            "{} replacement sheets; other graphics use defaults.",
            pack.changed
        );
        self.previews.clear();
        for (i, &e) in Effect::ALL.iter().enumerate() {
            self.previews
                .push(Preview::new(e.spec().0, &pack.effects[i]));
        }
        for (i, &o) in Object::ALL.iter().enumerate() {
            self.previews
                .push(Preview::new(o.spec().0, &pack.objects[i]));
        }
        self.page = 0;
    }

    fn select(&mut self, i: usize, base: &Art) {
        let selected = i.min(self.dirs.len());
        if selected == self.selected {
            return;
        }
        self.selected = selected;
        self.scroll = self.scroll.min(selected);
        if selected >= self.scroll + ROWS {
            self.scroll = selected + 1 - ROWS;
        }
        self.refresh(base);
    }

    fn set(&mut self, art: &mut Art, base: &Art) -> bool {
        let pack = Pack::load(self.dir(), base);
        if self.selected != 0 && pack.changed == 0 {
            self.status = "No compatible replacement sheets in this pack.".into();
            return false;
        }
        let name = self
            .dir()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if let Err(e) = std::fs::write(selection(), name) {
            self.status = format!("Could not save: {e}");
            return false;
        }
        pack.apply(art);
        self.close();
        true
    }

    pub fn close(&mut self) {
        self.open = false;
        self.previews.clear();
    }

    fn origin() -> (f32, f32) {
        ((view::ui_w() - W) / 2.0, (view::ui_h() - H) / 2.0)
    }

    pub fn update(&mut self, art: &mut Art, base: &Art) -> bool {
        while get_char_pressed().is_some() {}
        if is_key_pressed(KeyCode::Escape) {
            self.close();
            return false;
        }
        if is_key_pressed(KeyCode::Up) || mouse_wheel().1 > 0.0 {
            self.select(self.selected.saturating_sub(1), base);
        }
        if is_key_pressed(KeyCode::Down) || mouse_wheel().1 < 0.0 {
            self.select(self.selected + 1, base);
        }
        if is_key_pressed(KeyCode::Left) {
            self.page = self.page.saturating_sub(1);
        }
        if is_key_pressed(KeyCode::Right) && (self.page + 1) * PAGE < self.previews.len() {
            self.page += 1;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            return self.set(art, base);
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            let (ox, oy) = Self::origin();
            let (mx, my) = view::ui_mouse();
            let (x, y) = (mx - ox, my - oy);
            if (8.0..244.0).contains(&x) && (42.0..294.0).contains(&y) {
                let i = self.scroll + ((y - 42.0) / 14.0) as usize;
                if i <= self.dirs.len() {
                    self.select(i, base);
                }
            } else if (318.0..342.0).contains(&y) {
                if (256.0..310.0).contains(&x) {
                    self.page = self.page.saturating_sub(1);
                } else if (316.0..370.0).contains(&x) {
                    if (self.page + 1) * PAGE < self.previews.len() {
                        self.page += 1;
                    }
                } else if (440.0..512.0).contains(&x) {
                    return self.set(art, base);
                } else if (520.0..610.0).contains(&x) {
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
        // Buttons light up under the mouse (owner, 2026-12-16).
        let button = |s: &str, x: f32, y: f32| {
            crate::ui::hover_fill(crate::ui::text_rect(ox + x, oy + y, s));
            font.draw(s, ox + x, oy + y, TextColour::Yellow);
        };
        tube_frame(Rect::new(ox, oy, W, H), Color::from_rgba(10, 25, 10, 255));
        text(
            "-= Graphics Pack Selector =-",
            198.0,
            7.0,
            TextColour::Green,
        );
        text("Graphics Packs", 10.0, 28.0, TextColour::Crimson);
        text("Animated Preview", 258.0, 28.0, TextColour::Crimson);
        draw_rectangle(ox + 250.0, oy + 25.0, 1.0, 270.0, GRAY);
        for (row, i) in (self.scroll..=self.dirs.len()).take(ROWS).enumerate() {
            let y = 42.0 + row as f32 * 14.0;
            if i == self.selected {
                draw_rectangle(
                    ox + 8.0,
                    oy + y - 1.0,
                    236.0,
                    14.0,
                    Color::from_rgba(24, 57, 16, 255),
                );
            } else {
                crate::ui::hover_fill(Rect::new(ox + 8.0, oy + y - 1.0, 236.0, 14.0));
            }
            let name: String = if i == 0 {
                "Default".into()
            } else {
                self.dirs[i - 1]
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .chars()
                    .take(28)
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
        for (i, p) in self
            .previews
            .iter()
            .skip(self.page * PAGE)
            .take(PAGE)
            .enumerate()
        {
            let x = 254.0 + (i % 3) as f32 * 120.0;
            let y = 42.0 + (i / 3) as f32 * 63.0;
            p.draw(ox + x, oy + y);
            let name = p.name.trim_end_matches(".bm2");
            text(
                name,
                x + (116.0 - name.len() as f32 * 8.0) / 2.0,
                y + 45.0,
                TextColour::Green,
            );
        }
        let status: String = self.status.chars().take(73).collect();
        text(&status, 10.0, 302.0, TextColour::White);
        button("[Prev]", 256.0, 324.0);
        button("[Next]", 316.0, 324.0);
        button("[Set]", 450.0, 324.0);
        button("[Cancel]", 530.0, 324.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_pack_files_keep_original_sheets() {
        let base = Art::load_from(&[], &[]);
        let pack = Pack::load(None, &base);
        assert_eq!(pack.changed, 0);
        assert_eq!(pack.effects.len(), Effect::ALL.len());
        assert_eq!(pack.objects.len(), Object::ALL.len());
        assert_eq!(pack.effects[0].image, base.effects[0].image);
    }
}
