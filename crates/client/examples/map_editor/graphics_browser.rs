//! Extended Graphics authoring workspace, independent of the tile palette.
use super::{blueprint, button, draw_status_text, egfx, EDGE, GREEN, INK, PANEL, TEAL};
use macroquad::prelude::*;
use std::{
    cell::OnceCell,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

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
    modal: Option<GraphicsModal>,
    pub placing: bool,
    pub editing: bool,
    imprint_drag: bool,
    history_doc_revision: Option<u64>,
    property_draft: Option<(usize, usize)>,
    artwork_properties: std::collections::BTreeMap<usize, ArtworkProperties>,
    moving: bool,
    pub(super) snap_to_grid: bool,
    placement_drag: Option<(u32, i32, i32)>,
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
    selected: Option<usize>,
    thumbnail: Option<(usize, Option<Texture2D>)>,
    dirty: bool,
    missing_association: bool,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    high_water: u32,
}

#[derive(Clone, Copy, Default)]
struct ArtworkProperties {
    order: u8,
    solid: bool,
}

impl ArtworkProperties {
    fn preset(self) -> usize {
        if self.solid {
            2
        } else {
            usize::from(self.order == 1)
        }
    }

    fn apply(&mut self, preset: usize) {
        self.solid = preset == 2;
        if !self.solid {
            self.order = preset as u8;
        }
    }
}

const ARTWORK_PROPERTIES: [&str; 3] = ["Fly over", "Fly under", "Solid"];

struct GraphicsModal {
    confirm_clear: bool,
    placement_properties: Option<Vec2>,
    background: Texture2D,
    picker: Option<GraphicsPicker>,
}

impl GraphicsModal {
    fn new(picker: Option<GraphicsPicker>) -> Self {
        Self {
            confirm_clear: false,
            placement_properties: None,
            background: Texture2D::from_image(&get_screen_data()),
            picker,
        }
    }

    fn picker(directory: &Path, save: bool, preview_after: bool, tilesets: bool) -> Self {
        let mut picker = GraphicsPicker {
            directory: PathBuf::new(),
            entries: Vec::new(),
            first: 0,
            save,
            preview_after,
            tilesets,
            filename: "graphics.egfx".into(),
            error: String::new(),
        };
        let directory = directory
            .canonicalize()
            .or_else(|_| std::env::current_dir())
            .unwrap_or_else(|_| PathBuf::from("."));
        picker.scan(directory);
        Self::new(Some(picker))
    }

    fn draw_frame(&self) -> Rect {
        draw_texture_ex(
            &self.background,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(screen_width(), screen_height())),
                flip_y: true,
                ..Default::default()
            },
        );
        let w = (screen_width() - 16.0).clamp(240.0, 520.0);
        let max_height = if self.picker.is_some() { 350.0 } else { 250.0 };
        let h = (screen_height() - 16.0).clamp(180.0, max_height);
        let bounds = Rect::new(
            (screen_width() - w) * 0.5,
            (screen_height() - h) * 0.5,
            w,
            h,
        );
        draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, PANEL);
        draw_rectangle_lines(bounds.x, bounds.y, bounds.w, bounds.h, 1.0, TEAL);
        let title = match self.picker.as_ref() {
            Some(p) if p.tilesets => "Import Tileset",
            Some(p) if p.save => "Save Extended Graphics",
            Some(_) => "Import Extended Graphics",
            None => "Extended Graphics",
        };
        draw_status_text(
            title,
            Rect::new(bounds.x + 10.0, bounds.y + 11.0, bounds.w - 98.0, 20.0),
            GREEN,
        );
        bounds
    }
}

struct GraphicsPicker {
    directory: PathBuf,
    entries: Vec<(PathBuf, bool)>,
    first: usize,
    save: bool,
    preview_after: bool,
    tilesets: bool,
    filename: String,
    error: String,
}

