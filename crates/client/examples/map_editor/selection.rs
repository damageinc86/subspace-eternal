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

    pub fn paste(&self, doc: &mut Document, layer: u8, p: Position) -> Result<(), &'static str> {
        if layer > 3
            || u32::from(p.0) + u32::from(self.width) > u32::from(doc.edge())
            || u32::from(p.1) + u32::from(self.height) > u32::from(doc.edge())
        {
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
