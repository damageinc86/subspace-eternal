//! Engineering > Ship settings editor: edit a settings set from
//! `conf\<name>\<name>.conf` live, flying the edited ship in a small preview
//! arena (design: `docs/superpowers/specs/2026-12-08-ship-settings-live-arena-design.md`).

// Until the editor is wired into the game (plan Task 10).
#![allow(dead_code)]

pub mod arena_map;
pub mod conf_doc;
pub mod info;
pub mod picker;
pub mod sets;
pub mod targets;
