//! Editable legacy records, deliberately separate from the expanded simulation map.
use std::collections::BTreeMap;

const EDGE: u16 = 1024;
pub type Position = (u16, u16);
type Edit = (Position, u8, u8);

#[derive(Clone)]
pub struct Document {
    edge: u16,
    prefix: Vec<u8>,
    records: Vec<[u8; 4]>,
    changes: BTreeMap<Position, u8>,
    tiles: BTreeMap<Position, u8>,
    undo: Vec<Vec<Edit>>,
    redo: Vec<Vec<Edit>>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            edge: EDGE,
            prefix: Vec::new(),
            records: Vec::new(),
            changes: BTreeMap::new(),
            tiles: BTreeMap::new(),
            undo: Vec::new(),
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

    /// Native v1 wraps the lossless legacy payload with explicit canvas size.
    /// Small canvases store local coordinates, not centered export coordinates.
    pub fn encode_native(&self) -> Vec<u8> {
        let payload = if self.edge == 512 {
            let mut local = self.clone();
            local.edge = EDGE;
            local.encode()
        } else {
            self.encode()
        };
        let mut bytes = b"ELV\0".to_vec();
        bytes.extend_from_slice(&1u16.to_le_bytes());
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
        if u16::from_le_bytes(bytes[4..6].try_into().unwrap()) != 1 {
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
        let mut doc = Self::parse(payload)?;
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
        let mut edits = Vec::new();
        for (p, id) in cells {
            if p.0 >= self.edge || p.1 >= self.edge || self.get(p) == id {
                continue;
            }
            let old = self.get(p);
            self.apply(p, id);
            edits.push((p, old, id));
        }
        if !edits.is_empty() {
            self.undo.push(edits);
            self.redo.clear();
        }
    }

    pub fn undo(&mut self) {
        if let Some(edits) = self.undo.pop() {
            for &(p, old, _) in edits.iter().rev() {
                self.apply(p, old);
            }
            self.redo.push(edits);
        }
    }

    pub fn redo(&mut self) {
        if let Some(edits) = self.redo.pop() {
            for &(p, _, new) in &edits {
                self.apply(p, new);
            }
            self.undo.push(edits);
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        if self.edge == 512 {
            let mut bytes = Vec::new();
            for (&(x, y), &id) in &self.tiles {
                let word =
                    u32::from(x + 256) | (u32::from(y + 256) << 12) | (u32::from(id) << 24);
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
    fn invalid_inputs_are_rejected() {
        assert!(Document::parse(b"BM").is_err());
        assert!(Document::parse(&[1, 2, 3]).is_err());
    }
}
