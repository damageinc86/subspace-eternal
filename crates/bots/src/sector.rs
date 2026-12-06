//! Named parts of a map that bots plan around. For now: the Trench Wars
//! flag room, found the way zero's `TrenchWars::BuildFlagroom` finds it
//! (plushmonkey's zero, MIT).

use sim::map::TileMap;

/// The flag room: where the base's flags are, the tile just below its
/// entrance, and every tile counted as inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagRoom {
    pub flag: (i64, i64),
    pub entrance: (i64, i64),
    pub tiles: Vec<(i64, i64)>,
}

impl FlagRoom {
    /// Whether tile `(x, y)` is inside the flag room.
    pub fn contains(&self, x: i64, y: i64) -> bool {
        self.tiles.binary_search(&(x, y)).is_ok()
    }
}

const MAX_FLOOD_DISTANCE: i32 = 100;
const MAX_DOOR_TRAVERSE: i32 = 2;
const CORRIDOR_INCLUSION: i32 = 6;

fn is_door(map: &TileMap, x: i64, y: i64) -> bool {
    (162..=169).contains(&map.get(x, y))
}

/// Solid with every door open (zero's `IsSolidEmptyDoors`).
fn solid_open(map: &TileMap, x: i64, y: i64) -> bool {
    !is_door(map, x, y) && map.is_solid(x, y)
}

/// Whether a ship of zero's 0.85-tile radius can be on tile `(x, y)` with
/// the doors open (zero's `CanOverlapTile`: the tile is open and some 2x2
/// square holding it is open).
fn occupiable(map: &TileMap, x: i64, y: i64) -> bool {
    if solid_open(map, x, y) {
        return false;
    }
    [(-1, -1), (1, -1), (-1, 1), (1, 1)]
        .iter()
        .any(|&(dx, dy)| {
            !solid_open(map, x + dx, y)
                && !solid_open(map, x, y + dy)
                && !solid_open(map, x + dx, y + dy)
        })
}

fn door_corridor_size(map: &TileMap, x: i64, y: i64, h: i64, v: i64) -> i32 {
    let side = |sign: i64| {
        (1..=5)
            .take_while(|&i| is_door(map, x + sign * i * h, y + sign * i * v))
            .count() as i32
    };
    side(-1) + side(1) + 1
}

fn empty_corridor_size(map: &TileMap, x: i64, y: i64, h: i64, v: i64) -> i32 {
    let side = |sign: i64| {
        let mut n = 0;
        for i in 1..=3 {
            let (tx, ty) = (x + sign * i * h, y + sign * i * v);
            if solid_open(map, tx, ty) {
                break;
            }
            if !is_door(map, tx, ty) {
                n += 1;
            }
        }
        n
    };
    1 + side(-1) + side(1)
}

#[derive(PartialEq)]
enum Corridor {
    None,
    Vertical,
    Horizontal,
}

fn corridor_type(map: &TileMap, x: i64, y: i64, center: bool) -> Corridor {
    if is_door(map, x, y) {
        let hs = door_corridor_size(map, x, y, 1, 0);
        let vs = door_corridor_size(map, x, y, 0, 1);
        if hs == 3 || hs == 5 {
            return Corridor::Horizontal;
        }
        if vs == 3 || vs == 5 {
            return Corridor::Vertical;
        }
        if hs == 1 && vs == 1 {
            return Corridor::Horizontal;
        }
        return Corridor::None;
    }
    let size_check = 2 + center as i32;
    if empty_corridor_size(map, x, y, 1, 0) <= size_check {
        return Corridor::Horizontal;
    }
    if empty_corridor_size(map, x, y, 0, 1) <= size_check {
        return Corridor::Vertical;
    }
    Corridor::None
}

