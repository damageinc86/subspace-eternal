//! Base Duel bot teams (owner, 2026-12-15): a bot set of its own, apart
//! from the zero bots. Its brain is the Devastation Base Duel brain of
//! jonpad01's My-Marvin, read for its facts only (My-Marvin has no
//! licence; see `docs/DESIGN.md`, "Base Duel bots"), written here on this
//! crate's zero parts (plushmonkey's zero, MIT), which it uses as they are.

pub mod attach;
pub mod brain;
pub mod combat;
pub mod danger;
pub mod movement;
pub mod route;
pub mod target;
pub mod team;
#[cfg(test)]
pub mod testkit;

use crate::zero::behavior::*;

/// The bot's role on the blackboard (`i32`): 0 rusher, 1 anchor.
pub const ROLE_KEY: &str = "bd_role";
pub const ROLE_RUSHER: i32 = 0;
pub const ROLE_ANCHOR: i32 = 1;

/// Our role is the anchor's.
pub fn is_anchor(ctx: &ExecuteContext) -> bool {
    ctx.bb.value::<i32>(ROLE_KEY) == Some(ROLE_ANCHOR)
}

/// The current base's route for our ship (`None` between rounds, while
/// it's being worked out, or if the base has none).
pub fn current_route(ctx: &mut ExecuteContext) -> Option<route::BaseRoute> {
    let d = ctx.duel?;
    let (base, tiles) = (d.base?, d.tiles?);
    let p = ctx.world.players.get(ctx.me as usize)?;
    let radius_px = ctx.world.ships[p.kind.index()].radius_pixels();
    let tick = ctx.world.tick;
    ctx.cache
        .base_route(&ctx.world.map, tick, base, tiles, radius_px)
        .cloned()
}

/// The Base Duel tree.
pub fn tree() -> Node {
    exec(|ctx| {
        if let Some(b) = ctx.duel.and_then(|d| d.base) {
            ctx.bb.set("bd_seen_base", b as i32);
        }
        ExecuteResult::Success
    })
}
