//! What a map's regions say about Killer Wasp (owner, 2026-12-29: his names
//! `freighter track`, `freq0 finish line`, `freq0_cb_01` ..., and the rest in
//! the same style). Capital letters, spaces, `_` and zeros in front of a
//! number make no difference.

use super::track::{self, Track};
use super::TILE;
use sim::elvl::Region;
use sim::map::TileMap;
use std::collections::{BTreeMap, VecDeque};

/// What a side of an upgrade station gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Upgrade {
    Laser,
    Mace,
    Sword,
    Speed,
    Shield,
}

impl Upgrade {
    pub const ALL: [Upgrade; 5] = [
        Upgrade::Laser,
        Upgrade::Mace,
        Upgrade::Sword,
        Upgrade::Speed,
        Upgrade::Shield,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Upgrade::Laser => "laser",
            Upgrade::Mace => "mace",
            Upgrade::Sword => "sword",
            Upgrade::Speed => "speed",
            Upgrade::Shield => "shield",
        }
    }

    pub fn from_name(name: &str) -> Option<Upgrade> {
        Upgrade::ALL.into_iter().find(|u| u.name() == name)
    }

    /// Makes a worker a warrior.
    pub fn is_weapon(self) -> bool {
        matches!(self, Upgrade::Laser | Upgrade::Mace | Upgrade::Sword)
    }
}

pub type Tiles = Vec<(i64, i64)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Station {
    pub number: u32,
    pub sides: [(Upgrade, Tiles); 2],
}

/// An area where cargo comes from, and how many pods the map maker wants
/// there (`cargo field 3 x9`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub number: u32,
    pub tiles: Tiles,
    pub pods: Option<u32>,
}

/// A queen's pod (owner, 2026-12-30): it hangs from its area's upper edge, 5
/// tiles wide and 6 high.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueenPod {
    /// The tile a ship is on in there.
    pub seat: (i64, i64),
}

/// Rows from a pod's upper edge to its seat.
pub const SEAT: i64 = 3;

/// Everything the mode needs from the map. Tiles by row, then column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub track: Track,
    pub finish: [Tiles; 2],
    /// Each team's cargo bays, by number.
    pub bays: [Vec<Tiles>; 2],
    pub bases: [Tiles; 2],
    /// The pods each queen comes out of, by number: the tile a ship is on in
    /// one, and its upper edge. May be none; as many for both teams.
    pub pods: [Vec<QueenPod>; 2],
    pub fields: Vec<Field>,
    pub stations: Vec<Station>,
    /// Where ships only crawl along (`molasses`).
    pub molasses: Tiles,
    /// Closed doors keep both teams in their hives.
    pub gated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    /// There when nothing is missing.
    pub layout: Option<Layout>,
    /// What must be mended before the map can be played.
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

/// Fewest and most cargo bays of a team.
pub const BAYS: std::ops::RangeInclusive<usize> = 4..=20;

/// A region name without its spelling: small letters, words and numbers
/// apart, numbers without zeros in front.
pub fn key(name: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut kind = 0; // 0: between words, 1: letters, 2: digits
    for c in name.chars() {
        let k = if c.is_ascii_digit() {
            2
        } else if c.is_alphanumeric() {
            1
        } else {
            0
        };
        if k != 0 {
            if k != kind {
                words.push(String::new());
            }
            if let Some(w) = words.last_mut() {
                w.extend(c.to_lowercase());
            }
        }
        kind = k;
    }
    for w in &mut words {
        if w.starts_with('0') {
            let short = w.trim_start_matches('0');
            *w = if short.is_empty() { "0" } else { short }.to_owned();
        }
    }
    words.join(" ")
}

fn tiles_of(r: &Region) -> Tiles {
    r.spans
        .iter()
        .flat_map(|s| (s.x0..=s.x1).map(move |x| (i64::from(x), i64::from(s.y))))
        .collect()
}

/// A station painted as one area, cut across its longer side: left and right,
/// or, when it is higher than wide, upper and lower. None for a single tile.
fn halves(tiles: &[(i64, i64)]) -> Option<[Tiles; 2]> {
    let ends = |of: fn(&(i64, i64)) -> i64| {
        let (a, b) = (tiles.iter().map(of).min()?, tiles.iter().map(of).max()?);
        Some((a, b - a + 1))
    };
    let ((x, w), (y, h)) = (ends(|t| t.0)?, ends(|t| t.1)?);
    if w.max(h) < 2 {
        return None;
    }
    let first = |t: &(i64, i64)| {
        if w >= h {
            (t.0 - x) * 2 + 1 < w
        } else {
            (t.1 - y) * 2 + 1 < h
        }
    };
    let (one, two) = tiles.iter().copied().partition(first);
    Some([one, two])
}