impl GraphicsPicker {
    fn scan(&mut self, directory: PathBuf) {
        let listing = match std::fs::read_dir(&directory) {
            Ok(listing) => listing,
            Err(error) => {
                self.error = error.to_string();
                return;
            }
        };
        self.directory = directory;
        self.first = 0;
        self.error.clear();
        self.entries = listing
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let folder = path.is_dir();
                let artwork = !self.save
                    && path.extension().is_some_and(|ext| {
                        let supported: &[&str] = if self.tilesets {
                            &["bmp", "etz"]
                        } else {
                            &["lvz", "egfx", "png"]
                        };
                        supported
                            .iter()
                            .any(|supported| ext.eq_ignore_ascii_case(supported))
                    });
                (folder || artwork).then_some((path, folder))
            })
            .collect();
        self.entries
            .sort_unstable_by(|(left, left_dir), (right, right_dir)| {
                right_dir.cmp(left_dir).then_with(|| left.cmp(right))
            });
    }

    fn draw(&mut self, bounds: Rect) -> Option<PathBuf> {
        let x = bounds.x + 8.0;
        let y = bounds.y;
        let w = bounds.w - 16.0;
        if button(x, y + 41.0, 48.0, "Up", false) {
            if let Some(parent) = self.directory.parent() {
                self.scan(parent.to_path_buf());
            }
        }
        draw_status_text(
            &self.directory.to_string_lossy(),
            Rect::new(x + 54.0, y + 45.0, w - 54.0, 18.0),
            INK,
        );
        let total = ((bounds.h - 123.0) / 26.0).floor().max(1.0) as usize;
        let max_first = self.entries.len().saturating_sub(total);
        self.first = self.first.min(max_first);
        let wheel = mouse_wheel().1;
        let list = Rect::new(x, y + 75.0, w, total as f32 * 26.0);
        if list.contains(mouse_position().into()) {
            if wheel > 0.0 {
                self.first = self.first.saturating_sub(1);
            }
            if wheel < 0.0 {
                self.first = (self.first + 1).min(max_first);
            }
        }
        let mut chosen = None;
        for (i, (path, folder)) in self.entries.iter().skip(self.first).take(total).enumerate() {
            let label = path.file_name().unwrap_or_default().to_string_lossy();
            let row = Rect::new(x, list.y + i as f32 * 26.0, w, 24.0);
            let hover = row.contains(mouse_position().into());
            if hover {
                draw_rectangle(row.x, row.y, row.w, row.h, super::CHROME);
            }
            let label = if *folder {
                format!("[Folder] {label}")
            } else {
                label.into_owned()
            };
            draw_status_text(
                &label,
                Rect::new(row.x + 4.0, row.y + 2.0, row.w - 8.0, 20.0),
                INK,
            );
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                chosen = Some((path.clone(), *folder));
            }
        }
        if let Some((path, folder)) = chosen {
            if folder {
                self.scan(path);
            } else {
                return Some(path);
            }
        }
        let footer = y + bounds.h - 38.0;
        if self.save {
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control()
                    && !matches!(ch, '/' | '\\')
                    && self.filename.len() + ch.len_utf8() < 255
                {
                    self.filename.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                self.filename.pop();
            }
            if is_key_pressed(KeyCode::Delete) {
                self.filename.clear();
            }
            draw_rectangle_lines(x, footer, w - 74.0, 28.0, 1.0, EDGE);
            draw_status_text(
                &self.filename,
                Rect::new(x + 4.0, footer + 4.0, w - 82.0, 20.0),
                INK,
            );
            if (button(x + w - 68.0, footer, 68.0, "Save", false) || is_key_pressed(KeyCode::Enter))
                && !self.filename.trim().is_empty()
            {
                return Some(self.directory.join(&self.filename).with_extension("egfx"));
            }
        } else {
            draw_status_text(
                if self.error.is_empty() {
                    if self.tilesets {
                        "Choose a BMP or ETZ tileset."
                    } else {
                        "Choose an LVZ, EGFX or PNG. Scroll for more files."
                    }
                } else {
                    &self.error
                },
                Rect::new(x, footer + 3.0, w, 20.0),
                INK,
            );
        }
        None
    }
}

