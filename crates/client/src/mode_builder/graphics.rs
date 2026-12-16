//! Extended graphics files and their previews in the arena graphics editor.

use crate::art::{self, Sheet};
use macroquad::prelude::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

const ROOT: &str = "extended graphics";
// Eight frames, held for 80 ms each. The source sheet has no timing.
const LOOP_TICKS: u32 = 64;

pub use modes::baseduel::GraphicSlot as Assignment;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Asset {
    pub folder: String,
    pub file: String,
}

impl Asset {
    pub fn from_choice(text: &str) -> Option<Self> {
        let (folder, file) = text.split_once('/')?;
        (valid_name(folder) && valid_name(file) && is_png(file)).then(|| Self {
            folder: folder.to_owned(),
            file: file.to_owned(),
        })
    }

    pub fn choice(&self) -> String {
        format!("{}/{}", self.folder, self.file)
    }

    pub fn name(&self) -> &str {
        Path::new(&self.file)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(&self.file)
    }

    pub fn uses_digits(&self) -> bool {
        is_digit_sheet(&self.file)
    }

    fn path(&self, base: &Path) -> PathBuf {
        base.join(ROOT).join(&self.folder).join(&self.file)
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

/// A counter's digits: always at least two, with a leading zero ("05";
/// owner, 2026-12-15, for every mode and every digit sheet).
pub fn number_text(value: u32) -> String {
    format!("{value:02}")
}

pub(super) fn is_digit_sheet(file: &str) -> bool {
    file.to_ascii_lowercase().ends_with(".digits.png")
}

fn is_png(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
}

pub(super) struct Folder {
    pub name: String,
    pub files: Vec<String>,
}

pub(super) fn folders(base: &Path) -> Vec<Folder> {
    fn entries(path: &Path) -> Vec<(String, bool)> {
        let mut names: Vec<_> = std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let kind = entry.file_type().ok()?;
                let name = entry.file_name().into_string().ok()?;
                (valid_name(&name) && (kind.is_dir() || kind.is_file()))
                    .then_some((name, kind.is_dir()))
            })
            .collect();
        names.sort_by_cached_key(|(name, _)| name.to_lowercase());
        names
    }

    let root = base.join(ROOT);
    entries(&root)
        .into_iter()
        .filter(|(_, dir)| *dir)
        .map(|(name, _)| Folder {
            files: entries(&root.join(&name))
                .into_iter()
                .filter(|(file, dir)| !dir && is_png(file))
                .map(|(file, _)| file)
                .collect(),
            name,
        })
        .collect()
}

pub(super) struct Browser {
    pub folders: Vec<Folder>,
    pub folder: Option<usize>,
    pub file: Option<usize>,
    pub scroll: [usize; 2],
    pub confirm_clear: bool,
    pub preview: Option<Graphic>,
    pub countdown_preview: Option<(u32, Instant)>,
}

impl Browser {
    pub fn new(base: &Path, selected: Option<&Asset>) -> Self {
        let folders = folders(base);
        let folder = selected.and_then(|asset| folders.iter().position(|f| f.name == asset.folder));
        let file = selected.and_then(|asset| {
            folders
                .get(folder?)?
                .files
                .iter()
                .position(|f| *f == asset.file)
        });
        Self {
            folders,
            folder,
            file,
            scroll: [0; 2],
            confirm_clear: false,
            preview: None,
            countdown_preview: None,
        }
    }

    pub fn current_folder(&self) -> Option<&Folder> {
        self.folders.get(self.folder?)
    }

    pub fn selected_file(&self) -> Option<&str> {
        self.current_folder()?
            .files
            .get(self.file?)
            .map(String::as_str)
    }

    pub fn selected(&self) -> Option<Asset> {
        Some(Asset {
            folder: self.current_folder()?.name.clone(),
            file: self.selected_file()?.to_owned(),
        })
    }
}

pub(crate) struct Graphic {
    sheet: Sheet,
    texture: Texture2D,
}

impl Graphic {
    pub(super) fn load(base: &Path, asset: &Asset) -> Result<Self, String> {
        let bytes = std::fs::read(asset.path(base))
            .map_err(|_| format!("Couldn't load {} as a PNG (4096 px max).", asset.choice()))?;
        Self::from_bytes(&asset.choice(), &bytes)
    }

