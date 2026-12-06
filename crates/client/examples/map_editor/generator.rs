//! Deterministic room-and-corridor generation, independent of the UI.
use super::document::Position;

#[derive(Clone, Copy)]
pub struct Settings {
    pub rooms: usize,
    pub corridor: usize,
    pub symmetry: u8,
    pub style: u8,
    pub extra_routes: bool,
    /// Relative motif density preference (0–1000); zero uses the style default.
    pub density: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rooms: 24,
            corridor: 7,
            symmetry: 1,
            style: 0,
            extra_routes: false,
            density: 0,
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
        layout.carve(
            hub.0 - hub_radius,
            hub.1 - hub_radius,
            2 * hub_radius + 1,
            2 * hub_radius + 1,
        );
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
                let cx = if quadrant & 1 == 0 {
                    edge / 4
                } else {
                    3 * edge / 4
                };
                let cy = if quadrant & 2 == 0 {
                    edge / 4
                } else {
                    3 * edge / 4
                };
                let spread = edge / 5;
                (
                    (cx - spread / 2 + random(spread))
                        .saturating_sub(w / 2)
                        .clamp(margin, edge - w - margin),
                    (cy - spread / 2 + random(spread))
                        .saturating_sub(h / 2)
                        .clamp(margin, edge - h - margin),
                )
            } else {
                (
                    margin + random(edge - w - 2 * margin),
                    margin + random(edge - h - 2 * margin),
                )
            };
            layout.carve(x, y, w, h);
            let center = (x + w / 2, y + h / 2);
            let source = if settings.style == 2 || settings.style == 3 {
                hub
            } else {
                previous
            };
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
        for axis in [1u8, 2, 4] {
            if symmetry & axis == 0 {
                continue;
            }
            for y in 0..edge {
                for x in 0..edge {
                    let a = y * edge + x;
                    let b = match axis {
                        1 => y * edge + edge - 1 - x,
                        2 => (edge - 1 - y) * edge + x,
                        _ => (edge - 1 - y) * edge + edge - 1 - x,
                    };
                    let open = if self.obstacles {
                        self.open[a] && self.open[b]
                    } else {
                        self.open[a] || self.open[b]
                    };
                    self.open[a] = open;
                    self.open[b] = open;
                }
            }
        }
    }

    // These styles use actual obstacle masks rather than enclosing every flight area.
    // A false cell is a wall; the outer canvas remains open.
    fn architecture(
        &mut self,
        settings: Settings,
        corridor: usize,
        random: &mut impl FnMut(usize) -> usize,
    ) {
        let edge = self.edge;
        self.open.fill(true);
        let count = settings.rooms.clamp(4, 64);
        let grid = (1..=8).find(|n| n * n >= count).unwrap_or(8);
        let spacing = (edge - 32) / grid;
        let max_size = (spacing.saturating_sub(corridor + 8))
            .max(12)
            .min(spacing - 4);
        // Scale motifs, not individual wall tiles, to preserve their architectural grammar.
        let size = if settings.density == 0 {
            max_size
        } else {
            let ratio = (settings.density.min(1000) as f64 / 1000.0).sqrt();
            ((max_size as f64 * ratio).round() as usize).clamp(12, max_size)
        };
        for i in 0..count {
            let bx = 16 + (i % grid) * spacing;
            let by = 16 + (i / grid) * spacing;
            let jitter = (spacing - size).max(1);
            let x = bx + random(jitter);
            let y = by + random(jitter);
            let style = if settings.style == 14 {
                4 + random(10) as u8
            } else {
                settings.style
            };
            match style {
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
                    self.carve(
                        x + size / 2,
                        y + size / 4,
                        1,
                        (corridor / 2).min(size / 4).max(1),
                    );
                    self.carve(
                        x + size / 4,
                        y + size / 2,
                        (corridor / 2).min(size / 4).max(1),
                        1,
                    );
                    self.carve(x + size / 2, y + 3 * size / 4, 1, 1);
                    self.carve(x + 3 * size / 4, y + size / 2, 1, 1);
                }
                6 => {
                    // Urban blocks with streets and alleys between them.
                    let half = size / 2;
                    // Leave wider streets around the three solid buildings.
                    let inset = (size / 10).max(1);
                    let building = (half - 2 * inset).max(1);
                    self.block(x + inset, y + inset, building, building);
                    self.block(x + half + inset, y + inset, building, building);
                    self.block(x + inset, y + half + inset, building, building);
                    self.room_outline(
                        x + half + 1,
                        y + half + 1,
                        size - half - 1,
                        size - half - 1,
                        corridor,
                    );
                }
                8 => {
                    // Alternating maze baffles with generous turn-around space.
                    self.room_outline(x, y, size, size, corridor);
                    let lanes = (size / (corridor + 2)).clamp(2, 8);
                    let step = size / lanes;
                    let gap = corridor.min(size / 3).max(3);
                    for lane in 1..lanes {
                        let xx = x + lane * step;
                        if lane % 2 == 0 {
                            self.block(xx, y + 1, 1, size - gap - 1);
                        } else {
                            self.block(xx, y + gap, 1, size - gap - 1);
                        }
                        if settings.extra_routes {
                            self.carve(xx, y + size / 2, 1, gap);
                        }
                    }
                }
                9 => {
                    // Sports field: a long pitch, paired goal recesses and center markings as gaps.
                    let h = (size * 2 / 3).max(8);
                    self.room_outline(x, y, size, h, corridor);
                    let goal = (h / 3).max(2);
                    self.carve(x, y + (h - goal) / 2, 1, goal);
                    self.carve(x + size - 1, y + (h - goal) / 2, 1, goal);
                    self.block(x + size / 2, y + 1, 1, 2);
                    self.block(x + size / 2, y + h - 3, 1, 2);
                }
                10 => {
                    // Tournament courts deliberately sealed from the surrounding map.
                    self.block(x, y, size, 1);
                    self.block(x, y + size - 1, size, 1);
                    self.block(x, y, 1, size);
                    self.block(x + size - 1, y, 1, size);
                    let post = (size / 8).max(2);
                    for dx in [size / 4, 3 * size / 4] {
                        self.block(x + dx, y + size / 2 - post / 2, 1, post);
                    }
                }
                11 => {
                    // Irregular planetary islands, built from overlapping elliptical masses.
                    let radius = (size / 4).max(3);
                    for _ in 0..4 {
                        let cx = x + radius + random(size - 2 * radius);
                        let cy = y + radius + random(size - 2 * radius);
                        let ry = (radius / 2 + random(radius)).min(radius);
                        for dy in 0..=2 * ry {
                            for dx in 0..=2 * radius {
                                let a = dx as i64 - radius as i64;
                                let b = dy as i64 - ry as i64;
                                let rx = radius as i64;
                                let ry = ry as i64;
                                if a * a * ry * ry + b * b * rx * rx <= rx * rx * ry * ry {
                                    self.block(cx + dx - radius, cy + dy - ry as usize, 1, 1);
                                }
                            }
                        }
                    }
                }
                12 => {
                    // Sector hubs: four satellite structures around an open central plaza.
                    let side = (size / 3).max(4);
                    for dx in [0, size - side] {
                        for dy in [0, size - side] {
                            self.room_outline(x + dx, y + dy, side, side, corridor);
                        }
                    }
                }
                13 => {
                    // Infiltration: staggered internal partitions and offset access.
                    self.room_outline(x, y, size, size, corridor);
                    let gate = corridor.min(size / 3).max(2);
                    for k in 1..4 {
                        let yy = y + k * size / 4;
                        self.block(x + 1, yy, size - 2, 1);
                        let offset = if k % 2 == 0 { size / 4 } else { size / 2 };
                        self.carve(x + offset, yy, gate.min(size - offset - 1), 1);
                        if settings.extra_routes {
                            self.carve(x + 1, yy, gate, 1);
                        }
                    }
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
                    && (self.obstacles
                        || neighbors(x, y, self.edge)
                            .any(|(nx, ny)| self.open[ny * self.edge + nx]));
                let px = usize::from(origin.0) + x;
                let py = usize::from(origin.1) + y;
                if boundary && px < 1024 && py < 1024 {
                    result.push(((px as u16, py as u16), wall));
                }
            }
        }
        result
    }

    /// Actual emitted wall coverage, in basis points of the full canvas.
    pub fn coverage(&self) -> usize {
        self.cells((0, 0), 1).len() * 10_000 / (self.edge * self.edge)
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
    fn rotation_and_density_controls() {
        let settings = Settings {
            style: 4,
            symmetry: 4,
            density: 100,
            ..Settings::default()
        };
        let sparse = Layout::generate(2003, 512, settings);
        let dense = Layout::generate(
            2003,
            512,
            Settings {
                density: 1000,
                ..settings
            },
        );
        assert!(sparse.coverage() < dense.coverage());
        for i in 0..sparse.open.len() {
            assert_eq!(sparse.open[i], sparse.open[sparse.open.len() - 1 - i]);
        }
    }

    #[test]
    fn archive_styles_have_distinct_obstacle_geometry() {
        for edge in [512, 1024] {
            let mut results = Vec::new();
            for style in 4..15 {
                let settings = Settings {
                    style,
                    symmetry: 0,
                    ..Settings::default()
                };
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
            let settings = Settings {
                rooms: 16,
                corridor: 15,
                symmetry: 3,
                style,
                extra_routes: true,
                ..Settings::default()
            };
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
