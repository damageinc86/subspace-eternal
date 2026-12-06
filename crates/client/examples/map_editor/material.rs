//! Opt-in material groups with explicit or consecutive NESW artwork variants.
use super::document::{Document, Position};
use std::collections::BTreeSet;

pub fn brush(doc: &mut Document, layer: u8, p: Position, base: u16, erase: bool) {
    if !(256..=u16::MAX - 15).contains(&base) {
        return;
    }
    let variants = std::array::from_fn(|i| base + i as u16);
    brush_variants(doc, layer, p, &variants, erase);
}

/// Apply explicit connectivity variants as one reversible map operation.
/// Nonmembers are never overwritten, including while erasing.
pub fn brush_variants(doc: &mut Document, layer: u8, p: Position, variants: &[u16; 16], erase: bool) {
    if !(1..=2).contains(&layer)
        || variants.contains(&0)
        || p.0 >= doc.edge()
        || p.1 >= doc.edge()
    {
        return;
    }
    let member = |id| variants.contains(&id);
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
            let mut mask = 0usize;
            for (i, n) in neighbors(q).into_iter().enumerate() {
                if occupied(n) {
                    mask |= 1 << i;
                }
            }
            edits.push((q, variants[mask]));
        }
    }
    doc.paint_layer_many(layer, edits);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_variants_retile_and_preserve_foreign_art() {
        let mut doc = Document::blank(512);
        let variants = std::array::from_fn(|i| 20 + i as u16 * 2);
        doc.paint_layer_many(1, [((6, 4), 99)]);
        brush_variants(&mut doc, 1, (4, 4), &variants, false);
        brush_variants(&mut doc, 1, (5, 4), &variants, false);
        assert_eq!(doc.layer_tile(1, (4, 4)), variants[2]);
        assert_eq!(doc.layer_tile(1, (5, 4)), variants[8]);
        brush_variants(&mut doc, 1, (6, 4), &variants, false);
        assert_eq!(doc.layer_tile(1, (6, 4)), 99);
        brush_variants(&mut doc, 1, (5, 4), &variants, true);
        assert_eq!(doc.layer_tile(1, (4, 4)), variants[0]);
        doc.undo();
        assert_eq!(doc.layer_tile(1, (5, 4)), variants[8]);
    }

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
