//! Killer Wasp (owner, 2026-12-29): a top-down take on Killer Queen Black,
//! built from one map's regions. Two teams, three ways to win: kill the
//! enemy's queen three times, fill your cargo bays, or bring the freighter
//! over your finish line. Design:
//! `docs/superpowers/specs/2026-12-29-killer-wasp-design.md`.

pub mod scan;
pub mod track;

/// Position units per tile and per pixel, as in `sim`.
pub(crate) const TILE: i64 = sim::UNITS_PER_TILE;
pub(crate) const PIXEL: i64 = sim::UNITS_PER_PIXEL;

/// The middle of a tile.
pub(crate) fn middle(t: (i64, i64)) -> (i64, i64) {
    (t.0 * TILE + TILE / 2, t.1 * TILE + TILE / 2)
}

/// The tile a position is on.
pub(crate) fn tile_of(p: (i64, i64)) -> (i64, i64) {
    (p.0.div_euclid(TILE), p.1.div_euclid(TILE))
}
