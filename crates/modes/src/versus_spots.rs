//! Where two teams start on any map (owner, 2026-12-31): the Game mode
//! builder's map scan looks for open areas near the corners and sides, in
//! opposite pairs, each with a radius that fits.

use sim::map::TileMap;
use sim::rng::VieRng;
use sim::settings::ArenaSettings;

const N: usize = 1024;
/// Teams stand no further from their spot than this.
const WIDEST: i64 = 12;

/// A place for a team: its middle and how far from it ships stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub x: i64,
    pub y: i64,
    pub radius: i64,
}

/// Where the spots come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Regions,
    Scan,
    Settings,
}

/// The start spots of a map: pairs, one of which a match uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Starts {
    pub pairs: Vec<Pair>,
    pub from: From,
    /// Of 100 pilots who appear after a death as the settings say, so many
    /// would be where they can't fly to the start spots from.
    pub astray: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// "upper left and lower right".
    pub name: String,
    pub spots: [Spot; 2],
    /// The tiles there on which a ship may stand.
    pub ground: [Vec<(i64, i64)>; 2],
}

/// The map as the biggest ship sees it. Doors count as closed.
struct Room {
    /// Solid tiles above and left of each tile corner.
    sums: Vec<u32>,
    safe: Vec<bool>,
    /// Tiles from a tile's corner a ship reaches.
    half: i64,
}

fn at(x: i64, y: i64) -> usize {
    y as usize * N + x as usize
}

impl Room {
    fn new(map: &TileMap, ship_pixels: i64) -> Room {
        let mut shut = map.clone();
        shut.doors_closed = 0xFF;
        let mut sums = vec![0u32; (N + 1) * (N + 1)];
        let mut safe = vec![false; N * N];
        for y in 0..N {
            let mut row = 0;
            for x in 0..N {
                let (tx, ty) = (x as i64, y as i64);
                row += u32::from(shut.is_solid(tx, ty));
                safe[y * N + x] = shut.is_safe_tile(shut.get(tx, ty));
                sums[(y + 1) * (N + 1) + x + 1] = sums[y * (N + 1) + x + 1] + row;
            }
        }
        Room {
            sums,
            safe,
            half: (ship_pixels + 15) / 16,
        }
    }

    /// No solid tile from (x0, y0) up to, not with, (x1, y1).
    fn open(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> bool {
        if x0 < 0 || y0 < 0 || x1 > N as i64 || y1 > N as i64 {
            return false;
        }
        let s = |x: i64, y: i64| self.sums[y as usize * (N + 1) + x as usize];
        s(x1, y1) + s(x0, y0) == s(x0, y1) + s(x1, y0)
    }

    /// The ship fits with its middle on the tile's upper left corner.
    fn fits(&self, x: i64, y: i64) -> bool {
        let h = self.half;
        self.open(x - h, y - h, x + h, y + h)
    }

    /// `r` tiles of room on all sides of the tile.
    fn clear(&self, x: i64, y: i64, r: i64) -> bool {
        self.open(x - r, y - r, x + r + 1, y + r + 1)
    }

    /// A ship may stand in the middle of the tile when a match begins.
    fn stands(&self, x: i64, y: i64) -> bool {
        self.clear(x, y, self.half) && !self.safe[at(x, y)]
    }

    /// Everything a ship reaches from (x, y) by whole tiles, within `far`
    /// of it. `seen` keeps what was found.
    fn flood(&self, from: (i64, i64), far: i64, seen: &mut [u32], mark: u32) -> Vec<(i64, i64)> {
        let mut all = vec![from];
        seen[at(from.0, from.1)] = mark;
        let mut i = 0;
        while i < all.len() {
            let (x, y) = all[i];
            i += 1;
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if (nx - from.0).abs() <= far
                    && (ny - from.1).abs() <= far
                    && self.fits(nx, ny)
                    && seen[at(nx, ny)] != mark
                {
                    seen[at(nx, ny)] = mark;
                    all.push((nx, ny));
                }
            }
        }
        all
    }

