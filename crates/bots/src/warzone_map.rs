//! Static geometry analysis. Run once on a worker, not during bot ticks.
use sim::map::{TileMap, MAP_TILES};
use std::collections::VecDeque;

const N: usize = MAP_TILES as usize;
const INF: u16 = u16::MAX;
type Tile = (u16, u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseCandidate {
    pub room: Tile,
    pub entrance: Tile,
    pub depth: u16,
    pub clearance: u16,
}

fn neighbors(i: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % N, i / N);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < N).then(|| i + 1),
        (y > 0).then(|| i - N),
        (y + 1 < N).then(|| i + N),
    ]
    .into_iter()
    .flatten()
}

fn tile(i: usize) -> Tile {
    ((i % N) as u16, (i / N) as u16)
}

/// Find candidate rooms behind maze passages. Open doors are assumed for
/// static analysis. Results are hypotheses, not proof of a usable base.
/// Ship-specific routes and safe-zone/drop-radius checks remain necessary.
pub fn scan(map: &TileMap) -> Vec<BaseCandidate> {
    let mut clearance = vec![INF; N * N];
    let mut queue = VecDeque::new();
    for (i, c) in clearance.iter_mut().enumerate() {
        let (x, y) = tile(i);
        let (x, y) = (i64::from(x), i64::from(y));
        let id = map.get(x, y);
        if map.is_solid(x, y) && !(162..=169).contains(&id) {
            *c = 0;
            queue.push_back(i);
        }
    }
    if queue.is_empty() {
        return Vec::new();
    }
    while let Some(i) = queue.pop_front() {
        for j in neighbors(i) {
            if clearance[j] == INF {
                clearance[j] = clearance[i] + 1;
                queue.push_back(j);
            }
        }
    }
    // Flood inward from broad open space. A room at the end of a winding
    // corridor has greater geodesic depth than a pocket beside open space.
    let mut depth = vec![INF; N * N];
    let mut parent = vec![usize::MAX; N * N];
    for (i, &c) in clearance.iter().enumerate() {
        if c >= 16 {
            depth[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        for j in neighbors(i) {
            if clearance[j] >= 2 && depth[j] == INF {
                depth[j] = depth[i] + 1;
                parent[j] = i;
                queue.push_back(j);
            }
        }
    }
    let mut peaks: Vec<usize> = (0..N * N)
        .filter(|&i| {
            depth[i] != INF
                && depth[i] >= 24
                && clearance[i] >= 4
                && !map.is_safe_tile(map.get((i % N) as i64, (i / N) as i64))
                && neighbors(i).all(|j| clearance[j] <= clearance[i])
        })
        .collect();
    peaks.sort_unstable_by_key(|&i| {
        (
            std::cmp::Reverse(depth[i]),
            std::cmp::Reverse(clearance[i]),
            i,
        )
    });
    let mut result: Vec<BaseCandidate> = Vec::new();
    for i in peaks {
        let room = tile(i);
        if result
            .iter()
            .any(|b| b.room.0.abs_diff(room.0).max(b.room.1.abs_diff(room.1)) < 48)
        {
            continue;
        }
        let mut at = i;
        let mut neck = i;
        while parent[at] != usize::MAX {
            at = parent[at];
            if clearance[at] < clearance[neck] {
                neck = at;
            }
        }
        if clearance[neck] >= clearance[i] {
            continue;
        }
        result.push(BaseCandidate {
            room,
            entrance: tile(neck),
            depth: depth[i],
            clearance: clearance[i],
        });
        if result.len() == 32 {
            break;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_map_has_no_base() {
        assert!(scan(&TileMap::empty()).is_empty());
    }

    #[test]
    fn two_narrow_entrances_lead_to_deep_rooms() {
        let mut map = TileMap::empty();
        for x0 in [100, 700] {
            for x in x0..x0 + 24 {
                map.set(x, 100, 1);
                map.set(x, 160, 1);
                if !(x0 + 10..=x0 + 13).contains(&x) {
                    map.set(x, 122, 1);
                }
            }
            for y in 100..=160 {
                map.set(x0, y, 1);
                map.set(x0 + 23, y, 1);
                if y > 122 && y < 150 {
                    map.set(x0 + 8, y, 1);
                    map.set(x0 + 15, y, 1);
                }
            }
            for x in x0 + 10..=x0 + 13 {
                map.set(x, 100, 0);
            }
        }
        let bases = scan(&map);
        for x0 in [100, 700] {
            assert!(bases.iter().any(|b| (x0..x0 + 24).contains(&b.room.0)));
        }
    }
}
