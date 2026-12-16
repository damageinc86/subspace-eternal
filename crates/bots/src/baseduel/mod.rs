//! Base Duel bot teams (owner, 2026-12-15): a bot set of its own, apart
//! from the zero bots. Its brain is the Devastation Base Duel brain of
//! jonpad01's My-Marvin, read for its facts only (My-Marvin has no
//! licence; see `docs/DESIGN.md`, "Base Duel bots"), written here on this
//! crate's zero parts (plushmonkey's zero, MIT), which it uses as they are.

pub mod brain;
pub mod route;
pub mod team;
#[cfg(test)]
pub mod testkit;

use crate::zero::behavior::*;

/// The bot's role on the blackboard (`i32`): 0 rusher, 1 anchor.
pub const ROLE_KEY: &str = "bd_role";
pub const ROLE_RUSHER: i32 = 0;
pub const ROLE_ANCHOR: i32 = 1;

/// The Base Duel tree.
pub fn tree() -> Node {
    exec(|ctx| {
        if let Some(b) = ctx.duel.and_then(|d| d.base) {
            ctx.bb.set("bd_seen_base", b as i32);
        }
        ExecuteResult::Success
    })
}