/// The tile nearest an area's middle (as Base Duel's warp-in tile); of the
/// free ones, if there are any.
pub fn middle_tile(map: &TileMap, tiles: &[(i64, i64)]) -> Option<(i64, i64)> {
    let n = tiles.len() as i64;
    let (sx, sy) = tiles.iter().fold((0, 0), |(a, b), &(x, y)| (a + x, b + y));
    let room =
        |&(x, y): &(i64, i64)| !(-1..=1).any(|dx| (-1..=1).any(|dy| map.is_solid(x + dx, y + dy)));
    let far = |&(x, y): &(i64, i64)| ((x * n - sx).pow(2) + (y * n - sy).pow(2), y, x);
    tiles
        .iter()
        .copied()
        .min_by_key(|t| (!room(t), map.is_solid(t.0, t.1), far(t)))
}

/// Scan `map`'s regions.
pub fn scan(map: &TileMap) -> Scan {
    let mut out = Scan::default();
    let mut named: BTreeMap<String, Tiles> = BTreeMap::new();
    for r in map.regions() {
        let tiles = tiles_of(r);
        if tiles.is_empty() {
            let k = key(&r.name);
            if ["freighter", "freq 0", "freq 1", "station", "cargo"]
                .iter()
                .any(|w| k.starts_with(w))
            {
                out.warnings
                    .push(format!("\"{}\" has no tiles and is left out.", r.name));
            }
            continue;
        }
        // Two regions of one name count as one.
        let all = named.entry(key(&r.name)).or_default();
        all.extend(tiles);
        all.sort_by_key(|&(x, y)| (y, x));
        all.dedup();
    }
    let mut need = |name: &str| -> Tiles {
        named.get(&key(name)).cloned().unwrap_or_else(|| {
            out.problems.push(format!("No region called \"{name}\"."));
            Vec::new()
        })
    };
    let painted = need("freighter track");
    let finish = [need("freq0 finish line"), need("freq1 finish line")];
    let bases = [need("freq0 base"), need("freq1 base")];

    let mut bays: [BTreeMap<u32, Tiles>; 2] = Default::default();
    let mut pods: [BTreeMap<u32, Tiles>; 2] = Default::default();
    let mut fields = Vec::new();
    let mut molasses = Tiles::new();
    let mut stations: BTreeMap<u32, Vec<(Upgrade, Tiles)>> = BTreeMap::new();
    for (k, tiles) in &named {
        let words: Vec<&str> = k.split(' ').collect();
        match words[..] {
            ["freq", f @ ("0" | "1"), "cb", n] => {
                if let Ok(n) = n.parse() {
                    bays[usize::from(f == "1")].insert(n, tiles.clone());
                }
            }
            ["freq", f @ ("0" | "1"), "queen", "pod", n] => {
                if let Ok(n) = n.parse() {
                    pods[usize::from(f == "1")].insert(n, tiles.clone());
                }
            }
            ["cargo", "field"] => fields.push(Field {
                number: 0,
                tiles: tiles.clone(),
                pods: None,
            }),
            ["cargo", "field", n, ref rest @ ..] => {
                let pods = match rest {
                    ["x", p] => p.parse().ok(),
                    _ => None,
                };
                if let Ok(number) = n.parse() {
                    fields.push(Field {
                        number,
                        tiles: tiles.clone(),
                        pods,
                    });
                }
            }
            // (Any number, and any spelling that starts right.)
            [w, ..] if w.starts_with("molas") => molasses.extend(tiles),
            // `station 1 laser & mace` is a whole station, `station 1 laser`
            // one half of it.
            ["station", n, ref names @ ..] => {
                let Ok(n) = n.parse::<u32>() else { continue };
                let mut ups = Vec::new();
                let mut odd = false;
                for what in names.iter().filter(|w| !matches!(**w, "and" | "or")) {
                    match Upgrade::from_name(what) {
                        Some(u) => ups.push(u),
                        None => {
                            odd = true;
                            out.warnings.push(format!(
                                "Station {n}: \"{what}\" is no upgrade (laser, mace, sword, speed, shield)."
                            ));
                        }
                    }
                }
                let sides = stations.entry(n).or_default();
                match ups[..] {
                    [u] => sides.push((u, tiles.clone())),
                    [a, b] => match halves(tiles) {
                        Some([one, two]) => sides.extend([(a, one), (b, two)]),
                        None => out.warnings.push(format!(
                            "Station {n} is only one tile: paint a rectangle of 8 x 4 or 4 x 8 tiles."
                        )),
                    },
                    // (A wrong name is said already.)
                    _ if odd => {}
                    _ => out.warnings.push(format!(
                        "Station {n} needs the names of two upgrades, like \"station {n} laser & mace\"."
                    )),
                }
                if sides.is_empty() {
                    stations.remove(&n);
                }
            }
            _ => {}
        }
    }
    fields.sort_by_key(|f| f.number);
    molasses.sort_by_key(|&(x, y)| (y, x));
    molasses.dedup();

    let counts = [bays[0].len(), bays[1].len()];
    if counts[0] != counts[1] {
        out.problems.push(format!(
            "Freq 0 has {} cargo bays, freq 1 has {}. Both need the same number.",
            counts[0], counts[1]
        ));
    } else if !BAYS.contains(&counts[0]) {
        out.problems.push(format!(
            "4 to 20 cargo bays per team are needed (freq0_cb_01, freq1_cb_01 ...); there are {}.",
            counts[0]
        ));
    }
    let pods = pods.map(|p| -> Vec<QueenPod> {
        p.values()
            .map(|t| {
                let edge = |of: fn(&(i64, i64)) -> i64| {
                    let all = || t.iter().map(of);
                    (all().min().unwrap_or(0), all().max().unwrap_or(0))
                };
                let ((x0, x1), (y0, _)) = (edge(|t| t.0), edge(|t| t.1));
                QueenPod {
                    seat: ((x0 + x1) / 2, y0 + SEAT),
                }
            })
            .collect()
    });
    if pods[0].len() != pods[1].len() {
        out.problems.push(format!(
            "Freq 0 has {} queen pods, freq 1 has {}. Both need the same number (or none).",
            pods[0].len(),
            pods[1].len()
        ));
    }
    for (f, p) in pods.iter().enumerate() {
        for (i, p) in p.iter().enumerate() {
            let (x, y) = p.seat;
            if (y - 1..=y + 5).any(|y| (x - 1..=x + 1).any(|x| map.is_solid(x, y))) {
                out.problems.push(format!(
                    "A wall stands in or under the freq {f} queen pod {}: it needs 5 x 6 free tiles and room below.",
                    i + 1
                ));
            }
        }
    }
    if fields.is_empty() {
        out.problems
            .push("No region called \"cargo field 1\".".to_owned());
    }
    let mut whole = Vec::new();
    for (number, mut sides) in stations {
        // Left (or, one above the other, upper) side first.
        sides.sort_by_key(|(u, t)| {
            let (x, y) = super::station::centre(t);
            (x, y, *u)
        });
        match <[(Upgrade, Tiles); 2]>::try_from(sides) {
            Ok(sides) => whole.push(Station { number, sides }),
            Err(s) if s.len() == 1 => out.problems.push(format!(
                "Station {number} has only one side ({}).",
                s[0].0.name()
            )),
            Err(s) => out.problems.push(format!(
                "Station {number} has {} sides; it needs two.",
                s.len()
            )),
        }
    }
    if whole.is_empty() && out.problems.is_empty() {
        out.warnings
            .push("There are no upgrade stations, so there will be no warriors.".to_owned());
    }
    let mut found = None;
    if !painted.is_empty() && finish.iter().all(|f| !f.is_empty()) {
        match track::find(&painted, &finish[0], &finish[1]) {
            Ok(t) if t.length < 20 * TILE => out
                .problems
                .push("The freighter track is too short: 20 tiles at least.".to_owned()),
            Ok(t) => {
                // Tiles next to the way only make it wider.
                let beside = painted
                    .iter()
                    .filter(|p| {
                        !t.tiles
                            .iter()
                            .any(|w| (w.0 - p.0).abs().max((w.1 - p.1).abs()) <= 2)
                    })
                    .count();
                if beside > 0 {
                    out.warnings.push(format!(
                        "{beside} tiles of the freighter track lie beside the way and aren't used."
                    ));
                }
                if t.tiles.iter().any(|&(x, y)| map.is_solid(x, y)) {
                    out.warnings
                        .push("The freighter track leads through a wall.".to_owned());
                }
                found = Some(t);
            }
            Err(e) => out.problems.push(e),
        }
    }
    for (what, tiles) in [("freq0 base", &bases[0]), ("freq1 base", &bases[1])] {
        if let Some((x, y)) = middle_tile(map, tiles) {
            if map.is_solid(x, y) {
                out.problems
                    .push(format!("\"{what}\" lies entirely inside walls."));
            }
        }
    }
    let Some(track) = found.filter(|_| out.problems.is_empty()) else {
        return out;
    };
    let [b0, b1] = bays;
    let mut open = map.clone();
    open.doors_closed = 0;
    let mut layout = Layout {
        track,
        finish,
        bays: [b0.into_values().collect(), b1.into_values().collect()],
        bases,
        pods,
        fields,
        stations: whole,
        molasses,
        gated: false,
    };
    ways(&open, &layout, &mut out.warnings);
    layout.gated = gated(map, &layout);
    if let Some((x, y)) = walled(&open, &layout.track) {
        out.warnings.push(format!(
            "At {x},{y} the freighter's docks go through a wall: leave more room round the track."
        ));
    }
    for s in &layout.stations {
        out.warnings.extend(station_fits(&open, s));
    }
    if !layout.gated && open.tile_count_of(162..=169) > 0 {
        out.warnings.push(
            "The doors don't close both hives, so ships are held still before a round.".to_owned(),
        );
    }
    out.layout = Some(layout);
    out
}

