//! Native extension atlas. Legacy artwork remains in its original atlas.
pub const COLUMNS: u16 = 19;
pub const TILE: u16 = 16;
pub const FIRST_NATIVE: u16 = 256;
const WIDTH: u16 = COLUMNS * TILE;
const MAX_ROWS: u16 = 128;

use std::collections::BTreeMap;

/// Optional authoring overrides. Absence preserves the legacy tile behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Properties {
    // 0 = inherit, 1 = passable, 2 = solid.
    pub collision: u8,
    // 0 = normal, 1 = below ships, 2 = above ships.
    pub order: u8,
    pub opacity: u8,
    pub material: u16,
}

impl Default for Properties {
    fn default() -> Self {
        Self {
            collision: 0,
            order: 0,
            opacity: 255,
            material: 0,
        }
    }
}

#[derive(Clone, Default)]
pub struct Extension {
    pub rows: u16,
    pub pixels: Vec<u8>,
    // Original 19x10 BMP bytes, when provided. Empty uses the map's base artwork.
    pub base_bmp: Vec<u8>,
    pub properties: BTreeMap<u16, Properties>,
}

/// Reversible atlas edits. Only appended rows or a single changed tile are
/// copied, never the full base BMP or the entire atlas.
#[derive(Clone)]
enum Edit {
    Properties {
        id: u16,
        before: Properties,
        after: Properties,
    },
    Append {
        before_rows: u16,
        after_rows: u16,
        pixels: Vec<u8>,
    },
    Replace {
        id: u16,
        before: image::RgbaImage,
        after: image::RgbaImage,
    },
}

#[derive(Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl History {
    fn record(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
    }

    pub fn properties(
        &mut self,
        atlas: &mut Extension,
        id: u16,
        after: Properties,
    ) -> Result<(), &'static str> {
        let before = atlas.properties.get(&id).copied().unwrap_or_default();
        atlas.set_properties(id, after)?;
        if before != after {
            self.record(Edit::Properties { id, before, after });
        }
        Ok(())
    }

    pub fn append(
        &mut self,
        atlas: &mut Extension,
        image: &image::RgbaImage,
    ) -> Result<(u16, u16), &'static str> {
        let before_rows = atlas.rows;
        let (first, count) = atlas.append_sheet(image)?;
        let pixels = atlas.pixels[Extension::pixel_len(before_rows)..].to_vec();
        self.record(Edit::Append {
            before_rows,
            after_rows: atlas.rows,
            pixels,
        });
        Ok((first, count))
    }

    pub fn replace(
        &mut self,
        atlas: &mut Extension,
        id: u16,
        after: &image::RgbaImage,
    ) -> Result<(), &'static str> {
        let before = atlas.tile_image(id)?;
        atlas.replace_tile(id, after)?;
        if before != *after {
            self.record(Edit::Replace {
                id,
                before,
                after: after.clone(),
            });
        }
        Ok(())
    }

    pub fn undo(
        &mut self,
        atlas: &mut Extension,
        used: impl IntoIterator<Item = u16>,
    ) -> Result<bool, &'static str> {
        let Some(edit) = self.undo.last() else {
            return Ok(false);
        };
        if let Edit::Append { before_rows, .. } = edit {
            let cutoff = FIRST_NATIVE + before_rows * COLUMNS;
            if used.into_iter().any(|id| id >= cutoff)
                || atlas.properties.keys().any(|&id| id >= cutoff)
            {
                return Err("Remove map tiles using the appended rows before undoing their import");
            }
        }
        Self::apply(atlas, edit, false)?;
        self.redo.push(self.undo.pop().unwrap());
        Ok(true)
    }

    pub fn redo(&mut self, atlas: &mut Extension) -> Result<bool, &'static str> {
        let Some(edit) = self.redo.last() else {
            return Ok(false);
        };
        Self::apply(atlas, edit, true)?;
        self.undo.push(self.redo.pop().unwrap());
        Ok(true)
    }

    fn apply(atlas: &mut Extension, edit: &Edit, forward: bool) -> Result<(), &'static str> {
        match edit {
            Edit::Properties { id, before, after } => {
                atlas.set_properties(*id, if forward { *after } else { *before })
            }
            Edit::Replace { id, before, after } => {
                atlas.replace_tile(*id, if forward { after } else { before })
            }
            Edit::Append {
                before_rows,
                after_rows,
                pixels,
            } => {
                if forward {
                    if atlas.rows != *before_rows {
                        return Err("Atlas history no longer matches");
                    }
                    atlas.pixels.extend_from_slice(pixels);
                    atlas.rows = *after_rows;
                } else {
                    if atlas.rows != *after_rows {
                        return Err("Atlas history no longer matches");
                    }
                    atlas.pixels.truncate(Extension::pixel_len(*before_rows));
                    atlas.rows = *before_rows;
                }
                Ok(())
            }
        }
    }
}

