//! The map split into areas a ship of one size can fly between, with each
//! area's outer wall ("edge"), as My-Marvin's `RegionRegistry` /
//! `RegionFiller` work it out (read for facts; written here). The edge is
//! what Marvin's route searches and line-of-sight checks stop at, so they
//! never cut through the base's outer wall but do see over small inner
//! blocks.

use crate::zero::map::{OccupiedRect, ZMap};
use crate::zero::math::v2;

const N: usize = 1024;
const NONE: u32 = u32::MAX;
const FREQ: u32 = 0xFFFF;

pub struct Regions {
    coord_regions: Vec<u32>,
    edges: Vec<bool>,
    tile_counts: Vec<u32>,
}

#[inline]
fn idx(x: u16, y: u16) -> usize {
    y as usize * N + x as usize
}

#[inline]
fn valid(x: i32, y: i32) -> bool {
    (0..N as i32).contains(&x) && (0..N as i32).contains(&y)
}

struct Filler<'a> {
    map: ZMap<'a>,
    radius: f32,
    region: u32,
    potential: Vec<u32>,
    highest: (i32, i32),
    stack: Vec<(i32, i32)>,
    rects: Vec<OccupiedRect>,
}

impl Regions {
    /// `RegionRegistry::Create` for ships of `radius` tiles.
    pub fn build(map: ZMap, radius: f32) -> Self {
        let mut r = Regions {
            coord_regions: vec![NONE; N * N],
            edges: vec![false; N * N],
            tile_counts: Vec::new(),
        };
        let mut f = Filler {
            map,
            radius,
            region: 0,
            potential: vec![NONE; N * N],
            highest: (9999, 9999),
            stack: Vec::new(),
            rects: Vec::with_capacity(64),
        };
        for y in 0..N as u16 {
            for x in 0..N as u16 {
                if r.coord_regions[idx(x, y)] != NONE {
                    continue;
                }
                if !map.can_overlap_tile(v2(x as f32, y as f32), radius, FREQ) {
                    continue;
                }
                f.region = r.tile_counts.len() as u32;
                r.tile_counts.push(0);
                f.fill_empty(&mut r, (x as i32, y as i32));
                f.fill_solid(&mut r);
                f.highest = (9999, 9999);
            }
        }
        r
    }

    /// The area at `p` (tiles), if any.
    pub fn region(&self, x: f32, y: f32) -> Option<u32> {
        if !valid(x as i32, y as i32) || x < 0.0 || y < 0.0 {
            return None;
        }
        let r = self.coord_regions[idx(x as u16, y as u16)];
        (r != NONE).then_some(r)
    }

    /// `IsConnected`.
    pub fn is_connected(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        match (self.region(a.0, a.1), self.region(b.0, b.1)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        }
    }

    /// `IsEdge`: part of some area's outer wall (off the map counts).
    pub fn is_edge(&self, x: u16, y: u16) -> bool {
        if x as usize >= N || y as usize >= N {
            return true;
        }
        self.edges[idx(x, y)]
    }

    /// `GetTileCount`: tiles in the area at `p` (0 outside any).
    pub fn tile_count(&self, x: f32, y: f32) -> usize {
        self.region(x, y)
            .map(|r| self.tile_counts[r as usize] as usize)
            .unwrap_or(0)
    }
}