/// Whether nobody gets out of a hive to the track while the doors are closed.
fn gated(map: &TileMap, l: &Layout) -> bool {
    let mut shut = map.clone();
    shut.doors_closed = 0xFF;
    l.bases.iter().all(|b| {
        middle_tile(&shut, b).is_some_and(|m| {
            let far = steps(&shut, m, 0);
            l.track.tiles.iter().all(|&t| far[place(t)] == u32::MAX)
        })
    })
}

/// What is wrong with a station's size or place: its picture has one size (8
/// tiles from side to side, 4 across), and only its middle lets workers in.
fn station_fits(map: &TileMap, s: &Station) -> Option<String> {
    let all = || s.sides.iter().flat_map(|(_, t)| t);
    let size = |of: fn(&(i64, i64)) -> i64| {
        let (a, b) = (all().map(of).min()?, all().map(of).max()?);
        Some(b - a + 1)
    };
    let (w, h) = (size(|t| t.0)?, size(|t| t.1)?);
    let (long, wide) = if s.across() == 10 { (w, h) } else { (h, w) };
    if !(6..=11).contains(&long) || !(2..=6).contains(&wide) {
        return Some(format!(
            "Station {} is {w} x {h} tiles, but stations are drawn 8 x 4 (or 4 x 8) tiles large: \
             paint it as one rectangle of that size.",
            s.number
        ));
    }
    let (x, y) = super::station::station_centre(s);
    let (a, b) = if s.across() == 10 { (4, 2) } else { (2, 4) };
    let (x, y) = (x - TILE / 2, y - TILE / 2);
    let covered =
        |v: i64, r: i64| (v - r * TILE + TILE / 2) / TILE..=(v + r * TILE + TILE / 2) / TILE;
    let wall = covered(x, a - 1).any(|tx| covered(y, b - 1).any(|ty| map.is_solid(tx, ty)));
    wall.then(|| format!("A wall stands in station {}.", s.number))
}

