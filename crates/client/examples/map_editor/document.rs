//! Editable legacy records, deliberately separate from the expanded simulation map.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

fn next_revision() -> u64 {
    static REVISION: AtomicU64 = AtomicU64::new(1);
    REVISION.fetch_add(1, Ordering::Relaxed)
}

const EDGE: u16 = 1024;
pub type Position = (u16, u16);
type Edit = (u8, Position, u16, u16);

#[derive(Clone)]
enum History {
    Tiles(Vec<Edit>),
    Entity(u32, Option<Entity>, Option<Entity>),
    Sector(u32, Option<Sector>, Option<Sector>),
    Metadata(Box<Metadata>, Box<Metadata>),
}

/// Stable document-local identity; kind is data, not executable game logic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entity {
    pub id: u32,
    pub kind: u16,
    pub position: Position,
    pub team: u16,
}

/// Authoring properties only; the simulation must explicitly opt in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Environment {
    pub ambient: u8,
    pub hazard: u8,
    pub flags: u16,
}

/// Role assigned to the entire rectangular sector by the editor.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectorKind {
    #[default]
    General,
    SpawnArea,
    Base,
    Objective,
    Checkpoint,
}

impl SectorKind {
    const ALL: [Self; 5] = [
        Self::General,
        Self::SpawnArea,
        Self::Base,
        Self::Objective,
        Self::Checkpoint,
    ];

    fn from_byte(byte: u8) -> Result<Self, &'static str> {
        Self::ALL
            .get(usize::from(byte))
            .copied()
            .ok_or("Invalid sector type")
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::SpawnArea => "Spawn area",
            Self::Base => "Base",
            Self::Objective => "Objective",
            Self::Checkpoint => "Checkpoint",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sector {
    pub id: u32,
    pub min: Position,
    pub max: Position,
    pub name: String,
    pub kind: SectorKind,
    pub environment: Environment,
}

/// Portable, document-relative asset names; no paths are opened by the decoder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub title: String,
    pub author: String,
    pub description: String,
    pub revision: String,
    pub tileset: String,
    pub graphics: String,
    pub objects: Vec<String>,
}

impl Metadata {
    fn validate(&self) -> Result<(), &'static str> {
        if self.title.len() > 255
            || self.author.len() > 255
            || self.description.len() > 4096
            || self.revision.len() > 255
            || self.objects.len() > 256
        {
            return Err("Metadata exceeds format limits");
        }
        if !self.tileset.is_empty()
            && !valid_asset(&self.tileset, ".etz")
            && !valid_asset(&self.tileset, ".bmp")
        {
            return Err("Invalid tileset asset name");
        }
        if !self.graphics.is_empty() && !valid_asset(&self.graphics, ".egfx") {
            return Err("Invalid extended graphics asset name");
        }
        let mut unique = std::collections::BTreeSet::new();
        for name in &self.objects {
            if !valid_asset(name, ".eob") || !unique.insert(name.to_ascii_lowercase()) {
                return Err("Invalid or duplicate object asset name");
            }
        }
        Ok(())
    }
}

fn valid_asset(name: &str, suffix: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('/')
        && name.ends_with(suffix)
        && name.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        })
}

#[derive(Clone)]
pub struct Document {
    geometry_revision: u64,
    content_revision: u64,
    edge: u16,
    metadata: Metadata,
    native_layers: BTreeMap<(u8, Position), u16>,
    entities: BTreeMap<u32, Entity>,
    sectors: BTreeMap<u32, Sector>,
    next_entity_id: u32,
    next_sector_id: u32,
    prefix: Vec<u8>,
    records: Vec<[u8; 4]>,
    changes: BTreeMap<Position, u8>,
    tiles: BTreeMap<Position, u8>,
    undo: Vec<History>,
    stroke_open: bool,
    redo: Vec<History>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            geometry_revision: next_revision(),
            content_revision: next_revision(),
            edge: EDGE,
            metadata: Metadata::default(),
            native_layers: BTreeMap::new(),
            entities: BTreeMap::new(),
            sectors: BTreeMap::new(),
            next_entity_id: 1,
            next_sector_id: 1,
            prefix: Vec::new(),
            records: Vec::new(),
            changes: BTreeMap::new(),
            tiles: BTreeMap::new(),
            undo: Vec::new(),
            stroke_open: false,
            redo: Vec::new(),
        }
    }
}

impl Document {
    pub fn blank(edge: u16) -> Self {
        assert!(matches!(edge, 512 | 1024));
        Self {
            edge,
            ..Self::default()
        }
    }

    pub fn edge(&self) -> u16 {
        self.edge
    }

    /// In-memory cache key for tile geometry, never part of the arena format.
    #[allow(dead_code)] // The shared runtime codec does not need the editor cache.
    pub fn geometry_revision(&self) -> u64 {
        self.geometry_revision
    }

    /// In-memory identity of all serialized map content, excluding external assets.
    #[allow(dead_code)] // Shared with the runtime codec.
    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    fn mark_geometry_changed(&mut self) {
        self.geometry_revision = next_revision();
        self.content_revision = self.geometry_revision;
    }

