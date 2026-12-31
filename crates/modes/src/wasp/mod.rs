//! Killer Wasp (owner, 2026-12-29): a top-down take on Killer Queen Black,
//! built from one map's regions. Two teams, three ways to win: kill the
//! enemy's queen three times, fill your cargo bays, or bring the freighter
//! over your finish line. Design:
//! `docs/superpowers/specs/2026-12-29-killer-wasp-design.md`.

pub mod cargo;
pub mod freighter;
pub mod game;
pub mod join;
pub mod net;
pub mod rules;
pub mod scan;
mod score;
pub mod station;
pub mod stats;
pub mod track;

use scan::Upgrade;
use sim::settings::ShipKind;
use sim::world::World;

/// Position units per tile and per pixel, as in `sim`.
pub(crate) const TILE: i64 = sim::UNITS_PER_TILE;
pub(crate) const PIXEL: i64 = sim::UNITS_PER_PIXEL;

pub const QUEEN: ShipKind = ShipKind::Nightwasp;
pub const WORKER: ShipKind = ShipKind::Spider;

/// What a warrior flies: each weapon has its own block in the settings file.
/// (On the screen all three are armoured Lancasters.)
pub fn warrior(weapon: Upgrade) -> ShipKind {
    match weapon {
        Upgrade::Mace => ShipKind::Javelin,
        Upgrade::Sword => ShipKind::Warbird,
        _ => ShipKind::Lancaster,
    }
}

/// The middle of a tile.
pub(crate) fn middle(t: (i64, i64)) -> (i64, i64) {
    (t.0 * TILE + TILE / 2, t.1 * TILE + TILE / 2)
}

/// The tile a position is on.
pub(crate) fn tile_of(p: (i64, i64)) -> (i64, i64) {
    (p.0.div_euclid(TILE), p.1.div_euclid(TILE))
}

/// Whether an area holds a tile (areas are sorted by row, then column).
pub fn has(tiles: &[(i64, i64)], t: (i64, i64)) -> bool {
    tiles
        .binary_search_by_key(&(t.1, t.0), |&(x, y)| (y, x))
        .is_ok()
}

/// Who plays on team `f`.
pub(crate) fn team(world: &World, f: u16) -> Vec<u16> {
    world
        .players
        .iter()
        .filter(|p| p.frequency == f && !p.left && !p.spectating)
        .map(|p| p.id)
        .collect()
}

pub(crate) fn alive(world: &World, id: u16) -> bool {
    world
        .players
        .get(id as usize)
        .is_some_and(|p| p.in_game && !p.is_dead() && !p.left)
}

/// A living worker of team `f` whom nothing holds.
pub(crate) fn free_worker(world: &World, id: u16, f: u16) -> bool {
    let p = &world.players[id as usize];
    alive(world, id)
        && p.kind == WORKER
        && p.frequency == f
        && world.duty(id).is_some_and(|d| d.hold.is_none())
}

pub(crate) fn place(world: &World, id: u16) -> (i64, i64) {
    let s = &world.players[id as usize].ship;
    (s.x, s.y)
}

/// Shared by the tests of the parts.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use sim::ship::Input;

    /// The small test map with these players on it, in place, on duty.
    pub fn arena(at: &[(u16, ShipKind, i64, i64)]) -> (World, scan::Layout) {
        let map = scan::tests::map_of(scan::tests::regions());
        let l = scan::scan(&map).layout.unwrap();
        let mut w = World::new(map);
        for &(f, kind, ..) in at {
            let id = w.add_player(kind, f);
            w.on_duty(id, true);
        }
        w.step(&[]);
        w.step(&[]);
        for (i, &(_, kind, x, y)) in at.iter().enumerate() {
            if w.players[i].kind != kind {
                w.refit(i as u16, kind);
            }
            put(&mut w, i as u16, (x, y));
        }
        (w, l)
    }

    /// Put a ship on a tile, standing still.
    pub fn put(w: &mut World, id: u16, t: (i64, i64)) {
        let s = &mut w.players[id as usize].ship;
        (s.x, s.y) = middle(t);
        (s.vx, s.vy) = (0, 0);
    }

    /// One tick of the world; `keys`: who holds the fire key.
    pub fn step(w: &mut World, keys: &[u16]) {
        let input: Vec<Input> = (0..w.players.len() as u16)
            .map(|id| Input {
                bullet: keys.contains(&id),
                ..Input::NONE
            })
            .collect();
        w.step(&input);
    }
}
