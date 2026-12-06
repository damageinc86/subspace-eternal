//! Extended Graphics authoring workspace, independent of the tile palette.
use super::{blueprint, button, draw_status_text, egfx, EDGE, GREEN, INK, PANEL, TEAL};
use macroquad::prelude::*;
use std::{cell::OnceCell, io::Write, path::Path, sync::Arc};

pub(super) type ArenaPayload = Result<Option<Arc<[u8]>>, String>;

// Store only changed placement records, not PNGs or whole package snapshots.
#[derive(Clone)]
struct Edit {
    index: usize,
    before: Option<egfx::Placement>,
    after: Option<egfx::Placement>,
}

#[derive(Default)]
pub struct Browser {
    pub open: bool,
    pub placing: bool,
    pub editing: bool,
    moving: bool,
    animate: bool,
    transform_tab: bool,
    canvas_textures: std::collections::BTreeMap<usize, Texture2D>,
    texture_last_used: std::collections::BTreeMap<usize, u64>,
    texture_frame: u64,
    selected_placement: Option<u32>,
    preview_texture: Option<(usize, Texture2D)>,
    package: egfx::Package,
    cached_payload: OnceCell<ArenaPayload>,
    draw_order: Option<Vec<usize>>,
    artwork_dimensions: std::collections::BTreeMap<usize, Option<(u32, u32)>>,
    path: String,
    status: String,
    warnings: Vec<String>,
    page: usize,
    selected: Option<usize>,
    thumbnails: Vec<Option<Texture2D>>,
    dirty: bool,
    missing_association: bool,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    high_water: u32,
}

// Bounds of a center-rotated rectangle relative to its unrotated top-left.
fn transformed_bounds(w: f32, h: f32, degrees: u16) -> Rect {
    let (sin, cos) = f32::from(degrees).to_radians().sin_cos();
    let bw = w * cos.abs() + h * sin.abs();
    let bh = w * sin.abs() + h * cos.abs();
    Rect::new((w - bw) * 0.5, (h - bh) * 0.5, bw, bh)
}

const MAX_CANVAS_TEXTURES: usize = 32;

// Never evict a texture referenced by this frame's queued draw commands.
fn texture_eviction_candidate(
    last_used: &std::collections::BTreeMap<usize, u64>,
    frame: u64,
) -> Option<usize> {
    last_used
        .iter()
        .filter(|&(_, &used)| used != frame)
        .min_by_key(|&(&index, &used)| (used, index))
        .map(|(&index, _)| index)
}

fn ordered_placements(placements: &[egfx::Placement]) -> Vec<usize> {
    let mut indices: Vec<_> = (0..placements.len()).collect();
    indices.sort_by_key(|&i| (placements[i].order, i));
    indices
}

fn artwork_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    // Read the PNG header through the image decoder; no pixel allocation.
    let (w, h) =
        image::ImageReader::with_format(std::io::Cursor::new(png), image::ImageFormat::Png)
            .into_dimensions()
            .ok()?;
    (w > 0 && h > 0 && w <= 2048 && h <= 2048).then_some((w, h))
}

fn intersects_canvas(bounds: Rect, canvas: Rect) -> bool {
    bounds.x + bounds.w > canvas.x
        && bounds.y + bounds.h > canvas.y
        && bounds.x < canvas.x + canvas.w
        && bounds.y < canvas.y + canvas.h
}

fn fits_canvas(x: i32, y: i32, bounds: Rect, edge: u16) -> bool {
    let limit = f32::from(edge) * 16.0;
    let x = x as f32 + bounds.x;
    let y = y as f32 + bounds.y;
    x >= -0.001 && y >= -0.001 && x + bounds.w <= limit + 0.001 && y + bounds.h <= limit + 0.001
}

impl Browser {
    fn rebuild(&mut self) {
        self.thumbnails.clear();
        self.thumbnails
            .resize_with(self.package.artwork.len(), || None);
        self.page = 0;
        self.selected = None;
        self.selected_placement = None;
        self.preview_texture = None;
        self.placing = false;
        self.editing = false;
        self.moving = false;
        self.canvas_textures.clear();
        self.texture_last_used.clear();
        self.texture_frame = 0;
        self.artwork_dimensions.clear();
        self.draw_order = None;
    }