    /// The tiles around (x, y) a team may stand on, within `radius` and
    /// without a wall between.
    fn around(&self, x: i64, y: i64, radius: i64) -> Vec<(i64, i64)> {
        if !self.fits(x, y) {
            return Vec::new();
        }
        // (Small enough for a list instead of a whole map.)
        let mut all = vec![(x, y)];
        let mut i = 0;
        let side = 2 * WIDEST + 1;
        let mut seen = vec![false; (side * side) as usize];
        let place = |a: i64, b: i64| ((b - y + WIDEST) * side + a - x + WIDEST) as usize;
        seen[place(x, y)] = true;
        while i < all.len() {
            let (a, b) = all[i];
            i += 1;
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let (c, d) = (a + dx, b + dy);
                let near = (c - x).pow(2) + (d - y).pow(2) <= radius * radius;
                if near && self.fits(c, d) && !std::mem::replace(&mut seen[place(c, d)], true) {
                    all.push((c, d));
                }
            }
        }
        all.retain(|&(a, b)| self.stands(a, b));
        all
    }

    /// The widest radius in which most of the ground is free.
    fn radius(&self, x: i64, y: i64) -> i64 {
        for r in (1..=WIDEST).rev() {
            let disc = (-r..=r)
                .flat_map(|a| (-r..=r).map(move |b| a * a + b * b <= r * r))
                .filter(|&inside| inside)
                .count();
            if self.around(x, y, r).len() * 10 >= disc * 7 {
                return r;
            }
        }
        0
    }

    fn pair(&self, name: String, spots: [Spot; 2]) -> Pair {
        Pair {
            name,
            ground: spots.map(|s| self.around(s.x, s.y, s.radius)),
            spots,
        }
    }

    fn spot(&self, x: i64, y: i64) -> Spot {
        let radius = self.radius(x, y);
        Spot { x, y, radius }
    }
}

/// Pixels from the middle to the edge of the biggest ship.
pub fn biggest(ships: &[sim::settings::ShipSettings]) -> i64 {
    let all = ships.iter().map(|s| s.radius_pixels());
    all.max().unwrap_or(14)
}

/// Where teams 0 and 1 may start on this map: the map's regions `tv0_1` and
/// `tv1_1`, `tv0_2` and `tv1_2`, ...; else what the scan finds; else (or
/// first, with `settings_first`) the settings' `[Spawn]`.
pub fn find(
    map: &TileMap,
    arena: &ArenaSettings,
    ship_pixels: i64,
    settings_first: bool,
) -> Result<Starts, String> {
    let room = Room::new(map, ship_pixels);
    let mut found = look(map, arena, &room, settings_first)?;
    let mut seen = vec![0; N * N];
    let s = found.pairs[0].spots[0];
    room.flood((s.x, s.y), N as i64, &mut seen, 1);
    found.astray = (0..100)
        .filter(|&i| {
            let freq = (i % 2) as u16;
            let (x, y) = sim::spawn::spawn_tile(arena, map, ship_pixels, freq, 8, i * 7919 + 1);
            !(0..1024).contains(&x) || !(0..1024).contains(&y) || seen[at(x, y)] == 0
        })
        .count() as u32;
    Ok(found)
}

fn look(
    map: &TileMap,
    arena: &ArenaSettings,
    room: &Room,
    settings_first: bool,
) -> Result<Starts, String> {
    if let Some(done) = marked(map, room) {
        return done;
    }
    let by_settings = || of_settings(arena, room);
    if settings_first {
        return by_settings().unwrap_or_else(|| {
            Err("the settings file has no Team0 and Team1 under [Spawn]".into())
        });
    }
    match scan(room, middle(arena)) {
        Some(pairs) => Ok(Starts {
            pairs,
            from: From::Scan,
            astray: 0,
        }),
        None => by_settings().unwrap_or_else(|| {
            Err("the map has no two open areas far enough apart that ships can fly between".into())
        }),
    }
}

fn numbered(room: &Room, pairs: Vec<[Spot; 2]>) -> Vec<Pair> {
    let name = |i: usize| format!("pair {}", i + 1);
    (pairs.into_iter().enumerate())
        .map(|(i, spots)| room.pair(name(i), spots))
        .collect()
}

