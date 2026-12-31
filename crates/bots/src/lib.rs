//! Built-in bots: they fly ships through the same keys a player has
//! ([`sim::ship::Input`]), so physics stays identical.
//!
//! Rules for this crate: no dependencies but `sim`, deterministic (the same
//! world and seeds give the same fight, tick for tick). Floating point is
//! allowed for the zero port ([`zero`]), as zero uses it; it only chooses
//! keys, the physics stays integer in `sim`.
pub mod admin;
pub mod baseduel;
pub mod basing;
pub mod behaviours;
pub mod brain;
pub mod command;
pub mod duelview;
pub mod king;
pub mod lineup;
pub mod maths;
pub mod nodes;
pub mod path;
pub mod perceive;
pub mod perf;
pub mod reach;
pub mod runner;
pub mod sector;
pub mod set;
pub mod skill;
pub mod steer;
pub mod tree;
pub mod trial;
pub mod versus;
pub mod versus_attach;
pub mod warzone;
pub mod warzone_aim;
pub mod warzone_captain;
pub mod warzone_dodge;
pub mod warzone_fight;
pub mod warzone_greens;
pub mod warzone_items;
pub mod warzone_lines;
pub mod warzone_live;
pub mod warzone_map;
pub mod warzone_nav;
pub mod warzone_sense;
pub mod warzone_team;
pub mod warzone_tree;
pub mod wasp;
pub mod zero;
