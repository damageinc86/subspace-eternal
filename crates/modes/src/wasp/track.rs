//! The freighter's track: a string of painted tiles, which has no direction
//! of its own. The way is the shortest one along the tiles from freq 0's
//! finish line to freq 1's.

use super::{middle, TILE};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// A step to a neighbour tile, and one across a corner.
const STRAIGHT: i64 = TILE;
const ACROSS: i64 = 22_627;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    /// From freq 0's finish to freq 1's.
    pub tiles: Vec<(i64, i64)>,
    /// Position units from the first tile's middle to the last one's.
    pub length: i64,
}

fn step(a: (i64, i64), b: (i64, i64)) -> i64 {
    if a.0 != b.0 && a.1 != b.1 {
        ACROSS
    } else {
        STRAIGHT
    }
}

impl Track {
    fn new(tiles: Vec<(i64, i64)>) -> Track {
        let length = tiles.windows(2).map(|w| step(w[0], w[1])).sum();
        Track { tiles, length }
    }

    /// The point `along` units from the start (held between the ends).
    pub fn at(&self, along: i64) -> (i64, i64) {
        let Some(&first) = self.tiles.first() else {
            return (0, 0);
        };
        let mut left = along.clamp(0, self.length);
        for w in self.tiles.windows(2) {
            let long = step(w[0], w[1]);
            if left <= long {
                let (a, b) = (middle(w[0]), middle(w[1]));
                return (
                    a.0 + (b.0 - a.0) * left / long,
                    a.1 + (b.1 - a.1) * left / long,
                );
            }
            left -= long;
        }
        middle(*self.tiles.last().unwrap_or(&first))
    }

    /// Which of the 40 directions the track goes in there, toward freq 1's
    /// finish: seen over the two tiles before and after, so that a bend
    /// turns the freighter bit by bit.
    pub fn facing(&self, along: i64) -> u8 {
        let along = along.clamp(0, self.length);
        let (a, b) = (self.at(along - 2 * TILE), self.at(along + 2 * TILE));
        direction_of(b.0 - a.0, b.1 - a.1)
    }
}

/// The nearest of the 40 ship directions to a vector (0 is up, 10 right).
pub fn direction_of(dx: i64, dy: i64) -> u8 {
    let mut best = (i64::MIN, 0);
    for d in 0..40u8 {
        let (x, y) = sim::trig::scaled(u32::from(d), 1000);
        let dot = x * dx + y * dy;
        if dot > best.0 {
            best = (dot, d);
        }
    }
    best.1
}

/// The way along the painted `tiles` from the finish line `from` (freq 0's)
/// to `to`; a finish line is reached when a track tile is in it or next to
/// it.
pub fn find(tiles: &[(i64, i64)], from: &[(i64, i64)], to: &[(i64, i64)]) -> Result<Track, String> {
    let painted: BTreeSet<(i64, i64)> = tiles.iter().copied().collect();
    let near = |line: &[(i64, i64)]| -> Vec<(i64, i64)> {
        let line: BTreeSet<(i64, i64)> = line.iter().copied().collect();
        painted
            .iter()
            .copied()
            .filter(|&(x, y)| {
                (-1..=1).any(|dx| (-1..=1).any(|dy| line.contains(&(x + dx, y + dy))))
            })
            .collect()
    };
    let (starts, ends) = (near(from), near(to));
    for (f, e) in [(0, &starts), (1, &ends)] {
        if e.is_empty() {
            return Err(format!(
                "The freighter track doesn't reach freq {f}'s finish line."
            ));
        }
    }
    // Shortest way; ties go to the lower row number, then column.
    let mut far: BTreeMap<(i64, i64), i64> = BTreeMap::new();
    let mut back: BTreeMap<(i64, i64), (i64, i64)> = BTreeMap::new();
    let mut open = BinaryHeap::new();
    for &s in &starts {
        far.insert(s, 0);
        open.push(Reverse((0i64, s.1, s.0)));
    }
    let ends: BTreeSet<(i64, i64)> = ends.into_iter().collect();
    while let Some(Reverse((d, y, x))) = open.pop() {
        let t = (x, y);
        if far[&t] < d {
            continue;
        }
        if ends.contains(&t) {
            let mut way = vec![t];
            let mut at = t;
            while let Some(&b) = back.get(&at) {
                way.push(b);
                at = b;
            }
            way.reverse();
            return Ok(Track::new(way));
        }
        for dy in -1..=1 {
            for dx in -1..=1 {
                let n = (x + dx, y + dy);
                if n == t || !painted.contains(&n) {
                    continue;
                }
                let nd = d + step(t, n);
                if far.get(&n).is_none_or(|&o| nd < o) {
                    far.insert(n, nd);
                    back.insert(n, t);
                    open.push(Reverse((nd, n.1, n.0)));
                }
            }
        }
    }
    Err("The freighter track has a gap: it doesn't lead from one finish line to the other.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(xs: std::ops::RangeInclusive<i64>, y: i64) -> Vec<(i64, i64)> {
        xs.map(|x| (x, y)).collect()
    }
    fn col(x: i64, ys: std::ops::RangeInclusive<i64>) -> Vec<(i64, i64)> {
        ys.map(|y| (x, y)).collect()
    }

    #[test]
    fn a_straight_track() {
        let t = find(&row(10..=60, 50), &col(9, 45..=55), &col(61, 45..=55)).unwrap();
        assert_eq!((t.tiles[0], *t.tiles.last().unwrap()), ((10, 50), (60, 50)));
        assert_eq!(t.length, 50 * TILE);
        assert_eq!(t.at(0), (10 * TILE + 8_000, 50 * TILE + 8_000));
        assert_eq!(t.at(TILE / 2), (10 * TILE + 16_000, 50 * TILE + 8_000));
        assert_eq!(t.facing(t.length / 2), 10);
        assert_eq!(t.facing(0), 10);
        assert_eq!(t.facing(t.length), 10);
        // Never off the ends.
        assert_eq!(t.at(-5), t.at(0));
        assert_eq!(t.at(t.length + 5), t.at(t.length));
    }

    #[test]
    fn two_tiles_wide_and_bends_are_fine() {
        let mut wide = row(10..=60, 50);
        wide.extend(row(10..=60, 51));
        let t = find(&wide, &col(9, 45..=55), &col(61, 45..=55)).unwrap();
        assert_eq!(t.length, 50 * TILE);
        let mut bent = row(10..=30, 50);
        bent.extend(col(30, 51..=80));
        bent.extend(row(31..=60, 80));
        let t = find(&bent, &col(9, 45..=55), &col(61, 75..=85)).unwrap();
        assert_eq!(t.facing(10 * TILE), 10);
        assert_eq!(t.facing(t.length / 2), 20);
        // In the bend it is on the way from one to the other.
        let mid = t.facing(19 * TILE + 8_000);
        assert!((11..20).contains(&mid), "{mid}");
    }

    #[test]
    fn gaps_and_short_tracks_are_said_plainly() {
        let mut gap = row(10..=30, 50);
        gap.extend(row(32..=60, 50));
        assert_eq!(
            find(&gap, &col(9, 45..=55), &col(61, 45..=55)).unwrap_err(),
            "The freighter track has a gap: it doesn't lead from one finish line to the other."
        );
        assert_eq!(
            find(&row(20..=60, 50), &col(9, 45..=55), &col(61, 45..=55)).unwrap_err(),
            "The freighter track doesn't reach freq 0's finish line."
        );
        assert!(find(&[], &col(9, 45..=55), &col(61, 45..=55)).is_err());
    }
}
