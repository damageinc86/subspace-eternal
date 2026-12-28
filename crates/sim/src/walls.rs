//! Walls as solid as they look (owner, 2026-12-28; `docs/DESIGN.md`).
//!
//! Continuum stops a ship at the whole 16 x 16 square of a wall tile. Here
//! the black (see-through) part of a wall tile is open, with two exceptions
//! worked out for the whole map when a world is made ([`Walls::fit`]):
//!
//! - Black that no ship fits into is filled in: the holes of a chain-link
//!   fence, the insides of letters. Ships don't notice; it keeps bullets
//!   from slipping through.
//! - Where open black would let ships into a place Continuum keeps them out
//!   of, the walls responsible stay whole squares, and meet ships as squares.
//!
//! "Free" below always means: a ship's centre can be there.

use crate::bmp::{Tile, FULL};
use crate::map::MAP_TILES;
use crate::UNITS_PER_PIXEL;

const N: usize = MAP_TILES as usize;
/// How far beyond where Continuum lets a ship be it may get by following
/// the artwork, in pixels. Farther is a place of its own: sealed off.
const DEPTH: u8 = 40;

/// A whole square, met by a round ship.
const SQUARE: u32 = 0;
/// A whole square, met by a square ship: exactly Continuum's rule.
const KEPT: u32 = 1;
/// Cells from here on are `shapes[cell - SHAPES]`.
const SHAPES: u32 = 2;

/// Pixels looked at before a map is given up on (it then has whole squares).
/// The biggest real maps need under a half. A count, not a time: every
/// computer in a game must decide alike.
const PATIENCE: u64 = 20_000_000;

/// The shape of every wall tile on a map.
#[derive(Clone, PartialEq, Eq)]
pub struct Walls {
    radius: i64,
    cells: Vec<u32>,
    shapes: Vec<Tile>,
    /// Tiles whose shape follows the artwork, and tiles kept square.
    pub cut: usize,
    pub kept: usize,
    /// Pixels it took, for the curious.
    pub work: u64,
    /// Not a map to follow the artwork of: made to take forever.
    pub given_up: bool,
}

/// How a wall tile meets things.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    Square,
    Kept,
    Cut(&'a Tile),
}

impl Walls {
    /// The cell for a tile of this shape.
    fn name(&mut self, known: &mut std::collections::HashMap<Tile, u32>, shape: Tile) -> u32 {
        *known.entry(shape).or_insert_with(|| {
            self.shapes.push(shape);
            self.shapes.len() as u32 - 1 + SHAPES
        })
    }

    /// The ship radius the walls were worked out for.
    pub fn radius(&self) -> i64 {
        self.radius
    }

    pub fn shape(&self, x: i64, y: i64) -> Shape<'_> {
        if !(0..MAP_TILES).contains(&x) || !(0..MAP_TILES).contains(&y) {
            return Shape::Square;
        }
        match self.cells[y as usize * N + x as usize] {
            SQUARE => Shape::Square,
            KEPT => Shape::Kept,
            n => Shape::Cut(&self.shapes[(n - SHAPES) as usize]),
        }
    }

    /// The tile was changed: a whole square from now on.
    pub fn forget(&mut self, x: i64, y: i64) {
        self.cells[y as usize * N + x as usize] = SQUARE;
    }

    /// The radius walls are worked out for, given the smallest ship's.
    ///
    /// A ship of exactly 8 or 16 pixels touches both sides of a gap one or
    /// two tiles wide, so whether it fits hangs on nothing; one pixel less
    /// settles it. Bigger ships fit into nothing these don't.
    pub fn working_radius(smallest: i64) -> i64 {
        match smallest.clamp(1, 15) {
            8 => 7,
            r => r,
        }
    }

    /// Work out the walls of a map. `solid(x, y)`: a tile that stops ships,
    /// with every door shut; `art(x, y)`: the pixels its picture shows
    /// ([`FULL`] for anything that stays a square).
    pub fn fit(
        smallest: i64,
        solid: impl Fn(usize, usize) -> bool,
        art: impl Fn(usize, usize) -> Tile,
    ) -> Self {
        let radius = Self::working_radius(smallest);
        let mut m = Fitting::new(radius as i32, solid, art);
        let done = if m.seal() { m.shapes() } else { None };
        let mut walls = done.unwrap_or(Walls {
            radius,
            cells: Vec::new(),
            shapes: Vec::new(),
            cut: 0,
            kept: 0,
            work: 0,
            given_up: true,
        });
        (walls.radius, walls.work) = (radius, m.work);
        walls
    }
}

/// Continuum's free places: a square ship among square tiles. All pixels of
/// a tile in which the ship covers the same tiles are one spot, so the map
/// is at most 3 x 3 spots per tile.
struct Before {
    radius: i32,
    /// Spot within its tile, for each pixel.
    spot: [usize; 16],
    /// The connected area each spot belongs to; 0 = not free.
    area: Vec<u32>,
}

const SPOTS: usize = N * 3;

impl Before {
    fn new(radius: i32, solid: &[bool]) -> Self {
        // Walls in the rectangle above and left of each tile corner.
        let mut sum = vec![0u32; (N + 1) * (N + 1)];
        for y in 0..N {
            let mut line = 0;
            for x in 0..N {
                line += u32::from(solid[y * N + x]);
                sum[(y + 1) * (N + 1) + x + 1] = sum[y * (N + 1) + x + 1] + line;
            }
        }
        let covers = |p: i32| ((p - radius) >> 4, (p + radius) >> 4);
        let mut spot = [0; 16];
        let mut first = [0; 3];
        for p in 1..16 {
            spot[p] = spot[p - 1];
            if covers(p as i32) != covers(p as i32 - 1) {
                spot[p] += 1;
                first[spot[p]] = p as i32;
            }
        }
        let used = spot[15] + 1;
        // The tiles covered from each row (or column) of spots.
        let spans: Vec<_> = (0..SPOTS)
            .map(|i| {
                let (lo, hi) = covers((i / 3 * 16) as i32 + first[i % 3]);
                let real = i % 3 < used && lo >= 0 && hi < N as i32;
                real.then_some((lo as usize, hi as usize + 1))
            })
            .collect();
        // Row by row: each stretch of free spots takes the name of one it
        // touches in the row above; stretches touching two join them.
        let mut area = vec![0u32; SPOTS * SPOTS];
        let mut same = vec![0u32];
        fn root(same: &mut [u32], mut a: u32) -> u32 {
            while same[a as usize] != a {
                same[a as usize] = same[same[a as usize] as usize];
                a = same[a as usize];
            }
            a
        }
        let columns: Vec<usize> = (0..SPOTS).filter(|i| i % 3 < used).collect();
        let mut above = vec![0u32; SPOTS];
        for y in columns.iter().copied() {
            let row = &mut area[y * SPOTS..(y + 1) * SPOTS];
            if let Some((t, b)) = spans[y] {
                let (top, bottom) = (&sum[t * (N + 1)..], &sum[b * (N + 1)..]);
                let mut name = 0;
                for &x in &columns {
                    let free =
                        spans[x].is_some_and(|(l, r)| bottom[r] + top[l] == bottom[l] + top[r]);
                    if !free {
                        name = 0;
                        continue;
                    }
                    let up = above[x];
                    if name == 0 {
                        name = up;
                        if name == 0 {
                            name = same.len() as u32;
                            same.push(name);
                        }
                    } else if up != 0 && up != name {
                        let (a, b) = (root(&mut same, name), root(&mut same, up));
                        same[a.max(b) as usize] = a.min(b);
                    }
                    row[x] = name;
                }
            }
            above.copy_from_slice(row);
        }
        for a in 0..same.len() as u32 {
            same[a as usize] = root(&mut same, a);
        }
        for a in &mut area {
            *a = same[*a as usize];
        }
        Self { radius, spot, area }
    }

