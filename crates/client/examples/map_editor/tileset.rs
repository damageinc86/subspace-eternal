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

/// Frame IDs are artwork references, not replacement collision tiles.
/// Durations are in deterministic 100 Hz ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Animation {
    pub frames: Vec<u16>,
    pub frame_ticks: u16,
    pub looping: bool,
}

impl Animation {
    pub fn frame_at(&self, ticks: u64) -> u16 {
        let index = ticks / u64::from(self.frame_ticks);
        let count = self.frames.len() as u64;
        self.frames[if self.looping {
            (index % count) as usize
        } else {
            index.min(count - 1) as usize
        }]
    }
}

/// Explicit NESW mask-to-artwork mapping, independent of atlas order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Material {
    pub name: String,
    pub variants: [u16; 16],
}

/// Optional pixel-resolution collision shape. Each row stores 16 bits,
/// bit zero is the leftmost pixel. An empty mask is explicitly passable;
/// absence inherits the tile's ordinary collision rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollisionMask(pub [u16; 16]);

impl CollisionMask {
    pub fn solid(&self, x: usize, y: usize) -> bool {
        x < 16 && y < 16 && self.0[y] & (1 << x) != 0
    }

    pub fn set(&mut self, x: usize, y: usize, solid: bool) {
        if x < 16 && y < 16 {
            if solid {
                self.0[y] |= 1 << x;
            } else {
                self.0[y] &= !(1 << x);
            }
        }
    }
}

/// Optional game-mode authoring metadata. No effect on classic physics.
/// Damage is energy points per second; drag is per-mille (1000 = unchanged).
/// Team restriction is optional; destructible HP zero means indestructible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behavior {
    pub damage_per_second: u16,
    pub drag_per_mille: u16,
    pub team: Option<u16>,
    pub destructible_hp: u16,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            damage_per_second: 0,
            drag_per_mille: 1000,
            team: None,
            destructible_hp: 0,
        }
    }
}

impl Behavior {
    fn valid(self) -> bool {
        self.drag_per_mille <= 1000 && self.team.is_none_or(|team| team <= 9999)
    }
}

#[derive(Clone, Default)]
pub struct Extension {
    pub rows: u16,
    pub pixels: Vec<u8>,
    // Original 19x10 BMP bytes, when provided. Empty uses the map's base artwork.
    pub base_bmp: Vec<u8>,
    pub properties: BTreeMap<u16, Properties>,
    pub animations: BTreeMap<u16, Animation>,
    pub materials: BTreeMap<u16, Material>,
    pub collision_masks: BTreeMap<u16, CollisionMask>,
    pub behaviors: BTreeMap<u16, Behavior>,
}

/// Reversible atlas edits. Only appended rows or a single changed tile are
/// copied, never the full base BMP or the entire atlas.
#[derive(Clone)]
enum Edit {
    Behavior {
        id: u16,
        before: Behavior,
        after: Behavior,
    },
    Properties {
        id: u16,
        before: Properties,
        after: Properties,
    },
    CollisionUpgrade(Vec<(u16, CollisionMask)>),
    Collision {
        id: u16,
        before: Option<CollisionMask>,
        after: Option<CollisionMask>,
    },
    Material {
        id: u16,
        before: Option<Material>,
        after: Option<Material>,
    },
    Animation {
        id: u16,
        before: Option<Animation>,
        after: Option<Animation>,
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
    pub(super) fn has_edits(&self) -> bool {
        !self.undo.is_empty()
    }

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

    pub fn behavior(
        &mut self,
        atlas: &mut Extension,
        id: u16,
        after: Behavior,
    ) -> Result<(), &'static str> {
        let before = atlas.behaviors.get(&id).copied().unwrap_or_default();
        atlas.set_behavior(id, after)?;
        if before != after {
            self.record(Edit::Behavior { id, before, after });
        }
        Ok(())
    }

