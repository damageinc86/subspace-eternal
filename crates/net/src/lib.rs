//! LAN and online play: messages, connections, clocks and finding zones
//! (`docs/superpowers/specs/2026-12-23-lan-play-design.md`).
//!
//! Everything above the connection only sees [`link::Link`], so tests run
//! whole games over [`memory::Net`], with delay, loss and reordering made up
//! from a seed. The real connection is QUIC ([`quic`]): encrypted UDP.

pub mod cert;
pub mod clock;
pub mod control;
pub mod directory;
pub mod discovery;
pub mod files;
pub mod link;
pub mod memory;
pub mod msg;
pub mod player;
pub mod quic;
pub mod veil;