    /// A picture named `name` (`folder/file`; `.digits.png`: ten digit
    /// cells) from its PNG bytes.
    pub fn from_bytes(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let mut image = art::decode(bytes)
            .filter(|i| i.width <= 4096 && i.height <= 4096)
            .ok_or_else(|| format!("Couldn't load {name} as a PNG (4096 px max)."))?;
        // The pilot's 192 x 96 sheet has eight 48 x 48 frames. Other
        // dimensions are shown as a single image.
        let (columns, rows) = if is_digit_sheet(name) {
            if image.width < 10 || !image.width.is_multiple_of(10) {
                let short = name.rsplit('/').next().unwrap_or(name);
                let short = short.strip_suffix(".png").unwrap_or(short);
                return Err(format!("{short} needs ten equal digit cells, 0 through 9."));
            }
            (10, 1)
        } else if (image.width, image.height) == (192, 96) {
            (4, 2)
        } else {
            (1, 1)
        };
        image.black_to_transparent();
        let texture = crate::texture(&image);
        Ok(Self {
            sheet: Sheet {
                image,
                columns,
                rows,
            },
            texture,
        })
    }

    fn frame_rect(&self, tick: u64) -> (u32, u32, u32, u32) {
        self.sheet
            .frame_rect(art::animation_frame(tick, self.sheet.frames(), LOOP_TICKS))
    }

    pub fn draw_preview(&self, x: f32, y: f32, max_size: f32, seconds: u32) {
        if self.sheet.columns == 10 {
            self.draw_number(seconds, x + max_size / 2.0, y, max_size / 2.0, max_size);
            return;
        }
        let (sx, sy, width, height) = self.frame_rect((get_time() * 100.0) as u64);
        let size = vec2(width as f32, height as f32);
        let scale = (max_size / size.max_element()).min(1.0);
        draw_texture_ex(
            &self.texture,
            x,
            y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(sx as f32, sy as f32, size.x, size.y)),
                dest_size: Some(size * scale),
                ..Default::default()
            },
        );
    }

    pub fn draw_number(&self, value: u32, center: f32, top: f32, max_width: f32, max_height: f32) {
        let number = number_text(value);
        let (width, height) = self.sheet.frame_size();
        let size = vec2(width as f32, height as f32);
        let scale = (max_width / (size.x * number.len() as f32))
            .min(max_height / size.y)
            .min(1.0);
        let step = size.x * scale;
        let left = center - step * number.len() as f32 / 2.0;
        for (index, digit) in number.bytes().enumerate() {
            let (sx, sy, _, _) = self.sheet.frame_rect(u32::from(digit - b'0'));
            draw_texture_ex(
                &self.texture,
                (left + index as f32 * step).round(),
                top,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(sx as f32, sy as f32, size.x, size.y)),
                    dest_size: Some(size * scale),
                    ..Default::default()
                },
            );
        }
    }

    pub fn draw_banner(&self, elapsed: f64, width: f32, top: f32) {
        let (sx, sy, w, h) = self.frame_rect((elapsed * 100.0) as u64);
        let size = vec2(w as f32, h as f32);
        let scale = (width * 0.8 / size.x)
            .min(crate::view::ui_h() * 0.18 / size.y)
            .min(1.0);
        draw_texture_ex(
            &self.texture,
            ((width - size.x * scale) / 2.0).round(),
            top,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(sx as f32, sy as f32, size.x, size.y)),
                dest_size: Some(size * scale),
                ..Default::default()
            },
        );
    }

    pub fn draw_world(&self, tiles: &BTreeSet<(i64, i64)>, cam: (f32, f32), tick: u64) {
        let frame = self.frame_rect(tick);
        let (width, height) = (frame.2 as f32, frame.3 as f32);
        let (world_w, world_h) = (crate::view::world_w(), crate::view::world_h());
        for &(tile_x, tile_y) in tiles {
            let (x, y) = crate::to_screen(
                cam,
                tile_x as f32 * 16.0 + 8.0 - width / 2.0,
                tile_y as f32 * 16.0 + 8.0 - height / 2.0,
            );
            if x + width > 0.0 && x < world_w && y + height > 0.0 && y < world_h {
                crate::draw_map_sub(&self.texture, x, y, frame);
            }
        }
    }
}

#[cfg(test)]
mod number_tests {
    use super::*;

    #[test]
    fn digit_sheets_always_show_leading_zeros() {
        // Owner, 2026-12-15: game-wide, a counter shows "05", not "5".
        assert_eq!(number_text(5), "05");
        assert_eq!(number_text(0), "00");
        assert_eq!(number_text(10), "10");
        assert_eq!(number_text(123), "123");
    }
}
