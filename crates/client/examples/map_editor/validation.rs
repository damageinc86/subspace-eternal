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
    pub pinch_candidates: usize,
    pub critical_tiles: usize,
    pub pixels: Vec<u8>,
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
    let narrow = distance
        .iter()
        .filter(|&&d| d > radius && d <= radius.saturating_add(1))
        .count();
    let mut labels = vec![0u32; edge * edge];
    let mut regions = 0;
    let mut largest = 0;
    for start in 0..labels.len() {
        if labels[start] != 0 || distance[start] <= radius {
            continue;
        }
        regions += 1;
        let mut count = 0;
        labels[start] = regions as u32;
        queue.push_back(start);
        while let Some(i) = queue.pop_front() {
            count += 1;
            let (x, y) = (i % edge, i / edge);
            for (xx, yy) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if xx >= edge || yy >= edge {
                    continue;
                }
                let j = yy * edge + xx;
                if labels[j] == 0 && distance[j] > radius {
                    labels[j] = regions as u32;
                    queue.push_back(j);
                }
            }
        }
        largest = largest.max(count);
    }
    let critical = articulation_tiles(edge, &labels);
    let critical_tiles = critical.iter().filter(|&&v| v).count();
    let palette = [
        [50, 126, 98],
        [62, 107, 173],
        [145, 91, 158],
        [162, 131, 57],
        [66, 145, 157],
    ];
    let mut pixels = Vec::with_capacity(edge * edge * 4);
    let mut pinch_candidates = 0;
    for i in 0..distance.len() {
        let (x, y) = (i % edge, i / edge);
        let pass =
            |xx: usize, yy: usize| xx < edge && yy < edge && distance[yy * edge + xx] > radius;
        let horizontal = pass(x.wrapping_sub(1), y) && pass(x + 1, y);
        let vertical = pass(x, y.wrapping_sub(1)) && pass(x, y + 1);
        let pinch = distance[i] == radius.saturating_add(1)
            && ((horizontal && !pass(x, y.wrapping_sub(1)) && !pass(x, y + 1))
                || (vertical && !pass(x.wrapping_sub(1), y) && !pass(x + 1, y)));
        pinch_candidates += usize::from(pinch);
        let rgb = if solid[i] {
            [190, 194, 185]
        } else if labels[i] == 0 {
            [105, 37, 42]
        } else if critical[i] {
            [255, 84, 160]
        } else if pinch {
            [255, 193, 58]
        } else if distance[i] == radius.saturating_add(1) {
            [125, 94, 46]
        } else {
            palette[(labels[i] as usize - 1) % palette.len()]
        };
        pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    Report {
        walls,
        free: edge * edge - walls,
        navigable,
        regions,
        largest,
        narrow,
        pinch_candidates,
        critical_tiles,
        pixels,
    }
}

/// Iterative Tarjan articulation-point analysis on the four-neighbor flight graph.
/// Removing a marked vertex increases its connected component count.
/// Explicit stack avoids recursion overflow on a full 1024-square canvas.
fn articulation_tiles(edge: usize, labels: &[u32]) -> Vec<bool> {
    let n = labels.len();
    let mut discovered = vec![0u32; n];
    let mut low = vec![0u32; n];
    let mut critical = vec![false; n];
    let mut clock = 0u32;
    // Frames hold vertex, parent, next neighbor direction and DFS child count.
    let mut stack: Vec<(usize, usize, u8, u8)> = Vec::new();
    for root in 0..n {
        if labels[root] == 0 || discovered[root] != 0 {
            continue;
        }
        clock += 1;
        discovered[root] = clock;
        low[root] = clock;
        stack.push((root, n, 0, 0));
        while let Some(&(v, parent, direction, children)) = stack.last() {
            if direction == 4 {
                stack.pop();
                if parent == n {
                    critical[v] = children > 1;
                } else {
                    low[parent] = low[parent].min(low[v]);
                    if discovered[parent] <= low[v]
                        && stack.last().is_some_and(|frame| frame.1 != n)
                    {
                        critical[parent] = true;
                    }
                }
                continue;
            }
            stack.last_mut().unwrap().2 += 1;
            let (x, y) = (v % edge, v / edge);
            let neighbor = match direction {
                0 if x > 0 => v - 1,
                1 if x + 1 < edge => v + 1,
                2 if y > 0 => v - edge,
                3 if y + 1 < edge => v + edge,
                _ => continue,
            };
            if labels[neighbor] == 0 || neighbor == parent {
                continue;
            }
            if discovered[neighbor] == 0 {
                stack.last_mut().unwrap().3 += 1;
                clock += 1;
                discovered[neighbor] = clock;
                low[neighbor] = clock;
                stack.push((neighbor, v, 0, 0));
            } else {
                low[v] = low[v].min(discovered[neighbor]);
            }
        }
    }
    critical
}