/// Where a wall stands in the way of a dock, if anywhere.
fn walled(map: &TileMap, t: &Track) -> Option<(i64, i64)> {
    use super::freighter::{Freighter, HALF_LONG};
    let mut f = Freighter::new(t);
    f.along = HALF_LONG;
    while f.along <= t.length - HALF_LONG {
        for team in 0..2 {
            let h = f.dock_place(t, team);
            let at = super::tile_of((h.x, h.y));
            if map.is_solid(at.0, at.1) {
                return Some(at);
            }
        }
        f.along += TILE;
    }
    None
}

/// Is it fair, and can everything be reached? Counted in steps of a tile, with
/// a tile of room on every side, from each team's base.
fn ways(map: &TileMap, l: &Layout, warnings: &mut Vec<String>) {
    let far: Vec<Vec<u32>> = l
        .bases
        .iter()
        .map(|b| middle_tile(map, b).map_or_else(Vec::new, |m| flood(map, m)))
        .collect();
    let to = |team: usize, tiles: &Tiles| -> Option<u32> {
        tiles
            .iter()
            .filter_map(|&t| far[team].get(place(t)).copied())
            .min()
            .filter(|&d| d != u32::MAX)
    };
    let mut own = [Vec::new(), Vec::new()];
    for f in &l.fields {
        match (to(0, &f.tiles), to(1, &f.tiles)) {
            (Some(a), Some(b)) => {
                own[0].push(a);
                own[1].push(b);
            }
            _ => warnings.push(format!("Cargo field {} can't be reached.", f.number)),
        }
    }
    for s in &l.stations {
        for (u, tiles) in &s.sides {
            if to(0, tiles).is_none() || to(1, tiles).is_none() {
                warnings.push(format!(
                    "Station {}'s {} side can't be reached.",
                    s.number,
                    u.name()
                ));
            }
        }
    }
    // The nearer half of the fields is what a team really uses.
    let sum = |v: &mut Vec<u32>| -> u32 {
        v.sort_unstable();
        v.iter().take(v.len().div_ceil(2)).sum()
    };
    let [a, b] = &mut own;
    let (a, b) = (sum(a), sum(b));
    let (near, wide) = (a.min(b), a.max(b));
    if near > 0 && wide * 10 > near * 11 {
        warnings.push(format!(
            "Freq {}'s way to the cargo is {}% longer than freq {}'s.",
            u8::from(b > a),
            (wide - near) * 100 / near,
            u8::from(b <= a),
        ));
    }
}

/// Where a tile is in a [`flood`]'s answer.
fn place((x, y): (i64, i64)) -> usize {
    (y * 1024 + x) as usize
}

/// Steps to every tile from `from`; `u32::MAX` where no way leads.
fn flood(map: &TileMap, from: (i64, i64)) -> Vec<u32> {
    steps(map, from, 1)
}

