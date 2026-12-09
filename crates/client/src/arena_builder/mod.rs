//! Engineering > Arena builder (owner, 2026-12-09): choose a game mode, a
//! compatible settings file and a map, fly the arena live with the mode
//! running, adjust its arena settings, and build an `.arena` pack holding
//! its own copies of the three.
//! Design: `docs/superpowers/specs/2026-12-09-arena-builder-design.md`.

pub mod maps;
pub mod pack;
pub mod zip;