    /// The area pixel `(x, y)` is in, 0 if a ship couldn't be there.
    fn area(&self, x: i32, y: i32) -> u32 {
        let size = (N * 16) as i32;
        if x < 0 || y < 0 || x >= size || y >= size {
            return 0;
        }
        let at = |p: i32| (p >> 4) as usize * 3 + self.spot[(p & 15) as usize];
        self.area[at(y) * SPOTS + at(x)]
    }

    /// The free pixels of a tile.
    fn tile(&self, x: usize, y: usize) -> Tile {
        core::array::from_fn(|j| {
            (0..16).fold(0, |row, i| {
                let free = self.area((x * 16 + i) as i32, (y * 16 + j) as i32) != 0;
                row | u16::from(free) << i
            })
        })
    }
}

/// All of a tile is free, or none of it is.
const OPEN: u32 = 0;
const SHUT: u32 = 1;
/// Tiles from here on are `free[near - PARTLY]`.
const PARTLY: u32 = 2;

struct Fitting {
    radius: i32,
    /// The round ship taken 3/4 pixel small and large ([`spans`]).
    small: Vec<(i32, i32)>,
    large: Vec<(i32, i32)>,
    /// A ship small enough to fit well inside a gap that another can pass.
    inner: Vec<(i32, i32)>,
    solid: Vec<bool>,
    /// Pictures of the walls that aren't whole squares, one of each kind,
    /// and which one a tile has (0 = none).
    art: Vec<Tile>,
    kind: Vec<u16>,
    kept: Vec<bool>,
    before: Before,
    near: Vec<u32>,
    free: Vec<Tile>,
    /// Free now but not before, and not looked at yet.
    fresh: Vec<Tile>,
    /// Tile of each entry in `free`.
    places: Vec<(u16, u16)>,
    /// Pixels looked at so far.
    work: u64,
}

enum Settled {
    /// It leads nowhere it shouldn't.
    Yes,
    /// Walls were made squares: look again.
    Changed,
    /// Nothing left to make square.
    Never,
}

/// One pixel reached beyond Continuum's free places.
struct Step {
    x: i32,
    y: i32,
    area: u32,
    depth: u8,
    /// The step this way in began with.
    way: u32,
}

impl Fitting {
    fn new(
        radius: i32,
        is_solid: impl Fn(usize, usize) -> bool,
        picture: impl Fn(usize, usize) -> Tile,
    ) -> Self {
        let mut solid = vec![false; N * N];
        let mut kind = vec![0; N * N];
        let mut art = vec![FULL];
        for i in 0..N * N {
            solid[i] = is_solid(i % N, i / N);
            if solid[i] {
                let a = picture(i % N, i / N);
                // No picture at all is a wall meant to be invisible.
                if a != FULL && a != [0; 16] {
                    let n = art.iter().position(|b| *b == a).unwrap_or_else(|| {
                        art.push(a);
                        art.len() - 1
                    });
                    kind[i] = n as u16;
                }
            }
        }
        let mut m = Self {
            radius,
            small: spans(4 * radius - 3),
            large: spans(4 * radius + 3),
            inner: spans(2 * radius),
            before: Before::new(radius, &solid),
            solid,
            art,
            kind,
            kept: vec![false; N * N],
            near: vec![OPEN; N * N],
            free: Vec::new(),
            fresh: Vec::new(),
            places: Vec::new(),
            work: 0,
        };
        // The same few arrangements of walls come up again and again.
        let mut known = std::collections::HashMap::new();
        for y in 0..N {
            for x in 0..N {
                let i = y * N + x;
                if m.solid[i] && m.kind[i] == 0 {
                    m.near[i] = SHUT;
                } else if let Some(walls) = m.walls_around(x as i32, y as i32) {
                    let (free, before) = *known
                        .entry(walls)
                        .or_insert_with(|| (m.free_in(x as i32, y as i32), m.before.tile(x, y)));
                    if free == [0; 16] {
                        m.near[i] = SHUT;
                        continue;
                    }
                    m.near[i] = PARTLY + m.free.len() as u32;
                    m.free.push(free);
                    m.fresh.push(core::array::from_fn(|k| free[k] & !before[k]));
                    m.places.push((x as u16, y as u16));
                }
            }
        }
        m
    }

    fn is_solid(&self, x: i32, y: i32) -> bool {
        let n = N as i32;
        x < 0 || y < 0 || x >= n || y >= n || self.solid[(y * n + x) as usize]
    }

