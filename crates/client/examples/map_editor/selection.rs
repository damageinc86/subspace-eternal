//! Rectangular layer clipboard. Empty cells are preserved for exact pasting.
use super::document::{Document, Position};

pub(super) enum Geometry<'a> {
    Rectangle(Position, Position),
    Polygon(&'a [Position]),
    Mask(&'a TileMask),
}

impl Geometry<'_> {
    pub fn bounds(&self) -> (Position, Position) {
        match self {
            Self::Rectangle(a, b) => ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))),
            Self::Polygon(points) => {
                let mut low = points[0];
                let mut high = low;
                for &(x, y) in &points[1..] {
                    low = (low.0.min(x), low.1.min(y));
                    high = (high.0.max(x), high.1.max(y));
                }
                (low, high)
            }
            Self::Mask(mask) => (mask.origin, mask.end),
        }
    }

    pub fn contains(&self, p: Position) -> bool {
        match self {
            Self::Rectangle(_, _) => {
                let (a, b) = self.bounds();
                (a.0..=b.0).contains(&p.0) && (a.1..=b.1).contains(&p.1)
            }
            Self::Polygon(points) => polygon_contains(points, p),
            Self::Mask(mask) => mask.contains(p),
        }
    }
}

pub(super) fn geometry<'a>(
    area: Option<(Position, Position)>,
    polygon: &'a [Position],
    mask: Option<&'a TileMask>,
) -> Option<Geometry<'a>> {
    if let Some(mask) = mask {
        Some(Geometry::Mask(mask))
    } else if polygon.len() >= 3 {
        Some(Geometry::Polygon(polygon))
    } else {
        area.map(|(a, b)| Geometry::Rectangle(a, b))
    }
}

pub(super) fn translate((x, y): Position, (dx, dy): (i32, i32)) -> Option<Position> {
    Some((
        (i32::from(x) + dx).try_into().ok()?,
        (i32::from(y) + dy).try_into().ok()?,
    ))
}

pub(super) struct TileMask {
    pub origin: Position,
    end: Position,
    cells: Vec<bool>,
}

impl TileMask {
    pub fn from_positions(positions: &[Position]) -> Option<Self> {
        let min = (
            positions.iter().map(|p| p.0).min()?,
            positions.iter().map(|p| p.1).min()?,
        );
        let max = (
            positions.iter().map(|p| p.0).max()?,
            positions.iter().map(|p| p.1).max()?,
        );
        let width = usize::from(max.0 - min.0 + 1);
        let mut cells = vec![false; width * usize::from(max.1 - min.1 + 1)];
        for &(x, y) in positions {
            cells[usize::from(y - min.1) * width + usize::from(x - min.0)] = true;
        }
        Some(Self {
            origin: min,
            end: max,
            cells,
        })
    }

    pub fn contains(&self, (x, y): Position) -> bool {
        let (a, b) = (self.origin, self.end);
        x >= a.0
            && y >= a.1
            && x <= b.0
            && y <= b.1
            && self.cells[usize::from(y - a.1) * usize::from(b.0 - a.0 + 1) + usize::from(x - a.0)]
    }

    pub fn copy(&self, doc: &Document, layer: u8) -> Option<Clipboard> {
        let mut clip = Clipboard::copy(doc, layer, self.origin, self.end)?;
        clip.mask.clone_from(&self.cells);
        Some(clip)
    }

    pub fn move_to(
        &mut self,
        doc: &mut Document,
        layer: u8,
        target: Position,
        keep_destination_tiles: bool,
    ) -> Result<(), &'static str> {
        let mut clip = self.copy(doc, layer).ok_or("Invalid selection")?;
        if keep_destination_tiles {
            clip.skip_empty();
        }
        clip.move_from(doc, layer, self.origin, target)?;
        self.end = (
            target.0 + self.end.0 - self.origin.0,
            target.1 + self.end.1 - self.origin.1,
        );
        self.origin = target;
        Ok(())
    }
}

