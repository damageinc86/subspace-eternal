//! Deterministic room-and-corridor generation, independent of the UI.
use super::document::Position;

#[derive(Clone, Copy)]
pub struct Settings {
    pub rooms: usize,
    pub corridor: usize,
    pub symmetry: u8,
    pub style: u8,
    pub extra_routes: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rooms: 24,
            corridor: 7,
            symmetry: 1,
            style: 0,
            extra_routes: false,
        }
    }
}

pub struct Layout {
    edge: usize,
    open: Vec<bool>,
}

impl Layout {
    pub fn generate(seed: u32, edge: usize, settings: Settings) -> Self {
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
        let corridor = settings.corridor.clamp(3, 31) | 1;
        let hub = (edge / 2, edge / 2);
        let hub_radius = if settings.style == 3 { edge / 10 } else { 20 };
        layout.carve(hub.0 - hub_radius, hub.1 - hub_radius, 2 * hub_radius + 1, 2 * hub_radius + 1);
        let mut previous = hub;
        let mut centers = vec![hub];
        let margin = corridor / 2 + 2;
        for i in 0..settings.rooms.clamp(4, 64) {
            let (w, h) = match settings.style {
                1 => (24 + random(edge / 8), 16 + random(edge / 24)),
                2 => (20 + random(edge / 16), 20 + random(edge / 16)),
                3 => (edge / 12 + random(edge / 9), edge / 12 + random(edge / 9)),
                _ => (20 + random(edge / 10), 20 + random(edge / 10)),
            };
            let (x, y) = if settings.style == 2 {
                let quadrant = i % 4;
                let cx = if quadrant & 1 == 0 { edge / 4 } else { 3 * edge / 4 };
                let cy = if quadrant & 2 == 0 { edge / 4 } else { 3 * edge / 4 };
                let spread = edge / 5;
                (
                    (cx - spread / 2 + random(spread)).saturating_sub(w / 2).clamp(margin, edge - w - margin),
                    (cy - spread / 2 + random(spread)).saturating_sub(h / 2).clamp(margin, edge - h - margin),
                )
            } else {
                (margin + random(edge - w - 2 * margin), margin + random(edge - h - 2 * margin))
            };
            layout.carve(x, y, w, h);
            let center = (x + w / 2, y + h / 2);
            let source = if settings.style == 2 || settings.style == 3 { hub } else { previous };
            layout.connect(source, center, corridor);
            if settings.extra_routes && i > 1 {
                layout.connect(centers[random(centers.len())], center, corridor);
            }
            centers.push(center);
            previous = center;
        }
        for axis in [1u8, 2] {
            if settings.symmetry & axis == 0 {
                continue;
            }
            for y in 0..edge {
                for x in 0..edge {
                    let a = y * edge + x;
                    let b = if axis == 1 { y * edge + edge - 1 - x } else { (edge - 1 - y) * edge + x };
                    let open = layout.open[a] || layout.open[b];
                    layout.open[a] = open;
                    layout.open[b] = open;
                }
            }
        }
        layout
    }

    fn connect(&mut self, a: (usize, usize), b: (usize, usize), width: usize) {
        let radius = width / 2;
        self.carve(a.0.min(b.0), a.1 - radius, a.0.abs_diff(b.0) + 1, width);
        self.carve(b.0 - radius, a.1.min(b.1), width, a.1.abs_diff(b.1) + 1);
    }

    fn carve(&mut self, x: usize, y: usize, w: usize, h: usize) {
        for row in y..y + h {
            for col in x..x + w {
                self.open[row * self.edge + col] = true;
            }
        }
    }

    /// Return the generated wall outline for a new document.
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
    fn presets_connected_and_four_way() {
        for style in 0..4 {
            let settings = Settings { rooms: 16, corridor: 15, symmetry: 3, style, extra_routes: true };
            let a = Layout::generate(42, 512, settings);
            assert!(a.connected());
            for y in 0..512 {
                for x in 0..512 {
                    assert_eq!(a.open[y * 512 + x], a.open[(511 - y) * 512 + x]);
                    assert_eq!(a.open[y * 512 + x], a.open[y * 512 + 511 - x]);
                }
            }
        }
    }

    #[test]
    fn reproducible_connected_and_mirrored() {
        for edge in [512, 1024] {
            for seed in 0..3 {
                let a = Layout::generate(seed, edge, Settings::default());
                let b = Layout::generate(seed, edge, Settings::default());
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
