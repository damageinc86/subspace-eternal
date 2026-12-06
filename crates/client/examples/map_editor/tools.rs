//! Pure construction tools; caller commits the returned cells as one transaction.
use super::document::{Document, Position};
use std::collections::VecDeque;

pub fn line(a: Position, b: Position) -> Vec<Position> {
    let (mut x, mut y) = (i32::from(a.0), i32::from(a.1));
    let (tx, ty) = (i32::from(b.0), i32::from(b.1));
    let dx = (tx - x).abs();
    let dy = -(ty - y).abs();
    let sx = if x < tx { 1 } else { -1 };
    let sy = if y < ty { 1 } else { -1 };
    let mut error = dx + dy;
    let mut cells = Vec::new();
    loop {
        cells.push((x as u16, y as u16));
        if (x, y) == (tx, ty) {
            break;
        }
        let e = 2 * error;
        if e >= dy {
            error += dy;
            x += sx;
        }
        if e <= dx {
            error += dx;
            y += sy;
        }
    }
    cells
}

pub fn rectangle(a: Position, b: Position, filled: bool) -> Vec<Position> {
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    let mut cells = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if filled || x == x0 || x == x1 || y == y0 || y == y1 {
                cells.push((x, y));
            }
        }
    }
    cells
}

/// Raster ellipse contained within the inclusive bounding rectangle.
pub fn ellipse(a: Position, b: Position, filled: bool) -> Vec<Position> {
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    let w = i64::from(x1 - x0);
    let h = i64::from(y1 - y0);
    if w == 0 || h == 0 {
        return line(a, b);
    }
    let inside = |x: i64, y: i64| {
        let dx = 2 * x - w;
        let dy = 2 * y - h;
        dx * dx * h * h + dy * dy * w * w <= w * w * h * h
    };
    let mut cells = Vec::new();
    for y in 0..=h {
        for x in 0..=w {
            if inside(x, y)
                && (filled
                    || !inside(x - 1, y)
                    || !inside(x + 1, y)
                    || !inside(x, y - 1)
                    || !inside(x, y + 1))
            {
                cells.push((x0 + x as u16, y0 + y as u16));
            }
        }
    }
    cells
}

/// Interpolated square brush footprint, clipped to the canvas.
pub fn stroke(a: Position, b: Position, radius: u16, edge: u16, symmetry: u8) -> Vec<Position> {
    let mut cells = std::collections::BTreeSet::new();
    for (x, y) in line(a, b) {
        for yy in y.saturating_sub(radius)..=y.saturating_add(radius).min(edge - 1) {
            for xx in x.saturating_sub(radius)..=x.saturating_add(radius).min(edge - 1) {
                cells.insert((xx, yy));
                if symmetry & 1 != 0 {
                    cells.insert((edge - 1 - xx, yy));
                }
                if symmetry & 2 != 0 {
                    cells.insert((xx, edge - 1 - yy));
                }
                if symmetry & 3 == 3 {
                    cells.insert((edge - 1 - xx, edge - 1 - yy));
                }
            }
        }
    }
    cells.into_iter().collect()
}

/// Use the same rasterization for previews and committed shapes.
pub fn shape(tool: u8, a: Position, b: Position, edge: u16, symmetry: u8) -> Vec<Position> {
    let original = match tool {
        1 => line(a, b),
        6 => rectangle(a, b, true),
        7 => ellipse(a, b, false),
        8 => ellipse(a, b, true),
        _ => rectangle(a, b, false),
    };
    if symmetry == 0 {
        return original;
    }
    let mut cells = std::collections::BTreeSet::new();
    for (x, y) in original {
        cells.insert((x, y));
        if symmetry & 1 != 0 {
            cells.insert((edge - 1 - x, y));
        }
        if symmetry & 2 != 0 {
            cells.insert((x, edge - 1 - y));
        }
        if symmetry & 3 == 3 {
            cells.insert((edge - 1 - x, edge - 1 - y));
        }
    }
    cells.into_iter().collect()
}

pub fn fill(doc: &Document, start: Position, replacement: u8) -> Vec<Position> {
    fill_layer(doc, 0, start, u16::from(replacement))
}

pub fn fill_layer(doc: &Document, layer: u8, start: Position, replacement: u16) -> Vec<Position> {
    if start.0 >= doc.edge()
        || start.1 >= doc.edge()
        || layer_value(doc, layer, start) == replacement
    {
        return Vec::new();
    }
    matching_region(doc, layer, start)
}

pub(super) fn layer_value(doc: &Document, layer: u8, cell: Position) -> u16 {
    if layer == 0 {
        u16::from(doc.get(cell))
    } else {
        doc.layer_tile(layer, cell)
    }
}

pub(super) fn matching_region(doc: &Document, layer: u8, start: Position) -> Vec<Position> {
    let edge = usize::from(doc.edge());
    if usize::from(start.0) >= edge || usize::from(start.1) >= edge {
        return Vec::new();
    }
    let target = layer_value(doc, layer, start);
    let mut seen = vec![false; edge * edge];
    let mut queue = VecDeque::from([start]);
    let mut result = Vec::new();
    while let Some((x, y)) = queue.pop_front() {
        let index = usize::from(y) * edge + usize::from(x);
        if seen[index] {
            continue;
        }
        seen[index] = true;
        if layer_value(doc, layer, (x, y)) != target {
            continue;
        }
        result.push((x, y));
        if x > 0 {
            queue.push_back((x - 1, y));
        }
        if y > 0 {
            queue.push_back((x, y - 1));
        }
        if usize::from(x) + 1 < edge {
            queue.push_back((x + 1, y));
        }
        if usize::from(y) + 1 < edge {
            queue.push_back((x, y + 1));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_and_fill_are_undoable() {
        let mut doc = Document::default();
        let border = rectangle((4, 4), (8, 8), false);
        assert_eq!(border.len(), 16);
        doc.paint_many(border.into_iter().map(|p| (p, 1)));
        let inside = fill(&doc, (5, 5), 2);
        assert_eq!(inside.len(), 9);
        doc.paint_many(inside.into_iter().map(|p| (p, 2)));
        doc.undo();
        assert_eq!(doc.get((5, 5)), 0);
        assert_eq!(doc.get((4, 4)), 1);
        doc.redo();
        assert_eq!(doc.get((5, 5)), 2);
    }

    #[test]
    fn ellipse_and_mirrored_stroke() {
        let cells = ellipse((2, 2), (8, 8), true);
        assert!(cells.contains(&(5, 5)));
        assert!(!cells.contains(&(2, 2)));
        assert!(!ellipse((2, 2), (8, 8), false).contains(&(5, 5)));
        let brush = stroke((0, 0), (3, 0), 1, 512, 3);
        assert!(brush.contains(&(4, 1)));
        assert!(brush.contains(&(507, 1)));
        assert!(brush.contains(&(511, 0)));
        assert!(brush.contains(&(511, 511)));
        assert!(brush.contains(&(0, 511)));
    }

    #[test]
    fn geometric_symmetry_matches_four_quadrants() {
        let cells = shape(6, (1, 2), (3, 4), 512, 3);
        assert_eq!(cells.len(), 36);
        assert!(cells.contains(&(1, 2)));
        assert!(cells.contains(&(510, 2)));
        assert!(cells.contains(&(1, 509)));
        assert!(cells.contains(&(510, 509)));
    }

    #[test]
    fn lines_include_both_ends() {
        let cells = line((9, 2), (2, 6));
        assert_eq!(cells.first(), Some(&(9, 2)));
        assert_eq!(cells.last(), Some(&(2, 6)));
        assert_eq!(cells.len(), 8);
    }
}
