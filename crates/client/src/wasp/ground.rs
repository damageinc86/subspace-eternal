//! Areas a map maker painted, of any size and shape (owner, 2026-12-30: "we
//! want to allow all sorts of maps to be created"): bays, finish lines, cargo
//! fields. Every tile is laid from four quarters, and each quarter
//! is an outer corner, an edge, an inner corner or plain middle, whatever its
//! neighbours make of it. Molasses is a cloud of puffs, some for every tile.

use super::art::built_in;
use super::faded;
use macroquad::prelude::*;
use modes::wasp::has;

const TILE: f32 = 16.0;
const HALF: f32 = 8.0;

/// Which of the five pictures of a sheet a quarter takes: 0 an outer corner, 1
/// an edge above (or below), 2 an edge beside, 3 an inner corner, 4 middle.
/// `right`, `low`: which quarter of tile `t` it is.
pub fn piece(area: &[(i64, i64)], t: (i64, i64), right: bool, low: bool) -> usize {
    let (dx, dy) = (if right { 1 } else { -1 }, if low { 1 } else { -1 });
    let beside = has(area, (t.0 + dx, t.1));
    let above = has(area, (t.0, t.1 + dy));
    match (beside, above) {
        (false, false) => 0,
        (true, false) => 1,
        (false, true) => 2,
        _ if !has(area, (t.0 + dx, t.1 + dy)) => 3,
        _ => 4,
    }
}