    // Refuse cropping and opaque legacy metadata rather than silently losing it.
    pub fn resize(&mut self, edge: u16) -> Result<(), &'static str> {
        if !matches!(edge, 512 | 1024) {
            return Err("Unsupported canvas size");
        }
        if edge == self.edge {
            return Ok(());
        }
        if !self.prefix.is_empty() || !self.records.is_empty() {
            return Err("Resize imported legacy maps only after native conversion");
        }
        if !self.native_layers.is_empty() {
            return Err("Resize layered maps is not supported yet");
        }
        if !self.entities.is_empty() || !self.sectors.is_empty() {
            return Err("Resize would affect native entities or sectors");
        }
        let shift = (i32::from(edge) - i32::from(self.edge)) / 2;
        let mut next = Self::blank(edge);
        for (&(x, y), &id) in &self.tiles {
            let x = i32::from(x) + shift;
            let y = i32::from(y) + shift;
            if x < 0 || y < 0 || x >= i32::from(edge) || y >= i32::from(edge) {
                return Err("Resize would crop tiles");
            }
            next.paint((x as u16, y as u16), id);
        }
        next.metadata = self.metadata.clone();
        next.next_entity_id = self.next_entity_id;
        next.next_sector_id = self.next_sector_id;
        next.undo.clear();
        *self = next;
        Ok(())
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        let offset = if bytes.starts_with(b"BM") {
            let len = bytes.get(2..6).ok_or("Incomplete bitmap header")?;
            let n = u32::from_le_bytes(len.try_into().unwrap()) as usize;
            if n < 14 || n > bytes.len() {
                return Err("Invalid embedded bitmap length");
            }
            n
        } else {
            0
        };
        if !(bytes.len() - offset).is_multiple_of(4) {
            return Err("Incomplete tile record");
        }
        let mut doc = Self {
            prefix: bytes[..offset].to_vec(),
            ..Self::default()
        };
        for &record in bytes[offset..].as_chunks::<4>().0 {
            let (p, id) = decode(record);
            if p.0 < EDGE && p.1 < EDGE {
                if id == 0 {
                    doc.tiles.remove(&p);
                } else {
                    doc.tiles.insert(p, id);
                }
            }
            doc.records.push(record);
        }
        Ok(doc)
    }

    /// Native v2 adds sparse independent layers to the legacy payload.
    /// Small canvases store local coordinates, not centered export coordinates.
    pub fn encode_native(&self) -> Vec<u8> {
        let typed_sectors = self
            .sectors
            .values()
            .any(|sector| sector.kind != SectorKind::General);
        let version = if typed_sectors { 7u16 } else { 6u16 };
        let legacy = self.local_legacy_bytes();
        let mut payload = (legacy.len() as u64).to_le_bytes().to_vec();
        payload.extend_from_slice(&legacy);
        payload.extend_from_slice(&(self.native_layers.len() as u32).to_le_bytes());
        for (&(layer, (x, y)), &id) in &self.native_layers {
            payload.push(layer);
            payload.extend_from_slice(&x.to_le_bytes());
            payload.extend_from_slice(&y.to_le_bytes());
            payload.extend_from_slice(&id.to_le_bytes());
        }
        payload.extend_from_slice(&(self.entities.len() as u32).to_le_bytes());
        for entity in self.entities.values() {
            payload.extend_from_slice(&entity.id.to_le_bytes());
            payload.extend_from_slice(&entity.kind.to_le_bytes());
            payload.extend_from_slice(&entity.position.0.to_le_bytes());
            payload.extend_from_slice(&entity.position.1.to_le_bytes());
            payload.extend_from_slice(&entity.team.to_le_bytes());
        }
        payload.extend_from_slice(&(self.sectors.len() as u32).to_le_bytes());
        for sector in self.sectors.values() {
            payload.extend_from_slice(&sector.id.to_le_bytes());
            for v in [sector.min.0, sector.min.1, sector.max.0, sector.max.1] {
                payload.extend_from_slice(&v.to_le_bytes());
            }
            payload.extend_from_slice(&(sector.name.len() as u16).to_le_bytes());
            payload.extend_from_slice(sector.name.as_bytes());
            payload.push(sector.environment.ambient);
            payload.push(sector.environment.hazard);
            payload.extend_from_slice(&sector.environment.flags.to_le_bytes());
            if typed_sectors {
                payload.push(sector.kind as u8);
            }
        }
        for field in [
            &self.metadata.title,
            &self.metadata.author,
            &self.metadata.description,
            &self.metadata.revision,
            &self.metadata.tileset,
        ] {
            write_string(&mut payload, field);
        }
        payload.extend_from_slice(&(self.metadata.objects.len() as u16).to_le_bytes());
        for name in &self.metadata.objects {
            write_string(&mut payload, name);
        }
        write_string(&mut payload, &self.metadata.graphics);
        let mut bytes = b"ELV\0".to_vec();
        bytes.extend_from_slice(&version.to_le_bytes());
        bytes.extend_from_slice(&self.edge.to_le_bytes());
        bytes.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        bytes.extend_from_slice(&checksum(&payload).to_le_bytes());
        bytes.extend_from_slice(&payload);
        bytes
    }

    pub fn parse_native(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 20 || !bytes.starts_with(b"ELV\0") {
            return Err("Invalid ELV header");
        }
        let version = u16::from_le_bytes(bytes[4..6].try_into().unwrap());
        if !matches!(version, 1..=7) {
            return Err("Unsupported ELV version");
        }
        let edge = u16::from_le_bytes(bytes[6..8].try_into().unwrap());
        if !matches!(edge, 512 | 1024) {
            return Err("Invalid ELV canvas size");
        }
        let length = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let payload = &bytes[20..];
        if length != payload.len() as u64 {
            return Err("Invalid ELV payload length");
        }
        if checksum(payload) != u32::from_le_bytes(bytes[16..20].try_into().unwrap()) {
            return Err("ELV checksum mismatch");
        }
        let (legacy, layers) = if version >= 2 {
            let size = payload.get(..8).ok_or("Missing legacy payload length")?;
            let size = usize::try_from(u64::from_le_bytes(size.try_into().unwrap()))
                .map_err(|_| "Legacy payload too large")?;
            let rest = &payload[8..];
            let legacy = rest.get(..size).ok_or("Invalid legacy payload length")?;
            (legacy, &rest[size..])
        } else {
            (payload, &[][..])
        };
        let (layers, extra) = if version >= 3 {
            let mut rest = layers;
            let count = read_u32(&mut rest)? as usize;
            let length = count.checked_mul(7).ok_or("Layer count overflow")?;
            (take(&mut rest, length)?, rest)
        } else {
            (layers, &[][..])
        };
        let mut doc = Self::parse(legacy)?;
        doc.edge = edge;
        if !layers.as_chunks::<7>().1.is_empty() {
            return Err("Incomplete native layer record");
        }
        for entry in layers.as_chunks::<7>().0 {
            let layer = entry[0];
            let x = u16::from_le_bytes([entry[1], entry[2]]);
            let y = u16::from_le_bytes([entry[3], entry[4]]);
            let id = u16::from_le_bytes([entry[5], entry[6]]);
            if !(1..=3).contains(&layer) || x >= edge || y >= edge || id == 0 {
                return Err("Invalid native layer record");
            }
            if doc.native_layers.insert((layer, (x, y)), id).is_some() {
                return Err("Duplicate native layer record");
            }
        }
        if edge == 512 {
            if !doc.prefix.is_empty() {
                return Err("Embedded legacy metadata not supported on small canvas");
            }
            for &record in &doc.records {
                let (p, _) = decode(record);
                if p.0 >= edge || p.1 >= edge {
                    return Err("ELV record outside canvas");
                }
            }
            doc.records.clear();
            doc.changes = doc.tiles.clone();
        }
        if version >= 3 {
            let mut rest = extra;
            let count = read_u32(&mut rest)?;
            if count > 65_536 {
                return Err("Too many entities");
            }
            for _ in 0..count {
                let id = read_u32(&mut rest)?;
                let kind = read_u16(&mut rest)?;
                let position = (read_u16(&mut rest)?, read_u16(&mut rest)?);
                let team = read_u16(&mut rest)?;
                doc.add_entity(Entity {
                    id,
                    kind,
                    position,
                    team,
                })?;
            }
            let count = read_u32(&mut rest)?;
            if count > 65_536 {
                return Err("Too many sectors");
            }
            for _ in 0..count {
                let id = read_u32(&mut rest)?;
                let min = (read_u16(&mut rest)?, read_u16(&mut rest)?);
                let max = (read_u16(&mut rest)?, read_u16(&mut rest)?);
                let length = usize::from(read_u16(&mut rest)?);
                let name = std::str::from_utf8(take(&mut rest, length)?)
                    .map_err(|_| "Invalid sector name")?
                    .to_owned();
                let environment = if version >= 4 {
                    let values = take(&mut rest, 2)?;
                    Environment {
                        ambient: values[0],
                        hazard: values[1],
                        flags: read_u16(&mut rest)?,
                    }
                } else {
                    Environment::default()
                };
                let kind = if version >= 7 {
                    SectorKind::from_byte(take(&mut rest, 1)?[0])?
                } else {
                    SectorKind::General
                };
                doc.add_sector(Sector {
                    id,
                    min,
                    max,
                    name,
                    kind,
                    environment,
                })?;
            }
            if version >= 5 {
                let mut metadata = Metadata {
                    title: read_string(&mut rest)?,
                    author: read_string(&mut rest)?,
                    description: read_string(&mut rest)?,
                    revision: read_string(&mut rest)?,
                    tileset: read_string(&mut rest)?,
                    graphics: String::new(),
                    objects: Vec::new(),
                };
                let count = read_u16(&mut rest)?;
                if count > 256 {
                    return Err("Too many asset references");
                }
                for _ in 0..count {
                    metadata.objects.push(read_string(&mut rest)?);
                }
                if version >= 6 {
                    metadata.graphics = read_string(&mut rest)?;
                }
                metadata.validate()?;
                doc.metadata = metadata;
            }
            if !rest.is_empty() {
                return Err("Unexpected ELV trailing data");
            }
        }
        doc.undo.clear();
        Ok(doc)
    }

    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    pub fn update_metadata(&mut self, metadata: Metadata) -> Result<(), &'static str> {
        metadata.validate()?;
        if self.metadata != metadata {
            let old = std::mem::replace(&mut self.metadata, metadata.clone());
            self.record(History::Metadata(Box::new(old), Box::new(metadata)));
        }
        Ok(())
    }

    pub fn add_entity(&mut self, entity: Entity) -> Result<(), &'static str> {
        if entity.id == 0
            || entity.kind == 0
            || entity.position.0 >= self.edge
            || entity.position.1 >= self.edge
            || self.entities.len() >= 65_536
            || self.entities.contains_key(&entity.id)
        {
            return Err("Invalid or duplicate entity");
        }
        self.next_entity_id = self.next_entity_id.max(entity.id.saturating_add(1));
        self.entities.insert(entity.id, entity.clone());
        self.record(History::Entity(entity.id, None, Some(entity)));
        Ok(())
    }

    pub fn add_sector(&mut self, sector: Sector) -> Result<(), &'static str> {
        if sector.id == 0
            || sector.min.0 > sector.max.0
            || sector.min.1 > sector.max.1
            || sector.max.0 >= self.edge
            || sector.max.1 >= self.edge
            || sector.name.is_empty()
            || sector.name.len() > 255
            || self.sectors.len() >= 65_536
            || self.sectors.contains_key(&sector.id)
        {
            return Err("Invalid or duplicate sector");
        }
        self.next_sector_id = self.next_sector_id.max(sector.id.saturating_add(1));
        self.sectors.insert(sector.id, sector.clone());
        self.record(History::Sector(sector.id, None, Some(sector)));
        Ok(())
    }

    #[allow(dead_code)] // The runtime still consumes point entities from older arenas.
    pub fn entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.values()
    }

    pub fn sectors(&self) -> impl Iterator<Item = &Sector> {
        self.sectors.values()
    }

    #[cfg(test)]
    pub fn place_entity(
        &mut self,
        kind: u16,
        position: Position,
        team: u16,
    ) -> Result<u32, &'static str> {
        let id = self.next_entity_id;
        if id == u32::MAX {
            return Err("Entity identity exhausted");
        }
        self.add_entity(Entity {
            id,
            kind,
            position,
            team,
        })?;
        Ok(id)
    }

    pub fn create_sector(&mut self, a: Position, b: Position) -> Result<u32, &'static str> {
        let id = self.next_sector_id;
        if id == u32::MAX {
            return Err("Sector identity exhausted");
        }
        self.add_sector(Sector {
            id,
            min: (a.0.min(b.0), a.1.min(b.1)),
            max: (a.0.max(b.0), a.1.max(b.1)),
            name: format!("Sector {id}"),
            kind: SectorKind::General,
            environment: Environment::default(),
        })?;
        Ok(id)
    }

    #[cfg(test)]
    pub fn update_entity(&mut self, entity: Entity) -> Result<(), &'static str> {
        if !self.entities.contains_key(&entity.id)
            || entity.kind == 0
            || entity.position.0 >= self.edge
            || entity.position.1 >= self.edge
        {
            return Err("Invalid entity edit");
        }
        let old = self.entities.insert(entity.id, entity.clone());
        if old.as_ref() != Some(&entity) {
            self.record(History::Entity(entity.id, old, Some(entity)));
        }
        Ok(())
    }

    pub fn update_sector(&mut self, sector: Sector) -> Result<(), &'static str> {
        if !self.sectors.contains_key(&sector.id)
            || sector.min.0 > sector.max.0
            || sector.min.1 > sector.max.1
            || sector.max.0 >= self.edge
            || sector.max.1 >= self.edge
            || sector.name.is_empty()
            || sector.name.len() > 255
        {
            return Err("Invalid sector edit");
        }
        let old = self.sectors.insert(sector.id, sector.clone());
        if old.as_ref() != Some(&sector) {
            self.record(History::Sector(sector.id, old, Some(sector)));
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn remove_entity(&mut self, id: u32) -> Option<Entity> {
        let old = self.entities.remove(&id)?;
        self.record(History::Entity(id, Some(old.clone()), None));
        Some(old)
    }

    pub fn remove_sector(&mut self, id: u32) -> Option<Sector> {
        let old = self.sectors.remove(&id)?;
        self.record(History::Sector(id, Some(old.clone()), None));
        Some(old)
    }

    /// The legacy geometry in local native arena coordinates.
    pub fn local_legacy_bytes(&self) -> Vec<u8> {
        if self.edge == 512 {
            let mut local = self.clone();
            local.edge = EDGE;
            local.encode()
        } else {
            self.encode()
        }
    }

    pub fn occupied_positions(&self) -> impl Iterator<Item = Position> + '_ {
        self.tiles
            .keys()
            .copied()
            .chain(self.native_layers.keys().map(|&(_, p)| p))
    }

    /// IDs actually present in the arena, independent of the loaded palette.
    pub fn used_tile_ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.tiles
            .values()
            .copied()
            .map(u16::from)
            .chain(self.native_layers.values().copied())
    }

    pub fn layer_tile(&self, layer: u8, p: Position) -> u16 {
        self.native_layers.get(&(layer, p)).copied().unwrap_or(0)
    }

    #[cfg(test)]
    pub fn set_layer_tile(&mut self, layer: u8, p: Position, id: u16) {
        self.paint_layer_many(layer, [(p, id)]);
    }

    pub fn paint_layer_many(
        &mut self,
        layer: u8,
        cells: impl IntoIterator<Item = (Position, u16)>,
    ) {
        if layer > 3 {
            return;
        }
        let mut edits = Vec::new();
        for (p, id) in cells {
            if p.0 >= self.edge || p.1 >= self.edge || (layer == 0 && id > 255) {
                continue;
            }
            let old = if layer == 0 {
                u16::from(self.get(p))
            } else {
                self.layer_tile(layer, p)
            };
            if old != id {
                self.apply_layer(layer, p, id);
                edits.push((layer, p, old, id));
            }
        }
        if !edits.is_empty() {
            self.mark_geometry_changed();
            if self.stroke_open {
                if let Some(History::Tiles(stroke)) = self.undo.last_mut() {
                    stroke.extend(edits);
                }
            } else {
                self.undo.push(History::Tiles(edits));
            }
            self.redo.clear();
        }
    }

    pub fn begin_stroke(&mut self) {
        if !self.stroke_open {
            self.undo.push(History::Tiles(Vec::new()));
            self.stroke_open = true;
        }
    }

    pub fn end_stroke(&mut self) {
        if self.stroke_open {
            self.stroke_open = false;
            if matches!(self.undo.last(), Some(History::Tiles(edits)) if edits.is_empty()) {
                self.undo.pop();
            }
        }
    }

    fn apply_layer(&mut self, layer: u8, p: Position, id: u16) {
        if layer == 0 {
            self.apply(p, id as u8);
        } else if id == 0 {
            self.native_layers.remove(&(layer, p));
        } else {
            self.native_layers.insert((layer, p), id);
        }
    }

    pub fn legacy_export(&self) -> Result<Vec<u8>, &'static str> {
        if !self.native_layers.is_empty() {
            return Err("Legacy export would lose native layers");
        }
        if !self.entities.is_empty() || !self.sectors.is_empty() {
            return Err("Legacy export would lose native entities or sectors");
        }
        if self.metadata != Metadata::default() {
            return Err("Legacy export would lose native metadata or asset references");
        }
        Ok(self.encode())
    }

    pub fn get(&self, p: Position) -> u8 {
        self.tiles.get(&p).copied().unwrap_or(0)
    }

    fn apply(&mut self, p: Position, id: u8) {
        if id == 0 {
            self.tiles.remove(&p);
        } else {
            self.tiles.insert(p, id);
        }
        self.changes.insert(p, id);
    }

    pub fn paint(&mut self, p: Position, id: u8) {
        self.paint_many([(p, id)]);
    }

    /// One reversible operation, even when thousands of cells change.
    pub fn paint_many(&mut self, cells: impl IntoIterator<Item = (Position, u8)>) {
        self.paint_layer_many(0, cells.into_iter().map(|(p, id)| (p, u16::from(id))));
    }

    fn record(&mut self, edit: History) {
        self.content_revision = next_revision();
        self.end_stroke();
        self.undo.push(edit);
        self.redo.clear();
    }

    fn apply_history(&mut self, edit: &History, forward: bool) {
        if !matches!(edit, History::Tiles(_)) {
            self.content_revision = next_revision();
        }
        match edit {
            History::Tiles(edits) => {
                if !edits.is_empty() {
                    self.mark_geometry_changed();
                }
                if forward {
                    for &(layer, p, _, new) in edits {
                        self.apply_layer(layer, p, new);
                    }
                } else {
                    for &(layer, p, old, _) in edits.iter().rev() {
                        self.apply_layer(layer, p, old);
                    }
                }
            }
            History::Entity(id, old, new) => {
                if let Some(value) = if forward { new } else { old } {
                    self.entities.insert(*id, value.clone());
                } else {
                    self.entities.remove(id);
                }
            }
            History::Metadata(old, new) => {
                self.metadata = if forward { new.as_ref() } else { old.as_ref() }.clone();
            }
            History::Sector(id, old, new) => {
                if let Some(value) = if forward { new } else { old } {
                    self.sectors.insert(*id, value.clone());
                } else {
                    self.sectors.remove(id);
                }
            }
        }
    }

    pub fn undo(&mut self) {
        self.end_stroke();
        if let Some(edit) = self.undo.pop() {
            self.apply_history(&edit, false);
            self.redo.push(edit);
        }
    }

    pub fn redo(&mut self) {
        self.end_stroke();
        if let Some(edit) = self.redo.pop() {
            self.apply_history(&edit, true);
            self.undo.push(edit);
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        if self.edge == 512 {
            let mut bytes = Vec::new();
            for (&(x, y), &id) in &self.tiles {
                let word = u32::from(x + 256) | (u32::from(y + 256) << 12) | (u32::from(id) << 24);
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            return bytes;
        }
        let mut bytes = self.prefix.clone();
        // Preserve original ordering, duplicates, unknown and out-of-range
        // records at untouched coordinates, and all opaque metadata.
        for &record in &self.records {
            if !self.changes.contains_key(&decode(record).0) {
                bytes.extend_from_slice(&record);
            }
        }
        for (&(x, y), &id) in &self.changes {
            if id != 0 {
                let word = u32::from(x) | (u32::from(y) << 12) | (u32::from(id) << 24);
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        bytes
    }
}

fn take<'a>(rest: &mut &'a [u8], length: usize) -> Result<&'a [u8], &'static str> {
    let value = rest.get(..length).ok_or("Truncated ELV section")?;
    *rest = &rest[length..];
    Ok(value)
}

fn write_string(bytes: &mut Vec<u8>, value: &str) {
    bytes.extend_from_slice(&(value.len() as u16).to_le_bytes());
    bytes.extend_from_slice(value.as_bytes());
}

fn read_string(rest: &mut &[u8]) -> Result<String, &'static str> {
    let length = usize::from(read_u16(rest)?);
    std::str::from_utf8(take(rest, length)?)
        .map(str::to_owned)
        .map_err(|_| "Invalid metadata UTF-8")
}

fn read_u16(rest: &mut &[u8]) -> Result<u16, &'static str> {
    Ok(u16::from_le_bytes(take(rest, 2)?.try_into().unwrap()))
}