pub struct Clipboard {
    pub width: u16,
    pub height: u16,
    cells: Vec<u16>,
    mask: Vec<bool>,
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
            mask: vec![true; cells.len()],
            cells,
        })
    }

    pub fn copy_polygon(doc: &Document, layer: u8, points: &[Position]) -> Option<Self> {
        if points.len() < 3 || points.len() > 256 {
            return None;
        }
        let a = (
            points.iter().map(|p| p.0).min()?,
            points.iter().map(|p| p.1).min()?,
        );
        let b = (
            points.iter().map(|p| p.0).max()?,
            points.iter().map(|p| p.1).max()?,
        );
        let mut clip = Self::copy(doc, layer, a, b)?;
        for y in 0..clip.height {
            for x in 0..clip.width {
                let index = usize::from(y) * usize::from(clip.width) + usize::from(x);
                clip.mask[index] = polygon_contains(points, (a.0 + x, a.1 + y));
            }
        }
        Some(clip)
    }

    pub fn rotate(&mut self) {
        let mut cells = vec![0; self.cells.len()];
        let mut mask = vec![false; self.mask.len()];
        for y in 0..usize::from(self.height) {
            for x in 0..usize::from(self.width) {
                let dst = x * usize::from(self.height) + usize::from(self.height) - 1 - y;
                let src = y * usize::from(self.width) + x;
                cells[dst] = self.cells[src];
                mask[dst] = self.mask[src];
            }
        }
        self.cells = cells;
        self.mask = mask;
        std::mem::swap(&mut self.width, &mut self.height);
    }

    pub fn mirror(&mut self) {
        for row in self.cells.chunks_exact_mut(usize::from(self.width)) {
            row.reverse();
        }
        for row in self.mask.chunks_exact_mut(usize::from(self.width)) {
            row.reverse();
        }
    }

    pub fn mirror_vertical(&mut self) {
        self.cells.reverse();
        self.mask.reverse();
        self.mirror();
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = b"EPF\0".to_vec();
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&self.width.to_le_bytes());
        bytes.extend_from_slice(&self.height.to_le_bytes());
        for id in &self.cells {
            bytes.extend_from_slice(&id.to_le_bytes());
        }
        bytes.extend(self.mask.iter().map(|&selected| u8::from(selected)));
        bytes
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 10
            || &bytes[..4] != b"EPF\0"
            || !matches!(u16::from_le_bytes([bytes[4], bytes[5]]), 1 | 2)
        {
            return Err("Invalid EPF header or version");
        }
        let width = u16::from_le_bytes([bytes[6], bytes[7]]);
        let height = u16::from_le_bytes([bytes[8], bytes[9]]);
        if !(1..=1024).contains(&width) || !(1..=1024).contains(&height) {
            return Err("Invalid prefab dimensions");
        }
        let count = usize::from(width) * usize::from(height);
        let version = bytes[4];
        if bytes.len() != 10 + count * if version == 1 { 2 } else { 3 } {
            return Err("Invalid prefab payload length");
        }
        let cells: Vec<u16> = bytes[10..10 + count * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let mask = if version == 1 {
            vec![true; count]
        } else {
            let raw = &bytes[10 + count * 2..];
            if raw.iter().any(|&v| v > 1) {
                return Err("Invalid prefab mask");
            }
            raw.iter().map(|&v| v == 1).collect()
        };
        Ok(Self {
            width,
            height,
            cells,
            mask,
        })
    }

    pub fn fits(&self, edge: u16, p: Position) -> bool {
        u32::from(p.0) + u32::from(self.width) <= u32::from(edge)
            && u32::from(p.1) + u32::from(self.height) <= u32::from(edge)
    }

    pub fn selected(&self, x: u16, y: u16) -> bool {
        self.mask[usize::from(y) * usize::from(self.width) + usize::from(x)]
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
        let origin = (a.0.min(b.0), a.1.min(b.1));
        clip.move_from(doc, layer, origin, target)
    }

    pub fn move_marquee(
        doc: &mut Document,
        layer: u8,
        a: Position,
        b: Position,
        target: Position,
    ) -> Result<(), &'static str> {
        let mut clip = Self::copy(doc, layer, a, b).ok_or("Invalid selection")?;
        clip.skip_empty();
        clip.move_from(doc, layer, (a.0.min(b.0), a.1.min(b.1)), target)
    }

    pub fn move_polygon(
        doc: &mut Document,
        layer: u8,
        points: &mut [Position],
        target: Position,
        keep_destination_tiles: bool,
    ) -> Result<(), &'static str> {
        let mut clip = Self::copy_polygon(doc, layer, points).ok_or("Invalid polygon")?;
        if keep_destination_tiles {
            clip.skip_empty();
        }
        let origin = (
            points.iter().map(|p| p.0).min().ok_or("Empty polygon")?,
            points.iter().map(|p| p.1).min().ok_or("Empty polygon")?,
        );
        clip.move_from(doc, layer, origin, target)?;
        for p in points {
            *p = (target.0 + p.0 - origin.0, target.1 + p.1 - origin.1);
        }
        Ok(())
    }

    fn skip_empty(&mut self) {
        for (selected, &id) in self.mask.iter_mut().zip(&self.cells) {
            *selected &= id != 0;
        }
    }

    fn move_from(
        &self,
        doc: &mut Document,
        layer: u8,
        origin: Position,
        target: Position,
    ) -> Result<(), &'static str> {
        if !self.fits(doc.edge(), origin) || !self.fits(doc.edge(), target) {
            return Err("Move would exceed canvas");
        }
        doc.begin_stroke();
        doc.paint_layer_many(
            layer,
            (0..self.height).flat_map(|y| {
                (0..self.width).filter_map(move |x| {
                    self.selected(x, y)
                        .then_some(((origin.0 + x, origin.1 + y), 0))
                })
            }),
        );
        let result = self.paste(doc, layer, target);
        doc.end_stroke();
        result
    }

    pub fn paste(&self, doc: &mut Document, layer: u8, p: Position) -> Result<(), &'static str> {
        if layer > 3 || !self.fits(doc.edge(), p) {
            return Err("Paste would exceed canvas");
        }
        if layer == 0
            && self
                .cells
                .iter()
                .zip(&self.mask)
                .any(|(&id, &selected)| selected && id > 255)
        {
            return Err("Native tile IDs cannot be pasted to legacy layer");
        }
        let width = usize::from(self.width);
        doc.paint_layer_many(
            layer,
            self.cells
                .iter()
                .enumerate()
                .filter(|(i, _)| self.mask[*i])
                .map(|(i, &id)| ((p.0 + (i % width) as u16, p.1 + (i / width) as u16), id)),
        );
        Ok(())
    }
}

