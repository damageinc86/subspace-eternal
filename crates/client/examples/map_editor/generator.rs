//! Deterministic room-and-corridor generation, independent of the UI.
use super::document::Position;

pub struct Layout {
    edge: usize,
    open: Vec<bool>,
}

impl Layout {
    pub fn generate(seed: u32, symmetric: bool, edge: usize) -> Self {
        assert!(matches!(edge, 512 | 1024));
        let mut state = seed;
        let mut random = |limit: usize| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 8) as usize) % limit
        };
        let mut layout = Self {
            edge,
            open: vec![false; edge * edge],
        };
        let mut previous = (edge / 2, edge / 2);
        layout.carve(previous.0 - 12, previous.1 - 12, 25, 25);
        for _ in 0..24 {
            let w = 20 + random(edge / 10);
            let h = 20 + random(edge / 10);
            let x = 4 + random(edge - w - 8);
            let y = 4 + random(edge - h - 8);
            layout.carve(x, y, w, h);
            let center = (x + w / 2, y + h / 2);
            layout.carve(
                center.0.min(previous.0),
                previous.1 - 3,
                center.0.abs_diff(previous.0) + 1,
                7,
            );
            layout.carve(
                center.0 - 3,
                center.1.min(previous.1),
                7,
                center.1.abs_diff(previous.1) + 1,
            );
            previous = center;
        }
        if symmetric {
            for y in 0..edge {
                for x in 0..edge / 2 {
                    let a = y * edge + x;
                    let b = y * edge + edge - 1 - x;
                    let open = layout.open[a] || layout.open[b];
                    layout.open[a] = open;
                    layout.open[b] = open;
                }
            }
        }
        layout
    }

    fn carve(&mut self, x: usize, y: usize, w: usize, h: usize) {
        for row in y..y + h {
            for col in x..x + w {
                self.open[row * self.edge + col] = true;
            }
        }
    }

    /// Replace the entire bounded rectangle with a generated wall outline.
    /// The caller must preview/confirm replacement of existing geometry.
    pub fn cells(&self, origin: Position, wall: u8) -> Vec<(Position, u8)> {
        let mut result = Vec::new();
        for y in 0..self.edge {
            for x in 0..self.edge {
                let boundary = !self.open[y * self.edge + x]
                    && neighbors(x, y, self.edge).any(|(nx, ny)| self.open[ny * self.edge + nx]);
                let px = usize::from(origin.0) + x;
                let py = usize::from(origin.1) + y;
                if boundary && px < 1024 && py < 1024 {
                    result.push(((px as u16, py as u16), wall));
                }
            }
        }
        result
    }

    /// Four-neighbor connectivity, not a ship clearance or gameplay check.
    pub fn connected(&self) -> bool {
        let Some(start) = self.open.iter().position(|&cell| cell) else {
            return false;
        };
        let mut seen = vec![false; self.edge * self.edge];
        let mut stack = vec![(start % self.edge, start / self.edge)];
        while let Some((x, y)) = stack.pop() {
            let i = y * self.edge + x;
            if seen[i] || !self.open[i] {
                continue;
            }
            seen[i] = true;
            stack.extend(neighbors(x, y, self.edge));
        }
        self.open
            .iter()
            .zip(seen)
            .all(|(&open, visited)| !open || visited)
    }
}

fn neighbors(x: usize, y: usize, edge: usize) -> impl Iterator<Item = (usize, usize)> {
    [
        (x.wrapping_sub(1), y),
        (x + 1, y),
        (x, y.wrapping_sub(1)),
        (x, y + 1),
    ]
    .into_iter()
    .filter(move |&(nx, ny)| nx < edge && ny < edge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproducible_connected_and_mirrored() {
        for edge in [512, 1024] {
            for seed in 0..3 {
                let a = Layout::generate(seed, true, edge);
                let b = Layout::generate(seed, true, edge);
                assert_eq!(a.open, b.open);
                assert!(a.connected());
                for y in 0..edge {
                    for x in 0..edge {
                        assert_eq!(a.open[y * edge + x], a.open[y * edge + edge - 1 - x]);
                    }
                }
            }
        }
    }
}
