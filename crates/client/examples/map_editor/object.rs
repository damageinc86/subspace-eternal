//! Eternal Object: sparse, reusable multilayer construction data.
use super::document::{Document, Position};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub width: u16,
    pub height: u16,
    pub anchor: Position,
    /// Stable palette identity (v1 files have no identity).
    pub palette: Option<u64>,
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
            palette: None,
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
        for value in [
            if self.palette.is_some() { 2 } else { 1 },
            self.width,
            self.height,
            self.anchor.0,
            self.anchor.1,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&(self.cells.len() as u32).to_le_bytes());
        for (&(layer, (x, y)), &id) in &self.cells {
            bytes.push(layer);
            for value in [x, y, id] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        if let Some(identity) = self.palette {
            bytes.extend_from_slice(&identity.to_le_bytes());
        }
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 18 || !bytes.starts_with(b"EOB\0") {
            return Err("Invalid EOB header");
        }
        let read = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let version = read(4);
        if !matches!(version, 1 | 2) {
            return Err("Unsupported EOB version");
        }
        let count = u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize;
        let end = 18 + count * 7;
        if count > 4 * 1024 * 1024 || bytes.len() != end + if version == 2 { 8 } else { 0 } {
            return Err("Invalid EOB payload length");
        }
        let mut object = Self {
            width: read(6),
            height: read(8),
            anchor: (read(10), read(12)),
            palette: (version == 2).then(|| u64::from_le_bytes(bytes[end..].try_into().unwrap())),
            cells: BTreeMap::new(),
        };
        for record in bytes[18..end].as_chunks::<7>().0 {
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

    /// Fingerprint the complete effective atlas, including original bitmap,
    /// animation, collision, materials and behavior. Conservative equality
    /// check, not a cryptographic signature or automatic tile remapping.
    pub fn palette_identity(
        atlas: Option<&super::tileset::Extension>,
        base_bmp: &[u8],
    ) -> Result<u64, &'static str> {
        let mut effective = atlas.cloned().unwrap_or_default();
        if effective.base_bmp.is_empty() {
            effective.base_bmp = super::tileset::Extension::from_bmp(base_bmp.to_vec())?.base_bmp;
        }
        let bytes = effective.encode()?;
        Ok(bytes.iter().fold(0xcbf29ce484222325u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        }))
    }

    pub fn check_palette(&self, identity: u64) -> Result<(), &'static str> {
        match self.palette {
            Some(value) if value == identity => Ok(()),
            Some(_) => Err("Object was created with a different tileset; load its original library"),
            None => Err("Unbound v1 object; explicitly bind to the current palette after checking its preview"),
        }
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

/// Bounded, read-only directory browser. Thumbnails represent occupancy
/// per layer rather than guessing the source artwork from tile IDs.
pub struct Entry {
    pub path: std::path::PathBuf,
    pub width: u16,
    pub height: u16,
    pub palette: Option<u64>,
    pub thumbnail: [u8; 32 * 32],
}

pub fn load(path: &std::path::Path) -> Result<Object, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Object exceeds size limit".into());
    }
    Object::parse(&bytes).map_err(str::to_owned)
}

pub fn browse(root: &std::path::Path) -> Result<(Vec<Entry>, usize), String> {
    let mut paths = Vec::new();
    let mut skipped = 0;
    for item in std::fs::read_dir(root)
        .map_err(|e| e.to_string())?
        .take(4096)
    {
        let Ok(item) = item else {
            skipped += 1;
            continue;
        };
        let path = item.path();
        if item.file_type().is_ok_and(|t| t.is_file())
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("eob"))
        {
            paths.push(path);
        }
    }
    paths.sort();
    let mut entries = Vec::new();
    let mut budget = 64 * 1024 * 1024u64;
    for path in paths {
        let len = std::fs::metadata(&path).map_or(u64::MAX, |m| m.len());
        if entries.len() >= 256 || len > budget || len > 32 * 1024 * 1024 {
            skipped += 1;
            continue;
        }
        budget -= len;
        let Ok(obj) = load(&path) else {
            skipped += 1;
            continue;
        };
        let mut thumbnail = [0; 32 * 32];
        for &(layer, (x, y)) in obj.cells.keys() {
            let tx = usize::from(x) * 32 / usize::from(obj.width);
            let ty = usize::from(y) * 32 / usize::from(obj.height);
            thumbnail[ty * 32 + tx] |= 1 << layer;
        }
        entries.push(Entry {
            path,
            width: obj.width,
            height: obj.height,
            palette: obj.palette,
            thumbnail,
        });
    }
    Ok((entries, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_binding_roundtrips_and_rejects_other_palettes() {
        let mut doc = Document::blank(512);
        doc.paint((10, 10), 1);
        let mut obj = Object::capture(&doc, (10, 10), (10, 10)).unwrap();
        assert!(obj.check_palette(1).is_err());
        obj.palette = Some(1);
        let restored = Object::parse(&obj.encode().unwrap()).unwrap();
        assert_eq!(obj, restored);
        assert!(restored.check_palette(1).is_ok());
        assert!(restored.check_palette(2).is_err());
    }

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
