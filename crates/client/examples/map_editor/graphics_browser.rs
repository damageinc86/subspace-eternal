//! Extended Graphics authoring workspace, independent of the tile palette.
use super::{GREEN, PANEL, TEAL, blueprint, button, egfx};
use macroquad::prelude::*;
use std::{io::Write, path::Path};

#[derive(Default)]
pub struct Browser {
    pub open: bool,
    pub placing: bool,
    selected_placement: Option<u32>,
    preview_texture: Option<(usize, Texture2D)>,
    package: egfx::Package,
    path: String,
    status: String,
    warnings: Vec<String>,
    page: usize,
    selected: Option<usize>,
    thumbnails: Vec<Option<Texture2D>>,
    dirty: bool,
}

impl Browser {
    fn rebuild(&mut self) {
        self.thumbnails.clear();
        self.thumbnails.resize_with(self.package.artwork.len(), || None);
        self.page = 0;
        self.selected = None;
        self.selected_placement = None;
        self.preview_texture = None;
        self.placing = false;
    }

    fn load(&mut self) -> Result<(), String> {
        let path = Path::new(self.path.trim());
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "lvz" | "egfx" => {
                if self.dirty {
                    return Err("Save current package before replacing it".into());
                }
                let (package, warnings) = if ext == "lvz" {
                    egfx::Package::import_lvz(&bytes)?
                } else {
                    (egfx::Package::parse(&bytes).map_err(str::to_owned)?, Vec::new())
                };
                self.package = package;
                self.warnings = warnings;
                self.dirty = ext == "lvz";
            }
            "png" => {
                let name = path.file_name().and_then(|n| n.to_str()).ok_or("Invalid filename")?;
                self.package.add_png(name.to_owned(), bytes).map_err(str::to_owned)?;
                self.dirty = true;
            }
            _ => return Err("Enter an LVZ, PNG or EGFX filename".into()),
        }
        self.rebuild();
        self.status = format!("{} images; {} placements; {} conversion warnings", self.package.artwork.len(), self.package.placements.len(), self.warnings.len());
        Ok(())
    }

    fn save(&mut self) -> Result<(), String> {
        let path = Path::new(self.path.trim());
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("egfx")) {
            return Err("Enter a new .egfx output filename".into());
        }
        let bytes = self.package.encode().map_err(str::to_owned)?;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
        if let Err(e) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(e.to_string());
        }
        self.dirty = false;
        self.status = format!("Saved {}", path.display());
        Ok(())
    }

    fn texture_for_selected(&mut self) -> Option<&Texture2D> {
        let i = self.selected?;
        if self.preview_texture.as_ref().is_none_or(|(index, _)| *index != i) {
            let image = blueprint::decode(&self.package.artwork.get(i)?.png).ok()?;
            let tex = Texture2D::from_rgba8(image.width() as u16, image.height() as u16, image.as_raw());
            tex.set_filter(FilterMode::Nearest);
            self.preview_texture = Some((i, tex));
        }
        self.preview_texture.as_ref().map(|(_, tex)| tex)
    }

    /// Pointer coordinates are converted to native world pixels, not tile indices.
    pub fn canvas_frame(&mut self, canvas: Rect, origin: (i32, i32), tile_size: f32, edge: u16, status: &mut String) {
        if !self.placing {
            return;
        }
        if is_key_pressed(KeyCode::Escape) {
            self.placing = false;
            return;
        }
        let Some(index) = self.selected else {
            self.placing = false;
            return;
        };
        let (mx, my) = mouse_position();
        if !canvas.contains(vec2(mx, my)) {
            return;
        }
        let scale = tile_size / 16.0;
        let x = origin.0 * 16 + ((mx - canvas.x) / scale).floor() as i32;
        let y = origin.1 * 16 + ((my - canvas.y) / scale).floor() as i32;
        let Some(tex) = self.texture_for_selected() else {
            *status = "Artwork preview unavailable".into();
            return;
        };
        let (w, h) = (tex.width(), tex.height());
        let dw = (w * scale).min(canvas.x + canvas.w - mx);
        let dh = (h * scale).min(canvas.y + canvas.h - my);
        if dw > 0.0 && dh > 0.0 {
            draw_texture_ex(tex, mx, my, Color::new(1.0, 1.0, 1.0, 0.65), DrawTextureParams {
                dest_size: Some(vec2(dw, dh)),
                source: Some(Rect::new(0.0, 0.0, dw / scale, dh / scale)),
                ..Default::default()
            });
            draw_rectangle_lines(mx, my, dw, dh, 1.0, TEAL);
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            let limit = i32::from(edge) * 16;
            if x < 0 || y < 0 || x + w as i32 > limit || y + h as i32 > limit {
                *status = "Artwork would exceed canvas".into();
                return;
            }
            let Some(id) = self.package.placements.iter().map(|p| p.id).max().unwrap_or(0).checked_add(1) else {
                *status = "Placement identity exhausted".into();
                return;
            };
            self.package.placements.push(egfx::Placement {
                id, artwork: index as u32, x, y, order: 0, opacity: 255,
                solid: false, frames_x: 1, frames_y: 1, frame_time: 0, legacy: None,
            });
            if let Err(e) = self.package.validate() {
                self.package.placements.pop();
                *status = e.into();
                return;
            }
            self.selected_placement = Some(id);
            self.dirty = true;
            *status = format!("Artwork {id} placed at pixel {x}, {y}");
        }
    }

    pub fn frame(&mut self) {
        clear_background(PANEL);
        draw_text("EXTENDED GRAPHICS", 20.0, 35.0, 28.0, GREEN);
        if button(20.0, 48.0, 110.0, "Back to map", false) || is_key_pressed(KeyCode::Escape) {
            self.open = false;
            return;
        }
        if button(140.0, 48.0, 130.0, "Import / Open", false) {
            if let Err(e) = self.load() {
                self.status = e;
            }
        }
        if button(280.0, 48.0, 130.0, "Save EGFX", false) {
            if let Err(e) = self.save() {
                self.status = e;
            }
        }
        if button(420.0, 48.0, 140.0, "Place selected", false) && self.selected.is_some() {
            self.placing = true;
            self.open = false;
            return;
        }
        draw_text("File path (LVZ / PNG / EGFX):", 20.0, 105.0, 18.0, GREEN);
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() && self.path.len() + ch.len_utf8() <= 4096 {
                self.path.push(ch);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.path.pop();
        }
        if is_key_pressed(KeyCode::Delete) {
            self.path.clear();
        }
        let width = (screen_width() - 40.0).max(80.0);
        draw_rectangle_lines(20.0, 115.0, width, 32.0, 1.0, TEAL);
        let tail: String = self.path.chars().rev().take(100).collect::<Vec<_>>().into_iter().rev().collect();
        draw_text(tail, 26.0, 137.0, 17.0, WHITE);
        let cols = ((screen_width() - 40.0) / 130.0).floor().max(1.0) as usize;
        let rows = ((screen_height() - 280.0) / 112.0).floor().max(1.0) as usize;
        let per_page = (cols * rows).min(48);
        let pages = self.package.artwork.len().div_ceil(per_page).max(1);
        self.page = self.page.min(pages - 1);
        if button(20.0, 157.0, 70.0, "Prev", false) {
            self.page = self.page.saturating_sub(1);
        }
        if button(100.0, 157.0, 70.0, "Next", false) {
            self.page = (self.page + 1).min(pages - 1);
        }
        draw_text(format!("Page {}/{} | {} images{}", self.page + 1, pages, self.package.artwork.len(), if self.dirty { " | UNSAVED" } else { "" }), 185.0, 178.0, 17.0, GREEN);
        let start = self.page * per_page;
        let end = (start + per_page).min(self.package.artwork.len());
        // Keep GPU thumbnail memory bounded to the currently visible page.
        for (i, thumbnail) in self.thumbnails.iter_mut().enumerate() {
            if i < start || i >= end {
                *thumbnail = None;
            }
        }
        for i in start..end {
            let art = &self.package.artwork[i];
            if self.thumbnails[i].is_none() {
                if let Ok(image) = blueprint::decode(&art.png) {
                    let small = image::imageops::thumbnail(&image, 112, 78);
                    let tex = Texture2D::from_rgba8(small.width() as u16, small.height() as u16, small.as_raw());
                    tex.set_filter(FilterMode::Nearest);
                    self.thumbnails[i] = Some(tex);
                }
            }
            let slot = i - start;
            let x = 20.0 + (slot % cols) as f32 * 130.0;
            let y = 200.0 + (slot / cols) as f32 * 112.0;
            for yy in 0..8 {
                for xx in 0..12 {
                    draw_rectangle(x + xx as f32 * 10.0, y + yy as f32 * 10.0, 10.0, 10.0, if (xx + yy) % 2 == 0 { DARKGRAY } else { GRAY });
                }
            }
            if let Some(tex) = &self.thumbnails[i] {
                draw_texture(tex, x + (120.0 - tex.width()) * 0.5, y + (80.0 - tex.height()) * 0.5, WHITE);
            }
            let short: String = art.name.chars().take(17).collect();
            draw_text(short, x, y + 98.0, 14.0, WHITE);
            draw_rectangle_lines(x, y, 120.0, 104.0, if self.selected == Some(i) { 3.0 } else { 1.0 }, if self.selected == Some(i) { TEAL } else { GRAY });
            let (mx, my) = mouse_position();
            if is_mouse_button_pressed(MouseButton::Left) && Rect::new(x, y, 120.0, 104.0).contains(vec2(mx, my)) {
                self.selected = Some(i);
                self.status = art.name.clone();
            }
        }
        let y = screen_height() - 48.0;
        draw_text(self.status.as_str(), 20.0, y, 16.0, GREEN);
        if let Some(warning) = self.warnings.first() {
            draw_text(format!("{} warnings; first: {}", self.warnings.len(), warning), 20.0, y + 22.0, 15.0, ORANGE);
        }
    }
}