// Bounds of a center-rotated rectangle relative to its unrotated top-left.
fn grid_position(x: i32, y: i32, enabled: bool) -> (i32, i32) {
    if enabled {
        (x.div_euclid(16) * 16, y.div_euclid(16) * 16)
    } else {
        (x, y)
    }
}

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
        self.thumbnail = None;
        self.property_draft = None;
        self.selected = (!self.package.artwork.is_empty()).then_some(0);
        self.selected_placement = None;
        self.preview_texture = None;
        self.placing = false;
        self.imprint_drag = false;
        self.editing = false;
        self.moving = false;
        self.placement_drag = None;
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

    pub(super) fn has_placements(&self) -> bool {
        !self.package.placements.is_empty() || self.missing_association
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
                let (package, warnings) = if ext == "lvz" {
                    egfx::Package::import_lvz(&bytes)?
                } else {
                    (
                        egfx::Package::parse(&bytes).map_err(str::to_owned)?,
                        Vec::new(),
                    )
                };
                let first_new = self.package.artwork.len();
                if self.missing_association || !self.has_graphics() {
                    self.package = package;
                    self.artwork_properties.clear();
                    self.undo.clear();
                    self.redo.clear();
                    self.history_doc_revision = None;
                    self.high_water = self
                        .package
                        .placements
                        .iter()
                        .map(|p| p.id)
                        .max()
                        .unwrap_or(0);
                    self.dirty = ext == "lvz";
                } else {
                    self.high_water = self.package.append(package, self.high_water)?;
                    self.dirty = true;
                }
                for placement in &self.package.placements {
                    self.artwork_properties
                        .entry(placement.artwork as usize)
                        .or_insert(ArtworkProperties {
                            order: if placement.order <= 1 {
                                placement.order
                            } else {
                                0
                            },
                            solid: placement.solid,
                        });
                }
                self.missing_association = false;
                self.warnings = warnings;
                self.rebuild();
                if first_new < self.package.artwork.len() {
                    self.selected = Some(first_new);
                }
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
        if ext == "png" {
            self.rebuild();
            self.selected = self.package.artwork.len().checked_sub(1);
        }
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
        self.placement_drag = None;
        self.dirty = true;
    }

    pub(super) fn retain_history_at(&mut self, revision: u64) {
        self.history_doc_revision = Some(revision);
    }

    pub(super) fn history_active(&self, revision: u64) -> bool {
        self.editing || self.placing || self.history_doc_revision == Some(revision)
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

    pub(super) fn remove_selected(&mut self, status: &mut String) {
        let Some(index) = self.selected else { return };
        match self.package.remove_unused_artwork(index) {
            Ok(()) => {
                self.artwork_properties = std::mem::take(&mut self.artwork_properties)
                    .into_iter()
                    .filter(|(i, _)| *i != index)
                    .map(|(i, props)| (if i > index { i - 1 } else { i }, props))
                    .collect();
                let references_removed = self.undo.iter().chain(&self.redo).any(|edit| {
                    edit.before
                        .iter()
                        .chain(&edit.after)
                        .any(|p| p.artwork as usize == index)
                });
                if references_removed {
                    self.undo.clear();
                    self.redo.clear();
                    self.history_doc_revision = None;
                } else {
                    for edit in self.undo.iter_mut().chain(&mut self.redo) {
                        for p in edit.before.iter_mut().chain(&mut edit.after) {
                            if p.artwork as usize > index {
                                p.artwork -= 1;
                            }
                        }
                    }
                }
                self.cached_payload.take();
                self.dirty = true;
                self.rebuild();
                self.selected = self
                    .package
                    .artwork
                    .len()
                    .checked_sub(1)
                    .map(|last| index.min(last));
                *status = "Artwork removed from this arena's graphics list".into();
            }
            Err(error) => *status = error.into(),
        }
    }

    pub(super) fn draw_remove(&mut self, x: f32, y: f32, input: bool, status: &mut String) {
        if super::panel_button(
            x,
            y,
            72.0,
            "Remove",
            false,
            input && self.selected.is_some(),
        ) {
            self.remove_selected(status);
        }
    }

    pub(super) fn draw_clear(&mut self, x: f32, y: f32, input: bool) {
        if super::panel_button(x, y, 72.0, "Clear all", false, input && self.has_graphics()) {
            let mut modal = GraphicsModal::new(None);
            modal.confirm_clear = true;
            self.modal = Some(modal);
        }
    }

    fn clear_artwork(&mut self) {
        self.package = egfx::Package::default();
        self.artwork_properties.clear();
        self.cached_payload.take();
        self.undo.clear();
        self.redo.clear();
        self.warnings.clear();
        self.history_doc_revision = None;
        self.missing_association = false;
        self.dirty = true;
        self.rebuild();
    }

    pub(super) fn draw_preview(&mut self, bounds: Rect, input: bool) -> bool {
        draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, BLACK);
        draw_rectangle_lines(bounds.x, bounds.y, bounds.w, bounds.h, 1.0, EDGE);
        let count = self.package.artwork.len();
        let arrow_y = bounds.y + (bounds.h - 28.0) * 0.5;
        let previous = super::panel_button(
            bounds.x + 4.0,
            arrow_y,
            28.0,
            "<",
            false,
            input && count > 1,
        );
        let next = super::panel_button(
            bounds.x + bounds.w - 32.0,
            arrow_y,
            28.0,
            ">",
            false,
            input && count > 1,
        );
        if let Some(mut i) = self.selected {
            if previous {
                i = (i + count - 1) % count;
            }
            if next {
                i = (i + 1) % count;
            }
            if self.selected != Some(i) {
                self.property_draft = None;
                self.selected = Some(i);
            }
            let art = &self.package.artwork[i];
            if self.thumbnail.as_ref().is_none_or(|(index, _)| *index != i) {
                let thumbnail = blueprint::decode(&art.png).ok().map(|image| {
                    let small = if image.width() > 1024 || image.height() > 1024 {
                        image::imageops::thumbnail(&image, 1024, 1024)
                    } else {
                        image
                    };
                    let texture = Texture2D::from_rgba8(
                        small.width() as u16,
                        small.height() as u16,
                        small.as_raw(),
                    );
                    texture.set_filter(FilterMode::Nearest);
                    texture
                });
                self.thumbnail = Some((i, thumbnail));
            }
            if let Some((_, Some(texture))) = &self.thumbnail {
                let scale =
                    ((bounds.h - 24.0) / texture.height()).min((bounds.w - 72.0) / texture.width());
                draw_texture_ex(
                    texture,
                    bounds.x + (bounds.w - texture.width() * scale) * 0.5,
                    bounds.y + (bounds.h - 20.0 - texture.height() * scale) * 0.5,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(texture.width() * scale, texture.height() * scale)),
                        ..Default::default()
                    },
                );
            }
            draw_status_text(
                &format!("{}/{}  {}", i + 1, count, art.name),
                Rect::new(
                    bounds.x + 38.0,
                    bounds.y + bounds.h - 19.0,
                    bounds.w - 76.0,
                    18.0,
                ),
                INK,
            );
        } else {
            draw_status_text(
                if self.package.source_lvz.is_empty() {
                    "Import an LVZ, EGFX or PNG"
                } else {
                    "No images decoded. See import details below."
                },
                Rect::new(bounds.x + 38.0, arrow_y + 5.0, bounds.w - 76.0, 18.0),
                INK,
            );
        }
        let image_area = Rect::new(bounds.x + 36.0, bounds.y, bounds.w - 72.0, bounds.h - 20.0);
        let hover =
            input && self.selected.is_some() && image_area.contains(mouse_position().into());
        if hover {
            draw_rectangle_lines(
                image_area.x,
                image_area.y,
                image_area.w,
                image_area.h,
                1.0,
                TEAL,
            );
        }
        hover && is_mouse_button_pressed(MouseButton::Left)
    }

    pub(super) fn draw_properties(&mut self, bounds: Rect, input: bool, status: &mut String) {
        draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, PANEL);
        draw_status_text(
            "Properties:",
            Rect::new(bounds.x + 6.0, bounds.y + 4.0, 78.0, 20.0),
            INK,
        );
        let input = input && self.selected.is_some();
        let x = bounds.x + 82.0;
        let y = bounds.y;
        let value_width = (bounds.w - 210.0).clamp(63.0, 128.0);
        let previous = super::panel_button(x, y, 24.0, "<", false, input);
        let next = super::panel_button(x + 26.0 + value_width, y, 24.0, ">", false, input);
        let properties = self
            .selected
            .and_then(|id| self.artwork_properties.get(&id))
            .copied()
            .unwrap_or_default();
        let mut preset = self
            .property_draft
            .filter(|&(index, _)| Some(index) == self.selected)
            .map_or_else(|| properties.preset(), |(_, preset)| preset);
        if previous {
            preset = (preset + ARTWORK_PROPERTIES.len() - 1) % ARTWORK_PROPERTIES.len();
        }
        if next {
            preset = (preset + 1) % ARTWORK_PROPERTIES.len();
        }
        let apply = super::panel_button(
            x + 54.0 + value_width,
            y,
            48.0,
            "SET",
            preset == properties.preset(),
            input,
        );
        if let Some(index) = self.selected {
            if apply {
                self.artwork_properties
                    .entry(index)
                    .or_default()
                    .apply(preset);
                self.property_draft = None;
                *status = format!(
                    "{} set for new placements of {}",
                    ARTWORK_PROPERTIES[preset], self.package.artwork[index].name
                );
            } else if previous || next {
                self.property_draft = Some((index, preset));
            }
        }
        draw_status_text(
            ARTWORK_PROPERTIES[preset],
            Rect::new(x + 30.0, y + 4.0, value_width - 7.0, 20.0),
            if self.selected.is_some() && (apply || preset == properties.preset()) {
                GREEN
            } else {
                INK
            },
        );
    }

    pub(super) fn start_imprint(&mut self, status: &mut String) {
        self.start_placement(status);
        self.imprint_drag = self.placing;
        *status = "Drag the artwork onto the map and release to place it".into();
    }

    pub(super) fn start_placement(&mut self, status: &mut String) {
        if self.selected.is_some() {
            self.placing = true;
            self.imprint_drag = false;
            self.editing = false;
            *status = "Click the map to place the selected graphic".into();
        } else {
            *status = "Import extended graphics first".into();
        }
    }

    pub(super) fn start_editing(&mut self) {
        self.placing = false;
        self.imprint_drag = false;
        self.editing = true;
    }

    pub fn cancel_tools(&mut self) {
        self.placing = false;
        self.imprint_drag = false;
        self.editing = false;
        self.moving = false;
        self.placement_drag = None;
        self.selected_placement = None;
    }

    /// Draw placed artwork, clip to the map viewport, and edit by hit testing.
    pub fn render_canvas(
        &mut self,
        canvas: Rect,
        origin: (i32, i32),
        tile_size: f32,
        edge: u16,
        input: Option<bool>,
        status: &mut String,
    ) -> bool {
        let mut changed = false;
        let move_tool = input == Some(true);
        if !move_tool || self.placing {
            self.placement_drag = None;
        }
        let scale = tile_size / 16.0;
        let (mx, my) = mouse_position();
        let inside = canvas.contains(vec2(mx, my));
        let world_x = origin.0 * 16 + ((mx - canvas.x) / scale).floor() as i32;
        let world_y = origin.1 * 16 + ((my - canvas.y) / scale).floor() as i32;
        let mut hit = None;
        let mut selected_hit = false;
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
            let local = transformed_bounds(w, h, p.rotation);
            let target = self
                .placement_drag
                .filter(|&(id, _, _)| id == p.id)
                .map(|(_, dx, dy)| (world_x.saturating_sub(dx), world_y.saturating_sub(dy)))
                .filter(|&point| point != (p.x, p.y))
                .map(|(x, y)| grid_position(x, y, self.snap_to_grid))
                .filter(|&(x, y)| inside && fits_canvas(x, y, local, edge));
            let (draw_x, draw_y) = target.unwrap_or((p.x, p.y));
            let x = canvas.x + (draw_x as f32 - origin.0 as f32 * 16.0) * scale;
            let y = canvas.y + (draw_y as f32 - origin.1 as f32 * 16.0) * scale;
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
            if (self.editing || move_tool) && self.selected_placement == Some(p.id) {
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
                selected_hit |= self.selected_placement == Some(p.id);
            }
        }
        if input.is_none() || (!self.editing && !move_tool) || self.placing {
            return false;
        }
        if selected_hit && is_mouse_button_pressed(MouseButton::Right) {
            let mut modal = GraphicsModal::new(None);
            modal.placement_properties = Some(vec2(mx, my));
            self.modal = Some(modal);
            self.placement_drag = None;
            self.moving = false;
            return false;
        }
        if is_key_pressed(KeyCode::Delete) {
            if let Some(id) = self.selected_placement.take() {
                if let Some(index) = self.package.placements.iter().position(|p| p.id == id) {
                    let before = self.package.placements.remove(index);
                    changed = true;
                    self.record(Edit {
                        index,
                        before: Some(before),
                        after: None,
                    });
                }
                self.moving = false;
                self.placement_drag = None;
                *status = format!("Deleted artwork {id}");
            }
        }
        if move_tool {
            if inside && is_mouse_button_pressed(MouseButton::Left) {
                self.selected_placement = hit;
                self.placement_drag = hit.and_then(|id| {
                    let p = self.package.placements.iter().find(|p| p.id == id)?;
                    Some((id, world_x.saturating_sub(p.x), world_y.saturating_sub(p.y)))
                });
                *status = hit.map_or_else(
                    || "No artwork selected".into(),
                    |id| format!("Artwork {id} selected; drag to move, right-click for properties"),
                );
            }
            if is_mouse_button_released(MouseButton::Left) {
                if let Some((id, dx, dy)) = self.placement_drag.take() {
                    let raw = (world_x.saturating_sub(dx), world_y.saturating_sub(dy));
                    let (x, y) = grid_position(raw.0, raw.1, self.snap_to_grid);
                    if inside && selected_size.is_some_and(|bounds| fits_canvas(x, y, bounds, edge))
                    {
                        if let Some(index) = self.package.placements.iter().position(|p| p.id == id)
                        {
                            let before = self.package.placements[index].clone();
                            if (before.x, before.y) != raw && (before.x, before.y) != (x, y) {
                                let mut after = before.clone();
                                after.x = x;
                                after.y = y;
                                self.package.placements[index] = after.clone();
                                changed = true;
                                self.record(Edit {
                                    index,
                                    before: Some(before),
                                    after: Some(after),
                                });
                                *status = format!("Artwork {id} moved to {x}, {y}");
                            }
                        }
                    }
                }
            }
            return changed;
        }
        if is_key_pressed(KeyCode::M) && self.selected_placement.is_some() {
            self.moving = true;
            *status = "Click new artwork top-left; Escape cancels".into();
        }
        if inside && is_mouse_button_pressed(MouseButton::Left) {
            if self.moving {
                let (world_x, world_y) = grid_position(world_x, world_y, self.snap_to_grid);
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
                                changed = true;
                                self.record(Edit {
                                    index,
                                    before: Some(before),
                                    after: Some(after),
                                });
                            }
                            self.moving = false;
                            self.placement_drag = None;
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
        changed
    }

    /// Pointer coordinates are converted to native world pixels, not tile indices.
    pub fn canvas_frame(
        &mut self,
        canvas: Rect,
        origin: (i32, i32),
        tile_size: f32,
        edge: u16,
        input: bool,
        status: &mut String,
    ) -> bool {
        if !self.placing {
            return false;
        }
        if is_key_pressed(KeyCode::Escape) {
            self.placing = false;
            self.imprint_drag = false;
            return false;
        }
        let dropping = self.imprint_drag && is_mouse_button_released(MouseButton::Left);
        if dropping || !is_mouse_button_down(MouseButton::Left) {
            self.imprint_drag = false;
        }
        let Some(index) = self.selected else {
            self.placing = false;
            return false;
        };
        let (mx, my) = mouse_position();
        if !input || !canvas.contains(vec2(mx, my)) {
            return false;
        }
        let scale = tile_size / 16.0;
        let x = origin.0 * 16 + ((mx - canvas.x) / scale).floor() as i32;
        let y = origin.1 * 16 + ((my - canvas.y) / scale).floor() as i32;
        let (x, y) = grid_position(x, y, self.snap_to_grid);
        let mx = canvas.x + (x as f32 - origin.0 as f32 * 16.0) * scale;
        let my = canvas.y + (y as f32 - origin.1 as f32 * 16.0) * scale;
        let Some(tex) = self.texture_for_selected() else {
            *status = "Artwork preview unavailable".into();
            return false;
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
        if dropping || (!self.imprint_drag && is_mouse_button_pressed(MouseButton::Left)) {
            let limit = i32::from(edge) * 16;
            if x < 0 || y < 0 || x + w as i32 > limit || y + h as i32 > limit {
                *status = "Artwork would exceed canvas".into();
                return false;
            }
            let Some(id) = self.high_water.checked_add(1) else {
                *status = "Placement identity exhausted".into();
                return false;
            };
            let properties = self
                .artwork_properties
                .get(&index)
                .copied()
                .unwrap_or_default();
            self.package.placements.push(egfx::Placement {
                id,
                artwork: index as u32,
                x,
                y,
                order: properties.order,
                opacity: 255,
                solid: properties.solid,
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
                return false;
            }
            self.high_water = id;
            self.selected_placement = Some(id);
            let index = self.package.placements.len() - 1;
            self.record(Edit {
                index,
                before: None,
                after: Some(self.package.placements[index].clone()),
            });
            self.placing = false;
            self.imprint_drag = false;
            *status = format!("Artwork {id} placed at pixel {x}, {y}");
            return true;
        }
        false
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

    pub(super) fn browse(
        &mut self,
        asset_root: &Path,
        save: bool,
        preview_after: bool,
        status: &mut String,
    ) {
        let directory = Path::new(&self.path)
            .parent()
            .filter(|p| p.is_dir())
            .unwrap_or(asset_root);
        #[cfg(target_os = "windows")]
        {
            let filter = if save {
                "Extended Graphics (*.egfx)|*.egfx"
            } else {
                "Legacy LVZ (*.lvz)|*.lvz|Extended graphics and PNG (*.egfx;*.png)|*.egfx;*.png|All supported files (*.lvz;*.egfx;*.png)|*.lvz;*.egfx;*.png"
            };
            let title = if save {
                "Save Extended Graphics"
            } else {
                "Import Extended Graphics"
            };
            match super::browse_file(&directory.to_string_lossy(), save, filter, "egfx", title) {
                Ok(Some(path)) => self.apply_path(path, save, preview_after, status),
                Ok(None) => {}
                Err(error) => {
                    *status = format!("File dialog unavailable: {error}");
                    self.modal = Some(GraphicsModal::picker(directory, save, preview_after, false));
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            *status = "Choose a graphics file or folder".into();
            self.modal = Some(GraphicsModal::picker(directory, save, preview_after, false));
        }
    }

    pub(super) fn browse_tileset(
        &mut self,
        directory: &Path,
        status: &mut String,
    ) -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        match super::browse_file(
            &directory.to_string_lossy(),
            false,
            "Tilesets (*.bmp;*.etz)|*.bmp;*.etz",
            "bmp",
            "Import Tileset",
        ) {
            Ok(path) => return path.map(PathBuf::from),
            Err(error) => *status = format!("File dialog unavailable: {error}"),
        }
        #[cfg(not(target_os = "windows"))]
        {
            *status = "Choose a BMP or ETZ tileset".into();
        }
        self.modal = Some(GraphicsModal::picker(directory, false, false, true));
        None
    }

    fn apply_path(&mut self, path: String, save: bool, preview_after: bool, status: &mut String) {
        let previous = std::mem::replace(&mut self.path, path);
        let result = if save { self.save() } else { self.load() };
        match result {
            Ok(()) => {
                status.clone_from(&self.status);
                if let Some(warning) = self.warnings.first().filter(|_| !save) {
                    status.push_str(" | ");
                    status.push_str(warning);
                }
                if !save && preview_after {
                    self.open_preview();
                }
            }
            Err(error) => {
                self.path = previous;
                *status = error;
            }
        }
    }

    pub(super) fn open_preview(&mut self) {
        self.modal = Some(GraphicsModal::new(None));
    }

    pub(super) fn modal_open(&self) -> bool {
        self.modal.is_some()
    }

    fn draw_placement_properties(
        &mut self,
        background: &Texture2D,
        pointer: Vec2,
        revision: u64,
        status: &mut String,
    ) -> bool {
        let Some(index) = self
            .package
            .placements
            .iter()
            .position(|p| Some(p.id) == self.selected_placement)
        else {
            return false;
        };
        let before = self.package.placements[index].clone();
        let bounds = Rect::new(
            pointer.x.min((screen_width() - 176.0).max(0.0)),
            pointer.y.min((screen_height() - 123.0).max(0.0)),
            176.0,
            123.0,
        );
        draw_texture_ex(
            background,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(screen_width(), screen_height())),
                flip_y: true,
                ..Default::default()
            },
        );
        draw_rectangle(bounds.x, bounds.y, bounds.w, bounds.h, PANEL);
        draw_rectangle_lines(bounds.x, bounds.y, bounds.w, bounds.h, 1.0, EDGE);
        draw_status_text(
            "Properties",
            Rect::new(bounds.x + 8.0, bounds.y + 6.0, 160.0, 20.0),
            GREEN,
        );
        let mut properties = ArtworkProperties {
            order: before.order,
            solid: before.solid,
        };
        for (preset, label) in ARTWORK_PROPERTIES.iter().enumerate() {
            if button(
                bounds.x + 4.0,
                bounds.y + 30.0 + preset as f32 * 30.0,
                168.0,
                label,
                if preset == 2 {
                    before.solid
                } else {
                    !before.solid && before.order == preset as u8
                },
            ) {
                properties.apply(preset);
                let after = egfx::Placement {
                    order: properties.order,
                    solid: properties.solid,
                    ..before.clone()
                };
                if before != after {
                    self.package.placements[index] = after.clone();
                    self.record(Edit {
                        index,
                        before: Some(before),
                        after: Some(after),
                    });
                    self.retain_history_at(revision);
                }
                *status = format!("Artwork properties updated to {label}");
                return false;
            }
        }
        !is_key_pressed(KeyCode::Escape)
            && !(is_mouse_button_pressed(MouseButton::Left)
                && !bounds.contains(mouse_position().into()))
    }

    pub(super) fn modal_frame(&mut self, revision: u64, status: &mut String) -> Option<PathBuf> {
        let mut modal = self.modal.take()?;
        if let Some(pointer) = modal.placement_properties {
            if self.draw_placement_properties(&modal.background, pointer, revision, status) {
                self.modal = Some(modal);
            }
            return None;
        }
        let bounds = modal.draw_frame();
        if is_key_pressed(KeyCode::Escape)
            || button(
                bounds.x + bounds.w - 80.0,
                bounds.y + 8.0,
                72.0,
                "Close",
                false,
            )
        {
            return None;
        }

        if modal.confirm_clear {
            draw_status_text(
                "Clear every image and placed graphic from this map?",
                Rect::new(bounds.x + 12.0, bounds.y + 58.0, bounds.w - 24.0, 20.0),
                INK,
            );
            if button(bounds.x + 12.0, bounds.y + 94.0, 100.0, "Clear all", false) {
                self.clear_artwork();
                *status = "Extended Graphics cleared from this map".into();
                return None;
            }
            if button(bounds.x + 120.0, bounds.y + 94.0, 80.0, "Cancel", false) {
                return None;
            }
            self.modal = Some(modal);
            return None;
        }
        if let Some(picker) = &mut modal.picker {
            if let Some(path) = picker.draw(bounds) {
                if picker.tilesets {
                    return Some(path);
                }
                self.apply_path(
                    path.to_string_lossy().into_owned(),
                    picker.save,
                    picker.preview_after,
                    status,
                );
                return None;
            }
        } else {
            let preview = Rect::new(
                bounds.x + 10.0,
                bounds.y + 43.0,
                bounds.w - 20.0,
                bounds.h - 83.0,
            );
            let activated = self.draw_preview(preview, true);
            self.draw_properties(
                Rect::new(preview.x, preview.y + preview.h + 2.0, preview.w, 28.0),
                true,
                status,
            );
            self.draw_remove(bounds.x + bounds.w - 156.0, bounds.y + 8.0, true, status);
            self.draw_clear(bounds.x + bounds.w - 232.0, bounds.y + 8.0, true);
            if self.modal.is_some() {
                return None;
            }
            if activated {
                self.start_imprint(status);
                return None;
            }
        }

        self.modal = Some(modal);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_artwork_presets_is_idempotent() {
        let mut properties = ArtworkProperties::default();
        properties.apply(1);
        properties.apply(2);
        properties.apply(2);
        assert_eq!(
            (properties.preset(), properties.order, properties.solid),
            (2, 1, true)
        );

        properties.apply(0);
        assert_eq!(
            (properties.preset(), properties.order, properties.solid),
            (0, 0, false)
        );
    }

    #[test]
    fn grid_snap_uses_the_containing_tile_and_can_be_disabled() {
        assert_eq!(grid_position(31, 50, true), (16, 48));
        assert_eq!(grid_position(-1, 16, true), (-16, 16));
        assert_eq!(grid_position(31, 50, false), (31, 50));
    }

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
