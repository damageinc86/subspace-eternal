//! Deterministic room-and-corridor generation, independent of the UI.
use super::document::Position;

pub const WIDTH: usize = 64;
pub const HEIGHT: usize = 48;

pub struct Layout {
    open: Vec<bool>,
}

impl Layout {
    pub fn generate(seed: u32, symmetric: bool) -> Self {
        let mut state = seed;
        let mut random = |limit: usize| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 8) as usize) % limit
        };
        let mut layout = Self {
            open: vec![false; WIDTH * HEIGHT],
        };
        let mut previous = (WIDTH / 2, HEIGHT / 2);
        layout.carve(previous.0 - 4, previous.1 - 4, 9, 9);
        for _ in 0..10 {
            let w = 5 + random(9);
            let h = 5 + random(7);
            let x = 2 + random(WIDTH - w - 4);
            let y = 2 + random(HEIGHT - h - 4);
            layout.carve(x, y, w, h);
            let center = (x + w / 2, y + h / 2);
            layout.carve(
                center.0.min(previous.0),
                previous.1 - 1,
                center.0.abs_diff(previous.0) + 1,
                3,
            );
            layout.carve(
                center.0 - 1,
                center.1.min(previous.1),
                3,
                center.1.abs_diff(previous.1) + 1,
            );
            previous = center;
        }
        if symmetric {
            for y in 0..HEIGHT {
                for x in 0..WIDTH / 2 {
                    let a = y * WIDTH + x;
                    let b = y * WIDTH + WIDTH - 1 - x;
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
                self.open[row * WIDTH + col] = true;
            }
        }
    }

    /// Replace the entire bounded rectangle with a generated wall outline.
    /// The caller must preview/confirm replacement of existing geometry.
    pub fn cells(&self, origin: Position, wall: u8) -> Vec<(Position, u8)> {
        let mut result = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let boundary = !self.open[y * WIDTH + x]
                    && neighbors(x, y).any(|(nx, ny)| self.open[ny * WIDTH + nx]);
                let px = usize::from(origin.0) + x;
                let py = usize::from(origin.1) + y;
                if px < 1024 && py < 1024 {
                    result.push(((px as u16, py as u16), if boundary { wall } else { 0 }));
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
        let mut seen = vec![false; WIDTH * HEIGHT];
        let mut stack = vec![(start % WIDTH, start / WIDTH)];
        while let Some((x, y)) = stack.pop() {
            let i = y * WIDTH + x;
            if seen[i] || !self.open[i] {
                continue;
            }
            seen[i] = true;
            stack.extend(neighbors(x, y));
        }
        self.open.iter().zip(seen).all(|(&open, visited)| !open || visited)
    }
}

fn neighbors(x: usize, y: usize) -> impl Iterator<Item = (usize, usize)> {
    [
        (x.wrapping_sub(1), y),
        (x + 1, y),
        (x, y.wrapping_sub(1)),
        (x, y + 1),
    ]
    .into_iter()
    .filter(|&(nx, ny)| nx < WIDTH && ny < HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproducible_connected_and_mirrored() {
        for seed in 0..100 {
            let a = Layout::generate(seed, true);
            let b = Layout::generate(seed, true);
            assert_eq!(a.open, b.open);
            assert!(a.connected());
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    assert_eq!(
                        a.open[y * WIDTH + x],
                        a.open[y * WIDTH + WIDTH - 1 - x]
                    );
                }
            }
        }
    }
}