    /// Apply a reviewed legacy upgrade as one undoable transaction.
    pub fn collision_upgrade(
        &mut self,
        atlas: &mut Extension,
        masks: &[(u16, CollisionMask)],
    ) -> Result<(), &'static str> {
        let mut ids = std::collections::BTreeSet::new();
        for &(id, mask) in masks {
            if !(1..=161).contains(&id)
                || !ids.insert(id)
                || atlas.collision_masks.contains_key(&id)
                || atlas.properties.get(&id).is_some_and(|p| p.collision != 0)
                || mask == CollisionMask::default()
                || mask == CollisionMask([u16::MAX; 16])
            {
                return Err("Invalid or conflicting legacy collision upgrade");
            }
        }
        if !masks.is_empty() {
            for &(id, mask) in masks {
                atlas.set_collision_mask(id, Some(mask))?;
            }
            self.record(Edit::CollisionUpgrade(masks.to_vec()));
        }
        Ok(())
    }

    pub fn collision_mask(
        &mut self,
        atlas: &mut Extension,
        id: u16,
        after: Option<CollisionMask>,
    ) -> Result<(), &'static str> {
        let before = atlas.collision_masks.get(&id).copied();
        atlas.set_collision_mask(id, after)?;
        if before != after {
            self.record(Edit::Collision { id, before, after });
        }
        Ok(())
    }

    pub fn material(
        &mut self,
        atlas: &mut Extension,
        id: u16,
        after: Option<Material>,
    ) -> Result<(), &'static str> {
        let before = atlas.materials.get(&id).cloned();
        atlas.set_material(id, after.clone())?;
        if before != after {
            self.record(Edit::Material { id, before, after });
        }
        Ok(())
    }

    pub fn animation(
        &mut self,
        atlas: &mut Extension,
        id: u16,
        after: Option<Animation>,
    ) -> Result<(), &'static str> {
        let before = atlas.animations.get(&id).cloned();
        atlas.set_animation(id, after.clone())?;
        if before != after {
            self.record(Edit::Animation { id, before, after });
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
                || atlas.collision_masks.keys().any(|&id| id >= cutoff)
                || atlas.behaviors.keys().any(|&id| id >= cutoff)
                || atlas
                    .animations
                    .iter()
                    .any(|(&id, a)| id >= cutoff || a.frames.iter().any(|&frame| frame >= cutoff))
                || atlas
                    .materials
                    .values()
                    .any(|m| m.variants.iter().any(|&id| id >= cutoff))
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
            Edit::Behavior { id, before, after } => {
                atlas.set_behavior(*id, if forward { *after } else { *before })
            }
            Edit::Properties { id, before, after } => {
                atlas.set_properties(*id, if forward { *after } else { *before })
            }
            Edit::CollisionUpgrade(masks) => {
                for &(id, mask) in masks {
                    atlas.set_collision_mask(id, forward.then_some(mask))?;
                }
                Ok(())
            }
            Edit::Collision { id, before, after } => {
                atlas.set_collision_mask(*id, if forward { *after } else { *before })
            }
            Edit::Material { id, before, after } => atlas.set_material(
                *id,
                if forward {
                    after.clone()
                } else {
                    before.clone()
                },
            ),
            Edit::Animation { id, before, after } => atlas.set_animation(
                *id,
                if forward {
                    after.clone()
                } else {
                    before.clone()
                },
            ),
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
        if atlas.rows > 0
            || !atlas.properties.is_empty()
            || !atlas.animations.is_empty()
            || !atlas.materials.is_empty()
            || !atlas.collision_masks.is_empty()
            || !atlas.behaviors.is_empty()
        {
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

    /// Derive candidate masks from the renderer's transparency-keyed
    /// legacy artwork. Fully invisible walls remain solid, as do doors,
    /// special objects, and any tile with an authored collision override.
    pub fn legacy_collision_candidates(
        &self,
        palette: &image::RgbaImage,
        used: impl IntoIterator<Item = u16>,
    ) -> Result<Vec<(u16, CollisionMask)>, &'static str> {
        if palette.dimensions() != (304, 160) {
            return Err("Legacy palette must be 304 x 160 pixels");
        }
        let ids: std::collections::BTreeSet<_> = used.into_iter().collect();
        let mut result = Vec::new();
        for id in ids {
            if !(1..=161).contains(&id)
                || self.collision_masks.contains_key(&id)
                || self.properties.get(&id).is_some_and(|p| p.collision != 0)
            {
                continue;
            }
            let n = u32::from(id - 1);
            let (sx, sy) = (n % 19 * 16, n / 19 * 16);
            let mut mask = CollisionMask::default();
            for y in 0..16 {
                for x in 0..16 {
                    let [r, g, b, a] = palette.get_pixel(sx + x, sy + y).0;
                    mask.set(x as usize, y as usize, a != 0 && [r, g, b] != [0; 3]);
                }
            }
            if mask != CollisionMask::default() && mask != CollisionMask([u16::MAX; 16]) {
                result.push((id, mask));
            }
        }
        Ok(result)
    }

    pub fn set_behavior(&mut self, id: u16, value: Behavior) -> Result<(), &'static str> {
        if !self.valid_tile(id) || !value.valid() {
            return Err("Invalid tile behavior");
        }
        if value == Behavior::default() {
            self.behaviors.remove(&id);
        } else {
            self.behaviors.insert(id, value);
        }
        Ok(())
    }

    pub fn set_collision_mask(
        &mut self,
        id: u16,
        value: Option<CollisionMask>,
    ) -> Result<(), &'static str> {
        if !self.valid_tile(id) {
            return Err("Invalid collision mask tile ID");
        }
        if let Some(mask) = value {
            self.collision_masks.insert(id, mask);
        } else {
            self.collision_masks.remove(&id);
        }
        Ok(())
    }

    pub fn set_material(&mut self, id: u16, value: Option<Material>) -> Result<(), &'static str> {
        if id == 0 {
            return Err("Material ID zero is reserved");
        }
        if let Some(m) = value {
            if m.name.trim().is_empty()
                || m.name.len() > 255
                || !m.variants.iter().all(|&tile| self.valid_tile(tile))
            {
                return Err("Material requires a name and sixteen valid artwork IDs");
            }
            if self.materials.iter().any(|(&other, group)| {
                other != id && group.variants.iter().any(|tile| m.variants.contains(tile))
            }) {
                return Err("Artwork tile already belongs to another explicit material");
            }
            self.materials.insert(id, m);
        } else {
            self.materials.remove(&id);
        }
        Ok(())
    }

    pub fn material_for_tile(&self, tile: u16) -> Option<&Material> {
        self.materials.values().find(|m| m.variants.contains(&tile))
    }

    pub fn set_animation(
        &mut self,
        id: u16,
        animation: Option<Animation>,
    ) -> Result<(), &'static str> {
        if !self.valid_tile(id) {
            return Err("Invalid animation owner tile");
        }
        if let Some(a) = animation {
            if !self.valid_animation(&a) {
                return Err("Animation needs 2 to 256 valid frame IDs and positive frame duration");
            }
            self.animations.insert(id, a);
        } else {
            self.animations.remove(&id);
        }
        Ok(())
    }

    fn valid_animation(&self, a: &Animation) -> bool {
        (2..=256).contains(&a.frames.len())
            && a.frame_ticks > 0
            && a.frames.iter().all(|&id| self.valid_tile(id))
    }

    /// Resolve one visual frame only; do not recursively animate frame IDs.
    pub fn visual_id(&self, id: u16, ticks: u64) -> u16 {
        self.animations.get(&id).map_or(id, |a| a.frame_at(ticks))
    }

    pub fn requires_etz(&self, used: impl IntoIterator<Item = u16>) -> bool {
        used.into_iter().any(|id| {
            id >= FIRST_NATIVE
                || self.properties.contains_key(&id)
                || self.animations.contains_key(&id)
                || self.material_for_tile(id).is_some()
                || self.collision_masks.contains_key(&id)
                || self.behaviors.contains_key(&id)
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        if self.rows > MAX_ROWS
            || self.pixels.len() != Self::pixel_len(self.rows)
            || self.base_bmp.len() > 16 * 1024 * 1024
            || (!self.base_bmp.is_empty() && !self.base_bmp.starts_with(b"BM"))
            || self.properties.len() > 4096
            || self.animations.len() > 4096
            || self.materials.len() > 4096
            || self.collision_masks.len() > 4096
            || self.behaviors.len() > 4096
        {
            return Err("Invalid ETZ atlas");
        }
        let mut out = b"ETZ\0".to_vec();
        out.extend_from_slice(&6u16.to_le_bytes());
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
        out.extend_from_slice(&(self.animations.len() as u16).to_le_bytes());
        for (&id, animation) in &self.animations {
            if !self.valid_tile(id) || !self.valid_animation(animation) {
                return Err("Invalid ETZ animation");
            }
            for value in [id, animation.frame_ticks, animation.frames.len() as u16] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            out.push(u8::from(animation.looping));
            for frame in &animation.frames {
                out.extend_from_slice(&frame.to_le_bytes());
            }
        }
        out.extend_from_slice(&(self.materials.len() as u16).to_le_bytes());
        for (&id, m) in &self.materials {
            if id == 0
                || m.name.trim().is_empty()
                || m.name.len() > 255
                || !m.variants.iter().all(|&tile| self.valid_tile(tile))
            {
                return Err("Invalid ETZ material");
            }
            out.extend_from_slice(&id.to_le_bytes());
            out.push(m.name.len() as u8);
            out.extend_from_slice(m.name.as_bytes());
            for tile in m.variants {
                out.extend_from_slice(&tile.to_le_bytes());
            }
        }
        out.extend_from_slice(&(self.collision_masks.len() as u16).to_le_bytes());
        for (&id, mask) in &self.collision_masks {
            if !self.valid_tile(id) {
                return Err("Invalid ETZ collision mask");
            }
            out.extend_from_slice(&id.to_le_bytes());
            for row in mask.0 {
                out.extend_from_slice(&row.to_le_bytes());
            }
        }
        out.extend_from_slice(&(self.behaviors.len() as u16).to_le_bytes());
        for (&id, behavior) in &self.behaviors {
            if !self.valid_tile(id) || !behavior.valid() || *behavior == Behavior::default() {
                return Err("Invalid ETZ behavior record");
            }
            for value in [
                id,
                behavior.damage_per_second,
                behavior.drag_per_mille,
                behavior.team.unwrap_or(u16::MAX),
                behavior.destructible_hp,
            ] {
                out.extend_from_slice(&value.to_le_bytes());
            }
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
        if !matches!(version, 2..=6) || bytes.len() < 14 {
            return Err("Unsupported ETZ version");
        }
        let bmp_size = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let count = usize::from(u16::from_le_bytes(bytes[12..14].try_into().unwrap()));
        if bmp_size > 16 * 1024 * 1024
            || count > 4096
            || bytes.len() < 14 + bmp_size + expected + count * 7
            || (version == 2 && bytes.len() != 14 + bmp_size + expected + count * 7)
        {
            return Err("Invalid ETZ payload length");
        }
        let end = 14 + bmp_size;
        let mut atlas = Self {
            rows,
            base_bmp: bytes[14..end].to_vec(),
            pixels: bytes[end..end + expected].to_vec(),
            properties: BTreeMap::new(),
            animations: BTreeMap::new(),
            materials: BTreeMap::new(),
            collision_masks: BTreeMap::new(),
            behaviors: BTreeMap::new(),
        };
        if !atlas.base_bmp.is_empty() {
            Self::from_bmp(atlas.base_bmp.clone())?;
        }
        let properties_end = end + expected + count * 7;
        for record in bytes[end + expected..properties_end].as_chunks::<7>().0 {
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
        if version >= 3 {
            let mut rest = &bytes[properties_end..];
            let count = usize::from(read_u16(&mut rest)?);
            if count > 4096 {
                return Err("Too many ETZ animations");
            }
            for _ in 0..count {
                let id = read_u16(&mut rest)?;
                let frame_ticks = read_u16(&mut rest)?;
                let frame_count = usize::from(read_u16(&mut rest)?);
                let looping = match rest.split_first() {
                    Some((&0, tail)) => {
                        rest = tail;
                        false
                    }
                    Some((&1, tail)) => {
                        rest = tail;
                        true
                    }
                    _ => return Err("Invalid ETZ animation loop flag"),
                };
                if !(2..=256).contains(&frame_count) || atlas.animations.contains_key(&id) {
                    return Err("Invalid ETZ animation frame count or duplicate owner");
                }
                let mut frames = Vec::with_capacity(frame_count);
                for _ in 0..frame_count {
                    frames.push(read_u16(&mut rest)?);
                }
                atlas.set_animation(
                    id,
                    Some(Animation {
                        frames,
                        frame_ticks,
                        looping,
                    }),
                )?;
            }
            if version >= 4 {
                let count = usize::from(read_u16(&mut rest)?);
                if count > 4096 {
                    return Err("Too many ETZ materials");
                }
                for _ in 0..count {
                    let id = read_u16(&mut rest)?;
                    let (&length, tail) = rest.split_first().ok_or("Truncated material name")?;
                    let length = usize::from(length);
                    let name =
                        std::str::from_utf8(tail.get(..length).ok_or("Truncated material name")?)
                            .map_err(|_| "Invalid material name")?
                            .to_owned();
                    rest = &tail[length..];
                    let mut variants = [0; 16];
                    for tile in &mut variants {
                        *tile = read_u16(&mut rest)?;
                    }
                    if atlas.materials.contains_key(&id) {
                        return Err("Duplicate ETZ material");
                    }
                    atlas.set_material(id, Some(Material { name, variants }))?;
                }
            }
            if version >= 5 {
                let count = usize::from(read_u16(&mut rest)?);
                if count > 4096 {
                    return Err("Too many ETZ collision masks");
                }
                for _ in 0..count {
                    let id = read_u16(&mut rest)?;
                    if atlas.collision_masks.contains_key(&id) {
                        return Err("Duplicate ETZ collision mask");
                    }
                    let mut rows = [0; 16];
                    for row in &mut rows {
                        *row = read_u16(&mut rest)?;
                    }
                    atlas.set_collision_mask(id, Some(CollisionMask(rows)))?;
                }
            }
            if version >= 6 {
                let count = usize::from(read_u16(&mut rest)?);
                if count > 4096 {
                    return Err("Too many ETZ behaviors");
                }
                for _ in 0..count {
                    let id = read_u16(&mut rest)?;
                    let damage_per_second = read_u16(&mut rest)?;
                    let drag_per_mille = read_u16(&mut rest)?;
                    let team = read_u16(&mut rest)?;
                    let destructible_hp = read_u16(&mut rest)?;
                    let behavior = Behavior {
                        damage_per_second,
                        drag_per_mille,
                        team: (team != u16::MAX).then_some(team),
                        destructible_hp,
                    };
                    if atlas.behaviors.contains_key(&id) || behavior == Behavior::default() {
                        return Err("Duplicate or empty ETZ behavior");
                    }
                    atlas.set_behavior(id, behavior)?;
                }
            }
            if !rest.is_empty() {
                return Err("Unexpected ETZ trailing data");
            }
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

fn read_u16(rest: &mut &[u8]) -> Result<u16, &'static str> {
    let data = rest.get(..2).ok_or("Truncated ETZ record")?;
    *rest = &rest[2..];
    Ok(u16::from_le_bytes(data.try_into().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_upgrade_detects_diagonal_and_preserves_special_and_invisible_walls() {
        let mut palette = image::RgbaImage::new(304, 160);
        for y in 0..16 {
            for x in 0..16 {
                if x <= y {
                    palette.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
                    palette.put_pixel(16 + x, y, image::Rgba([255, 255, 255, 255]));
                }
            }
        }
        let mut atlas = Extension::default();
        atlas
            .set_collision_mask(2, Some(CollisionMask([u16::MAX; 16])))
            .unwrap();
        let candidates = atlas
            .legacy_collision_candidates(&palette, [1, 1, 2, 3, 162, 173, 219])
            .unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].0, 1);
        assert!(candidates[0].1.solid(0, 15));
        assert!(!candidates[0].1.solid(15, 0));
        let mut history = History::default();
        history.collision_upgrade(&mut atlas, &candidates).unwrap();
        assert!(atlas.requires_etz([1]));
        assert!(history.undo(&mut atlas, [1, 2]).unwrap());
        assert!(!atlas.requires_etz([1]));
        assert!(atlas.collision_masks.contains_key(&2));
        assert!(history.redo(&mut atlas).unwrap());
        assert_eq!(
            Extension::parse(&atlas.encode().unwrap())
                .unwrap()
                .collision_masks[&1],
            candidates[0].1
        );
    }

    #[test]
    fn behavior_roundtrip_history_and_legacy_default() {
        let mut atlas = Extension::default();
        let mut history = History::default();
        let behavior = Behavior {
            damage_per_second: 100,
            drag_per_mille: 900,
            team: Some(2),
            destructible_hp: 500,
        };
        history.behavior(&mut atlas, 42, behavior).unwrap();
        assert!(atlas.requires_etz([42]));
        assert!(!atlas.requires_etz([43]));
        assert_eq!(
            Extension::parse(&atlas.encode().unwrap())
                .unwrap()
                .behaviors[&42],
            behavior
        );
        assert!(atlas
            .set_behavior(
                42,
                Behavior {
                    drag_per_mille: 1001,
                    ..behavior
                }
            )
            .is_err());
        assert!(history.undo(&mut atlas, [42]).unwrap());
        assert!(!atlas.requires_etz([42]));
        assert!(history.redo(&mut atlas).unwrap());
        assert_eq!(atlas.behaviors[&42], behavior);
        let mut old = Extension::default().encode().unwrap();
        old[4..6].copy_from_slice(&5u16.to_le_bytes());
        old.truncate(old.len() - 2);
        assert!(Extension::parse(&old).unwrap().behaviors.is_empty());
    }

    #[test]
    fn collision_masks_preserve_shape_empty_override_and_history() {
        let mut atlas = Extension::default();
        let mut history = History::default();
        let mut mask = CollisionMask::default();
        mask.set(0, 0, true);
        mask.set(15, 15, true);
        mask.set(16, 0, true);
        assert!(mask.solid(0, 0));
        assert!(mask.solid(15, 15));
        assert!(!mask.solid(16, 0));
        history.collision_mask(&mut atlas, 42, Some(mask)).unwrap();
        assert!(atlas.requires_etz([42]));
        let parsed = Extension::parse(&atlas.encode().unwrap()).unwrap();
        assert_eq!(parsed.collision_masks[&42], mask);
        history
            .collision_mask(&mut atlas, 42, Some(CollisionMask::default()))
            .unwrap();
        assert!(atlas.requires_etz([42]));
        assert!(history.undo(&mut atlas, [42]).unwrap());
        assert_eq!(atlas.collision_masks[&42], mask);
        assert!(history.undo(&mut atlas, [42]).unwrap());
        assert!(!atlas.requires_etz([42]));
        assert!(history.redo(&mut atlas).unwrap());
        assert_eq!(atlas.collision_masks[&42], mask);
    }

    #[test]
    fn explicit_material_roundtrip_and_history() {
        let mut atlas = Extension::default();
        let mut history = History::default();
        let material = Material {
            name: "Steel".into(),
            variants: std::array::from_fn(|i| 20 + i as u16 * 2),
        };
        history
            .material(&mut atlas, 1, Some(material.clone()))
            .unwrap();
        assert!(atlas.requires_etz([20]));
        assert_eq!(atlas.material_for_tile(22), Some(&material));
        assert!(atlas.set_material(2, Some(material.clone())).is_err());
        assert_eq!(
            Extension::parse(&atlas.encode().unwrap())
                .unwrap()
                .materials[&1],
            material
        );
        assert!(history.undo(&mut atlas, [20]).unwrap());
        assert!(!atlas.requires_etz([20]));
        assert!(history.redo(&mut atlas).unwrap());
        assert!(atlas.requires_etz([20]));
    }

    #[test]
    fn animation_roundtrip_timing_and_history() {
        let mut atlas = Extension::default();
        let mut history = History::default();
        history
            .append(&mut atlas, &image::RgbaImage::new(32, 16))
            .unwrap();
        let animation = Animation {
            frames: vec![256, 257, 1],
            frame_ticks: 5,
            looping: true,
        };
        history
            .animation(&mut atlas, 42, Some(animation.clone()))
            .unwrap();
        assert!(atlas.requires_etz([42]));
        assert_eq!(atlas.visual_id(42, 0), 256);
        assert_eq!(atlas.visual_id(42, 5), 257);
        assert_eq!(atlas.visual_id(42, 15), 256);
        let parsed = Extension::parse(&atlas.encode().unwrap()).unwrap();
        assert_eq!(parsed.animations[&42], animation);
        assert!(history.undo(&mut atlas, [42]).unwrap());
        assert!(!atlas.requires_etz([42]));
        assert!(history.redo(&mut atlas).unwrap());
        let mut once = animation;
        once.looping = false;
        assert_eq!(once.frame_at(1000), 1);
        assert!(atlas
            .set_animation(
                42,
                Some(Animation {
                    frames: vec![1, 5000],
                    frame_ticks: 5,
                    looping: true
                })
            )
            .is_err());
    }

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