    /// Load the arena's own package, without exposing another document's assets.
    pub fn open_associated(&mut self, path: &Path) -> Result<(), String> {
        self.cached_payload.take();
        self.missing_association = true;
        self.path = path.to_string_lossy().into_owned();
        self.load()
    }

    pub fn has_graphics(&self) -> bool {
        self.missing_association
            || !self.package.artwork.is_empty()
            || !self.package.placements.is_empty()
            || !self.package.source_lvz.is_empty()
    }

    pub fn collision_package(&self) -> Result<&egfx::Package, &'static str> {
        if self.missing_association {
            Err("Associated EGFX package unavailable")
        } else {
            Ok(&self.package)
        }
    }

    pub fn arena_payload(&self) -> ArenaPayload {
        self.cached_payload
            .get_or_init(|| self.encode_arena_payload())
            .clone()
    }

    fn encode_arena_payload(&self) -> ArenaPayload {
        if self.missing_association {
            return Err(
                "Associated EGFX is missing or invalid; open a replacement package first".into(),
            );
        }
        if self.has_graphics() {
            Ok(Some(self.package.encode().map_err(str::to_owned)?.into()))
        } else {
            Ok(None)
        }
    }

    pub fn mark_arena_saved(&mut self) {
        self.dirty = false;
    }

    fn load(&mut self) -> Result<(), String> {
        let path = Path::new(self.path.trim());
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "lvz" | "egfx" => {
                if self.dirty {
                    return Err("Save current package before replacing it".into());
                }
                let (package, warnings) = if ext == "lvz" {
                    egfx::Package::import_lvz(&bytes)?
                } else {
                    (
                        egfx::Package::parse(&bytes).map_err(str::to_owned)?,
                        Vec::new(),
                    )
                };
                self.package = package;
                self.missing_association = false;
                self.undo.clear();
                self.redo.clear();
                self.high_water = self
                    .package
                    .placements
                    .iter()
                    .map(|p| p.id)
                    .max()
                    .unwrap_or(0);
                self.warnings = warnings;
                self.dirty = ext == "lvz";
            }
            "png" => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or("Invalid filename")?;
                self.package
                    .add_png(name.to_owned(), bytes)
                    .map_err(str::to_owned)?;
                self.dirty = true;
            }
            _ => return Err("Enter an LVZ, PNG or EGFX filename".into()),
        }
        self.cached_payload.take();
        self.rebuild();
        self.status = format!(
            "{} images; {} placements; {} conversion warnings",
            self.package.artwork.len(),
            self.package.placements.len(),
            self.warnings.len()
        );
        Ok(())
    }

    fn save(&mut self) -> Result<(), String> {
        let path = Path::new(self.path.trim());
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("egfx"))
        {
            return Err("Enter a new .egfx output filename".into());
        }
        if self.missing_association {
            return Err("Associated EGFX must be recovered before saving".into());
        }
        let bytes = self.package.encode().map_err(str::to_owned)?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        if let Err(e) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(e.to_string());
        }
        self.dirty = false;
        self.status = format!("Saved {}", path.display());
        Ok(())
    }

    fn record(&mut self, edit: Edit) {
        self.cached_payload.take();
        self.draw_order = None;
        self.undo.push(edit);
        self.redo.clear();
        self.dirty = true;
    }

    fn apply_edit(&mut self, edit: &Edit, forward: bool) {
        self.cached_payload.take();
        self.draw_order = None;
        let (from, to) = if forward {
            (&edit.before, &edit.after)
        } else {
            (&edit.after, &edit.before)
        };
        match (from, to) {
            (Some(_), Some(p)) => self.package.placements[edit.index] = p.clone(),
            (None, Some(p)) => self.package.placements.insert(edit.index, p.clone()),
            (Some(_), None) => {
                self.package.placements.remove(edit.index);
            }
            (None, None) => {}
        }
        self.selected_placement = to.as_ref().map(|p| p.id);
        self.moving = false;
        self.dirty = true;
    }

    pub fn undo(&mut self) {
        if let Some(edit) = self.undo.pop() {
            self.apply_edit(&edit, false);
            self.redo.push(edit);
        }
    }

    pub fn redo(&mut self) {
        if let Some(edit) = self.redo.pop() {
            self.apply_edit(&edit, true);
            self.undo.push(edit);
        }
    }

    fn texture_for_selected(&mut self) -> Option<&Texture2D> {
        let i = self.selected?;
        if self
            .preview_texture
            .as_ref()
            .is_none_or(|(index, _)| *index != i)
        {
            let image = blueprint::decode(&self.package.artwork.get(i)?.png).ok()?;
            let tex =
                Texture2D::from_rgba8(image.width() as u16, image.height() as u16, image.as_raw());
            tex.set_filter(FilterMode::Nearest);
            self.preview_texture = Some((i, tex));
        }
        self.preview_texture.as_ref().map(|(_, tex)| tex)
    }

    pub(super) fn draw_docked_preview(&self, bounds: Rect) {
        draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, BLACK);
        draw_rectangle_lines(bounds.x, bounds.y, bounds.w, bounds.h, 1.0, EDGE);
        let text = if let Some(art) = self.selected.and_then(|i| self.package.artwork.get(i)) {
            &art.name
        } else if self.package.artwork.is_empty() {
            "Import PNG, LVZ or EGFX in Browse"
        } else {
            "Select artwork in Browse"
        };
        if let Some(texture) = self.selected.and_then(|i| self.thumbnails.get(i)?.as_ref()) {
            let scale = ((bounds.h - 8.0) / texture.height()).min(1.0);
            let height = texture.height() * scale;
            draw_texture_ex(
                texture,
                bounds.x + 6.0,
                bounds.y + (bounds.h - height) * 0.5,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(texture.width() * scale, height)),
                    ..Default::default()
                },
            );
        }
        let left = if self.selected.is_some() { 124.0 } else { 8.0 };
        draw_status_text(
            text,
            Rect::new(
                bounds.x + left,
                bounds.y + 24.0,
                bounds.w - left - 8.0,
                18.0,
            ),
            INK,
        );
    }

    pub fn cancel_tools(&mut self) {
        self.placing = false;
        self.editing = false;
        self.moving = false;
        self.selected_placement = None;
    }

    /// Draw placed artwork, clip to the map viewport, and edit by hit testing.
    pub fn render_canvas(
        &mut self,
        canvas: Rect,
        origin: (i32, i32),
        tile_size: f32,
        edge: u16,
        status: &mut String,
    ) {
        let scale = tile_size / 16.0;
        let (mx, my) = mouse_position();
        let inside = canvas.contains(vec2(mx, my));
        let world_x = origin.0 * 16 + ((mx - canvas.x) / scale).floor() as i32;
        let world_y = origin.1 * 16 + ((my - canvas.y) / scale).floor() as i32;
        let mut hit = None;
        let ticks = (get_time() * 100.0) as u64;
        let mut selected_size = None;
        self.texture_frame = self.texture_frame.wrapping_add(1);
        // Keep stable layer order until placement history changes.
        let indices = self
            .draw_order
            .get_or_insert_with(|| ordered_placements(&self.package.placements));
        for &i in indices.iter() {
            let p = &self.package.placements[i];
            let index = p.artwork as usize;
            let Some(art) = self.package.artwork.get(index) else {
                continue;
            };
            let Some((image_w, image_h)) = *self
                .artwork_dimensions
                .entry(index)
                .or_insert_with(|| artwork_dimensions(&art.png))
            else {
                continue;
            };
            let fw = image_w as f32 / f32::from(p.frames_x.max(1));
            let fh = image_h as f32 / f32::from(p.frames_y.max(1));
            let w = fw * f32::from(p.scale_x) / 100.0;
            let h = fh * f32::from(p.scale_y) / 100.0;
            let x = canvas.x + (p.x as f32 - origin.0 as f32 * 16.0) * scale;
            let y = canvas.y + (p.y as f32 - origin.1 as f32 * 16.0) * scale;
            let local = transformed_bounds(w, h, p.rotation);
            if self.selected_placement == Some(p.id) {
                selected_size = Some(local);
            }
            let bounds = Rect::new(
                x + local.x * scale,
                y + local.y * scale,
                local.w * scale,
                local.h * scale,
            );
            if !intersects_canvas(bounds, canvas) {
                continue;
            }
            // Only visible artwork may consume the bounded GPU texture cache.
            if !self.canvas_textures.contains_key(&index) {
                let eviction = if self.canvas_textures.len() >= MAX_CANVAS_TEXTURES {
                    let Some(old) =
                        texture_eviction_candidate(&self.texture_last_used, self.texture_frame)
                    else {
                        continue;
                    };
                    Some(old)
                } else {
                    None
                };
                let Ok(image) = blueprint::decode(&art.png) else {
                    continue;
                };
                if image.dimensions() != (image_w, image_h) {
                    continue;
                }
                if let Some(old) = eviction {
                    self.canvas_textures.remove(&old);
                    self.texture_last_used.remove(&old);
                }
                let tex = Texture2D::from_rgba8(
                    image.width() as u16,
                    image.height() as u16,
                    image.as_raw(),
                );
                tex.set_filter(FilterMode::Nearest);
                self.canvas_textures.insert(index, tex);
            }
            let Some(tex) = self.canvas_textures.get(&index) else {
                continue;
            };
            self.texture_last_used.insert(index, self.texture_frame);
            let count = u64::from(p.frames_x) * u64::from(p.frames_y);
            let frame = if self.animate && p.frame_time > 0 && count > 1 {
                (ticks % u64::from(p.frame_time)) * count / u64::from(p.frame_time)
            } else {
                0
            };
            let sx = (frame % u64::from(p.frames_x)) as f32 * fw;
            let sy = (frame / u64::from(p.frames_x)) as f32 * fh;
            // Scissor rather than crop the source rectangle: clipping must not
            // change the pivot or distort rotated sprites.
            unsafe {
                get_internal_gl().quad_gl.scissor(Some((
                    canvas.x as i32,
                    canvas.y as i32,
                    canvas.w as i32,
                    canvas.h as i32,
                )));
            }
            draw_texture_ex(
                tex,
                x,
                y,
                Color::new(1.0, 1.0, 1.0, f32::from(p.opacity) / 255.0),
                DrawTextureParams {
                    source: Some(Rect::new(sx, sy, fw, fh)),
                    dest_size: Some(vec2(w * scale, h * scale)),
                    rotation: f32::from(p.rotation).to_radians(),
                    ..Default::default()
                },
            );
            if self.editing && self.selected_placement == Some(p.id) {
                draw_rectangle_lines(bounds.x, bounds.y, bounds.w, bounds.h, 2.0, TEAL);
            }
            unsafe {
                get_internal_gl().quad_gl.scissor(None);
            }
            let center = vec2(x + w * scale * 0.5, y + h * scale * 0.5);
            let delta = vec2(mx, my) - center;
            let (sin, cos) = f32::from(p.rotation).to_radians().sin_cos();
            let local_x = delta.x * cos + delta.y * sin;
            let local_y = -delta.x * sin + delta.y * cos;
            if inside && local_x.abs() <= w * scale * 0.5 && local_y.abs() <= h * scale * 0.5 {
                hit = Some(p.id);
            }
        }
        if !self.editing || self.placing {
            return;
        }
        if is_key_pressed(KeyCode::Delete) {
            if let Some(id) = self.selected_placement.take() {
                if let Some(index) = self.package.placements.iter().position(|p| p.id == id) {
                    let before = self.package.placements.remove(index);
                    self.record(Edit {
                        index,
                        before: Some(before),
                        after: None,
                    });
                }
                self.moving = false;
                *status = format!("Deleted artwork {id}");
            }
        }
        if is_key_pressed(KeyCode::M) && self.selected_placement.is_some() {
            self.moving = true;
            *status = "Click new artwork top-left; Escape cancels".into();
        }
        if inside && is_mouse_button_pressed(MouseButton::Left) {
            if self.moving {
                if let (Some(id), Some(bounds)) = (self.selected_placement, selected_size) {
                    if fits_canvas(world_x, world_y, bounds, edge) {
                        if let Some(index) = self.package.placements.iter().position(|p| p.id == id)
                        {
                            let before = self.package.placements[index].clone();
                            let mut after = before.clone();
                            after.x = world_x;
                            after.y = world_y;
                            if before != after {
                                self.package.placements[index] = after.clone();
                                self.record(Edit {
                                    index,
                                    before: Some(before),
                                    after: Some(after),
                                });
                            }
                            self.moving = false;
                            *status = format!("Artwork {id} moved to {world_x}, {world_y}");
                        }
                    } else {
                        *status = "Artwork would exceed canvas".into();
                    }
                }
            } else {
                self.selected_placement = hit;
                *status = hit.map_or_else(
                    || "No artwork selected".into(),
                    |id| format!("Artwork {id} selected; M move, Delete remove"),
                );
            }
        }
    }

    /// Pointer coordinates are converted to native world pixels, not tile indices.
    pub fn canvas_frame(
        &mut self,
        canvas: Rect,
        origin: (i32, i32),
        tile_size: f32,
        edge: u16,
        status: &mut String,
    ) {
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
            draw_texture_ex(
                tex,
                mx,
                my,
                Color::new(1.0, 1.0, 1.0, 0.65),
                DrawTextureParams {
                    dest_size: Some(vec2(dw, dh)),
                    source: Some(Rect::new(0.0, 0.0, dw / scale, dh / scale)),
                    ..Default::default()
                },
            );
            draw_rectangle_lines(mx, my, dw, dh, 1.0, TEAL);
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            let limit = i32::from(edge) * 16;
            if x < 0 || y < 0 || x + w as i32 > limit || y + h as i32 > limit {
                *status = "Artwork would exceed canvas".into();
                return;
            }
            let Some(id) = self.high_water.checked_add(1) else {
                *status = "Placement identity exhausted".into();
                return;
            };
            self.package.placements.push(egfx::Placement {
                id,
                artwork: index as u32,
                x,
                y,
                order: 0,
                opacity: 255,
                solid: false,
                frames_x: 1,
                frames_y: 1,
                frame_time: 0,
                legacy: None,
                scale_x: 100,
                scale_y: 100,
                rotation: 0,
            });
            if let Err(e) = self.package.validate() {
                self.package.placements.pop();
                *status = e.into();
                return;
            }
            self.high_water = id;
            self.selected_placement = Some(id);
            let index = self.package.placements.len() - 1;
            self.record(Edit {
                index,
                before: None,
                after: Some(self.package.placements[index].clone()),
            });
            *status = format!("Artwork {id} placed at pixel {x}, {y}");
        }
    }

    /// Independent rendering and collision properties; all edits persist in EGFX.
    pub fn inspector(&mut self, x: f32, y: f32, edge: u16, status: &mut String) {
        if !self.editing {
            return;
        }
        draw_rectangle(x, y, 398.0, 226.0, PANEL);
        draw_text("ARTWORK PROPERTIES", x + 8.0, y + 20.0, 18.0, GREEN);
        if button(x + 240.0, y + 2.0, 150.0, "Animate preview", self.animate) {
            self.animate = !self.animate;
        }
        let Some(index) = self
            .package
            .placements
            .iter()
            .position(|p| Some(p.id) == self.selected_placement)
        else {
            draw_text("Click artwork to select", x + 8.0, y + 54.0, 17.0, WHITE);
            return;
        };
        let old = self.package.placements[index].clone();
        let mut p = old.clone();
        if button(
            x + 245.0,
            y + 32.0,
            145.0,
            if self.transform_tab {
                "Animation / layer"
            } else {
                "Transform"
            },
            self.transform_tab,
        ) {
            self.transform_tab = !self.transform_tab;
        }
        draw_text(
            format!("#{}  X:{} Y:{}", p.id, p.x, p.y),
            x + 8.0,
            y + 48.0,
            16.0,
            WHITE,
        );
        if self.transform_tab {
            for (axis, py) in [(0, y + 66.0), (1, y + 100.0), (2, y + 134.0)] {
                let value = match axis {
                    0 => &mut p.scale_x,
                    1 => &mut p.scale_y,
                    _ => &mut p.rotation,
                };
                let fine = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
                let step = if fine {
                    1
                } else if axis == 2 {
                    15
                } else {
                    10
                };
                if button(x + 8.0, py, 42.0, "-", false) {
                    *value = if axis == 2 {
                        (*value + 360 - step) % 360
                    } else {
                        value.saturating_sub(step).max(1)
                    };
                }
                if button(x + 54.0, py, 42.0, "+", false) {
                    *value = if axis == 2 {
                        (*value + step) % 360
                    } else {
                        value.saturating_add(step).min(800)
                    };
                }
                draw_text(
                    format!(
                        "{}: {}{}",
                        ["Scale X", "Scale Y", "Rotation"][axis],
                        value,
                        if axis == 2 { " deg" } else { "%" }
                    ),
                    x + 108.0,
                    py + 20.0,
                    16.0,
                    WHITE,
                );
            }
            if button(x + 8.0, y + 168.0, 150.0, "Reset transform", false) {
                p.scale_x = 100;
                p.scale_y = 100;
                p.rotation = 0;
            }
            draw_text(
                "Shift: fine 1% / 1 degree steps",
                x + 8.0,
                y + 214.0,
                15.0,
                GRAY,
            );
        } else {
            if button(x + 8.0, y + 58.0, 124.0, "Fly over", p.order == 0) {
                p.order = 0;
            }
            if button(x + 138.0, y + 58.0, 124.0, "Fly under", p.order == 1) {
                p.order = 1;
            }
            if button(
                x + 268.0,
                y + 58.0,
                122.0,
                if p.solid { "Solid" } else { "Non-solid" },
                p.solid,
            ) {
                p.solid = !p.solid;
            }
            if button(x + 8.0, y + 92.0, 42.0, "-", false) {
                p.opacity = p.opacity.saturating_sub(16);
            }
            if button(x + 54.0, y + 92.0, 42.0, "+", false) {
                p.opacity = p.opacity.saturating_add(16);
            }
            draw_text(
                format!("Opacity {}%", u16::from(p.opacity) * 100 / 255),
                x + 105.0,
                y + 114.0,
                16.0,
                WHITE,
            );
            for (axis, pos) in [(0, x + 8.0), (1, x + 202.0)] {
                let value = if axis == 0 {
                    &mut p.frames_x
                } else {
                    &mut p.frames_y
                };
                if button(pos, y + 126.0, 36.0, "-", false) {
                    *value = value.saturating_sub(1).max(1);
                }
                if button(pos + 40.0, y + 126.0, 36.0, "+", false) {
                    *value = value.saturating_add(1).min(256);
                }
                draw_text(
                    format!("{} frames {}", if axis == 0 { "X" } else { "Y" }, value),
                    pos + 80.0,
                    y + 147.0,
                    15.0,
                    WHITE,
                );
            }
            if button(x + 8.0, y + 160.0, 42.0, "-", false) {
                p.frame_time = p.frame_time.saturating_sub(10);
            }
            if button(x + 54.0, y + 160.0, 42.0, "+", false) {
                p.frame_time = p.frame_time.saturating_add(10);
            }
            draw_text(
                format!("Cycle: {} ms", u32::from(p.frame_time) * 10),
                x + 105.0,
                y + 181.0,
                16.0,
                WHITE,
            );
        }
        let dimensions = self
            .canvas_textures
            .get(&(p.artwork as usize))
            .map(|t| (t.width() as u16, t.height() as u16));
        if p != old {
            if let Some((w, h)) = dimensions {
                if !w.is_multiple_of(p.frames_x) || !h.is_multiple_of(p.frames_y) {
                    *status = "Frame grid must divide image dimensions exactly".into();
                    return;
                }
                let bounds = transformed_bounds(
                    f32::from(w / p.frames_x) * f32::from(p.scale_x) / 100.0,
                    f32::from(h / p.frames_y) * f32::from(p.scale_y) / 100.0,
                    p.rotation,
                );
                if !fits_canvas(p.x, p.y, bounds, edge) {
                    *status = "Artwork bounds require correction before changing properties".into();
                    return;
                }
            } else if p.frames_x != old.frames_x || p.frames_y != old.frames_y {
                *status = "Artwork dimensions unavailable".into();
                return;
            }
            self.package.placements[index] = p.clone();
            self.record(Edit {
                index,
                before: Some(old.clone()),
                after: Some(p),
            });
            *status = "Artwork properties updated".into();
        }
        if self.transform_tab {
            return;
        }
        if old.order == 2 {
            draw_text(
                "Legacy order unresolved: choose fly over or under",
                x + 8.0,
                y + 214.0,
                15.0,
                ORANGE,
            );
        } else {
            draw_text(
                "Collision is authoring data; engine support pending",
                x + 8.0,
                y + 214.0,
                15.0,
                GRAY,
            );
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
            self.editing = false;
            self.open = false;
            return;
        }
        if button(570.0, 48.0, 140.0, "Edit placements", false) {
            self.placing = false;
            self.editing = true;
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
        let tail: String = self
            .path
            .chars()
            .rev()
            .take(100)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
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
        draw_text(
            format!(
                "Page {}/{} | {} images{}",
                self.page + 1,
                pages,
                self.package.artwork.len(),
                if self.dirty { " | UNSAVED" } else { "" }
            ),
            185.0,
            178.0,
            17.0,
            GREEN,
        );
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
                    let tex = Texture2D::from_rgba8(
                        small.width() as u16,
                        small.height() as u16,
                        small.as_raw(),
                    );
                    tex.set_filter(FilterMode::Nearest);
                    self.thumbnails[i] = Some(tex);
                }
            }
            let slot = i - start;
            let x = 20.0 + (slot % cols) as f32 * 130.0;
            let y = 200.0 + (slot / cols) as f32 * 112.0;
            for yy in 0..8 {
                for xx in 0..12 {
                    draw_rectangle(
                        x + xx as f32 * 10.0,
                        y + yy as f32 * 10.0,
                        10.0,
                        10.0,
                        if (xx + yy) % 2 == 0 { DARKGRAY } else { GRAY },
                    );
                }
            }
            if let Some(tex) = &self.thumbnails[i] {
                draw_texture(
                    tex,
                    x + (120.0 - tex.width()) * 0.5,
                    y + (80.0 - tex.height()) * 0.5,
                    WHITE,
                );
            }
            let short: String = art.name.chars().take(17).collect();
            draw_text(short, x, y + 98.0, 14.0, WHITE);
            draw_rectangle_lines(
                x,
                y,
                120.0,
                104.0,
                if self.selected == Some(i) { 3.0 } else { 1.0 },
                if self.selected == Some(i) { TEAL } else { GRAY },
            );
            let (mx, my) = mouse_position();
            if is_mouse_button_pressed(MouseButton::Left)
                && Rect::new(x, y, 120.0, 104.0).contains(vec2(mx, my))
            {
                self.selected = Some(i);
                self.status = art.name.clone();
            }
        }
        let y = screen_height() - 48.0;
        draw_text(self.status.as_str(), 20.0, y, 16.0, GREEN);
        if let Some(warning) = self.warnings.first() {
            draw_text(
                format!("{} warnings; first: {}", self.warnings.len(), warning),
                20.0,
                y + 22.0,
                15.0,
                ORANGE,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_eviction_protects_current_frame_and_prefers_oldest() {
        let mut used = std::collections::BTreeMap::from([(0, 3), (1, 2), (2, 4), (3, 2)]);
        assert_eq!(texture_eviction_candidate(&used, 4), Some(1));
        used.remove(&1);
        assert_eq!(texture_eviction_candidate(&used, 4), Some(3));
        used.insert(0, 4);
        used.insert(3, 4);
        assert_eq!(texture_eviction_candidate(&used, 4), None);
    }

    #[test]
    fn offscreen_culling_respects_rotated_bounds_and_viewport_edges() {
        let canvas = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert!(!intersects_canvas(
            Rect::new(100.0, 20.0, 10.0, 10.0),
            canvas
        ));
        assert!(intersects_canvas(Rect::new(99.0, 20.0, 10.0, 10.0), canvas));
        assert!(!intersects_canvas(
            Rect::new(-20.0, 20.0, 20.0, 10.0),
            canvas
        ));
        let local = transformed_bounds(10.0, 40.0, 90);
        assert!(intersects_canvas(
            Rect::new(105.0 + local.x, 20.0 + local.y, local.w, local.h),
            canvas
        ));
        assert_eq!(artwork_dimensions(b"invalid"), None);
    }

    #[test]
    fn arena_payload_cache_reuses_bytes_and_invalidates_on_history() {
        let mut browser = Browser::default();
        assert!(browser.arena_payload().unwrap().is_none());
        browser.package.artwork.push(egfx::Artwork {
            name: "test.png".into(),
            png: b"\x89PNG\r\n\x1a\n".to_vec(),
        });
        browser.cached_payload.take();
        let first = browser.arena_payload().unwrap().unwrap();
        let repeated = browser.arena_payload().unwrap().unwrap();
        assert!(Arc::ptr_eq(&first, &repeated));
        let placement = egfx::Placement {
            id: 1,
            artwork: 0,
            x: 10,
            y: 20,
            order: 0,
            opacity: 255,
            solid: false,
            frames_x: 1,
            frames_y: 1,
            frame_time: 0,
            legacy: None,
            scale_x: 100,
            scale_y: 100,
            rotation: 0,
        };
        browser.package.placements.push(placement.clone());
        browser.record(Edit {
            index: 0,
            before: None,
            after: Some(placement),
        });
        let edited = browser.arena_payload().unwrap().unwrap();
        browser.draw_order = Some(ordered_placements(&browser.package.placements));
        assert_eq!(browser.draw_order.as_deref(), Some([0usize].as_slice()));
        assert_ne!(first, edited);
        browser.undo();
        assert!(browser.draw_order.is_none());
        assert_eq!(first, browser.arena_payload().unwrap().unwrap());
        browser.redo();
        assert_eq!(edited, browser.arena_payload().unwrap().unwrap());
        browser.mark_arena_saved();
        assert_eq!(edited, browser.arena_payload().unwrap().unwrap());
    }

    #[test]
    fn placement_history_preserves_order_and_properties() {
        let mut browser = Browser::default();
        let first = egfx::Placement {
            id: 1,
            artwork: 0,
            x: 10,
            y: 20,
            order: 0,
            opacity: 255,
            solid: false,
            frames_x: 1,
            frames_y: 1,
            frame_time: 0,
            legacy: None,
            scale_x: 100,
            scale_y: 100,
            rotation: 0,
        };
        browser.package.placements.push(first.clone());
        browser.record(Edit {
            index: 0,
            before: None,
            after: Some(first.clone()),
        });
        let mut moved = first.clone();
        moved.x = 40;
        moved.solid = true;
        browser.package.placements[0] = moved.clone();
        browser.record(Edit {
            index: 0,
            before: Some(first.clone()),
            after: Some(moved.clone()),
        });
        browser.package.placements.remove(0);
        browser.record(Edit {
            index: 0,
            before: Some(moved.clone()),
            after: None,
        });
        browser.undo();
        assert_eq!(browser.package.placements, vec![moved.clone()]);
        browser.undo();
        assert_eq!(browser.package.placements, vec![first]);
        browser.undo();
        assert!(browser.package.placements.is_empty());
        browser.redo();
        browser.redo();
        assert_eq!(browser.package.placements, vec![moved]);
        browser.redo();
        assert!(browser.package.placements.is_empty());
    }
}