    /// The kinds of the 3 x 3 tiles around (0 = open); `None` if all are.
    fn walls_around(&self, x: i32, y: i32) -> Option<[u16; 9]> {
        let walls = core::array::from_fn(|k| {
            let (x, y) = (x + k as i32 % 3 - 1, y + k as i32 / 3 - 1);
            let inside = (0..N as i32).contains(&x) && (0..N as i32).contains(&y);
            match (self.is_solid(x, y), inside) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => self.kind[y as usize * N + x as usize] + 1,
            }
        });
        (walls != [0; 9]).then_some(walls)
    }

    /// The pixels of a tile where a ship's centre can be. The round ship is
    /// taken 3/4 pixel small, so nothing between two pixels is missed.
    fn free_in(&self, tx: i32, ty: i32) -> Tile {
        // The walls around, 48 x 48 pixels: round-ship and square-ship ones.
        let mut round = [0u64; 48];
        let mut square = [0u64; 48];
        for j in 0..3 {
            for i in 0..3 {
                let (x, y) = (tx + i - 1, ty + j - 1);
                if !self.is_solid(x, y) {
                    continue;
                }
                let inside = (0..N as i32).contains(&x) && (0..N as i32).contains(&y);
                let at = (y * N as i32 + x) as usize;
                let kept = inside && self.kept[at];
                let kind = if inside { self.kind[at] as usize } else { 0 };
                for (k, art) in self.art[kind].iter().enumerate() {
                    let row = j as usize * 16 + k;
                    if kept {
                        square[row] |= 0xFFFF << (i * 16);
                    } else {
                        round[row] |= u64::from(*art) << (i * 16);
                    }
                }
            }
        }
        let any_square = square.iter().any(|r| *r != 0);
        core::array::from_fn(|k| {
            let y = 16 + k as i32;
            let mut hit = 0;
            for &(dy, m) in &self.small {
                if let Some(row) = usize::try_from(y + dy).ok().and_then(|r| round.get(r)) {
                    if *row != 0 {
                        hit |= smear(*row << (m + 1), 2 * m + 2);
                    }
                }
            }
            if any_square {
                let r = self.radius;
                for dy in -r..=r {
                    if let Some(row) = usize::try_from(y + dy).ok().and_then(|r| square.get(r)) {
                        if *row != 0 {
                            hit |= smear(*row << r, 2 * r + 1);
                        }
                    }
                }
            }
            !(hit >> 16) as u16
        })
    }

    fn is_free(&self, x: i32, y: i32) -> bool {
        let size = (N * 16) as i32;
        if x < 0 || y < 0 || x >= size || y >= size {
            return false;
        }
        match self.near[(y >> 4) as usize * N + (x >> 4) as usize] {
            OPEN => true,
            SHUT => false,
            n => self.free[(n - PARTLY) as usize][(y & 15) as usize] >> (x & 15) & 1 == 1,
        }
    }

    /// The entry of a pixel's tile in `free`.
    fn entry(&self, x: i32, y: i32) -> usize {
        (self.near[(y >> 4) as usize * N + (x >> 4) as usize] - PARTLY) as usize
    }

    /// Look at every place that has become free, and shut the ways into
    /// places that were sealed. False if it can't be done, or not in time.
    fn seal(&mut self) -> bool {
        // The step that reached a pixel, by entry in `free`; made as needed.
        let mut seen: Vec<Option<Box<[u32; 256]>>> = Vec::new();
        seen.resize_with(self.free.len(), || None);
        for e in 0..self.fresh.len() {
            for k in 0..16 {
                while self.fresh[e][k] != 0 {
                    let (tx, ty) = self.places[e];
                    let x = i32::from(tx) * 16 + self.fresh[e][k].trailing_zeros() as i32;
                    let y = i32::from(ty) * 16 + k as i32;
                    let patch = self.take_patch(x, y);
                    loop {
                        self.work += patch.len() as u64;
                        if self.work > PATIENCE {
                            return false;
                        }
                        match self.settle(&patch, &mut seen) {
                            Settled::Yes => break,
                            Settled::Changed => {}
                            Settled::Never => return false,
                        }
                    }
                }
            }
        }
        true
    }

    /// All fresh pixels connected with this one.
    fn take_patch(&mut self, x: i32, y: i32) -> Vec<(i32, i32)> {
        let mut patch = Vec::new();
        let mut i = 0;
        self.take(x, y, &mut patch);
        while let Some(&(x, y)) = patch.get(i).filter(|_| i as u64 <= PATIENCE / 4) {
            i += 1;
            for (dx, dy) in AROUND {
                self.take(x + dx, y + dy, &mut patch);
            }
        }
        patch
    }

    fn take(&mut self, x: i32, y: i32, patch: &mut Vec<(i32, i32)>) {
        // (On a tile that is free all over, nothing is fresh.)
        if self.is_free(x, y) && self.near[(y >> 4) as usize * N + (x >> 4) as usize] >= PARTLY {
            let e = self.entry(x, y);
            let row = &mut self.fresh[e][(y & 15) as usize];
            if *row >> (x & 15) & 1 == 1 {
                *row &= !(1 << (x & 15));
                patch.push((x, y));
            }
        }
    }

    /// A patch too small to lead anywhere, next to one area only: what
    /// nearly all of them are.
    fn is_nook(&self, patch: &[(i32, i32)]) -> bool {
        let (x0, y0) = patch[0];
        let mut area = 0;
        for &(x, y) in patch {
            // (Half as wide each way from the first pixel.)
            let half = i32::from(DEPTH) / 2;
            if (x - x0).abs() > half || (y - y0).abs() > half {
                return false;
            }
            for (dx, dy) in AROUND {
                let a = self.before.area(x + dx, y + dy);
                if a != 0 && area != 0 && a != area {
                    return false;
                }
                area = area.max(a);
            }
        }
        area != 0 && patch.iter().all(|&(x, y)| self.is_free(x, y))
    }

    /// Walk into a patch from Continuum's free places, and make the walls
    /// squares that let it lead somewhere it shouldn't.
    fn settle(&mut self, patch: &[(i32, i32)], seen: &mut [Option<Box<[u32; 256]>>]) -> Settled {
        if self.is_nook(patch) {
            return Settled::Yes;
        }
        let at = |x: i32, y: i32| ((y & 15) * 16 + (x & 15)) as usize;
        let mut steps: Vec<Step> = Vec::new();
        let mut bad: Vec<(i32, i32)> = Vec::new();
        for &(x, y) in patch {
            if !self.is_free(x, y) {
                continue;
            }
            let mut areas = AROUND
                .iter()
                .map(|(dx, dy)| self.before.area(x + dx, y + dy))
                .filter(|a| *a != 0);
            let Some(area) = areas.next() else { continue };
            if areas.any(|a| a != area) {
                bad.push((x, y));
            }
            let way = steps.len() as u32;
            seen[self.entry(x, y)].get_or_insert_with(|| Box::new([0; 256]))[at(x, y)] = way + 1;
            steps.push(Step {
                x,
                y,
                area,
                depth: 0,
                way,
            });
        }
        let mut i = 0;
        while i < steps.len() {
            let Step {
                x,
                y,
                area,
                depth,
                way,
            } = steps[i];
            i += 1;
            if depth == DEPTH {
                let w = &steps[way as usize];
                if bad.last() != Some(&(w.x, w.y)) {
                    bad.push((w.x, w.y));
                }
                continue;
            }
            for (dx, dy) in AROUND {
                let (x, y) = (x + dx, y + dy);
                if !self.is_free(x, y) || self.before.area(x, y) != 0 {
                    continue;
                }
                let s =
                    &mut seen[self.entry(x, y)].get_or_insert_with(|| Box::new([0; 256]))[at(x, y)];
                if *s == 0 {
                    steps.push(Step {
                        x,
                        y,
                        area,
                        depth: depth + 1,
                        way,
                    });
                    *s = steps.len() as u32;
                } else if steps[*s as usize - 1].area != area {
                    bad.push((x, y));
                }
            }
        }
        if bad.is_empty() {
            // What no ship reaches isn't free.
            for &(x, y) in patch {
                if self.is_free(x, y) {
                    let e = self.entry(x, y);
                    if seen[e].as_ref().is_none_or(|s| s[at(x, y)] == 0) {
                        self.free[e][(y & 15) as usize] &= !(1 << (x & 15));
                    }
                }
            }
        }
        for s in &steps {
            // (Given back, or a big map would hold a gigabyte of them.)
            let e = self.entry(s.x, s.y);
            seen[e] = None;
        }
        if bad.is_empty() {
            return Settled::Yes;
        }
        let r = self.before.radius;
        let mut changed = Vec::new();
        for (x, y) in bad {
            for ty in (y - r) >> 4..=(y + r) >> 4 {
                for tx in (x - r) >> 4..=(x + r) >> 4 {
                    if !(0..N as i32).contains(&tx) || !(0..N as i32).contains(&ty) {
                        continue;
                    }
                    let i = ty as usize * N + tx as usize;
                    if self.solid[i] && !self.kept[i] {
                        self.kept[i] = true;
                        changed.push((tx, ty));
                    }
                }
            }
        }
        if changed.is_empty() {
            return Settled::Never;
        }
        let mut around: Vec<(i32, i32)> = changed
            .iter()
            .flat_map(|&(x, y)| (-1..=1).flat_map(move |j| (-1..=1).map(move |i| (x + i, y + j))))
            .filter(|&(x, y)| (0..N as i32).contains(&x) && (0..N as i32).contains(&y))
            .collect();
        around.sort_unstable();
        around.dedup();
        for (x, y) in around {
            let n = self.near[y as usize * N + x as usize];
            if n >= PARTLY {
                let e = (n - PARTLY) as usize;
                let free = self.free_in(x, y);
                for (k, row) in free.iter().enumerate() {
                    self.free[e][k] &= row;
                    self.fresh[e][k] &= row;
                }
            }
        }
        Settled::Changed
    }

    /// The final walls: the artwork, plus all black no ship can cover.
    /// `None` if it takes too long.
    fn shapes(&mut self) -> Option<Walls> {
        let mut walls = Walls {
            radius: 0,
            cells: vec![SQUARE; N * N],
            shapes: Vec::new(),
            cut: 0,
            kept: 0,
            work: 0,
            given_up: false,
        };
        let mut open = std::collections::HashMap::new();
        let mut known = std::collections::HashMap::new();
        for y in 0..N {
            for x in 0..N {
                let i = y * N + x;
                if self.kept[i] {
                    walls.cells[i] = KEPT;
                    walls.kept += 1;
                } else if self.kind[i] != 0 {
                    let free = self.free_around(x as i32, y as i32);
                    let covered = match open.get(&free) {
                        Some(c) => *c,
                        None => {
                            let (covered, looks) = self.covered_in(&free);
                            self.work += looks;
                            if self.work > PATIENCE {
                                return None;
                            }
                            open.insert(free, covered);
                            covered
                        }
                    };
                    let art = self.art[self.kind[i] as usize];
                    let shape: Tile = core::array::from_fn(|k| art[k] | !covered[k]);
                    if shape == FULL {
                        continue;
                    }
                    walls.cut += 1;
                    walls.cells[i] = walls.name(&mut known, shape);
                }
            }
        }
        // Around corners of a thin fence the filling can leave a pixel all
        // by itself. Nothing should catch on that.
        let mut lone = Vec::new();
        for (i, kind) in self.kind.iter().enumerate() {
            let (x, y) = ((i % N) as i64, (i / N) as i64);
            let Shape::Cut(shape) = walls.shape(x, y) else {
                continue;
            };
            if *kind == 0 {
                continue;
            }
            let art = self.art[*kind as usize];
            let stops = |px: i64, py: i64| {
                let (x, y) = (px >> 4, py >> 4);
                self.is_solid(x as i32, y as i32)
                    && match walls.shape(x, y) {
                        Shape::Cut(t) => t[(py & 15) as usize] >> (px & 15) & 1 == 1,
                        _ => true,
                    }
            };
            let clean: Tile = core::array::from_fn(|k| {
                let mut row = shape[k];
                let mut filled = row & !art[k];
                while filled != 0 {
                    let b = filled.trailing_zeros();
                    filled &= filled - 1;
                    let (px, py) = (x * 16 + i64::from(b), y * 16 + k as i64);
                    let near = |(dx, dy): &(i32, i32)| stops(px + *dx as i64, py + *dy as i64);
                    if !AROUND.iter().any(near) {
                        row &= !(1 << b);
                    }
                }
                row
            });
            if clean != *shape {
                lone.push((i, clean));
            }
        }
        for (i, clean) in lone {
            walls.cells[i] = walls.name(&mut known, clean);
        }
        Some(walls)
    }

    /// Where ships can be on a tile and the 8 around it, 48 x 48 pixels.
    fn free_around(&self, tx: i32, ty: i32) -> [u64; 48] {
        let mut free = [0u64; 48];
        for j in 0..3 {
            for i in 0..3 {
                let (x, y) = (tx + i - 1, ty + j - 1);
                if !(0..N as i32).contains(&x) || !(0..N as i32).contains(&y) {
                    continue;
                }
                let n = self.near[y as usize * N + x as usize];
                for k in 0..16 {
                    let row = match n {
                        OPEN => 0xFFFF,
                        SHUT => 0,
                        n => self.free[(n - PARTLY) as usize][k],
                    };
                    free[j as usize * 16 + k] |= u64::from(row) << (i * 16);
                }
            }
        }
        free
    }

    /// The pixels of the middle tile some ship can cover. The ship is taken
    /// 3/4 pixel large, so the filling never touches one that flies between
    /// pixels. Not open are gaps in a thin wall, which ships on either side
    /// cover but none can go through. Also how many pixels that took.
    fn covered_in(&self, free: &[u64; 48]) -> (Tile, u64) {
        let mut looks = 1;
        let covered = |spans: &[(i32, i32)], k: usize| {
            let y = 16 + k as i32;
            let mut covered = 0;
            for &(dy, m) in spans {
                let m = m.min(15);
                if let Some(row) = usize::try_from(y - dy).ok().and_then(|r| free.get(r)) {
                    if *row != 0 {
                        covered |= smear(*row << m, 2 * m + 2);
                    }
                }
            }
            (covered >> 16) as u16
        };
        let tile = core::array::from_fn(|k| {
            let mut open = covered(&self.large, k);
            // Well inside where a ship can be, there is no gap to mind.
            let mut look = open & !covered(&self.inner, k);
            while look != 0 {
                let x = look.trailing_zeros();
                look &= look - 1;
                looks += 1;
                if self.is_gap(free, 16 + x as i32, 16 + k as i32) {
                    open &= !(1 << x);
                }
            }
            open
        });
        (tile, looks)
    }

    /// Whether the ships that cover this pixel are in places apart from each
    /// other, on opposite sides of it: it is in a gap between them. (On one
    /// side alone, places can seem apart only because pixels are coarse.)
    fn is_gap(&self, free: &[u64; 48], x: i32, y: i32) -> bool {
        // Those ships, a row of pixels each.
        let mut ships = [0u64; 48];
        for &(dy, m) in &self.large {
            let m = m.min(15);
            if let Some(r) = usize::try_from(y - dy).ok().filter(|r| *r < 48) {
                // Centres from x - m to x + m + 1.
                let width = (1u64 << (2 * m + 2)) - 1;
                ships[r] = free[r] & (width << (x - m));
            }
        }
        let Some(first) = ships.iter().position(|r| *r != 0) else {
            return false;
        };
        // All that hang together with the first.
        let mut one = [0u64; 48];
        one[first] = ships[first] & ships[first].wrapping_neg();
        loop {
            let mut grown = false;
            for down in [true, false] {
                for i in 0..48 {
                    let r = if down { i } else { 47 - i };
                    let beside = one[r]
                        | if r > 0 { one[r - 1] } else { 0 }
                        | if r < 47 { one[r + 1] } else { 0 };
                    let mut row = (beside | beside << 1 | beside >> 1) & ships[r];
                    // Along the row as far as it goes.
                    loop {
                        let more = (row | row << 1 | row >> 1) & ships[r];
                        if more == row {
                            break;
                        }
                        row = more;
                    }
                    grown |= row != one[r];
                    one[r] = row;
                }
            }
            if !grown {
                break;
            }
        }
        // Which way each lot is from here, all told (in half pixels, from
        // the middle of the pixel).
        let way = |lot: &dyn Fn(usize) -> u64| {
            let mut sum = (0i64, 0i64);
            for r in 0..48 {
                let mut row = lot(r);
                while row != 0 {
                    sum.0 += 2 * (i64::from(row.trailing_zeros()) - i64::from(x)) - 1;
                    sum.1 += 2 * (r as i64 - i64::from(y)) - 1;
                    row &= row - 1;
                }
            }
            sum
        };
        let (a, b) = (way(&|r| one[r]), way(&|r| ships[r] & !one[r]));
        a.0 * b.0 + a.1 * b.1 < 0
    }
}

