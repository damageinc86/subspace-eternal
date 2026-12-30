//! Areas a map maker painted, of any size and shape (owner, 2026-12-30: "we
//! want to allow all sorts of maps to be created"): bays, finish lines, cargo
//! fields and molasses. Every tile is laid from four quarters, and each quarter
//! is an outer corner, an edge, an inner corner or plain middle, whatever its
//! neighbours make of it.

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
    molasses: Sheet,
    sheen: Texture2D,
    bubbles: Texture2D,
}

impl Ground {
    pub fn new() -> Ground {
        let sheet = |png: &[u8]| Sheet(built_in(png));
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
            molasses: sheet(include_bytes!("../../../../assets/wasp/molasses.png")),
            sheen: built_in(include_bytes!("../../../../assets/wasp/sheen.png")),
            bubbles: built_in(include_bytes!("../../../../assets/wasp/bubbles.png")),
        }
    }

    /// Molasses: thick syrup with a swollen, slowly heaving rim, light that
    /// crawls over it, and bubbles that swell and burst.
    pub fn molasses(&self, area: &[(i64, i64)], seen: &[((i64, i64), Vec2)], tick: u64) {
        let time = tick as f32 / 100.0;
        // Drops push out over the rim here and there, under it.
        for &((tx, ty), p) in seen {
            for (k, (dx, dy)) in [(0, -1), (0, 1), (-1, 0), (1, 0)].into_iter().enumerate() {
                if has(area, (tx + dx, ty + dy)) {
                    continue;
                }
                let odd = (tx * 31 + ty * 57 + k as i64 * 13).rem_euclid(17) as f32;
                let r = 6.0 + 2.2 * (time * 0.9 + odd * 1.7).sin();
                let side = vec2(dx as f32, dy as f32);
                let along = vec2(dy as f32, dx as f32) * (odd % 7.0 - 3.0);
                let m = p + HALF + side * 5.0 + along;
                draw_circle(m.x, m.y, r + 1.0, Color::new(0.20, 0.10, 0.035, 1.0));
                draw_circle(
                    m.x - 0.7,
                    m.y - 0.7,
                    r - 0.5,
                    Color::new(0.42, 0.22, 0.075, 1.0),
                );
            }
        }
        for &(t, p) in seen {
            self.molasses.lay(area, t, p, WHITE);
        }
        // Two layers of light that crawl over each other, not on the rim.
        for &(t, p) in seen {
            for (right, low) in [(false, false), (true, false), (false, true), (true, true)] {
                if piece(area, t, right, low) < 3 {
                    continue;
                }
                let off = vec2(if right { HALF } else { 0.0 }, if low { HALF } else { 0.0 });
                let on = vec2(t.0 as f32, t.1 as f32) * TILE + off;
                for (vx, vy, a) in [(4.0, 1.7, 0.34), (-2.6, 3.1, 0.22)] {
                    let from = (on + vec2(vx, vy) * time).rem_euclid(Vec2::splat(64.0));
                    draw_texture_ex(
                        &self.sheen,
                        p.x + off.x,
                        p.y + off.y,
                        Color::new(1.0, 0.66, 0.30, a),
                        DrawTextureParams {
                            source: Some(Rect::new(from.x, from.y, HALF, HALF)),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        // A bubble on some tiles, each at its own pace.
        for &((tx, ty), p) in seen {
            let odd = (tx * 73 + ty * 151).rem_euclid(97);
            if odd >= 24 {
                continue;
            }
            let odd = odd as f32;
            let age = (time * (0.20 + odd * 0.006) + odd * 0.37).fract();
            let frame = ((age * 1.5 - 0.5) * 8.0).floor();
            // (A third of the time there is none.)
            if !(0.0..8.0).contains(&frame) {
                continue;
            }
            let m = p + vec2(odd % 5.0 - 2.0, (odd * 3.0) % 5.0 - 2.0);
            let a = if frame > 6.0 { 0.6 } else { 1.0 };
            draw_texture_ex(
                &self.bubbles,
                m.x.round(),
                m.y.round(),
                faded(WHITE, a),
                DrawTextureParams {
                    source: Some(Rect::new(frame * TILE, 0.0, TILE, TILE)),
                    ..Default::default()
                },
            );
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
