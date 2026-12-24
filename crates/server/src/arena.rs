//! What the room asks of the game itself. The room lets players in and
//! passes on their ships and chat; the arena behind this trait knows the
//! rules (bots, flags, greens, doors, game modes).

use net::msg::{Flying, ToClient, ToServer};

/// Who a message is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    All,
    /// All but this player.
    Others(u16),
    One(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Out {
    pub to: To,
    pub reliable: bool,
    pub message: ToClient,
}

pub trait Arena {
    /// Somebody comes in with ship `ship` (index in `ShipKind::ALL`): his
    /// id here, and what he flies on which team.
    fn enter(&mut self, name: &str, ship: u8, host: bool) -> (u16, Flying);

    fn leave(&mut self, id: u16);

    /// Names in use that aren't people's (bots).
    fn names(&self) -> Vec<String> {
        Vec::new()
    }

    /// All that newcomer `id` must be told to see the arena as it is, after
    /// who the other people are.
    fn show(&mut self, _id: u16) -> Vec<ToClient> {
        Vec::new()
    }

    /// Player `id` said this. Positions and shots are of a possible time
    /// and place; `false` refuses a change of ship or team.
    fn hear(&mut self, id: u16, m: &ToServer, now: u32) -> bool;

    /// One hundredth of a second, after everybody was heard.
    fn tick(&mut self, now: u32);

    /// What to send, in order.
    fn take_out(&mut self) -> Vec<Out> {
        Vec::new()
    }

    fn take_log(&mut self) -> Vec<String> {
        Vec::new()
    }
}