/// The same with `room` tiles of room.
fn steps(map: &TileMap, from: (i64, i64), room: i64) -> Vec<u32> {
    let mut far = vec![u32::MAX; 1024 * 1024];
    far[place(from)] = 0;
    let mut open = VecDeque::from([from]);
    while let Some(t) = open.pop_front() {
        let d = far[place(t)];
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let n = (t.0 + dx, t.1 + dy);
            if (0..1024).contains(&n.0)
                && (0..1024).contains(&n.1)
                && far[place(n)] == u32::MAX
                && !(-room..=room)
                    .any(|dx| (-room..=room).any(|dy| map.is_solid(n.0 + dx, n.1 + dy)))
            {
                far[place(n)] = d + 1;
                open.push_back(n);
            }
        }
    }
    far
}

/// How many pods each field gets of `total`: what its name says, and the
/// others the same each; what is left over goes to them in turn, two by two
/// (1 and 2 first, then 3 and 4), so that no team gains.
pub fn shares(fields: &[Field], total: u32) -> Vec<u32> {
    let fixed: u32 = fields.iter().filter_map(|f| f.pods).sum();
    let open = fields.iter().filter(|f| f.pods.is_none()).count() as u32;
    let rest = total.saturating_sub(fixed);
    let mut extra = rest.checked_rem(open).unwrap_or(0) / 2 * 2;
    fields
        .iter()
        .map(|f| {
            f.pods.unwrap_or_else(|| {
                let one = u32::from(extra > 0);
                extra -= one;
                rest / open + one
            })
        })
        .collect()
}