/// Propose a bounded, symmetry-preserving opening in a straight wall.
/// Only accept an opening if it reduces clearance-region fragmentation or
/// critical navigation tiles without reducing navigable area.
/// The original geometry remains untouched.
pub fn refine(
    edge: usize,
    cells: &[(Position, u8)],
    radius: usize,
    symmetry: u8,
) -> Option<Vec<(Position, u8)>> {
    let baseline = analyze(edge, cells, radius);
    let mut solid = vec![false; edge * edge];
    for &((x, y), id) in cells {
        if usize::from(x) < edge && usize::from(y) < edge && (1..=160).contains(&id) {
            solid[usize::from(y) * edge + usize::from(x)] = true;
        }
    }
    let width = radius.saturating_mul(2).saturating_add(3).min(15);
    let margin = width + 1;
    if edge <= margin * 2 {
        return None;
    }
    let mut candidates = Vec::new();
    for y in margin..edge - margin {
        for x in margin..edge - margin {
            if !solid[y * edge + x] {
                continue;
            }
            let horizontal = (x - width / 2..=x + width / 2).all(|xx| {
                solid[y * edge + xx]
                    && (1..=radius + 1)
                        .all(|d| !solid[(y - d) * edge + xx] && !solid[(y + d) * edge + xx])
            });
            let vertical = (y - width / 2..=y + width / 2).all(|yy| {
                solid[yy * edge + x]
                    && (1..=radius + 1)
                        .all(|d| !solid[yy * edge + x - d] && !solid[yy * edge + x + d])
            });
            if horizontal || vertical {
                candidates.push((x, y, horizontal));
            }
        }
    }
    // Bound expensive full-map graph evaluations; sample across the canvas.
    let stride = candidates.len().div_ceil(8).max(1);
    for &(x, y, horizontal) in candidates.iter().step_by(stride).take(8) {
        let mut removed = std::collections::BTreeSet::new();
        for d in 0..width {
            let (xx, yy) = if horizontal {
                (x + d - width / 2, y)
            } else {
                (x, y + d - width / 2)
            };
            removed.insert((xx as u16, yy as u16));
            if symmetry & 1 != 0 {
                removed.insert(((edge - 1 - xx) as u16, yy as u16));
            }
            if symmetry & 2 != 0 {
                removed.insert((xx as u16, (edge - 1 - yy) as u16));
            }
            if symmetry & 3 == 3 || symmetry & 4 != 0 {
                removed.insert(((edge - 1 - xx) as u16, (edge - 1 - yy) as u16));
            }
        }
        let proposal: Vec<_> = cells
            .iter()
            .copied()
            .filter(|(p, id)| !(1..=160).contains(id) || !removed.contains(p))
            .collect();
        let report = analyze(edge, &proposal, radius);
        if report.navigable >= baseline.navigable
            && report.regions <= baseline.regions
            && (report.regions < baseline.regions
                || report.critical_tiles < baseline.critical_tiles)
        {
            return Some(proposal);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearance_distinguishes_single_tile_gateway() {
        let walls: Vec<_> = (0..21u16)
            .filter(|&y| y != 10)
            .map(|y| ((10, y), 1))
            .collect();
        let point = analyze(21, &walls, 0);
        let ship = analyze(21, &walls, 1);
        assert_eq!(point.regions, 1);
        assert_eq!(ship.regions, 2);
        assert!(ship.navigable < point.navigable);
        assert_eq!(point.walls, 20);
        assert!(point.pinch_candidates > 0);
        assert!(point.critical_tiles > 0);
        assert_eq!(ship.critical_tiles, 0);
        assert_eq!(point.pixels.len(), 21 * 21 * 4);
        assert!(ship.largest < ship.navigable);
        assert!(ship.narrow > 0);
    }

    #[test]
    fn redundant_gateway_removes_single_tile_bottleneck() {
        let walls: Vec<_> = (0..21u16)
            .filter(|&y| y != 5 && y != 15)
            .map(|y| ((10, y), 1))
            .collect();
        let report = analyze(21, &walls, 0);
        assert_eq!(report.regions, 1);
        assert_eq!(report.critical_tiles, 0);
        assert!(report.pinch_candidates > 0);
    }

    #[test]
    fn refinement_can_open_a_dividing_wall() {
        let walls: Vec<_> = (0..31u16).map(|y| ((15, y), 1)).collect();
        let refined = refine(31, &walls, 1, 0).unwrap();
        assert_eq!(analyze(31, &walls, 1).regions, 2);
        assert_eq!(analyze(31, &refined, 1).regions, 1);
        assert!(refined.len() < walls.len());
    }

    #[test]
    fn blank_canvas_respects_boundary() {
        let report = analyze(10, &[], 2);
        assert_eq!(report.navigable, 36);
        assert_eq!(report.regions, 1);
        assert_eq!(report.largest, 36);
        assert_eq!(report.free, 100);
        assert_eq!(report.critical_tiles, 0);
    }
}