fn marked(map: &TileMap, room: &Room) -> Option<Result<Starts, String>> {
    let mut spots: [Vec<(String, i64, i64)>; 2] = Default::default();
    for r in map.regions() {
        let name = r.name.to_ascii_lowercase();
        let of = ["tv0_", "tv1_"].iter().position(|p| name.starts_with(p));
        if let (Some(t), Some(s)) = (of, r.spans.first()) {
            spots[t].push((name[4..].to_owned(), i64::from(s.x0), i64::from(s.y)));
        }
    }
    if spots.iter().all(Vec::is_empty) {
        return None;
    }
    let mut pairs = Vec::new();
    for (n, x, y) in &spots[0] {
        let Some((_, x1, y1)) = spots[1].iter().find(|s| s.0 == *n) else {
            return Some(Err(format!(
                "the map marks a start spot for one team only: region tv0_{n} needs tv1_{n}"
            )));
        };
        for (t, x, y) in [(0, *x, *y), (1, *x1, *y1)] {
            if !room.stands(x, y) {
                return Some(Err(format!("start spot tv{t}_{n} is inside a wall")));
            }
        }
        pairs.push([room.spot(*x, *y), room.spot(*x1, *y1)]);
    }
    if pairs.len() < spots[1].len() {
        return Some(Err(
            "the map marks start spots for one team only (regions tv0_1 and tv1_1 are needed)"
                .into(),
        ));
    }
    Some(Ok(Starts {
        pairs: numbered(room, pairs),
        from: From::Regions,
        astray: 0,
    }))
}

fn of_settings(arena: &ArenaSettings, room: &Room) -> Option<Result<Starts, String>> {
    let mut spots = [Spot {
        x: 0,
        y: 0,
        radius: 0,
    }; 2];
    for (t, s) in spots.iter_mut().enumerate() {
        arena.spawns.get(t).filter(|a| a.is_set())?;
        let (x, y, radius) = sim::spawn::spawn_area(arena, t as u16)?;
        if !room.stands(x, y) {
            return Some(Err(format!("the start spot of freq {t} is inside walls")));
        }
        let radius = radius.clamp(0, WIDEST);
        *s = Spot { x, y, radius };
    }
    Some(Ok(Starts {
        pairs: numbered(room, vec![spots]),
        from: From::Settings,
        astray: 0,
    }))
}

/// Around where ships usually appear.
fn middle(arena: &ArenaSettings) -> (i64, i64) {
    match sim::spawn::spawn_area(arena, 0) {
        Some((x, y, _)) => (x.clamp(0, 1023), y.clamp(0, 1023)),
        None => (512, 512),
    }
}

/// The room the arena is: closed in by walls rather than the empty space
/// around it, and the biggest of those near the middle.
fn arena_room(room: &Room, (cx, cy): (i64, i64)) -> Option<Vec<(i64, i64)>> {
    let mut seen = vec![0u32; N * N];
    let mut mark = 0;
    let mut best: Option<(bool, Vec<(i64, i64)>)> = None;
    for y in (cy - 100).max(0)..=(cy + 100).min(1023) {
        for x in (cx - 100).max(0)..=(cx + 100).min(1023) {
            if seen[at(x, y)] != 0 || !room.fits(x, y) {
                continue;
            }
            mark += 1;
            let all = room.flood((x, y), N as i64, &mut seen, mark);
            let edge = |&(x, y): &(i64, i64)| x < 4 || y < 4 || x > 1019 || y > 1019;
            // (A cupboard isn't an arena.)
            let closed = all.len() >= 1500 && !all.iter().any(edge);
            let better = (best.as_ref()).is_none_or(|(c, b)| (closed, all.len()) > (*c, b.len()));
            if better {
                best = Some((closed, all));
            }
        }
    }
    let (closed, mut all) = best?;
    if !closed {
        // An open map: not a quarter of an hour's flight apart.
        all.retain(|&(x, y)| (x - cx).abs() <= 200 && (y - cy).abs() <= 200);
    }
    Some(all)
}

