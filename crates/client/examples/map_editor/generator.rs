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
    obstacles: bool,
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
            obstacles: settings.style >= 4,
        };
        let corridor = settings.corridor.clamp(3, 31) | 1;
        if settings.style >= 4 {
            layout.architecture(settings, corridor, &mut random);
            layout.reflect(settings.symmetry);
            return layout;
        }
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
        layout.reflect(settings.symmetry);
        layout
    }

    fn reflect(&mut self, symmetry: u8) {
        let edge = self.edge;
        for axis in [1u8, 2] {
            if symmetry & axis == 0 {
                continue;
            }
            for y in 0..edge {
                for x in 0..edge {
                    let a = y * edge + x;
                    let b = if axis == 1 { y * edge + edge - 1 - x } else { (edge - 1 - y) * edge + x };
                    let open = if self.obstacles { self.open[a] && self.open[b] } else { self.open[a] || self.open[b] };
                    self.open[a] = open;
                    self.open[b] = open;
                }
            }
        }
    }

    // These styles use actual obstacle masks rather than enclosing every flight area.
    // A false cell is a wall; the outer canvas remains open.
    fn architecture(&mut self, settings: Settings, corridor: usize, random: &mut impl FnMut(usize) -> usize) {
        let edge = self.edge;
        self.open.fill(true);
        let count = settings.rooms.clamp(4, 64);
        let grid = (1..=8).find(|n| n * n >= count).unwrap_or(8);
        let spacing = (edge - 32) / grid;
        let size = (spacing.saturating_sub(corridor + 8)).max(12).min(spacing - 4);
        for i in 0..count {
            let bx = 16 + (i % grid) * spacing;
            let by = 16 + (i / grid) * spacing;
            let jitter = (spacing - size).max(1);
            let x = bx + random(jitter);
            let y = by + random(jitter);
            match settings.style {
                4 => {
                    // Sparse open-space obstacles, with a small local mirrored motif.
                    let w = (size / 5).max(3);
                    let h = (size / 3).max(5);
                    self.block(x, y, w, h);
                    self.block(x + size - w, y + size - h, w, h);
                }
                5 => {
                    // Modular complexes: perimeter, cross partitions, staggered entrances.
                    self.room_outline(x, y, size, size, corridor);
                    self.block(x + size / 2, y + 1, 1, size - 2);
                    self.block(x + 1, y + size / 2, size - 2, 1);
                    self.carve(x + size / 2, y + size / 4, 1, (corridor / 2).min(size / 4).max(1));
                    self.carve(x + size / 4, y + size / 2, (corridor / 2).min(size / 4).max(1), 1);
                    self.carve(x + size / 2, y + 3 * size / 4, 1, 1);
                    self.carve(x + 3 * size / 4, y + size / 2, 1, 1);
                }
                6 => {
                    // Urban blocks with streets and alleys between them.
                    let half = size / 2;
                    self.block(x, y, half - 1, half - 1);
                    self.block(x + half + 1, y, size - half - 1, half - 1);
                    self.block(x, y + half + 1, half - 1, size - half - 1);
                    self.room_outline(x + half + 1, y + half + 1, size - half - 1, size - half - 1, corridor);
                }
                _ => {
                    // Fortified sectors: nested defensive walls and offset gateways.
                    self.room_outline(x, y, size, size, corridor);
                    let inset = (size / 5).max(2);
                    let inner = size - 2 * inset;
                    self.room_outline(x + inset, y + inset, inner, inner, corridor);
                    self.block(x + inset, y + size / 2, inner / 3, 1);
                    self.block(x + size - inset - inner / 3, y + size / 2, inner / 3, 1);
                }
            }
        }
    }

    fn block(&mut self, x: usize, y: usize, w: usize, h: usize) {
        for row in y..(y + h).min(self.edge) {
            for col in x..(x + w).min(self.edge) {
                self.open[row * self.edge + col] = false;
            }
        }
    }

    fn room_outline(&mut self, x: usize, y: usize, w: usize, h: usize, corridor: usize) {
        self.block(x, y, w, 1);
        self.block(x, y + h - 1, w, 1);
        self.block(x, y, 1, h);
        self.block(x + w - 1, y, 1, h);
        let gate = corridor.min(w / 3).max(1);
        self.carve(x + (w - gate) / 2, y, gate, 1);
        self.carve(x + (w - gate) / 2, y + h - 1, gate, 1);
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
                    && (self.obstacles || neighbors(x, y, self.edge).any(|(nx, ny)| self.open[ny * self.edge + nx]));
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
    fn archive_styles_have_distinct_obstacle_geometry() {
        for edge in [512, 1024] {
            let mut results = Vec::new();
            for style in 4..8 {
                let settings = Settings { style, symmetry: 0, ..Settings::default() };
                let a = Layout::generate(2003, edge, settings);
                let b = Layout::generate(2003, edge, settings);
                let cells = a.cells((0, 0), 1);
                assert_eq!(cells, b.cells((0, 0), 1));
                assert!(!cells.is_empty());
                assert!(cells.len() < edge * edge / 3);
                assert!(results.iter().all(|prior| prior != &cells));
                results.push(cells);
            }
        }
    }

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