const AROUND: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// For a circle of `quarters / 4` pixels round a pixel corner: the rows of
/// pixels it touches, and how far it reaches in each. In a row with reach
/// `m` it touches the pixels `-m - 1` to `m`.
fn spans(quarters: i32) -> Vec<(i32, i32)> {
    let max = quarters * quarters;
    let reach = quarters / 4;
    (-reach - 1..=reach)
        .filter_map(|dy| {
            // Pixels above or left of the centre are one nearer than they
            // count.
            let near = if dy < 0 { -dy - 1 } else { dy };
            let left = max - 16 * near * near;
            (left >= 0).then(|| (dy, crate::isqrt((left / 16) as u128) as i32))
        })
        .collect()
}

/// Each bit spread over the `n` places downward from itself.
fn smear(mut bits: u64, n: i32) -> u64 {
    let mut done = 1;
    while done * 2 <= n {
        bits |= bits >> done;
        done *= 2;
    }
    bits | bits >> (n - done)
}

/// Which way a wall faces: a vector pointing away from it, not of length 1.
/// Straight walls give exactly `(0, 1)`, `(-1, 0)` and so on.
pub type Facing = (i64, i64);

/// How the wall faces around the wall pixel `(x, y)`, looked at from `side`
/// (one of the four straight directions). The heights of the pixels to both
/// sides give the slope, so the steps a slanted line is drawn with don't
/// matter; slopes under about 8 degrees count as straight. `None` if no wall
/// faces that way here.
pub fn facing(wall: impl Fn(i64, i64) -> bool, x: i64, y: i64, side: Facing) -> Option<Facing> {
    const WIDE: i64 = 7;
    const HIGH: i64 = 7;
    let along = (side.1.abs(), side.0.abs());
    let (mut n, mut st, mut sh, mut stt, mut sth) = (0, 0, 0, 0, 0);
    // From the pixel outwards, until the wall ends or another begins.
    for way in [1, -1] {
        for k in i64::from(way < 0)..=WIDE {
            let t = way * k;
            let height = (-HIGH..=HIGH)
                .rev()
                .find(|h| wall(x + along.0 * t + side.0 * h, y + along.1 * t + side.1 * h));
            let Some(h) = height.filter(|h| *h < HIGH) else {
                break;
            };
            n += 1;
            st += t;
            sh += h;
            stt += t * t;
            sth += t * h;
        }
    }
    if n == 0 {
        return None;
    }
    let (rise, run) = (n * sth - st * sh, n * stt - st * st);
    if n < 3 || rise.abs() * 7 < run {
        return Some(side);
    }
    Some((side.0 * run - along.0 * rise, side.1 * run - along.1 * rise))
}