impl Filler<'_> {
    fn fill_empty(&mut self, r: &mut Regions, coord: (i32, i32)) {
        let (x, y) = (coord.0 as u16, coord.1 as u16);
        r.coord_regions[idx(x, y)] = self.region;
        r.tile_counts[self.region as usize] += 1;
        self.stack.clear();
        self.stack.push(coord);
        while let Some((cx, cy)) = self.stack.pop() {
            let from = (cx as f32 + 0.5, cy as f32 + 0.5);
            for to in [(cx - 1, cy), (cx + 1, cy), (cx, cy - 1), (cx, cy + 1)] {
                self.traverse_empty(r, from, to);
            }
        }
    }

    fn traverse_empty(&mut self, r: &mut Regions, from: (f32, f32), to: (i32, i32)) {
        if !valid(to.0, to.1) {
            return;
        }
        let i = idx(to.0 as u16, to.1 as u16);
        let at = v2(to.0 as f32, to.1 as f32);
        if !self.map.can_occupy_radius(at, self.radius, FREQ) {
            self.potential[i] = self.region;
            if to.1 < self.highest.1 {
                self.highest = to;
            }
        }
        if r.coord_regions[i] == NONE {
            let to_pos = v2(to.0 as f32 + 0.5, to.1 as f32 + 0.5);
            if self
                .map
                .can_traverse(v2(from.0, from.1), to_pos, self.radius, FREQ)
            {
                r.coord_regions[i] = self.region;
                r.tile_counts[self.region as usize] += 1;
                self.stack.push(to);
            }
        }
    }

    fn fill_solid(&mut self, r: &mut Regions) {
        let start = self.highest;
        if !valid(start.0, start.1) {
            return;
        }
        self.stack.clear();
        self.stack.push(start);
        while let Some((cx, cy)) = self.stack.pop() {
            if self.is_empty_base_tile(r, cx, cy) {
                continue;
            }
            for to in [
                (cx - 1, cy),
                (cx - 1, cy - 1),
                (cx - 1, cy + 1),
                (cx + 1, cy),
                (cx + 1, cy - 1),
                (cx + 1, cy + 1),
                (cx, cy - 1),
                (cx, cy + 1),
            ] {
                if !valid(to.0, to.1) {
                    continue;
                }
                let i = idx(to.0 as u16, to.1 as u16);
                if self.potential[i] != self.region {
                    continue;
                }
                self.stack.push(to);
                self.potential[i] = NONE;
                if r.coord_regions[i] != self.region && !self.is_empty_base_tile(r, to.0, to.1) {
                    r.edges[i] = true;
                }
            }
        }
    }

    /// `IsEmptyBaseTile`: an open tile a ship of this area could sit on.
    fn is_empty_base_tile(&mut self, r: &Regions, x: i32, y: i32) -> bool {
        if crate::warzone_nav::rays::solid(self.map, x, y) {
            return false;
        }
        let n = self.map.all_occupied_rects(
            v2(x as f32, y as f32),
            self.radius,
            FREQ,
            &mut self.rects,
            false,
        );
        if n == 0 {
            return false;
        }
        let rect = self.rects[0];
        let top = idx(rect.start_x, rect.start_y);
        let bottom = idx(rect.end_x, rect.end_y);
        r.coord_regions[top] == self.region || r.coord_regions[bottom] == self.region
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;

    /// Rooms with walls at `lo` and `hi` on both axes.
    fn rooms(boxes: &[(i64, i64)]) -> TileMap {
        let mut m = TileMap::empty();
        for &(lo, hi) in boxes {
            for i in lo..=hi {
                for (x, y) in [(i, lo), (i, hi), (lo, i), (hi, i)] {
                    m.set(x, y, 1);
                }
            }
        }
        m
    }

    const R: f32 = 14.0 / 16.0;

    #[test]
    fn box_room_is_one_region() {
        let m = rooms(&[(20, 40)]);
        let r = Regions::build(ZMap::new(&m), R);
        assert!(r.is_connected((22.5, 22.5), (38.5, 38.5)));
        assert!(!r.is_connected((22.5, 22.5), (60.5, 60.5)));
    }

    #[test]
    fn wall_ring_is_edge_inside_not() {
        let m = rooms(&[(20, 40)]);
        let r = Regions::build(ZMap::new(&m), R);
        assert!(r.is_edge(20, 30));
        assert!(r.is_edge(40, 30));
        assert!(!r.is_edge(30, 30));
        assert!(!r.is_edge(21, 30));
    }

    #[test]
    fn inner_block_is_not_edge() {
        let mut m = rooms(&[(20, 40)]);
        m.set(30, 30, 1);
        let r = Regions::build(ZMap::new(&m), R);
        assert!(!r.is_edge(30, 30));
        assert!(r.is_edge(20, 25));
    }

    #[test]
    fn separate_rooms_not_connected() {
        let m = rooms(&[(20, 40), (50, 70)]);
        let r = Regions::build(ZMap::new(&m), R);
        assert!(!r.is_connected((30.5, 30.5), (60.5, 60.5)));
    }

    #[test]
    fn tile_count_counts_room() {
        let m = rooms(&[(20, 40)]);
        let r = Regions::build(ZMap::new(&m), R);
        // 19 x 19 open tiles inside.
        assert_eq!(r.tile_count(30.0, 30.0), 19 * 19);
    }
}
