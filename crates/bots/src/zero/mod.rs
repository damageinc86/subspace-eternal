//! A faithful translation of plushmonkey's zero bot (MIT licence; see
//! THIRD_PARTY_NOTICES.md), from https://github.com/plushmonkey/zero at
//! commit b3858f8. Each file names the zero file it comes from.
//!
//! zero works in floating point (positions in tiles); so does this module.
//! The game's physics stays in `sim` (integer, deterministic): zero only
//! decides which keys a bot presses, and the floating-point maths here is
//! deterministic too on one machine.
pub mod baseduel;
pub mod basing;
pub mod behavior;
pub mod commands;
pub mod energy;
pub mod map;
pub mod math;
pub mod movement;
pub mod nodes;
pub mod path;
pub mod regions;
pub mod steering;
pub mod trench;
pub mod trench_other;