/// A speed mirrored on a wall facing `n`.
pub fn mirror(v: (i64, i64), n: Facing) -> (i64, i64) {
    let into = v.0 * n.0 + v.1 * n.1;
    let len = n.0 * n.0 + n.1 * n.1;
    (v.0 - 2 * into * n.0 / len, v.1 - 2 * into * n.1 / len)
}

/// The nearest point of the pixel (or longer stretch) from `lo` to `hi`, in
/// pixels, to `at`, in units. The far edge itself belongs to the next pixel,
/// as in Continuum's tiles.
pub(crate) fn nearest(at: i64, lo: i64, hi: i64) -> i64 {
    at.clamp(lo * UNITS_PER_PIXEL, (hi + 1) * UNITS_PER_PIXEL - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::TileMap;
    use crate::settings::{ArenaSettings, ShipKind, ShipSettings};
    use crate::ship::Ship;

    /// A map whose tileset has a slant from bottom left to top right with
    /// the wall below it (1), its mirror image with the wall above (2), a
    /// full wall (3), nothing at all (4), a mesh (5), a thin line (6), the same
    /// dashed (8), and one pixel in the lower right corner (7).
    fn map(rows: &[(i64, i64, u8)]) -> TileMap {
        let shows = |id: usize, x: usize, y: usize| match id {
            1 => x + y >= 15,
            2 => x + y <= 15,
            3 => true,
            5 => (x + y).is_multiple_of(8) || (x + 16 - y).is_multiple_of(8),
            6 => y == 8,
            7 => x == 15 && y == 15,
            8 => y == 8 && x % 8 < 4,
            _ => false,
        };
        let (w, h) = (304usize, 160usize);
        let mut b = vec![0u8; 54 + w * h * 4];
        b[..2].copy_from_slice(b"BM");
        let size = b.len() as u32;
        b[2..6].copy_from_slice(&size.to_le_bytes());
        b[10] = 54;
        b[14] = 40;
        b[18..22].copy_from_slice(&304i32.to_le_bytes());
        b[22..26].copy_from_slice(&(-160i32).to_le_bytes());
        b[28] = 32;
        for y in 0..16 {
            for x in 0..w {
                b[54 + (y * w + x) * 4] = u8::from(shows(x / 16 + 1, x % 16, y));
            }
        }
        for (x, y, id) in rows {
            let v = *x as u32 | (*y as u32) << 12 | u32::from(*id) << 24;
            b.extend_from_slice(&v.to_le_bytes());
        }
        let mut m = TileMap::from_lvl(&b).unwrap();
        m.fit_walls(14);
        m
    }

    /// A long corridor from bottom left to top right.
    fn corridor() -> TileMap {
        let mut t = Vec::new();
        for i in 0..40 {
            let (x, y) = (500 + i, 520 - i);
            t.extend([(x, y, 1), (x + 1, y, 3), (x + 2, y, 3)]);
            t.extend([(x, y - 5, 2), (x - 1, y - 5, 3), (x - 2, y - 5, 3)]);
        }
        map(&t)
    }

    const PX: i64 = UNITS_PER_PIXEL;

    fn settings() -> (ShipSettings, ArenaSettings) {
        let arena = ArenaSettings {
            bounce_factor: 16,
            ..ArenaSettings::svs()
        };
        (ShipSettings::svs(ShipKind::Warbird), arena)
    }

    #[test]
    fn the_black_half_of_a_slant_is_open_and_the_artwork_is_not() {
        let m = corridor();
        let (x, y) = (520 * 16, 500 * 16);
        assert!(m.is_cut(520, 500));
        assert!(!m.is_wall_pixel(x + 2, y + 2, 0));
        assert!(m.is_wall_pixel(x + 13, y + 13, 0));
        assert_eq!(m.walls().unwrap().kept, 0);
    }

    #[test]
    fn flying_along_a_slanted_corridor_touches_nothing() {
        let (s, a) = settings();
        let m = corridor();
        // Pressed close to the lower wall: the slant runs through pixels
        // with x + y = 15 in tile (505, 515); 14 px off it, plus a little.
        for off in [21, 24, 40, 60] {
            let mut ship = Ship::spawn(&s, 505 * 16 + 8 - off / 2, 515 * 16 + 7 - off / 2);
            (ship.vx, ship.vy) = (3000, -3000);
            for _ in 0..130 {
                ship.integrate(&s, &a, &m);
                assert!(!ship.bounced, "{off} px");
            }
            assert_eq!((ship.vx, ship.vy), (3000, -3000));
        }
        // In Continuum the same flight bounces about.
        let old = m.with_square_walls();
        let mut ship = Ship::spawn(&s, 505 * 16 - 4, 515 * 16 - 5);
        (ship.vx, ship.vy) = (3000, -3000);
        let mut bounces = 0;
        for _ in 0..130 {
            ship.integrate(&s, &a, &old);
            bounces += u32::from(ship.bounced);
        }
        assert!(bounces > 0);
    }

    #[test]
    fn a_ship_bounces_off_the_slope_itself() {
        let (s, a) = settings();
        let m = corridor();
        let mut ship = Ship::spawn(&s, 518 * 16, 500 * 16);
        ship.vx = 2000; // to the right, into a 45 degree slope
        while !ship.bounced {
            ship.integrate(&s, &a, &m);
        }
        assert_eq!((ship.vx, ship.vy), (0, -2000));
        // With the zone's loss.
        let half = ArenaSettings {
            bounce_factor: 32,
            ..a
        };
        let mut ship = Ship::spawn(&s, 518 * 16, 500 * 16);
        ship.vx = 2000;
        while !ship.bounced {
            ship.integrate(&s, &half, &m);
        }
        assert_eq!((ship.vx, ship.vy), (0, -1000));
    }

    #[test]
    fn completely_black_walls_stay_whole_squares() {
        let m = map(&[(510, 510, 4)]);
        for p in 0..256 {
            assert!(m.is_wall_pixel(510 * 16 + p % 16, 510 * 16 + p / 16, 0));
        }
    }

    #[test]
    fn a_mesh_is_filled_in() {
        let m = map(&[(510, 510, 5), (511, 510, 5), (512, 510, 5)]);
        // All but its rim.
        for x in 510 * 16 + 3..513 * 16 - 3 {
            assert!((3..13).all(|y| m.is_wall_pixel(x, 510 * 16 + y, 0)), "{x}");
        }
    }

    #[test]
    fn a_sealed_room_stays_sealed() {
        // A room whose top wall is three tiles thick but shows only a thin
        // line at one place, three tiles wide: open black on both sides.
        let mut t = Vec::new();
        for x in 500..520 {
            for y in [500, 501, 502, 519] {
                let gap = (508..512).contains(&x) && y < 503;
                // The line has a hole: tile 1 leaves its corner open.
                t.push((x, y, if gap { 1 } else { 3 }));
            }
        }
        for y in 500..520 {
            t.extend([(500, y, 3), (519, y, 3)]);
        }
        let m = map(&t);
        // Nothing gets in: fly at the gap from everywhere above.
        let (s, a) = settings();
        for dx in -60..60 {
            let mut ship = Ship::spawn(&s, 510 * 16 + dx, 496 * 16);
            (ship.vx, ship.vy) = (dx * 13, 2500);
            for _ in 0..200 {
                ship.integrate(&s, &a, &m);
                assert!(ship.y < 503 * 16 * PX, "in at {dx}");
            }
        }
    }

    #[test]
    fn two_rooms_joined_by_black_stay_apart() {
        // Half tiles facing each other across a wall two tiles thick: a
        // slanted hole wide enough for a ship.
        let mut t = Vec::new();
        for x in 480..540 {
            for y in 500..502 {
                if !(508..=513).contains(&x) {
                    t.push((x, y, 3));
                }
            }
        }
        for x in 508..=513 {
            t.extend([(x, 500, 6), (x, 501, 4)]);
        }
        t.retain(|(x, _, id)| *id != 4 || !(509..=512).contains(x));
        for x in 509..=512 {
            t.push((x, 501, 1));
        }
        let m = map(&t);
        let w = m.walls().unwrap();
        assert!(w.cut + w.kept > 0);
        let (s, a) = settings();
        for dx in -40..40 {
            let mut ship = Ship::spawn(&s, 511 * 16 + dx, 497 * 16);
            (ship.vx, ship.vy) = (dx * 11, 3000);
            for _ in 0..100 {
                ship.integrate(&s, &a, &m);
                assert!(ship.y < 502 * 16 * PX);
            }
        }
    }

    #[test]
    fn gaps_in_a_thin_wall_are_filled_in() {
        let m = map(&[(510, 510, 8), (511, 510, 8), (512, 510, 8)]);
        let y = 510 * 16 + 8;
        assert!((510 * 16..512 * 16 + 12).all(|x| m.is_wall_pixel(x, y, 0)));
        assert!(!m.is_wall_pixel(511 * 16, y - 4, 0));
    }

    #[test]
    fn ships_as_wide_as_a_corridor_keep_the_slants() {
        // Corridors of exactly one and two tiles beside the slanted one.
        let mut t = Vec::new();
        for i in 0..30 {
            let (x, y) = (500 + i, 520 - i);
            t.extend([(x, y, 1), (x + 1, y, 3), (x + 2, y, 3), (x + 4, y, 3)]);
            t.push((x + 7, y, 3));
        }
        for radius in [7, 8, 14, 15, 16, 30] {
            let mut m = map(&t);
            m.fit_walls(radius);
            assert!(m.is_cut(510, 510), "radius {radius}");
        }
    }

    #[test]
    fn a_map_made_to_take_forever_gets_whole_squares() {
        let t: Vec<_> = (0..MAP_TILES * MAP_TILES)
            .map(|i| (i % MAP_TILES, i / MAP_TILES, 7))
            .collect();
        let mut m = map(&t);
        m.fit_walls(2);
        assert!(m.walls().is_none());
        assert!(m.is_wall_pixel(500 * 16, 500 * 16, 0) && !m.is_cut(500, 500));
        // And flying there works.
        let (s, a) = settings();
        let mut ship = Ship::spawn(&s, 500 * 16, 500 * 16);
        ship.vx = 3000;
        ship.integrate(&s, &a, &m);
        m.set(500, 500, 0);
    }

    #[test]
    fn from_the_open_part_of_a_wall_things_are_laid_beside_it() {
        // The ship can be over the black part of a tile whose picture is
        // one far corner.
        let m = map(&[(510, 510, 7), (511, 510, 3), (510, 511, 3)]);
        let (x, y) = (510 * 16, 510 * 16 + 1);
        assert_eq!(m.touched(x * PX, y * PX, 14 * PX, 0), None);
        assert_eq!(m.tile_to_lay_on(x * PX, y * PX), (509, 510));
        assert_eq!(m.tile_to_lay_on(500 * 16 * PX, y * PX), (500, 510));
        assert_eq!(m.tile_to_lay_on(511 * 16 * PX, y * PX), (511, 510));
    }

    #[test]
    fn very_fast_ships_dont_jump_a_thin_wall() {
        let (s, a) = settings();
        let t: Vec<_> = (480..540).map(|x| (x, 510, 6)).collect();
        let m = map(&t);
        for v in [20_000, 45_000, 65_000] {
            for y in 0..60 {
                let mut ship = Ship::spawn(&s, 510 * 16, 507 * 16 - y);
                ship.vy = v;
                for _ in 0..6 {
                    ship.integrate(&s, &a, &m);
                    assert!(ship.y < 510 * 16 * PX, "{v}");
                }
            }
        }
    }

    #[test]
    fn walls_known_already_are_never_another_maps() {
        let one = corridor();
        let again = corridor();
        assert!(one == again);
        // A tile more, or another ship size: worked out anew.
        let mut t = vec![(700, 700, 1)];
        t.extend((0..40).map(|i| (500 + i, 520 - i, 1)));
        let other = map(&t);
        assert!(other.is_cut(700, 700) && !one.is_cut(700, 700));
        let mut small = corridor();
        small.fit_walls(5);
        assert_eq!(small.walls().unwrap().radius(), 5);
        assert_eq!(corridor().walls().unwrap().radius(), 14);
    }

    #[test]
    fn a_changed_tile_is_a_square_again() {
        let mut m = corridor();
        m.set(520, 500, 1);
        assert!(!m.is_cut(520, 500) && m.is_wall_pixel(520 * 16, 500 * 16, 0));
    }

    #[test]
    fn slopes_are_read_off_their_steps() {
        // A line rising 1 in `n`, wall below.
        for n in 1..=4 {
            let wall = |x: i64, y: i64| y >= -x.div_euclid(n);
            let (nx, ny) = facing(wall, 0, 0, (0, -1)).unwrap();
            // Facing up and to the left: x : y = 1 : n.
            assert!(nx < 0 && ny < 0, "{n}");
            let off = (nx * n - ny).abs() * 100 / ny.abs();
            assert!(off <= 20, "1 in {n}: {nx},{ny}");
        }
        for n in 9..40 {
            let wall = |x: i64, y: i64| y >= -x.div_euclid(n);
            assert_eq!(facing(wall, 0, 0, (0, -1)), Some((0, -1)));
        }
        // A bump and a hole of a pixel or two in a straight wall.
        let worn = |x: i64, y: i64| y >= if x == 3 { -1 } else { i64::from(x == -4) * 2 };
        assert_eq!(facing(worn, 0, 0, (0, -1)), Some((0, -1)));
    }

    /// Numbers that only look random.
    fn random(seed: u64) -> impl FnMut(i64, i64) -> i64 {
        let mut r = seed | 1;
        move |lo, hi| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            lo + (r >> 16) as i64 % (hi - lo + 1)
        }
    }

    /// Among whole squares, between bounces off anything but corners, the
    /// round ship does to the unit what Continuum's does.
    #[test]
    fn straight_walls_feel_as_before() {
        // A box of 8 x 6 tiles.
        let mut t = Vec::new();
        for i in 500..=509 {
            t.extend([(i, 500, 3), (i, 507, 3), (500, i, 3), (509, i, 3)]);
        }
        let new = map(&t);
        let old = new.clone().with_square_walls();
        let mut random = random(7);
        for bounce in [16, 20, 28, 48] {
            let (s, a) = settings();
            let a = ArenaSettings {
                bounce_factor: bounce,
                ..a
            };
            for _ in 0..300 {
                let mut one = Ship::spawn(&s, random(8030, 8110), random(8030, 8095));
                (one.vx, one.vy) = (random(-6000, 6000), random(-6000, 6000));
                let mut two = one;
                for t in 0..400 {
                    if t % 7 == 0 {
                        // Steering, for walls to be pressed against.
                        let push = (random(-400, 400), random(-400, 400));
                        for s in [&mut one, &mut two] {
                            s.vx += push.0;
                            s.vy += push.1;
                        }
                    }
                    one.integrate(&s, &a, &new);
                    two.integrate(&s, &a, &old);
                    let see = |s: &Ship| (s.x, s.y, s.vx, s.vy, s.bounced);
                    assert_eq!(see(&one), see(&two), "bounce {bounce}, tick {t}");
                }
            }
        }
    }

    /// What is filled in hangs together with the walls: no specks in the
    /// open for ships to catch on.
    #[test]
    fn filling_leaves_no_specks() {
        for lvl in [
            &include_bytes!("../../../testdata/bdeg/bdeg.lvl")[..],
            &include_bytes!("../../../testdata/svs/svs.lvl")[..],
            &include_bytes!("../../../assets/maps/trench.lvl")[..],
            &include_bytes!("../../../assets/maps/editor-preview.lvl")[..],
        ] {
            assert_eq!(specks(lvl, 14), 0);
        }
    }

    /// `WALL_MAPS=<folder>`: the same for all maps in it.
    #[test]
    #[ignore = "needs maps"]
    fn filling_leaves_no_specks_anywhere() {
        for f in std::fs::read_dir(std::env::var("WALL_MAPS").unwrap()).unwrap() {
            let f = f.unwrap().path();
            for r in [7, 14] {
                let n = specks(&std::fs::read(&f).unwrap(), r);
                assert!(n == 0, "{f:?}, radius {r}: {n}");
            }
        }
    }

    /// Filled-in pixels with nothing beside or above them.
    fn specks(lvl: &[u8], radius: i64) -> usize {
        let mut m = TileMap::from_lvl(lvl).unwrap();
        let art = crate::bmp::wall_tiles(lvl)
            .or_else(|| {
                crate::bmp::wall_tiles(include_bytes!("../../../assets/graphics/tiles.bm2"))
            })
            .unwrap();
        m.fit_walls(radius);
        let mut n = 0;
        for i in 0..MAP_TILES * MAP_TILES {
            let (tx, ty) = (i % MAP_TILES, i / MAP_TILES);
            if !m.is_cut(tx, ty) {
                continue;
            }
            let picture = art[usize::from(m.get(tx, ty)) - 1];
            for p in 0..256 {
                let (x, y) = (tx * 16 + p % 16, ty * 16 + p / 16);
                let filled =
                    picture[p as usize / 16] >> (p % 16) & 1 == 0 && m.is_wall_pixel(x, y, 0);
                let alone = AROUND
                    .iter()
                    .all(|(dx, dy)| !m.is_wall_pixel(x + i64::from(*dx), y + i64::from(*dy), 0));
                if filled && alone {
                    eprintln!("SPECK {x} {y}");
                }
                n += usize::from(filled && alone);
            }
        }
        n
    }

    /// Wild flights over real maps: never into a wall, never stuck.
    #[test]
    fn ships_never_enter_walls_and_never_stick() {
        for lvl in [
            &include_bytes!("../../../testdata/bdeg/bdeg.lvl")[..],
            &include_bytes!("../../../testdata/svs/svs.lvl")[..],
            &include_bytes!("../../../assets/maps/trench.lvl")[..],
            &include_bytes!("../../../assets/maps/editor-preview.lvl")[..],
        ] {
            let mut m = TileMap::from_lvl(lvl).unwrap();
            m.fit_walls(14);
            let (s, a) = settings();
            let a = ArenaSettings {
                bounce_factor: 24,
                ..a
            };
            let mut random = random(lvl.len() as u64);
            let mut flights = 0;
            while flights < 400 {
                let (x, y) = (random(200, 16184), random(200, 16184));
                let near_wall = m.touched(x * PX, y * PX, 30 * PX, 0).is_some();
                if !near_wall || m.touched(x * PX, y * PX, 14 * PX, 0).is_some() {
                    continue;
                }
                flights += 1;
                let mut ship = Ship::spawn(&s, x, y);
                let (mut thrust, mut from) = ((0, 0), (ship.x, ship.y));
                for t in 0..1500 {
                    if t % 150 == 0 {
                        thrust = (random(-30, 30), random(-30, 30));
                    }
                    ship.vx = (ship.vx + thrust.0).clamp(-7000, 7000);
                    ship.vy = (ship.vy + thrust.1).clamp(-7000, 7000);
                    ship.integrate(&s, &a, &m);
                    assert!(
                        m.touched(ship.x, ship.y, 14 * PX, 0).is_none(),
                        "in a wall at {} {}",
                        ship.x,
                        ship.y
                    );
                    if t % 750 == 749 {
                        assert_ne!((ship.x, ship.y), from, "stuck");
                        from = (ship.x, ship.y);
                    }
                }
            }
        }
    }
}
