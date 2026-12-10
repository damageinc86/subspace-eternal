//! The running game mode: the turf rounds or Base Duel, behind one face.

use crate::duel::Duel;
use crate::turf::{self, Out};
use sim::world::World;

/// A running mode.
#[derive(Clone, Debug)]
pub struct Runner {
    turf: turf::Runner,
    duel: Option<Duel>,
}

impl Runner {
    pub fn new(mode: &crate::Mode) -> Runner {
        let duel = match &mode.kind {
            crate::ModeKind::BaseDuel(r) => Some(Duel::new(r.clone())),
            _ => None,
        };
        Runner {
            turf: turf::Runner::new(mode),
            duel,
        }
    }

    /// Run with this tick's world events (once per world tick, after
    /// `World::step`).
    pub fn tick(&mut self, world: &mut World, name: &dyn Fn(u16) -> String) -> Vec<Out> {
        match &mut self.duel {
            Some(d) => d.tick(world, name),
            None => self.turf.tick(world, name),
        }
    }

    /// A chat line typed by `player`; `None` if the mode has no such
    /// command (`.startbd` for Base Duel).
    pub fn command(
        &mut self,
        world: &mut World,
        player: u16,
        text: &str,
        name: &dyn Fn(u16) -> String,
    ) -> Option<Vec<Out>> {
        self.duel.as_mut()?.command(world, player, text, name)
    }

    /// Base Duel's "Base 7   2 - 1" while a match runs.
    pub fn score_line(&self) -> Option<String> {
        self.duel.as_ref()?.score_line()
    }

    /// Whether a turf round is being played.
    pub fn playing(&self) -> bool {
        self.turf.playing()
    }

    /// The team holding the flag room.
    pub fn holder(&self) -> Option<u16> {
        self.turf.holder()
    }

    /// One line for `?time` and the screen.
    pub fn status(&self) -> String {
        match &self.duel {
            Some(d) => d.status(),
            None => self.turf.status(),
        }
    }

    /// The mode's screen pictures a viewer on `viewer_team` sees now.
    pub fn screen_objects(&self, viewer_team: u16) -> Vec<u16> {
        self.turf.screen_objects(viewer_team)
    }
}