/// The middle of an area in map pixels, or of its tile nearest to that.
pub fn heart(area: &[(i64, i64)]) -> Option<Vec2> {
    let n = area.len().max(1) as f32;
    let mid = |&(x, y): &(i64, i64)| vec2(x as f32 * TILE + HALF, y as f32 * TILE + HALF);
    let all = area.iter().map(mid).fold(Vec2::ZERO, |a, b| a + b) / n;
    let inside = (all / TILE).floor();
    if has(area, (inside.x as i64, inside.y as i64)) {
        return Some(all);
    }
    let far = |p: &Vec2| p.distance_squared(all);
    area.iter()
        .map(mid)
        .min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// A sheet of the five pieces.
pub struct Sheet(Texture2D);

impl Sheet {
    /// Lay tile `t` of `area` at `p` on the screen.
    pub fn lay(&self, area: &[(i64, i64)], t: (i64, i64), p: Vec2, c: Color) {
        for (right, low) in [(false, false), (true, false), (false, true), (true, true)] {
            let k = piece(area, t, right, low) as f32;
            let off = vec2(if right { HALF } else { 0.0 }, if low { HALF } else { 0.0 });
            draw_texture_ex(
                &self.0,
                p.x + off.x,
                p.y + off.y,
                c,
                DrawTextureParams {
                    source: Some(Rect::new(k * TILE + off.x, off.y, HALF, HALF)),
                    ..Default::default()
                },
            );
        }
    }
}

pub struct Ground {
    pub bay: [Sheet; 2],
    pub finish: [Sheet; 2],
    pub field: Sheet,
    /// Wisps of fog, 128 x 128 each.
    puffs: Texture2D,
}

impl Ground {
    pub fn new() -> Ground {
        let sheet = |png: &[u8]| Sheet(built_in(png));
        let puffs = built_in(include_bytes!("../../../../assets/wasp/puffs.png"));
        puffs.set_filter(FilterMode::Linear);
        Ground {
            bay: [
                sheet(include_bytes!("../../../../assets/wasp/bay.png")),
                sheet(include_bytes!("../../../../assets/wasp/bay-lights.png")),
            ],
            finish: [
                sheet(include_bytes!("../../../../assets/wasp/finish.png")),
                sheet(include_bytes!("../../../../assets/wasp/finish-lights.png")),
            ],
            field: sheet(include_bytes!("../../../../assets/wasp/field-lights.png")),
            puffs,
        }
    }

    /// One wisp of fog at `at`.
    pub fn wisp(&self, at: Vec2, size: f32, which: u64, c: Color) {
        draw_texture_ex(
            &self.puffs,
            at.x - size / 2.0,
            at.y - size / 2.0,
            c,
            DrawTextureParams {
                source: Some(Rect::new((which % 4) as f32 * 128.0, 0.0, 128.0, 128.0)),
                dest_size: Some(Vec2::splat(size)),
                ..Default::default()
            },
        );
    }

    /// Molasses: slight fog (owner, 2026-12-30: "gaseous cloudy", no slime, and
    /// nothing in it that looks like skulls). Every tile has its own large,
    /// thin wisps that wander round their place, so it takes any shape and
    /// thins out at the edge. Even in colour, with no light or shadow.
    pub fn molasses(&self, seen: &[((i64, i64), Vec2)], tick: u64) {
        let time = tick as f32 / 100.0;
        // How many tiles share a wisp, its size, how far and fast it wanders,
        // its colour.
        let layers = [
            (1, 58.0, 5.0, 0.20, Color::new(0.52, 0.34, 0.18, 0.075)),
            (3, 84.0, 12.0, 0.26, Color::new(0.82, 0.58, 0.33, 0.10)),
        ];
        for (n, (share, size, far, pace, colour)) in layers.into_iter().enumerate() {
            for &((tx, ty), p) in seen {
                let odd = (tx * 7919 + ty * 104_729 + n as i64 * 1299) ^ (tx * ty * 31);
                let odd = odd.rem_euclid(1009);
                if odd % share != 0 {
                    continue;
                }
                let own = odd as f32;
                let turn = time * pace;
                let m = p
                    + HALF
                    + vec2(
                        (turn + own).sin() + 0.5 * (turn * 0.61 + own * 2.3).cos(),
                        (turn * 0.83 + own * 1.7).cos() + 0.5 * (turn * 1.3 + own).sin(),
                    ) * far
                        * 0.67;
                // It swells and thins out, never all at once.
                let breath = (time * pace * 1.4 + own * 3.1).sin();
                let size = size * (1.0 + 0.10 * breath);
                let way = if odd % 2 == 0 { 1.0 } else { -1.0 };
                draw_texture_ex(
                    &self.puffs,
                    m.x - size / 2.0,
                    m.y - size / 2.0,
                    faded(colour, 0.85 + 0.15 * breath),
                    DrawTextureParams {
                        source: Some(Rect::new((odd % 4) as f32 * 128.0, 0.0, 128.0, 128.0)),
                        dest_size: Some(Vec2::splat(size)),
                        rotation: 0.35 * (turn * 0.7 * way + own).sin(),
                        ..Default::default()
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Areas are sorted by row, then column.
    fn area(rows: &[&str]) -> Vec<(i64, i64)> {
        let mut out = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                if c == '#' {
                    out.push((x as i64, y as i64));
                }
            }
        }
        out
    }

    #[test]
    fn every_quarter_fits_its_neighbours() {
        let a = area(&["###", "###", "##."]);
        let all = |t| {
            [(false, false), (true, false), (false, true), (true, true)]
                .map(|(r, l)| piece(&a, t, r, l))
        };
        // The corner, the upper edge, the tile inside beside the missing one.
        assert_eq!(all((0, 0)), [0, 1, 2, 4]);
        assert_eq!(all((1, 0)), [1, 1, 4, 4]);
        assert_eq!(all((1, 1)), [4, 4, 4, 3]);
        // A single tile is all corners.
        let one = area(&["#"]);
        assert_eq!(piece(&one, (0, 0), true, true), 0);
    }

    #[test]
    fn a_nugget_lies_inside_its_bay_whatever_the_shape() {
        for rows in [
            vec!["##", "##"],
            vec!["#.", "#.", "##"],
            vec!["####", "#..#", "#..#", "####"],
            vec![".#.", "###", ".#."],
        ] {
            let a = area(&rows);
            let m = heart(&a).unwrap() / TILE;
            // (On the line between two tiles is inside, too.)
            let t = (m.x.floor() as i64, m.y.floor() as i64);
            assert!(has(&a, t), "{rows:?}: {m}");
        }
        assert_eq!(heart(&area(&["##", "##"])), Some(vec2(16.0, 16.0)));
        assert_eq!(heart(&[]), None);
    }
}
