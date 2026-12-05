//! Geometry validation of emitted structural tiles, independent of generation.
use super::document::Position;
use std::collections::VecDeque;

#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub walls: usize,
    pub free: usize,
    pub navigable: usize,
    pub regions: usize,
    pub largest: usize,
    pub narrow: usize,
}

/// Conservative square clearance: a ship center requires radius tiles free
/// in every direction. This is not the simulation's exact collision model.
pub fn analyze(edge: usize, cells: &[(Position, u8)], radius: usize) -> Report {
    let mut solid = vec![false; edge * edge];
    for &((x, y), id) in cells {
        let (x, y) = (usize::from(x), usize::from(y));
        if x < edge && y < edge && (1..=160).contains(&id) {
            solid[y * edge + x] = true;
        }
    }
    let walls = solid.iter().filter(|&&v| v).count();
    let mut distance = vec![usize::MAX; edge * edge];
    let mut queue = VecDeque::new();
    for y in 0..edge {
        for x in 0..edge {
            let i = y * edge + x;
            if solid[i] {
                distance[i] = 0;
                queue.push_back(i);
            }
        }
    }
    // Eight-neighbor distance gives exact Chebyshev clearance to walls.
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % edge, i / edge);
        for yy in y.saturating_sub(1)..=(y + 1).min(edge - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(edge - 1) {
                let j = yy * edge + xx;
                if distance[j] == usize::MAX {
                    distance[j] = distance[i] + 1;
                    queue.push_back(j);
                }
            }
        }
    }
    for y in 0..edge {
        for x in 0..edge {
            let boundary = (x + 1).min(y + 1).min(edge - x).min(edge - y);
            let i = y * edge + x;
            distance[i] = distance[i].min(boundary);
        }
    }
    let navigable = distance.iter().filter(|&&d| d > radius).count();
    let narrow = distance.iter().filter(|&&d| d > radius && d <= radius.saturating_add(1)).count();
    let mut seen = vec![false; edge * edge];
    let mut regions = 0;
    let mut largest = 0;
    for start in 0..seen.len() {
        if seen[start] || distance[start] <= radius {
            continue;
        }
        regions += 1;
        let mut count = 0;
        seen[start] = true;
        queue.push_back(start);
        while let Some(i) = queue.pop_front() {
            count += 1;
            let (x, y) = (i % edge, i / edge);
            for (xx, yy) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if xx >= edge || yy >= edge {
                    continue;
                }
                let j = yy * edge + xx;
                if !seen[j] && distance[j] > radius {
                    seen[j] = true;
                    queue.push_back(j);
                }
            }
        }
        largest = largest.max(count);
    }
    Report { walls, free: edge * edge - walls, navigable, regions, largest, narrow }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearance_distinguishes_single_tile_gateway() {
        let walls: Vec<_> = (0..21u16).filter(|&y| y != 10).map(|y| ((10, y), 1)).collect();
        let point = analyze(21, &walls, 0);
        let ship = analyze(21, &walls, 1);
        assert_eq!(point.regions, 1);
        assert_eq!(ship.regions, 2);
        assert!(ship.navigable < point.navigable);
        assert_eq!(point.walls, 20);
        assert!(ship.largest < ship.navigable);
        assert!(ship.narrow > 0);
    }

    #[test]
    fn blank_canvas_respects_boundary() {
        let report = analyze(10, &[], 2);
        assert_eq!(report.navigable, 36);
        assert_eq!(report.regions, 1);
        assert_eq!(report.largest, 36);
        assert_eq!(report.free, 100);
    }
}
