//! Deterministic SubSpace / Continuum simulation.
//!
//! Rules for this crate (see `CLAUDE.md`):
//! - no dependencies, no rendering, no floating point in the simulation;
//! - one call to [`player::Player::tick`] (or [`ship::step`] for a ship
//!   that cannot die) is one tick: 1/100 s (a "centisecond"),
//!   exactly as in the original game.
//!
//! # Units
//!
//! These are the original game's units, as used in `.cfg` files, packets and
//! the integer reference client `nullspace-rs`:
//!
//! | Quantity  | Unit                                                    |
//! |-----------|---------------------------------------------------------|
//! | position  | 1/1000 pixel (a tile is 16 pixels = 16 000 units)       |
//! | velocity  | pixels per 10 s = 1/1000 pixel per tick                 |
//! | thrust    | velocity added per tick (along the facing direction)    |
//! | rotation  | 400 = one full turn per second                          |
//!
//! Because velocity in pixels per 10 s equals thousandths of a pixel per
//! tick, each tick is simply `position += velocity`, with no rounding.
//!
//! Facing is stored in 1/1000 of a direction step: 40 directions x 1000 =
//! 40 000 per turn. A `Rotation` of 400 adds 400 per tick = 40 000 per
//! second = one turn per second. The visible direction (sprite frame,
//! `0..40`) is `rotation / 1000`.

pub mod attach;
pub mod bmp;
pub mod cfg;
pub mod doors;
pub mod duty;
pub mod elvl;
pub mod flaggame;
pub mod greens;
pub mod map;
pub mod player;
pub mod prize;
pub mod region;
pub mod remote;
pub mod rng;
pub mod settings;
pub mod ship;
pub mod sniper;
pub mod spawn;
pub mod trig;
pub mod walls;
pub mod weapon;
pub mod world;

/// Simulation ticks per second (the original game runs at 100 Hz).
pub const TICKS_PER_SECOND: u32 = 100;

/// Position units per pixel.
pub const UNITS_PER_PIXEL: i64 = 1000;

/// Position units per tile (16 pixels).
pub const UNITS_PER_TILE: i64 = 16 * UNITS_PER_PIXEL;

/// Rotation units per full turn.
pub const ROTATION_FULL_TURN: i64 = 40_000;

/// Number of discrete facing directions.
pub const DIRECTIONS: u32 = 40;

/// Integer square root (floor). Deterministic on every platform.
pub fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    // Newton's method starting from a power of two above sqrt(n).
    let bits = 128 - n.leading_zeros();
    let mut x: u128 = 1 << bits.div_ceil(2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

#[cfg(test)]
mod tests {
    use super::isqrt;

    #[test]
    fn isqrt_is_floor_sqrt() {
        for n in 0u128..10_000 {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "n={n} r={r}");
        }
        let big = 9_000_000_000_000_000_000u128;
        let r = isqrt(big);
        assert!(r * r <= big && (r + 1) * (r + 1) > big);
    }
}
