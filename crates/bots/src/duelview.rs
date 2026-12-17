//! What the running Base Duel match tells its bots each tick (read-only):
//! the base being played and its two warp-in tiles. Bots never change the
//! match.

/// The Base Duel match as bots see it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DuelView {
    /// The base number being played (`None` between rounds and before
    /// `.startbd`).
    pub base: Option<u32>,
    /// `tiles[f]`: freq f's warp-in tile in that base (tiles).
    pub tiles: Option<[(i64, i64); 2]>,
    /// A round is on.
    pub playing: bool,
}
