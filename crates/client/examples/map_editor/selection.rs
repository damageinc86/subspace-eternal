//! Rectangular layer clipboard. Empty cells are preserved for exact pasting.
use super::document::{Document, Position};

pub struct Clipboard {
    pub width: u16,
    pub height: u16,
    cells: Vec<u16>,
}

impl Clipboard {
    pub fn copy(doc: &Document, layer: u8, a: Position, b: Position) -> Option<Self> {
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        let (right, bottom) = (a.0.max(b.0), a.1.max(b.1));
        if layer > 3 || right >= doc.edge() || bottom >= doc.edge() {
            return None;
        }
        let mut cells = Vec::new();
        for yy in y..=bottom {
            for xx in x..=right {
                cells.push(if layer == 0 {
                    u16::from(doc.get((xx, yy)))
                } else {
                    doc.layer_tile(layer, (xx, yy))
                });
            }
        }
        Some(Self {
            width: right - x + 1,
            height: bottom - y + 1,
            cells,
        })
    }

    pub fn rotate(&mut self) {
        let mut cells = vec![0; self.cells.len()];
        for y in 0..usize::from(self.height) {
            for x in 0..usize::from(self.width) {
                cells[x * usize::from(self.height) + usize::from(self.height) - 1 - y] =
                    self.cells[y * usize::from(self.width) + x];
            }
        }
        self.cells = cells;
        std::mem::swap(&mut self.width, &mut self.height);
    }

    pub fn mirror(&mut self) {
        for row in self.cells.chunks_exact_mut(usize::from(self.width)) {
            row.reverse();
        }
    }

    pub fn mirror_vertical(&mut self) {
        self.cells.reverse();
        self.mirror();
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = b"EPF\0".to_vec();
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&self.width.to_le_bytes());
        bytes.extend_from_slice(&self.height.to_le_bytes());
        for id in &self.cells {
            bytes.extend_from_slice(&id.to_le_bytes());
        }
        bytes
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 10 || &bytes[..6] != b"EPF\0\x01\x00" {
            return Err("Invalid EPF header or version");
        }
        let width = u16::from_le_bytes([bytes[6], bytes[7]]);
        let height = u16::from_le_bytes([bytes[8], bytes[9]]);
        if !(1..=1024).contains(&width) || !(1..=1024).contains(&height) {
            return Err("Invalid prefab dimensions");
        }
        if bytes.len() != 10 + 2 * usize::from(width) * usize::from(height) {
            return Err("Invalid prefab payload length");
        }
        let cells = bytes[10..]
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        Ok(Self {
            width,
            height,
            cells,
        })
    }

    pub fn fits(&self, edge: u16, p: Position) -> bool {
        u32::from(p.0) + u32::from(self.width) <= u32::from(edge)
            && u32::from(p.1) + u32::from(self.height) <= u32::from(edge)
    }

    pub fn cell(&self, x: u16, y: u16) -> u16 {
        self.cells[usize::from(y) * usize::from(self.width) + usize::from(x)]
    }

    /// Move a rectangle as one reversible edit, including overlapping destinations.
    pub fn move_area(
        doc: &mut Document,
        layer: u8,
        a: Position,
        b: Position,
        target: Position,
    ) -> Result<(), &'static str> {
        let clip = Self::copy(doc, layer, a, b).ok_or("Invalid selection")?;
        if !clip.fits(doc.edge(), target) {
            return Err("Move would exceed canvas");
        }
        let origin = (a.0.min(b.0), a.1.min(b.1));
        doc.begin_stroke();
        doc.paint_layer_many(
            layer,
            (0..clip.height).flat_map(|y| {
                (0..clip.width).map(move |x| ((origin.0 + x, origin.1 + y), 0))
            }),
        );
        let result = clip.paste(doc, layer, target);
        doc.end_stroke();
        result
    }

    pub fn paste(&self, doc: &mut Document, layer: u8, p: Position) -> Result<(), &'static str> {
        if layer > 3 || !self.fits(doc.edge(), p) {
            return Err("Paste would exceed canvas");
        }
        if layer == 0 && self.cells.iter().any(|&id| id > 255) {
            return Err("Native tile IDs cannot be pasted to legacy layer");
        }
        let width = usize::from(self.width);
        doc.paint_layer_many(
            layer,
            self.cells.iter().enumerate().map(|(i, &id)| {
                ((p.0 + (i % width) as u16, p.1 + (i / width) as u16), id)
            }),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_move_is_one_undo() {
        let mut doc = Document::blank(512);
        doc.paint_many([((1, 1), 10), ((2, 1), 20), ((3, 1), 30)]);
        Clipboard::move_area(&mut doc, 0, (1, 1), (2, 1), (2, 1)).unwrap();
        assert_eq!((doc.get((1, 1)), doc.get((2, 1)), doc.get((3, 1))), (0, 10, 20));
        doc.undo();
        assert_eq!((doc.get((1, 1)), doc.get((2, 1)), doc.get((3, 1))), (10, 20, 30));
        assert!(Clipboard::move_area(&mut doc, 0, (1, 1), (2, 1), (511, 1)).is_err());
    }

    #[test]
    fn prefab_roundtrip_and_vertical_mirror() {
        let mut doc = Document::blank(512);
        doc.set_layer_tile(1, (1, 1), 300);
        let mut clip = Clipboard::copy(&doc, 1, (1, 1), (2, 2)).unwrap();
        clip.mirror_vertical();
        let bytes = clip.encode();
        let decoded = Clipboard::parse(&bytes).unwrap();
        assert!(Clipboard::parse(&bytes[..bytes.len() - 1]).is_err());
        assert!(decoded.paste(&mut doc, 0, (10, 10)).is_err());
        decoded.paste(&mut doc, 1, (10, 10)).unwrap();
        assert_eq!(doc.layer_tile(1, (10, 11)), 300);
    }

    #[test]
    fn rotate_mirror_paste_and_undo() {
        let mut doc = Document::blank(512);
        doc.paint((1, 1), 10);
        doc.paint((2, 1), 20);
        let mut clip = Clipboard::copy(&doc, 0, (1, 1), (2, 2)).unwrap();
        clip.rotate();
        clip.mirror();
        clip.paste(&mut doc, 0, (10, 10)).unwrap();
        assert_eq!(doc.get((10, 10)), 10);
        assert_eq!(doc.get((10, 11)), 20);
        assert!(clip.paste(&mut doc, 0, (511, 511)).is_err());
        doc.undo();
        assert_eq!(doc.get((10, 10)), 0);
    }
}
