//! Explicit opt-in material groups; sixteen consecutive atlas IDs encode NESW masks.
use super::document::{Document, Position};
use std::collections::BTreeSet;

pub fn brush(doc: &mut Document, layer: u8, p: Position, base: u16, erase: bool) {
    if !(1..=2).contains(&layer)
        || base < 256
        || base > u16::MAX - 15
        || p.0 >= doc.edge()
        || p.1 >= doc.edge()
    {
        return;
    }
    let member = |id| id >= base && id <= base + 15;
    let old = doc.layer_tile(layer, p);
    if (erase && !member(old)) || (!erase && old != 0 && !member(old)) {
        return;
    }
    let neighbors = |(x, y): Position| {
        [
            (x, y.wrapping_sub(1)),
            (x + 1, y),
            (x, y + 1),
            (x.wrapping_sub(1), y),
        ]
    };
    let occupied = |q: Position| {
        q.0 < doc.edge()
            && q.1 < doc.edge()
            && if q == p {
                !erase
            } else {
                member(doc.layer_tile(layer, q))
            }
    };
    let mut affected = BTreeSet::from([p]);
    affected.extend(neighbors(p));
    let mut edits = Vec::new();
    for q in affected {
        if q == p && erase {
            edits.push((q, 0));
        } else if occupied(q) {
            let mut mask = 0u16;
            for (i, n) in neighbors(q).into_iter().enumerate() {
                if occupied(n) {
                    mask |= 1 << i;
                }
            }
            edits.push((q, base + mask));
        }
    }
    doc.paint_layer_many(layer, edits);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joining_and_removing_retiles_neighbors() {
        let mut doc = Document::blank(512);
        brush(&mut doc, 1, (4, 4), 256, false);
        brush(&mut doc, 1, (5, 4), 256, false);
        assert_eq!(doc.layer_tile(1, (4, 4)), 258);
        assert_eq!(doc.layer_tile(1, (5, 4)), 264);
        brush(&mut doc, 1, (5, 4), 256, true);
        assert_eq!(doc.layer_tile(1, (4, 4)), 256);
        doc.undo();
        assert_eq!(doc.layer_tile(1, (4, 4)), 258);
        assert_eq!(doc.layer_tile(1, (5, 4)), 264);
    }
}