/// Find the flag room: the map must have 1 or 3 flag tiles (170). A
/// breadth-first flood from the flags' average, at most 100 tiles deep and
/// two doors through, capped at side corridors and curved at the roof.
pub fn flag_room(map: &TileMap) -> Option<FlagRoom> {
    let edge = map.edge();
    let mut flags = Vec::new();
    for y in 0..edge {
        for x in 0..edge {
            if map.get(x, y) == 170 {
                flags.push((x, y));
            }
        }
    }
    if flags.len() != 1 && flags.len() != 3 {
        return None;
    }
    let n = flags.len() as i64;
    let fx = flags.iter().map(|f| f.0).sum::<i64>() / n;
    let fy = flags.iter().map(|f| f.1).sum::<i64>() / n;

    // Whether any door is near enough to bound the room (zero's map has
    // doors in the roof; within the flood's reach of 100 tiles).
    let doored = (fy - MAX_FLOOD_DISTANCE as i64..=fy + MAX_FLOOD_DISTANCE as i64).any(|y| {
        (fx - MAX_FLOOD_DISTANCE as i64..=fx + MAX_FLOOD_DISTANCE as i64)
            .any(|x| is_door(map, x, y) && (y - fy).abs() < 20 && (x - fx).abs() < 40)
    });
    let mut seen = vec![false; (edge * edge) as usize];
    let mut tiles = Vec::new();
    let mut visit = |x: i64, y: i64, seen: &mut Vec<bool>| {
        if (0..edge).contains(&x) && (0..edge).contains(&y) && !seen[(y * edge + x) as usize] {
            seen[(y * edge + x) as usize] = true;
            tiles.push((x, y));
        }
    };
    let visited = |x: i64, y: i64, seen: &Vec<bool>| {
        !(0..edge).contains(&x) || !(0..edge).contains(&y) || seen[(y * edge + x) as usize]
    };
    // (x, y, depth, doors passed, corridors passed)
    let mut queue = std::collections::VecDeque::new();
    queue.push_back((fx, fy, 0i32, 0i32, 0i32));
    visit(fx, fy, &mut seen);
    // Unreachable nooks beside the flags count as inside (zero: so ships
    // hiding there still count as in the flag room).
    for (x, y) in [
        (fx - 5, fy),
        (fx - 5, fy + 1),
        (fx + 5, fy),
        (fx + 5, fy + 1),
    ] {
        visit(x, y, &mut seen);
    }
    while let Some((x, y, mut depth, mut doors, mut corridors)) = queue.pop_front() {
        if corridors >= 4 || depth >= MAX_FLOOD_DISTANCE || solid_open(map, x, y) {
            continue;
        }
        if is_door(map, x, y) {
            doors += 1;
        }
        // The roof curve. zero curves the roof once the flood has passed a
        // door; on a map with no doors round the room (the owner's TW map)
        // nothing else would stop it, so the curve applies from the start.
        if (doors > 0 || !doored) && y < fy - 15 {
            let xo = (fx - x).abs();
            if fy - y > 19 - xo * xo / 60 {
                continue;
            }
        }
        if doors > MAX_DOOR_TRAVERSE {
            continue;
        }
        // Side cap for a doorless room: zero's side corridors start 34
        // tiles out and reach 6 more.
        if !doored && (x - fx).abs() > 34 + CORRIDOR_INCLUSION as i64 {
            continue;
        }
        let in_corridor_area = (y - fy > 0 && (x - fx).abs() < 3) || (x - fx).abs() > 34;
        if corridor_type(map, x, y, in_corridor_area) != Corridor::None {
            depth = MAX_FLOOD_DISTANCE - CORRIDOR_INCLUSION;
            corridors += 1;
        }
        for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if occupiable(map, nx, ny) && !visited(nx, ny, &seen) {
                queue.push_back((nx, ny, depth + 1, doors, corridors));
                visit(nx, ny, &mut seen);
            }
        }
    }
    tiles.sort_unstable();
    Some(FlagRoom {
        flag: (fx, fy),
        entrance: (fx, fy + 12),
        tiles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trench() -> TileMap {
        TileMap::from_lvl(include_bytes!("../../../assets/maps/trench.lvl")).unwrap()
    }

    #[test]
    fn flag_room_found_on_trench_map() {
        let room = flag_room(&trench()).expect("trench has a flag room");
        assert_eq!(room.flag, (512, 269));
        assert_eq!(room.entrance, (512, 281));
        for f in [(510, 269), (512, 269), (514, 269)] {
            assert!(room.contains(f.0, f.1), "flag tile {f:?} inside");
        }
        // A room, not the whole map: zero's flood stops 100 tiles out and
        // at most two doors deep.
        assert!(
            (100..20_000).contains(&room.tiles.len()),
            "{} tiles",
            room.tiles.len()
        );
        assert!(room.tiles.iter().all(|t| (t.0 - 512).abs() <= 100));
    }

    #[test]
    fn no_flag_room_on_svs_map_is_fine() {
        let map = TileMap::from_lvl(include_bytes!("../../../assets/maps/svs.lvl")).unwrap();
        assert_eq!(flag_room(&map), None);
        assert_eq!(flag_room(&TileMap::empty()), None);
    }
}
