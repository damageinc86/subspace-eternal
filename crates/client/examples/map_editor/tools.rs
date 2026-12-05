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

pub fn fill(doc: &Document, start: Position, replacement: u8) -> Vec<Position> {
    let edge = usize::from(doc.edge());
    if usize::from(start.0) >= edge || usize::from(start.1) >= edge {
        return Vec::new();
    }
    let target = doc.get(start);
    if target == replacement {
        return Vec::new();
    }
    let mut seen = vec![false; edge * edge];
    let mut queue = VecDeque::from([start]);
    let mut result = Vec::new();
    while let Some((x, y)) = queue.pop_front() {
        let index = usize::from(y) * edge + usize::from(x);
        if seen[index] {
            continue;
        }
        seen[index] = true;
        if doc.get((x, y)) != target {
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
    fn lines_include_both_ends() {
        let cells = line((9, 2), (2, 6));
        assert_eq!(cells.first(), Some(&(9, 2)));
        assert_eq!(cells.last(), Some(&(2, 6)));
        assert_eq!(cells.len(), 8);
    }
}
