//! Base Duel bot teams (owner, 2026-12-15): the Devastation Base Duel
//! brain of jonpad01's My-Marvin, read for its facts only (My-Marvin has
//! no licence; see `docs/DESIGN.md`, "Base Duel bots") and written here
//! on this crate's zero parts (plushmonkey's zero, MIT).

pub mod route;

use super::behavior::*;

/// The bot's role on the blackboard (`i32`): 0 rusher, 1 anchor.
pub const ROLE_KEY: &str = "bd_role";
pub const ROLE_RUSHER: i32 = 0;
pub const ROLE_ANCHOR: i32 = 1;

/// Set up a Base Duel bot (nothing to do yet: the role is set when the
/// brain is made).
pub fn on_initialize(_ctx: &mut ExecuteContext) {}

/// The Base Duel tree.
pub fn tree() -> Node {
    exec(|ctx| {
        if let Some(b) = ctx.duel.and_then(|d| d.base) {
            ctx.bb.set("bd_seen_base", b as i32);
        }
        ExecuteResult::Success
    })
}
