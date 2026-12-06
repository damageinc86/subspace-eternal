//! Eternal Object: sparse, reusable multilayer construction data.
use super::document::{Document, Position};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub width: u16,
    pub height: u16,
    pub anchor: Position,
    pub cells: BTreeMap<(u8, Position), u16>,
}

impl Object {
    pub fn capture(doc: &Document, a: Position, b: Position) -> Result<Self, &'static str> {
        let min = (a.0.min(b.0), a.1.min(b.1));
        let max = (a.0.max(b.0), a.1.max(b.1));
        if max.0 >= doc.edge() || max.1 >= doc.edge() {
            return Err("Object selection outside canvas");
        }
        let mut cells = BTreeMap::new();
        for y in min.1..=max.1 {
            for x in min.0..=max.0 {
                for layer in 0..=3 {
                    let id = if layer == 0 {
                        u16::from(doc.get((x, y)))
                    } else {
                        doc.layer_tile(layer, (x, y))
                    };
                    if id != 0 {
                        cells.insert((layer, (x - min.0, y - min.1)), id);
                    }
                }
            }
        }
        Ok(Self {
            width: max.0 - min.0 + 1,
            height: max.1 - min.1 + 1,
            anchor: (0, 0),
            cells,
        })
    }

    fn validate(&self) -> Result<(), &'static str> {
        if !(1..=1024).contains(&self.width)
            || !(1..=1024).contains(&self.height)
            || self.anchor.0 >= self.width
            || self.anchor.1 >= self.height
        {
            return Err("Invalid object dimensions or anchor");
        }
        for (&(layer, (x, y)), &id) in &self.cells {
            if layer > 3
                || x >= self.width
                || y >= self.height
                || id == 0
                || (layer == 0 && id > 255)
            {
                return Err("Invalid object tile");
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        let mut bytes = b"EOB\0".to_vec();
        for value in [1, self.width, self.height, self.anchor.0, self.anchor.1] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&(self.cells.len() as u32).to_le_bytes());
        for (&(layer, (x, y)), &id) in &self.cells {
            bytes.push(layer);
            for value in [x, y, id] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 18 || !bytes.starts_with(b"EOB\0") {
            return Err("Invalid EOB header");
        }
        let read = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        if read(4) != 1 {
            return Err("Unsupported EOB version");
        }
        let count = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
        if count > 4 * 1024 * 1024 || bytes.len() != 18 + count * 7 {
            return Err("Invalid EOB payload length");
        }
        let mut object = Self {
            width: read(6),
            height: read(8),
            anchor: (read(10), read(12)),
            cells: BTreeMap::new(),
        };
        for record in bytes[18..].as_chunks::<7>().0 {
            let x = u16::from_le_bytes([record[1], record[2]]);
            let y = u16::from_le_bytes([record[3], record[4]]);
            let id = u16::from_le_bytes([record[5], record[6]]);
            if object.cells.insert((record[0], (x, y)), id).is_some() {
                return Err("Duplicate object tile");
            }
        }
        object.validate()?;
        Ok(object)
    }

    /// Placement anchor follows the object when rotated or mirrored.
    pub fn rotate(&mut self) {
        let h = self.height;
        self.cells = std::mem::take(&mut self.cells)
            .into_iter()
            .map(|((layer, (x, y)), id)| ((layer, (h - 1 - y, x)), id))
            .collect();
        self.anchor = (h - 1 - self.anchor.1, self.anchor.0);
        std::mem::swap(&mut self.width, &mut self.height);
    }

    pub fn mirror(&mut self, horizontal: bool) {
        let transform = |(x, y): Position| {
            if horizontal {
                (self.width - 1 - x, y)
            } else {
                (x, self.height - 1 - y)
            }
        };
        self.cells = std::mem::take(&mut self.cells)
            .into_iter()
            .map(|((layer, p), id)| ((layer, transform(p)), id))
            .collect();
        self.anchor = transform(self.anchor);
    }

    pub fn origin(&self, target: Position, edge: u16) -> Option<Position> {
        let x = target.0.checked_sub(self.anchor.0)?;
        let y = target.1.checked_sub(self.anchor.1)?;
        (u32::from(x) + u32::from(self.width) <= u32::from(edge)
            && u32::from(y) + u32::from(self.height) <= u32::from(edge))
        .then_some((x, y))
    }

    /// Reject unsupported native art IDs before any cells are changed.
    pub fn check_atlas(
        &self,
        atlas: Option<&super::tileset::Extension>,
    ) -> Result<(), &'static str> {
        for (&(layer, _), &id) in &self.cells {
            if layer != 0
                && !(1..=190).contains(&id)
                && !atlas.is_some_and(|a| a.rect(id).is_some())
            {
                return Err("Object requires a compatible extended tileset");
            }
        }
        Ok(())
    }

    /// Nonempty cells stamp onto the corresponding layers; empty cells do not erase.
    pub fn stamp(&self, doc: &mut Document, target: Position) -> Result<(), &'static str> {
        self.validate()?;
        let (x, y) = self
            .origin(target, doc.edge())
            .ok_or("Object exceeds canvas")?;
        doc.end_stroke();
        doc.begin_stroke();
        for layer in 0..=3 {
            doc.paint_layer_many(
                layer,
                self.cells.iter().filter_map(|(&(l, (xx, yy)), &id)| {
                    (l == layer).then_some(((x + xx, y + yy), id))
                }),
            );
        }
        doc.end_stroke();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_transforms_preserve_anchor_and_layers() {
        let mut doc = Document::blank(512);
        doc.paint((10, 10), 1);
        doc.paint_layer_many(2, [((12, 11), 256)]);
        let mut obj = Object::capture(&doc, (10, 10), (12, 11)).unwrap();
        obj.anchor = (2, 1);
        let original = obj.clone();
        assert!(obj.check_atlas(None).is_err());
        obj.rotate();
        assert_eq!((obj.width, obj.height, obj.anchor), (2, 3, (0, 2)));
        assert_eq!(obj.cells[&(2, (0, 2))], 256);
        for _ in 0..3 {
            obj.rotate();
        }
        assert_eq!(obj, original);
        obj.mirror(true);
        obj.mirror(true);
        obj.mirror(false);
        obj.mirror(false);
        assert_eq!(obj, original);
    }

    #[test]
    fn multilayer_capture_roundtrip_and_atomic_stamp() {
        let mut source = Document::blank(512);
        source.paint((10, 10), 1);
        source.paint_layer_many(1, [((11, 10), 300)]);
        source.paint_layer_many(3, [((10, 10), 1)]);
        let object = Object::capture(&source, (10, 10), (11, 11)).unwrap();
        let restored = Object::parse(&object.encode().unwrap()).unwrap();
        assert_eq!(object, restored);
        let mut target = Document::blank(512);
        assert!(restored.stamp(&mut target, (511, 511)).is_err());
        restored.stamp(&mut target, (20, 20)).unwrap();
        assert_eq!(target.get((20, 20)), 1);
        assert_eq!(target.layer_tile(1, (21, 20)), 300);
        assert_eq!(target.layer_tile(3, (20, 20)), 1);
        target.undo();
        assert_eq!(target.get((20, 20)), 0);
        assert_eq!(target.layer_tile(1, (21, 20)), 0);
        target.redo();
        assert_eq!(target.layer_tile(3, (20, 20)), 1);
    }
}