impl Extension {
    pub fn tile_image(&self, id: u16) -> Result<image::RgbaImage, &'static str> {
        let (x, y) = self.rect(id).ok_or("Unknown extended tile")?;
        let mut image = image::RgbaImage::new(u32::from(TILE), u32::from(TILE));
        for row in 0..usize::from(TILE) {
            let from = ((usize::from(y) + row) * usize::from(WIDTH) + usize::from(x)) * 4;
            let to = row * usize::from(TILE) * 4;
            image.as_mut()[to..to + usize::from(TILE) * 4]
                .copy_from_slice(&self.pixels[from..from + usize::from(TILE) * 4]);
        }
        Ok(image)
    }

    /// Reusable libraries preserve all authored tiles and overrides, even
    /// when none of those tiles are currently placed in an arena.
    pub fn library_bytes(
        &self,
        fallback_bmp: &[u8],
    ) -> Result<(&'static str, Vec<u8>), &'static str> {
        let mut atlas = self.clone();
        if atlas.base_bmp.is_empty() {
            atlas.base_bmp = Self::from_bmp(fallback_bmp.to_vec())?.base_bmp;
        }
        if atlas.rows > 0 || !atlas.properties.is_empty() {
            Ok(("etz", atlas.encode()?))
        } else {
            Ok(("bmp", atlas.base_bmp))
        }
    }
    pub fn from_bmp(bytes: Vec<u8>) -> Result<Self, &'static str> {
        if bytes.len() > 16 * 1024 * 1024 || !bytes.starts_with(b"BM") {
            return Err("Invalid BMP tileset");
        }
        let reader =
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Bmp);
        if reader
            .into_dimensions()
            .map_err(|_| "Invalid BMP dimensions")?
            != (u32::from(WIDTH), 160)
        {
            return Err("Legacy tileset must be 304 x 160 pixels");
        }
        image::load_from_memory_with_format(&bytes, image::ImageFormat::Bmp)
            .map_err(|_| "Invalid BMP pixels")?;
        Ok(Self {
            base_bmp: bytes,
            ..Self::default()
        })
    }

    /// Append a tile-aligned PNG sheet, packed left to right into fresh
    /// 19-column rows. Existing IDs and pixels never move.
    pub fn append_sheet(&mut self, image: &image::RgbaImage) -> Result<(u16, u16), &'static str> {
        let (w, h) = image.dimensions();
        let tile = u32::from(TILE);
        if w == 0 || h == 0 || !w.is_multiple_of(tile) || !h.is_multiple_of(tile) {
            return Err("PNG dimensions must be multiples of 16");
        }
        let cols = w / tile;
        let count = cols.checked_mul(h / tile).ok_or("Too many tiles")?;
        let added = count.div_ceil(u32::from(COLUMNS));
        if u32::from(self.rows) + added > u32::from(MAX_ROWS) {
            return Err("Extended tileset exceeds 128 rows");
        }
        let first = FIRST_NATIVE + self.rows * COLUMNS;
        let new_rows = self.rows + added as u16;
        self.pixels.resize(Self::pixel_len(new_rows), 0);
        self.rows = new_rows;
        for index in 0..count {
            let sx = (index % cols) * tile;
            let sy = (index / cols) * tile;
            let id = first + index as u16;
            let (dx, dy) = self.rect(id).unwrap();
            for y in 0..tile {
                for x in 0..tile {
                    let at = ((usize::from(dy) + y as usize) * usize::from(WIDTH)
                        + usize::from(dx)
                        + x as usize)
                        * 4;
                    self.pixels[at..at + 4].copy_from_slice(&image.get_pixel(sx + x, sy + y).0);
                }
            }
        }
        Ok((first, count as u16))
    }

    /// Replace one existing extended tile without changing its identity or properties.
    pub fn replace_tile(&mut self, id: u16, image: &image::RgbaImage) -> Result<(), &'static str> {
        if image.dimensions() != (u32::from(TILE), u32::from(TILE)) {
            return Err("Replacement artwork must be exactly 16 x 16");
        }
        let (dx, dy) = self.rect(id).ok_or("Select an existing extended tile")?;
        for y in 0..usize::from(TILE) {
            let at = ((usize::from(dy) + y) * usize::from(WIDTH) + usize::from(dx)) * 4;
            let source = y * usize::from(TILE) * 4;
            self.pixels[at..at + usize::from(TILE) * 4]
                .copy_from_slice(&image.as_raw()[source..source + usize::from(TILE) * 4]);
        }
        Ok(())
    }

    fn pixel_len(rows: u16) -> usize {
        usize::from(WIDTH) * usize::from(rows) * usize::from(TILE) * 4
    }

    fn valid_tile(&self, id: u16) -> bool {
        (1..=190).contains(&id) || self.rect(id).is_some()
    }

    pub fn set_properties(&mut self, id: u16, value: Properties) -> Result<(), &'static str> {
        if !self.valid_tile(id) || value.collision > 2 || value.order > 2 {
            return Err("Invalid extended tile properties");
        }
        if value == Properties::default() {
            self.properties.remove(&id);
        } else {
            self.properties.insert(id, value);
        }
        Ok(())
    }

    pub fn requires_etz(&self, used: impl IntoIterator<Item = u16>) -> bool {
        used.into_iter()
            .any(|id| id >= FIRST_NATIVE || self.properties.contains_key(&id))
    }

    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        if self.rows > MAX_ROWS
            || self.pixels.len() != Self::pixel_len(self.rows)
            || self.base_bmp.len() > 16 * 1024 * 1024
            || (!self.base_bmp.is_empty() && !self.base_bmp.starts_with(b"BM"))
            || self.properties.len() > 4096
        {
            return Err("Invalid ETZ atlas");
        }
        let mut out = b"ETZ\0".to_vec();
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&self.rows.to_le_bytes());
        out.extend_from_slice(&(self.base_bmp.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.properties.len() as u16).to_le_bytes());
        out.extend_from_slice(&self.base_bmp);
        out.extend_from_slice(&self.pixels);
        for (&id, p) in &self.properties {
            if !self.valid_tile(id) || p.collision > 2 || p.order > 2 || *p == Properties::default()
            {
                return Err("Invalid ETZ property record");
            }
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&[p.collision, p.order, p.opacity]);
            out.extend_from_slice(&p.material.to_le_bytes());
        }
        Ok(out)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 8 || !bytes.starts_with(b"ETZ\0") {
            return Err("Invalid ETZ header");
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        let rows = u16::from_le_bytes([bytes[6], bytes[7]]);
        if rows > MAX_ROWS {
            return Err("Invalid ETZ row count");
        }
        let expected = Self::pixel_len(rows);
        if version == 1 {
            if rows == 0 || bytes.len() - 8 != expected {
                return Err("Invalid ETZ v1 pixel length");
            }
            return Ok(Self {
                rows,
                pixels: bytes[8..].to_vec(),
                ..Self::default()
            });
        }
        if version != 2 || bytes.len() < 14 {
            return Err("Unsupported ETZ version");
        }
        let bmp_size = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let count = usize::from(u16::from_le_bytes(bytes[12..14].try_into().unwrap()));
        if bmp_size > 16 * 1024 * 1024
            || count > 4096
            || bytes.len() != 14 + bmp_size + expected + count * 7
        {
            return Err("Invalid ETZ payload length");
        }
        let end = 14 + bmp_size;
        let mut atlas = Self {
            rows,
            base_bmp: bytes[14..end].to_vec(),
            pixels: bytes[end..end + expected].to_vec(),
            properties: BTreeMap::new(),
        };
        if !atlas.base_bmp.is_empty() {
            Self::from_bmp(atlas.base_bmp.clone())?;
        }
        for record in bytes[end + expected..].as_chunks::<7>().0 {
            let id = u16::from_le_bytes([record[0], record[1]]);
            let p = Properties {
                collision: record[2],
                order: record[3],
                opacity: record[4],
                material: u16::from_le_bytes([record[5], record[6]]),
            };
            if atlas.properties.contains_key(&id) || p == Properties::default() {
                return Err("Duplicate or empty ETZ property record");
            }
            atlas.set_properties(id, p)?;
        }
        Ok(atlas)
    }

    pub fn rect(&self, id: u16) -> Option<(u16, u16)> {
        let index = id.checked_sub(FIRST_NATIVE)?;
        if index >= self.rows * COLUMNS {
            return None;
        }
        Some(((index % COLUMNS) * TILE, (index / COLUMNS) * TILE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_and_replace_preserve_existing_tile_ids() {
        let mut atlas = Extension::default();
        let first = image::RgbaImage::from_pixel(32, 16, image::Rgba([10, 20, 30, 255]));
        assert_eq!(atlas.append_sheet(&first).unwrap(), (256, 2));
        let second = image::RgbaImage::from_pixel(16, 16, image::Rgba([50, 60, 70, 255]));
        assert_eq!(atlas.append_sheet(&second).unwrap(), (275, 1));
        assert_eq!(atlas.rect(256), Some((0, 0)));
        assert_eq!(&atlas.pixels[..4], &[10, 20, 30, 255]);
        atlas.replace_tile(256, &second).unwrap();
        assert_eq!(&atlas.pixels[..4], &[50, 60, 70, 255]);
        assert!(atlas.append_sheet(&image::RgbaImage::new(17, 16)).is_err());
        assert!(atlas.replace_tile(1, &second).is_err());
        let parsed = Extension::parse(&atlas.encode().unwrap()).unwrap();
        assert_eq!(parsed.pixels, atlas.pixels);
    }

    #[test]
    fn history_blocks_dangling_tiles_and_restores_artwork() {
        let mut atlas = Extension::default();
        let mut history = History::default();
        let red = image::RgbaImage::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]));
        let blue = image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 255, 255]));
        history.append(&mut atlas, &red).unwrap();
        history.replace(&mut atlas, 256, &blue).unwrap();
        let custom = Properties {
            collision: 2,
            ..Properties::default()
        };
        history.properties(&mut atlas, 256, custom).unwrap();
        assert!(history.undo(&mut atlas, [256]).unwrap());
        assert!(!atlas.properties.contains_key(&256));
        assert!(history.undo(&mut atlas, [256]).unwrap());
        assert_eq!(atlas.tile_image(256).unwrap(), red);
        assert!(history.undo(&mut atlas, [256]).is_err());
        assert!(history.undo(&mut atlas, []).unwrap());
        assert_eq!(atlas.rows, 0);
        assert!(history.redo(&mut atlas).unwrap());
        assert!(history.redo(&mut atlas).unwrap());
        assert!(history.redo(&mut atlas).unwrap());
        assert_eq!(atlas.tile_image(256).unwrap(), blue);
        assert_eq!(atlas.properties.get(&256), Some(&custom));
    }

    #[test]
    fn library_format_preserves_unused_artwork_and_overrides() {
        let image = image::RgbImage::new(304, 160);
        let mut bmp = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bmp, image::ImageFormat::Bmp).unwrap();
        let bmp = bmp.into_inner();
        let mut atlas = Extension::default();
        let (ext, bytes) = atlas.library_bytes(&bmp).unwrap();
        assert_eq!(ext, "bmp");
        assert_eq!(bytes, bmp);
        atlas
            .set_properties(
                1,
                Properties {
                    collision: 2,
                    ..Properties::default()
                },
            )
            .unwrap();
        let (ext, bytes) = atlas.library_bytes(&bmp).unwrap();
        assert_eq!(ext, "etz");
        assert_eq!(Extension::parse(&bytes).unwrap().base_bmp, bmp);
        atlas.set_properties(1, Properties::default()).unwrap();
        atlas.append_sheet(&image::RgbaImage::new(16, 16)).unwrap();
        assert_eq!(atlas.library_bytes(&bmp).unwrap().0, "etz");
        assert!(!atlas.requires_etz([1, 2]));
    }

    #[test]
    fn property_only_atlas_and_usage_roundtrip() {
        let mut atlas = Extension::default();
        let custom = Properties {
            collision: 2,
            order: 1,
            opacity: 170,
            material: 3,
        };
        atlas.set_properties(42, custom).unwrap();
        assert!(!atlas.requires_etz([1, 2, 3]));
        assert!(atlas.requires_etz([42]));
        assert!(atlas.requires_etz([256]));
        let encoded = atlas.encode().unwrap();
        let parsed = Extension::parse(&encoded).unwrap();
        assert_eq!(parsed.rows, 0);
        assert_eq!(parsed.properties.get(&42), Some(&custom));
        atlas.set_properties(42, Properties::default()).unwrap();
        assert!(!atlas.requires_etz([42]));
    }

    #[test]
    fn extension_rows_preserve_native_id_order() {
        let mut bytes = b"ETZ\0".to_vec();
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.resize(8 + usize::from(WIDTH) * 32 * 4, 0);
        let atlas = Extension::parse(&bytes).unwrap();
        assert_eq!(atlas.rect(255), None);
        assert_eq!(atlas.rect(256), Some((0, 0)));
        assert_eq!(atlas.rect(274), Some((288, 0)));
        assert_eq!(atlas.rect(275), Some((0, 16)));
        assert_eq!(atlas.rect(294), None);
        bytes.pop();
        assert!(Extension::parse(&bytes).is_err());
    }
}