fn read_u32(rest: &mut &[u8]) -> Result<u32, &'static str> {
    Ok(u32::from_le_bytes(take(rest, 4)?.try_into().unwrap()))
}

// CRC-32/ISO-HDLC, for accidental corruption detection.
fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

fn decode(record: [u8; 4]) -> (Position, u8) {
    let word = u32::from_le_bytes(record);
    (
        ((word & 4095) as u16, ((word >> 12) & 4095) as u16),
        record[3],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_revision_covers_metadata_entities_sectors_and_history() {
        let mut doc = Document::default();
        let initial = doc.content_revision();
        let original_bytes = doc.encode_native();
        doc.paint((2, 3), 0);
        assert_eq!(initial, doc.content_revision());
        let mut metadata = doc.metadata().clone();
        metadata.title = "Arena".into();
        doc.update_metadata(metadata.clone()).unwrap();
        let edited = doc.content_revision();
        assert_ne!(initial, edited);
        doc.update_metadata(metadata).unwrap();
        assert_eq!(edited, doc.content_revision());
        doc.undo();
        assert_ne!(edited, doc.content_revision());
        assert_eq!(original_bytes, doc.encode_native());
        let undone = doc.content_revision();
        doc.redo();
        assert_ne!(undone, doc.content_revision());
        let before_entity = doc.content_revision();
        let entity = doc.place_entity(1, (4, 5), 0).unwrap();
        assert_ne!(before_entity, doc.content_revision());
        let before_sector = doc.content_revision();
        doc.create_sector((1, 1), (5, 5)).unwrap();
        assert_ne!(before_sector, doc.content_revision());
        let before_removal = doc.content_revision();
        doc.remove_entity(entity).unwrap();
        assert_ne!(before_removal, doc.content_revision());
        let before_tile = doc.content_revision();
        doc.paint((2, 3), 1);
        assert_ne!(before_tile, doc.content_revision());
    }

    #[test]
    fn geometry_cache_revision_changes_only_for_tile_edits_or_new_documents() {
        let mut doc = Document::default();
        let initial = doc.geometry_revision();
        assert_ne!(initial, Document::default().geometry_revision());
        doc.paint((4, 5), 0);
        assert_eq!(doc.geometry_revision(), initial);
        doc.begin_stroke();
        doc.end_stroke();
        assert_eq!(doc.geometry_revision(), initial);
        doc.paint((4, 5), 1);
        let painted = doc.geometry_revision();
        assert_ne!(initial, painted);
        let mut clone = doc.clone();
        assert_eq!(clone.geometry_revision(), painted);
        clone.paint((4, 5), 2);
        assert_ne!(clone.geometry_revision(), painted);
        doc.set_layer_tile(1, (6, 7), 256);
        let layered = doc.geometry_revision();
        assert_ne!(layered, painted);
        doc.undo();
        let undone = doc.geometry_revision();
        assert_ne!(undone, layered);
        doc.redo();
        assert_ne!(doc.geometry_revision(), undone);
        let before_metadata = doc.geometry_revision();
        let mut metadata = doc.metadata().clone();
        metadata.title = "Test".into();
        doc.update_metadata(metadata).unwrap();
        assert_eq!(doc.geometry_revision(), before_metadata);
        assert_ne!(
            doc.geometry_revision(),
            Document::parse_native(&doc.encode_native())
                .unwrap()
                .geometry_revision()
        );
    }

    #[test]
    fn untouched_map_is_identical() {
        let bytes = include_bytes!("../../../../testdata/svs/svs.lvl");
        let doc = Document::parse(bytes).unwrap();
        assert_eq!(doc.encode(), bytes);
    }

    #[test]
    fn preserves_prefix_and_special_anchors() {
        let mut bytes = b"BM".to_vec();
        bytes.extend_from_slice(&14u32.to_le_bytes());
        bytes.extend_from_slice(&[0; 8]);
        let mut doc = Document::parse(&bytes).unwrap();
        doc.paint((10, 12), 219);
        let result = doc.encode();
        assert_eq!(&result[..14], &bytes);
        assert_eq!(result.len(), 18);
        assert_eq!(Document::parse(&result).unwrap().get((10, 12)), 219);
        assert_eq!(Document::parse(&result).unwrap().get((11, 12)), 0);
    }

    #[test]
    fn paint_erase_and_history() {
        let mut doc = Document::default();
        doc.paint((4, 7), 170);
        doc.paint((4, 7), 0);
        assert_eq!(doc.get((4, 7)), 0);
        doc.undo();
        assert_eq!(doc.get((4, 7)), 170);
        doc.redo();
        assert_eq!(doc.get((4, 7)), 0);
        assert!(doc.encode().is_empty());
    }

    #[test]
    fn small_canvas_exports_centered_and_rejects_outside_edits() {
        let mut doc = Document::blank(512);
        doc.paint((0, 0), 1);
        doc.paint((511, 511), 2);
        doc.paint((512, 0), 3);
        let exported = Document::parse(&doc.encode()).unwrap();
        assert_eq!(exported.get((256, 256)), 1);
        assert_eq!(exported.get((767, 767)), 2);
        assert_eq!(doc.get((512, 0)), 0);
        doc.resize(1024).unwrap();
        assert_eq!(doc.get((256, 256)), 1);
        doc.resize(512).unwrap();
        assert_eq!(doc.get((0, 0)), 1);
    }

    #[test]
    fn native_round_trip_and_corruption() {
        assert_eq!(checksum(b"123456789"), 0xcbf43926);
        for edge in [512, 1024] {
            let mut doc = Document::blank(edge);
            doc.paint((edge - 1, edge - 1), 190);
            let mut bytes = doc.encode_native();
            let restored = Document::parse_native(&bytes).unwrap();
            assert_eq!(restored.edge(), edge);
            assert_eq!(restored.encode(), doc.encode());
            assert_eq!(restored.get((edge - 1, edge - 1)), 190);
            let last = bytes.len() - 1;
            bytes[last] ^= 1;
            assert!(Document::parse_native(&bytes).is_err());
        }
    }

    #[test]
    fn layers_preserve_wide_ids_and_block_lossy_export() {
        let mut doc = Document::blank(512);
        doc.paint((12, 8), 190);
        doc.set_layer_tile(1, (12, 8), 4000);
        doc.set_layer_tile(2, (12, 8), 65535);
        let restored = Document::parse_native(&doc.encode_native()).unwrap();
        assert_eq!(restored.get((12, 8)), 190);
        assert_eq!(restored.layer_tile(1, (12, 8)), 4000);
        assert_eq!(restored.layer_tile(2, (12, 8)), 65535);
        assert!(restored.legacy_export().is_err());
    }

    #[test]
    fn native_layer_history_is_atomic() {
        let mut doc = Document::blank(512);
        doc.paint_layer_many(1, [((2, 3), 256), ((3, 3), 257)]);
        doc.undo();
        assert_eq!(doc.layer_tile(1, (2, 3)), 0);
        assert_eq!(doc.layer_tile(1, (3, 3)), 0);
        doc.redo();
        assert_eq!(doc.layer_tile(1, (3, 3)), 257);
    }

    #[test]
    fn native_entities_and_sectors_roundtrip() {
        let mut doc = Document::blank(512);
        let entity = Entity {
            id: 42,
            kind: 1,
            position: (10, 20),
            team: 2,
        };
        let sector = Sector {
            id: 7,
            min: (8, 8),
            max: (40, 50),
            name: "Hangar".into(),
            kind: SectorKind::Base,
            environment: Environment::default(),
        };
        doc.add_entity(entity.clone()).unwrap();
        doc.add_sector(sector.clone()).unwrap();
        assert!(doc.add_entity(entity.clone()).is_err());
        let restored = Document::parse_native(&doc.encode_native()).unwrap();
        assert_eq!(restored.entities.get(&42), Some(&entity));
        assert_eq!(restored.sectors.get(&7), Some(&sector));
        assert!(restored.legacy_export().is_err());
        assert!(doc.resize(1024).is_err());
    }

    #[test]
    fn entity_and_sector_edits_validate_and_persist() {
        let mut doc = Document::blank(512);
        let id = doc.place_entity(1, (10, 20), 0).unwrap();
        let sid = doc.create_sector((5, 5), (20, 20)).unwrap();
        let mut entity = doc.entities().next().unwrap().clone();
        entity.position = (30, 40);
        entity.team = 3;
        doc.update_entity(entity.clone()).unwrap();
        let mut sector = doc.sectors().next().unwrap().clone();
        sector.name = "Engineering".into();
        doc.update_sector(sector.clone()).unwrap();
        let mut bad = entity.clone();
        bad.position = (512, 0);
        assert!(doc.update_entity(bad).is_err());
        let mut restored = Document::parse_native(&doc.encode_native()).unwrap();
        assert_eq!(restored.remove_entity(id), Some(entity));
        assert_eq!(restored.remove_sector(sid), Some(sector));
        assert!(restored.legacy_export().is_ok());
    }

    #[test]
    fn mixed_history_and_nonreused_ids() {
        let mut doc = Document::blank(512);
        let id = doc.place_entity(1, (5, 5), 0).unwrap();
        doc.paint((6, 6), 1);
        let sid = doc.create_sector((2, 2), (8, 8)).unwrap();
        let mut sector = doc.sectors().next().unwrap().clone();
        sector.name = "Hangar".into();
        doc.update_sector(sector).unwrap();
        doc.remove_entity(id).unwrap();
        doc.undo();
        assert!(doc.entities.contains_key(&id));
        doc.undo();
        assert_eq!(doc.sectors[&sid].name, "Sector 1");
        doc.undo();
        assert!(doc.sectors.is_empty());
        doc.undo();
        assert_eq!(doc.get((6, 6)), 0);
        doc.redo();
        assert_eq!(doc.get((6, 6)), 1);
        doc.redo();
        doc.redo();
        doc.redo();
        assert!(doc.entities.is_empty());
        assert_eq!(doc.sectors[&sid].name, "Hangar");
        assert!(doc.place_entity(1, (7, 7), 0).unwrap() > id);
        let mut restored = Document::parse_native(&doc.encode_native()).unwrap();
        restored.undo();
        assert_eq!(restored.entities().count(), 1);
    }

    #[test]
    fn sector_roles_roundtrip_and_undo_with_legacy_general_default() {
        let mut doc = Document::blank(512);
        let id = doc.create_sector((1, 2), (5, 8)).unwrap();
        let legacy = doc.encode_native();
        assert_eq!(&legacy[4..6], &6u16.to_le_bytes());
        let general = &Document::parse_native(&legacy).unwrap().sectors[&id];
        assert_eq!(general.kind, SectorKind::General);
        let mut sector = general.clone();
        sector.kind = SectorKind::SpawnArea;
        doc.update_sector(sector).unwrap();
        let typed = doc.encode_native();
        assert_eq!(&typed[4..6], &7u16.to_le_bytes());
        assert_eq!(
            Document::parse_native(&typed).unwrap().sectors[&id].kind,
            SectorKind::SpawnArea
        );
        doc.undo();
        assert_eq!(doc.sectors[&id].kind, SectorKind::General);
        doc.redo();
        assert_eq!(doc.sectors[&id].kind, SectorKind::SpawnArea);
    }

    #[test]
    fn environment_properties_roundtrip_and_undo() {
        let mut doc = Document::blank(512);
        let id = doc.create_sector((1, 1), (9, 9)).unwrap();
        let mut sector = doc.sectors[&id].clone();
        sector.environment = Environment {
            ambient: 75,
            hazard: 2,
            flags: 3,
        };
        doc.update_sector(sector.clone()).unwrap();
        let restored = Document::parse_native(&doc.encode_native()).unwrap();
        assert_eq!(restored.sectors[&id], sector);
        doc.undo();
        assert_eq!(doc.sectors[&id].environment, Environment::default());
        doc.redo();
        assert_eq!(doc.sectors[&id], sector);
    }

    #[test]
    fn metadata_roundtrip_and_history() {
        let mut doc = Document::blank(512);
        let metadata = Metadata {
            title: "Hangar 18".into(),
            author: "Map designer".into(),
            description: "A station".into(),
            revision: "1.0".into(),
            tileset: "tiles/station.etz".into(),
            graphics: "graphics/station.egfx".into(),
            objects: vec!["objects/gate.eob".into()],
        };
        doc.update_metadata(metadata.clone()).unwrap();
        assert!(doc.legacy_export().is_err());
        assert_eq!(
            Document::parse_native(&doc.encode_native())
                .unwrap()
                .metadata(),
            &metadata
        );
        doc.undo();
        assert_eq!(doc.metadata(), &Metadata::default());
        doc.redo();
        assert_eq!(doc.metadata(), &metadata);
        let mut invalid = metadata.clone();
        invalid.tileset = "../escape.etz".into();
        assert!(doc.update_metadata(invalid).is_err());
        doc.resize(1024).unwrap();
        assert_eq!(doc.metadata(), &metadata);
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        assert!(Document::parse(b"BM").is_err());
        assert!(Document::parse(&[1, 2, 3]).is_err());
    }
}
