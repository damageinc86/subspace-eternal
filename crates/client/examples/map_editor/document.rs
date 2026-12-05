//! Editable legacy records, deliberately separate from the expanded simulation map.
use std::collections::BTreeMap;

const EDGE: u16 = 1024;
pub type Position = (u16, u16);
type Edit = (u8, Position, u16, u16);

#[derive(Clone)]
pub struct Document {
    edge: u16,
    native_layers: BTreeMap<(u8, Position), u16>,
    prefix: Vec<u8>,
    records: Vec<[u8; 4]>,
    changes: BTreeMap<Position, u8>,
    tiles: BTreeMap<Position, u8>,
    undo: Vec<Vec<Edit>>,
    stroke_open: bool,
    redo: Vec<Vec<Edit>>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            edge: EDGE,
            native_layers: BTreeMap::new(),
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
        if (bytes.len() - offset) % 4 != 0 {
            return Err("Incomplete tile record");
        }
        let mut doc = Self {
            prefix: bytes[..offset].to_vec(),
            ..Self::default()
        };
        for chunk in bytes[offset..].chunks_exact(4) {
            let record: [u8; 4] = chunk.try_into().unwrap();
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
        let legacy = if self.edge == 512 {
            let mut local = self.clone();
            local.edge = EDGE;
            local.encode()
        } else {
            self.encode()
        };
        let mut payload = (legacy.len() as u64).to_le_bytes().to_vec();
        payload.extend_from_slice(&legacy);
        for (&(layer, (x, y)), &id) in &self.native_layers {
            payload.push(layer);
            payload.extend_from_slice(&x.to_le_bytes());
            payload.extend_from_slice(&y.to_le_bytes());
            payload.extend_from_slice(&id.to_le_bytes());
        }
        let mut bytes = b"ELV\0".to_vec();
        bytes.extend_from_slice(&2u16.to_le_bytes());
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
        if !matches!(version, 1 | 2) {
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
        let (legacy, layers) = if version == 2 {
            let size = payload.get(..8).ok_or("Missing legacy payload length")?;
            let size = usize::try_from(u64::from_le_bytes(size.try_into().unwrap()))
                .map_err(|_| "Legacy payload too large")?;
            let rest = &payload[8..];
            let legacy = rest.get(..size).ok_or("Invalid legacy payload length")?;
            (legacy, &rest[size..])
        } else {
            (payload, &[][..])
        };
        let mut doc = Self::parse(legacy)?;
        if !layers.chunks_exact(7).remainder().is_empty() {
            return Err("Incomplete native layer record");
        }
        for entry in layers.chunks_exact(7) {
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
        doc.edge = edge;
        Ok(doc)
    }

    pub fn layer_tile(&self, layer: u8, p: Position) -> u16 {
        self.native_layers.get(&(layer, p)).copied().unwrap_or(0)
    }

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
            if self.stroke_open {
                if let Some(stroke) = self.undo.last_mut() {
                    stroke.extend(edits);
                }
            } else {
                self.undo.push(edits);
            }
            self.redo.clear();
        }
    }

    pub fn begin_stroke(&mut self) {
        if !self.stroke_open {
            self.undo.push(Vec::new());
            self.stroke_open = true;
        }
    }

    pub fn end_stroke(&mut self) {
        if self.stroke_open {
            self.stroke_open = false;
            if self.undo.last().is_some_and(Vec::is_empty) {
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

    pub fn undo(&mut self) {
        self.end_stroke();
        if let Some(edits) = self.undo.pop() {
            for &(layer, p, old, _) in edits.iter().rev() {
                self.apply_layer(layer, p, old);
            }
            self.redo.push(edits);
        }
    }

    pub fn redo(&mut self) {
        self.end_stroke();
        if let Some(edits) = self.redo.pop() {
            for &(layer, p, _, new) in &edits {
                self.apply_layer(layer, p, new);
            }
            self.undo.push(edits);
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
    fn invalid_inputs_are_rejected() {
        assert!(Document::parse(b"BM").is_err());
        assert!(Document::parse(&[1, 2, 3]).is_err());
    }
}