/// Even-odd polygon rasterization at tile centers; boundary tiles are included.
pub fn polygon_contains(points: &[Position], p: Position) -> bool {
    let (x, y) = (i64::from(p.0), i64::from(p.1));
    let mut inside = false;
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let (ax, ay) = (i64::from(a.0), i64::from(a.1));
        let (bx, by) = (i64::from(b.0), i64::from(b.1));
        let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
        if cross == 0 && x >= ax.min(bx) && x <= ax.max(bx) && y >= ay.min(by) && y <= ay.max(by) {
            return true;
        }
        if (ay > y) != (by > y) && (cross > 0) == (by > ay) {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wand_copies_only_the_contiguous_tile_region() {
        let mut doc = Document::blank(512);
        doc.paint_many([
            ((4, 4), 2),
            ((4, 5), 2),
            ((5, 5), 2),
            ((5, 4), 3),
            ((7, 4), 2),
        ]);
        let mask = TileMask::from_positions(&super::super::tools::matching_region(&doc, 0, (4, 4)))
            .unwrap();
        assert!(mask.contains((5, 5)));
        assert!(!mask.contains((5, 4)) && !mask.contains((7, 4)));
        let clip = mask.copy(&doc, 0).unwrap();
        doc.paint((21, 21), 8);
        clip.paste(&mut doc, 0, (20, 21)).unwrap();
        assert_eq!(doc.get((21, 21)), 8);
        assert_eq!(doc.get((21, 22)), 2);
    }

    #[test]
    fn polygon_mask_preserves_unselected_destination() {
        let mut doc = Document::blank(512);
        doc.paint((1, 1), 10);
        doc.paint((3, 3), 20);
        doc.paint((12, 12), 30);
        let clip = Clipboard::copy_polygon(&doc, 0, &[(1, 1), (3, 1), (1, 3)]).unwrap();
        assert!(!clip.selected(2, 2));
        let clip = Clipboard::parse(&clip.encode()).unwrap();
        clip.paste(&mut doc, 0, (10, 10)).unwrap();
        assert_eq!(doc.get((10, 10)), 10);
        assert_eq!(doc.get((12, 12)), 30);
    }

    #[test]
    fn polygon_move_preserves_unselected_cells() {
        let mut doc = Document::blank(512);
        doc.paint_many([((1, 1), 10), ((3, 3), 20), ((12, 12), 30)]);
        let mut points = [(1, 1), (3, 1), (1, 3)];
        Clipboard::move_polygon(&mut doc, 0, &mut points, (10, 10), false).unwrap();
        assert_eq!(points[0], (10, 10));
        assert_eq!(doc.get((1, 1)), 0);
        assert_eq!(doc.get((3, 3)), 20);
        assert_eq!(doc.get((10, 10)), 10);
        assert_eq!(doc.get((12, 12)), 30);
        doc.undo();
        assert_eq!(doc.get((1, 1)), 10);
        assert_eq!(doc.get((10, 10)), 0);
    }

    #[test]
    fn drag_moves_only_occupied_tiles_in_a_shaped_selection() {
        let mut doc = Document::blank(512);
        doc.paint_many([((1, 1), 10), ((2, 2), 20), ((6, 5), 30), ((6, 6), 40)]);
        let mut mask = TileMask::from_positions(&[(1, 1), (2, 1), (1, 2)]).unwrap();
        mask.move_to(&mut doc, 0, (5, 5), true).unwrap();

        assert_eq!(Geometry::Mask(&mask).bounds(), ((5, 5), (6, 6)));
        assert!(mask.contains((6, 5)));
        assert!(!mask.contains((6, 6)));
        assert_eq!(doc.get((5, 5)), 10);
        assert_eq!(doc.get((6, 5)), 30);
        assert_eq!(doc.get((6, 6)), 40);
        assert_eq!(doc.get((2, 2)), 20);
        doc.undo();
        assert_eq!(doc.get((1, 1)), 10);
        assert_eq!(doc.get((5, 5)), 0);
    }

    #[test]
    fn overlapping_move_is_one_undo() {
        let mut doc = Document::blank(512);
        doc.paint_many([((1, 1), 10), ((2, 1), 20), ((3, 1), 30)]);
        Clipboard::move_area(&mut doc, 0, (1, 1), (2, 1), (2, 1)).unwrap();
        assert_eq!(
            (doc.get((1, 1)), doc.get((2, 1)), doc.get((3, 1))),
            (0, 10, 20)
        );
        doc.undo();
        assert_eq!(
            (doc.get((1, 1)), doc.get((2, 1)), doc.get((3, 1))),
            (10, 20, 30)
        );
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