const PAIRS: [(&str, [(i64, i64); 2]); 4] = [
    ("upper left and lower right", [(0, 0), (2, 2)]),
    ("upper right and lower left", [(2, 0), (0, 2)]),
    ("left and right", [(0, 1), (2, 1)]),
    ("top and bottom", [(1, 0), (1, 2)]),
];

fn scan(room: &Room, middle: (i64, i64)) -> Option<Vec<Pair>> {
    let all = arena_room(room, middle)?;
    let (x0, x1) = (
        all.iter().map(|t| t.0).min()?,
        all.iter().map(|t| t.0).max()?,
    );
    let (y0, y1) = (
        all.iter().map(|t| t.1).min()?,
        all.iter().map(|t| t.1).max()?,
    );
    let (w, h) = (x1 - x0, y1 - y0);
    // How far from the corner or side itself still counts as there.
    let (near_x, near_y) = (w * 3 / 10, h * 3 / 10);
    let find = |(px, py): (i64, i64)| -> Option<Spot> {
        let (tx, ty) = (x0 + w * px / 2, y0 + h * py / 2);
        [10, 7, 5, 3].iter().find_map(|&space| {
            let spot = (all.iter().copied())
                .filter(|&(x, y)| (x - tx).abs() <= near_x && (y - ty).abs() <= near_y)
                .filter(|&(x, y)| room.stands(x, y) && room.clear(x, y, space))
                .min_by_key(|&(x, y)| ((x - tx).pow(2) + (y - ty).pow(2), y, x))?;
            Some(room.spot(spot.0, spot.1))
        })
    };
    let pairs: Vec<Pair> = (PAIRS.iter())
        .filter_map(|(name, [a, b])| {
            let spots = [find(*a)?, find(*b)?];
            // (In a flat or narrow arena top and bottom see each other.)
            let [a, b] = spots;
            let far = ((a.x - b.x).pow(2) + (a.y - b.y).pow(2)) as f64;
            (far.sqrt() >= 60f64.min(w.max(h) as f64 * 0.5).max(20.0))
                .then(|| room.pair((*name).to_owned(), spots))
        })
        .collect();
    (!pairs.is_empty()).then_some(pairs)
}