/// `n` spots in an area, as far from each other, its edge and walls as they can
/// be; the same ones every time. Fewer if the area is too small.
pub fn spread(map: &TileMap, area: &[(i64, i64)], n: u32) -> Tiles {
    let free = |r: i64| -> Tiles {
        area.iter()
            .copied()
            .filter(|&(x, y)| !(-r..=r).any(|dx| (-r..=r).any(|dy| map.is_solid(x + dx, y + dy))))
            .collect()
    };
    let mut spots = free(1);
    if spots.len() < n as usize {
        spots = free(0);
    }
    if spots.is_empty() || n == 0 {
        return Vec::new();
    }
    if spots.len() <= n as usize {
        return spots;
    }
    let sq = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2);
    let inside: std::collections::BTreeSet<_> = area.iter().copied().collect();
    // Tiles to the area's edge.
    let edge = |(x, y): (i64, i64)| -> i64 {
        (1..=8)
            .find(|&r| {
                (-r..=r).any(|d| {
                    [
                        (x + d, y - r),
                        (x + d, y + r),
                        (x - r, y + d),
                        (x + r, y + d),
                    ]
                    .iter()
                    .any(|t| !inside.contains(t))
                })
            })
            .unwrap_or(8)
    };
    let edges: Vec<i64> = spots.iter().map(|&t| (2 * edge(t)).pow(2)).collect();
    let first = (0..spots.len())
        .max_by_key(|&i| (edges[i], std::cmp::Reverse(i)))
        .unwrap_or(0);
    let mut out = vec![spots[first]];
    while out.len() < n as usize {
        let next = (0..spots.len()).max_by_key(|&i| {
            let near = out.iter().map(|&o| sq(o, spots[i])).min().unwrap_or(0);
            (near.min(edges[i]), near, std::cmp::Reverse(i))
        });
        match next {
            Some(i) if !out.contains(&spots[i]) => out.push(spots[i]),
            _ => {
                // Everything near is taken: any free spot.
                match spots.iter().find(|s| !out.contains(s)) {
                    Some(&s) => out.push(s),
                    None => break,
                }
            }
        }
    }
    // Settle: each to the middle of the spots nearest to it.
    for _ in 0..12 {
        let mut near: Vec<Tiles> = vec![Vec::new(); out.len()];
        for &s in &spots {
            let i = (0..out.len()).min_by_key(|&i| sq(out[i], s)).unwrap_or(0);
            near[i].push(s);
        }
        let settled: Tiles = near
            .iter()
            .zip(&out)
            .map(|(c, &old)| {
                let k = c.len() as i64;
                let (sx, sy) = c.iter().fold((0, 0), |(a, b), &(x, y)| (a + x, b + y));
                c.iter()
                    .copied()
                    .min_by_key(|&(x, y)| (x * k - sx).pow(2) + (y * k - sy).pow(2))
                    .unwrap_or(old)
            })
            .collect();
        if settled == out {
            break;
        }
        out = settled;
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small playable map without walls: bases left and right, the track
    /// along row 50 from x 20 to 100.
    pub(crate) fn regions() -> Vec<Region> {
        let mut r = vec![
            Region::rect("freighter track", 20, 50, 100, 50),
            Region::rect("freq0 finish line", 19, 45, 19, 55),
            Region::rect("Freq1_Finish_Line", 101, 45, 101, 55),
            Region::rect("freq0 base", 10, 10, 30, 30),
            Region::rect("freq1 base", 90, 10, 110, 30),
            Region::rect("cargo field 1", 20, 60, 29, 69),
            Region::rect("cargo field 2", 91, 60, 100, 69),
            Region::rect("Molassas 2", 40, 70, 44, 74),
            Region::rect("station 1 laser", 58, 20, 60, 24),
            Region::rect("station 1 mace", 61, 20, 63, 24),
            Region::rect("station 2 speed", 58, 80, 60, 84),
            Region::rect("station 2 shield", 61, 80, 63, 84),
            Region::rect("station 3 sword", 58, 34, 60, 38),
            Region::rect("station 3 speed", 61, 34, 63, 38),
        ];
        for n in 0..12u16 {
            let (x, y) = (12 + n % 4 * 4, 12 + n / 4 * 4);
            r.push(Region::rect(
                &format!("freq0_cb_{:02}", n + 1),
                x,
                y,
                x + 1,
                y + 1,
            ));
            r.push(Region::rect(
                &format!("freq1 cb {}", n + 1),
                119 - x,
                y,
                120 - x,
                y + 1,
            ));
        }
        r
    }

    pub(crate) fn map_of(regions: Vec<Region>) -> TileMap {
        let mut m = TileMap::empty();
        m.elvl = std::sync::Arc::new(sim::elvl::Elvl {
            regions,
            ..Default::default()
        });
        m
    }

    fn without(name: &str) -> Vec<Region> {
        regions().into_iter().filter(|r| r.name != name).collect()
    }

    #[test]
    fn spelling_makes_no_difference() {
        assert_eq!(key("Freq0 CB 01"), "freq 0 cb 1");
        assert_eq!(key("freq0_cb_1"), key("Freq0 CB 01"));
        assert_ne!(key("freq0_cb_1"), key("freq0_cb_10"));
        assert_eq!(key("  station__2  Laser "), "station 2 laser");
        assert_eq!(key(""), "");
    }

    #[test]
    fn a_whole_map_is_found() {
        let s = scan(&map_of(regions()));
        assert_eq!((s.problems, s.warnings), (vec![], vec![]));
        let l = s.layout.unwrap();
        assert_eq!(l.track.length, 80 * TILE);
        assert_eq!([l.bays[0].len(), l.bays[1].len()], [12, 12]);
        assert_eq!(l.bays[0][9][0], (16, 20)); // number 10 comes tenth
        assert_eq!(l.fields.len(), 2);
        assert_eq!((l.molasses.len(), l.molasses[0]), (25, (40, 70)));
        assert_eq!(l.stations.len(), 3);
        assert!(!l.gated);
        assert_eq!(l.stations[0].sides[0].0, Upgrade::Laser);
    }

    #[test]
    fn narrow_ways_out_dont_count_as_closed() {
        // Walls round freq 0's base with a way out two tiles wide.
        let mut m = map_of(regions());
        for i in 9..=31 {
            for (x, y) in [(i, 9), (i, 31), (9, i), (31, i)] {
                m.set(x, y, 1);
            }
        }
        for i in 89..=111 {
            for (x, y) in [(i, 9), (i, 31), (89, i - 80), (111, i - 80)] {
                m.set(x, y, 1);
            }
        }
        assert!(scan(&m).layout.unwrap().gated);
        m.set(20, 31, 0);
        m.set(21, 31, 0);
        assert!(!scan(&m).layout.unwrap().gated);
    }

    #[test]
    fn stations_that_dont_fit_their_picture_are_noticed() {
        let with = |a: Region, b: Region| {
            let mut r = without("station 1 laser");
            r.retain(|r| r.name != "station 1 mace");
            r.extend([a, b]);
            map_of(r)
        };
        let part =
            |n: &str, x0, y0, x1, y1| Region::rect(&format!("station 1 {n}"), x0, y0, x1, y1);
        // One above the other is fine, twenty tiles wide isn't.
        let m = with(part("laser", 60, 20, 62, 23), part("mace", 60, 24, 62, 27));
        assert_eq!(scan(&m).warnings, Vec::<String>::new());
        let m = with(part("laser", 50, 20, 59, 24), part("mace", 60, 20, 69, 24));
        let w = scan(&m).warnings;
        assert!(w.len() == 1 && w[0].contains("20 x 5 tiles"), "{w:?}");
        // A wall in it.
        let mut m = map_of(regions());
        m.set(59, 22, 1);
        assert_eq!(scan(&m).warnings, ["A wall stands in station 1."]);
    }

    #[test]
    fn one_rectangle_makes_a_whole_station() {
        let with = |name: &str, x1, y1| {
            let mut r = without("station 1 laser");
            r.retain(|r| r.name != "station 1 mace");
            r.push(Region::rect(name, 57, 20, x1, y1));
            scan(&map_of(r))
        };
        // Lying: the first name is on the left, however it is spelled.
        for name in [
            "station 1 laser & mace",
            "Station_01 Laser and Mace",
            "station 1 laser/mace",
        ] {
            let s = with(name, 64, 23);
            assert_eq!(s.warnings, Vec::<String>::new());
            let l = s.layout.unwrap();
            let [(a, left), (b, right)] = &l.stations[0].sides;
            assert_eq!((*a, *b), (Upgrade::Laser, Upgrade::Mace));
            assert_eq!((left.len(), right.len()), (16, 16));
            assert!(left.iter().all(|t| t.0 < 61) && right.iter().all(|t| t.0 >= 61));
            assert_eq!(l.stations[0].across(), 10);
            let middle = super::super::station::station_centre(&l.stations[0]);
            assert_eq!(middle, (61 * TILE, 22 * TILE));
        }
        // Standing: the first name is above.
        let l = with("station 1 mace & laser", 60, 27).layout.unwrap();
        let [(a, up), (b, down)] = &l.stations[0].sides;
        assert_eq!((*a, *b), (Upgrade::Mace, Upgrade::Laser));
        assert!(up.iter().all(|t| t.1 < 24) && down.iter().all(|t| t.1 >= 24));
        assert_ne!(l.stations[0].across(), 10);
        // What can't be right is said.
        for (name, x1, y1, says) in [
            ("station 1 laser & mace", 76, 23, "20 x 4 tiles"),
            ("station 1 laser & mace", 57, 20, "only one tile"),
            ("station 1", 64, 23, "two upgrades"),
            ("station 1 laser & mice", 64, 23, "\"mice\" is no upgrade"),
        ] {
            let s = with(name, x1, y1);
            let all = [s.warnings, s.problems].concat();
            assert!(all.iter().any(|w| w.contains(says)), "{name}: {all:?}");
        }
    }

    #[test]
    fn a_dock_that_goes_through_a_wall_is_noticed() {
        let mut m = map_of(regions());
        m.set(60, 50, 1);
        assert!(scan(&m)
            .warnings
            .iter()
            .any(|w| w.contains("wall") && w.contains("track")));
    }

    #[test]
    fn what_is_missing_is_said_plainly() {
        let says = |r: Vec<Region>, text: &str| {
            let s = scan(&map_of(r));
            assert!(s.layout.is_none());
            assert!(s.problems.iter().any(|p| p == text), "{:?}", s.problems);
        };
        says(
            without("Freq1_Finish_Line"),
            "No region called \"freq1 finish line\".",
        );
        says(
            without("freq1 cb 7"),
            "Freq 0 has 12 cargo bays, freq 1 has 11. Both need the same number.",
        );
        says(
            without("station 1 mace"),
            "Station 1 has only one side (laser).",
        );
        let few = regions()
            .into_iter()
            .filter(|r| !r.name.contains("cb") || r.name.ends_with("02") || r.name.ends_with(" 2"))
            .collect();
        says(
            few,
            "4 to 20 cargo bays per team are needed (freq0_cb_01, freq1_cb_01 ...); there are 1.",
        );
        // An empty map says everything and doesn't fall over.
        assert!(scan(&TileMap::empty()).problems.len() >= 6);
    }

    #[test]
    fn a_side_branch_and_strange_names() {
        let mut r = regions();
        r.push(Region::rect("freighter track", 60, 51, 60, 57));
        r.push(Region::rect("something else", 1, 1, 2, 2));
        r.push(Region::rect("station 9 banana", 1, 1, 2, 2));
        let s = scan(&map_of(r));
        assert!(s.layout.is_some());
        assert_eq!(
            s.warnings,
            vec![
                "Station 9: \"banana\" is no upgrade (laser, mace, sword, speed, shield).",
                "5 tiles of the freighter track lie beside the way and aren't used."
            ]
        );
    }

    #[test]
    fn an_unfair_map_is_noticed() {
        let mut r = without("cargo field 2");
        r.push(Region::rect("cargo field 2", 70, 60, 79, 69));
        let s = scan(&map_of(r));
        assert!(
            s.warnings.iter().any(|w| w.contains("% longer than freq")),
            "{:?}",
            s.warnings
        );
    }

    #[test]
    fn walled_off_things_are_noticed() {
        let mut m = map_of(regions());
        for x in 17..33 {
            for y in [57, 72] {
                m.set(x, y, 1);
            }
        }
        for y in 57..73 {
            for x in [17, 32] {
                m.set(x, y, 1);
            }
        }
        let w = scan(&m).warnings;
        assert!(
            w.contains(&"Cargo field 1 can't be reached.".to_owned()),
            "{w:?}"
        );
    }

    fn field(number: u32, pods: Option<u32>) -> Field {
        Field {
            number,
            tiles: vec![],
            pods,
        }
    }

    #[test]
    fn every_field_gets_the_same() {
        let f: Vec<Field> = (1..=8).map(|n| field(n, None)).collect();
        assert_eq!(shares(&f, 48), vec![6; 8]);
        // Left over ones go two by two; an odd one is left out.
        assert_eq!(shares(&f, 51), vec![7, 7, 6, 6, 6, 6, 6, 6]);
        let mut g = f.clone();
        g[2].pods = Some(9);
        assert_eq!(shares(&g, 51), vec![6, 6, 9, 6, 6, 6, 6, 6]);
        assert_eq!(shares(&[field(1, Some(5))], 48), vec![5]);
        assert_eq!(shares(&[], 48), Vec::<u32>::new());
        let mut r = without("cargo field 2");
        r.push(Region::rect("cargo field 2 x9", 91, 60, 100, 69));
        let l = scan(&map_of(r)).layout.unwrap();
        assert_eq!(shares(&l.fields, 48), vec![39, 9]);
    }

    #[test]
    fn pods_lie_apart_and_never_in_a_wall() {
        let mut m = TileMap::empty();
        let area: Tiles = (0..7)
            .flat_map(|y| (0..11).map(move |x| (100 + x, 200 + y)))
            .collect();
        let near = |p: &Tiles| {
            let mut n = i64::MAX;
            for (i, a) in p.iter().enumerate() {
                for b in &p[..i] {
                    n = n.min((a.0 - b.0).pow(2) + (a.1 - b.1).pow(2));
                }
            }
            n
        };
        let p = spread(&m, &area, 6);
        assert_eq!(p.len(), 6);
        assert!(near(&p) >= 9, "{p:?}");
        assert_eq!(p, spread(&m, &area, 6));
        for y in 200..207 {
            m.set(105, y, 1);
        }
        let p = spread(&m, &area, 6);
        assert_eq!(p.len(), 6);
        assert!(p.iter().all(|&(x, _)| !(104..=106).contains(&x)), "{p:?}");
        assert!(near(&p) >= 4, "{p:?}");
        // Too small an area: as many as fit, each on its own tile.
        assert_eq!(spread(&TileMap::empty(), &area[..3], 6).len(), 3);
        assert_eq!(spread(&TileMap::empty(), &area[..11], 11).len(), 11);
        assert!(spread(&TileMap::empty(), &[], 6).is_empty());
    }

    /// The game's own map.
    fn first_map() -> TileMap {
        TileMap::from_lvl(include_bytes!("../../../../assets/maps/killer-wasp.lvl")).unwrap()
    }

    #[test]
    fn the_first_map_is_complete_and_fair() {
        let m = first_map();
        assert!(m.elvl.problems.is_empty(), "{:?}", m.elvl.problems);
        let s = scan(&m);
        assert_eq!((s.problems, s.warnings), (vec![], vec![]));
        let l = s.layout.unwrap();
        assert_eq!([l.bays[0].len(), l.bays[1].len()], [12, 12]);
        assert_eq!((l.fields.len(), l.stations.len()), (8, 5));
        assert!(l.gated);
        for u in Upgrade::ALL {
            assert!(
                l.stations.iter().flat_map(|s| &s.sides).any(|s| s.0 == u),
                "{u:?}"
            );
        }
        assert_eq!(shares(&l.fields, 48), vec![6; 8]);
        // Mirrored: what is a wall on the left is one on the right.
        for y in 467..557 {
            for x in 0..80 {
                assert_eq!(m.is_solid(432 + x, y), m.is_solid(591 - x, y), "{x} {y}");
            }
        }
    }

    #[test]
    fn every_ship_gets_everywhere_on_the_first_map() {
        // The biggest ship (18 pixels) needs two tiles beside its middle in
        // the worst case; a worker (12) gets into every bay.
        let mut m = first_map();
        m.doors_closed = 0;
        let l = scan(&m).layout.unwrap();
        for f in 0..2 {
            let from = middle_tile(&m, &l.bases[f]).unwrap();
            let far = flood(&m, from);
            let there = |t: &(i64, i64)| far[place(*t)] != u32::MAX;
            assert!(l.fields.iter().all(|f| f.tiles.iter().any(there)));
            assert!(l
                .stations
                .iter()
                .all(|s| s.sides.iter().all(|(_, t)| t.iter().any(there))));
            // The place below each bay's opening, and nothing in the bay.
            for bay in &l.bays[f] {
                let (x, y) = *bay.last().unwrap();
                assert!(there(&(x, y + 2)) || there(&(x - 1, y + 2)), "{bay:?}");
                assert!(bay.iter().all(|&(x, y)| !m.is_solid(x, y)));
            }
        }
        // Behind closed doors nobody gets out.
        m.doors_closed = 0xFF;
        let far = flood(&m, middle_tile(&m, &l.bases[0]).unwrap());
        assert!(l.fields[0].tiles.iter().all(|t| far[place(*t)] == u32::MAX));
    }
}
