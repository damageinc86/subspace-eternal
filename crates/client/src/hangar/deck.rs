//! The hangar deck as a `sim` tile map: tiles outside the deck outline
//! are walls, so a ship flies with the game's own physics and bounces off
//! the hangar's walls and its blue barrier.

use sim::map::TileMap;

/// Whether point `p` is inside polygon `poly` (even-odd rule).
pub fn inside(poly: &[(i32, i32)], p: (i32, i32)) -> bool {
    let (px, py) = (p.0 as i64, p.1 as i64);
    let mut odd = false;
    let n = poly.len();
    for i in 0..n {
        let (ax, ay) = (poly[i].0 as i64, poly[i].1 as i64);
        let (bx, by) = (poly[(i + 1) % n].0 as i64, poly[(i + 1) % n].1 as i64);
        if (ay > py) != (by > py) {
            // x where the edge crosses the row, compared without division.
            let lhs = (px - ax) * (by - ay);
            let rhs = (bx - ax) * (py - ay);
            if (by > ay && lhs < rhs) || (by < ay && lhs > rhs) {
                odd = !odd;
            }
        }
    }
    odd
}

/// The deck as tiles (16 picture pixels each): open where the tile's
/// middle is inside the deck outline and not on a solid thing (`blocks`,
/// x y w h: crates, lockers, consoles), walls everywhere else in and
/// around the picture.
pub fn tile_map(deck: &[(i32, i32)], blocks: &[(i32, i32, i32, i32)]) -> TileMap {
    let mut m = TileMap::empty();
    let max_x = deck.iter().map(|p| p.0).max().unwrap_or(0) / 16 + 4;
    let max_y = deck.iter().map(|p| p.1).max().unwrap_or(0) / 16 + 4;
    for ty in 0..=max_y.min(1023) {
        for tx in 0..=max_x.min(1023) {
            let c = (tx * 16 + 8, ty * 16 + 8);
            let on_block = blocks
                .iter()
                .any(|&(x, y, w, h)| (x..x + w).contains(&c.0) && (y..y + h).contains(&c.1));
            if !inside(deck, c) || on_block {
                m.set(tx as i64, ty as i64, 1);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_test() {
        let square = [(0, 0), (100, 0), (100, 100), (0, 100)];
        assert!(inside(&square, (50, 50)));
        assert!(!inside(&square, (150, 50)));
        assert!(!inside(&square, (50, -5)));
    }

    #[test]
    fn hangar_18_walls_scanned_from_the_picture() {
        // Points in picture pixels (art pixel x 3) on the new Hangar 18.
        let l = crate::hangar::layout::parse(include_str!("../../../../assets/hangar/layout.txt"))
            .unwrap();
        let m = tile_map(&l.deck, &l.blocks);
        let solid = |px: i64, py: i64| m.is_solid(px / 16, py / 16);
        assert!(!solid(960, 600), "the landing square is open");
        assert!(!solid(400, 600), "the left side of the deck");
        assert!(!solid(1520, 600), "the right side of the deck");
        assert!(!solid(200, 620), "the left door alcove");
        assert!(!solid(1720, 620), "the right door alcove");
        assert!(!solid(960, 300), "under the blue barrier");
        assert!(solid(960, 230), "the blue barrier is a wall");
        assert!(solid(960, 100), "space beyond the barrier is shut");
        assert!(solid(120, 620), "the left door itself");
        assert!(solid(240, 800), "the left wall");
        assert!(solid(1680, 800), "the right wall");
        assert!(solid(960, 1000), "the bottom wall");
        assert!(solid(960, 930), "the bottom door's housing");
        assert!(solid(300, 960), "the cut-off bottom-left corner");
        assert!(solid(550, 330), "the lockers at the top left");
        assert!(solid(1350, 330), "the lockers at the top right");
        assert!(solid(1500, 320), "the data terminal console");
        assert!(solid(340, 750), "the upper crate");
        assert!(solid(380, 820), "the lower crate");
    }

    #[test]
    fn every_spot_is_on_open_deck() {
        let l = crate::hangar::layout::parse(include_str!("../../../../assets/hangar/layout.txt"))
            .unwrap();
        let m = tile_map(&l.deck, &l.blocks);
        for s in &l.spots {
            assert!(!m.is_solid(s.x as i64 / 16, s.y as i64 / 16), "spot {s:?}");
        }
    }
}