/// Places for `n` ships of a team at `spot`: spread out, not on each other.
pub fn places(spot: Spot, open: &[(i64, i64)], n: usize, rng: &mut VieRng) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    for apart in [5, 3, 2] {
        for _ in 0..200 {
            if out.len() >= n || open.is_empty() {
                break;
            }
            let t = open[rng.next() as usize % open.len()];
            let free = |o: &(i64, i64)| (o.0 - t.0).abs().max((o.1 - t.1).abs()) >= apart;
            if out.iter().all(free) {
                out.push(t);
            }
        }
    }
    out.resize(n, (spot.x, spot.y));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::cfg::Cfg;

    fn plain() -> ArenaSettings {
        ArenaSettings::from_cfg(&Cfg::parse("[Misc]\n"))
    }

    /// A walled box, with walls as `extra` says.
    fn boxed(x0: i64, y0: i64, x1: i64, y1: i64) -> TileMap {
        let mut m = TileMap::empty();
        for x in x0..=x1 {
            m.set(x, y0, 1);
            m.set(x, y1, 1);
        }
        for y in y0..=y1 {
            m.set(x0, y, 1);
            m.set(x1, y, 1);
        }
        m
    }

    #[test]
    fn a_walled_arena_has_all_four_pairs() {
        let m = boxed(400, 420, 640, 600);
        let s = find(&m, &plain(), 14, false).unwrap();
        assert_eq!(s.from, From::Scan);
        assert_eq!(s.pairs.len(), 4);
        let [a, b] = s.pairs[0].spots;
        assert_eq!((a.x, a.y), (411, 431), "ten tiles off the walls");
        assert_eq!((b.x, b.y), (629, 589));
        assert_eq!(s.astray, 0, "ships appear in the middle");
        let wide = ArenaSettings::from_cfg(&Cfg::parse("[Misc]\nWarpRadiusLimit=1024\n"));
        assert!(find(&m, &wide, 14, false).unwrap().astray > 5);
        for p in s.pairs.iter().flat_map(|p| p.spots) {
            assert!(p.radius >= 8, "{p:?}");
            assert!((400..640).contains(&p.x) && (420..600).contains(&p.y));
        }
    }

    #[test]
    fn a_blocked_corner_moves_the_spot_and_a_closed_room_isnt_one() {
        let mut m = boxed(400, 420, 640, 600);
        // The upper left corner is a closed room, the lower right is solid.
        for i in 0..=40 {
            m.set(400 + i, 460, 1);
            m.set(440, 420 + i, 1);
        }
        for x in 610..640 {
            for y in 570..600 {
                m.set(x, y, 1);
            }
        }
        let s = find(&m, &plain(), 14, false).unwrap();
        let room = Room::new(&m, 14);
        let mut seen = vec![0; N * N];
        let all = room.flood((520, 510), N as i64, &mut seen, 1);
        for p in s.pairs.iter().flat_map(|p| p.spots) {
            assert!(all.contains(&(p.x, p.y)), "{p:?} can't be reached");
        }
        let [a, b] = s.pairs[0].spots;
        assert!(a.x > 440 || a.y > 460, "{a:?}");
        assert!(b.x < 610 || b.y < 570, "{b:?}");
    }

    #[test]
    fn a_tight_place_has_a_small_radius_and_no_ship_in_a_wall() {
        let mut m = boxed(480, 480, 560, 560);
        // A hall six tiles wide along the left side.
        for y in 480..=540 {
            m.set(487, y, 1);
        }
        let room = Room::new(&m, 14);
        let s = room.spot(484, 500);
        assert!((1..=4).contains(&s.radius), "{s:?}");
        let mut rng = VieRng::new(7);
        for t in places(s, &room.around(s.x, s.y, s.radius), 4, &mut rng) {
            assert!(room.stands(t.0, t.1) && t.0 < 487, "{t:?}");
        }
        // Room for all: nobody stands on another.
        let wide = room.spot(520, 520);
        let p = places(wide, &room.around(wide.x, wide.y, wide.radius), 8, &mut rng);
        for (i, a) in p.iter().enumerate() {
            for b in &p[i + 1..] {
                assert!((a.0 - b.0).abs().max((a.1 - b.1).abs()) >= 2, "{p:?}");
            }
        }
    }

    #[test]
    fn an_open_map_keeps_teams_in_reach_and_a_full_one_has_none() {
        let s = find(&TileMap::empty(), &plain(), 14, false).unwrap();
        for p in s.pairs.iter().flat_map(|p| p.spots) {
            assert!((p.x - 512).abs() <= 200 && (p.y - 512).abs() <= 200);
        }
        let mut m = TileMap::empty();
        for x in 0..1024 {
            for y in 0..1024 {
                m.set(x, y, 1);
            }
        }
        assert!(find(&m, &plain(), 14, false).is_err());
    }

    #[test]
    fn the_settings_decide_if_the_mode_says_so() {
        let text = "[Spawn]\nTeam0-X=450\nTeam0-Y=500\nTeam0-Radius=5\n\
                    Team1-X=600\nTeam1-Y=500\nTeam1-Radius=5\n";
        let set = ArenaSettings::from_cfg(&Cfg::parse(text));
        let mut m = boxed(400, 420, 640, 600);
        assert_eq!(find(&m, &set, 14, false).unwrap().from, From::Scan);
        let s = find(&m, &set, 14, true).unwrap();
        assert_eq!(s.from, From::Settings);
        assert_eq!((s.pairs[0].spots[0].x, s.pairs[0].spots[1].x), (450, 600));
        assert!(find(&m, &plain(), 14, true)
            .unwrap_err()
            .contains("[Spawn]"));
        m.set(451, 500, 1);
        assert!(find(&m, &set, 14, true)
            .unwrap_err()
            .contains("inside walls"));
    }
}
