//! The running game mode: the turf rounds or Base Duel, behind one face.

use crate::duel::Duel;
use crate::turf::{self, Out};
use sim::world::World;

/// A running mode.
#[derive(Clone, Debug)]
pub struct Runner {
    turf: turf::Runner,
    duel: Option<Duel>,
    wasp: Option<crate::wasp::game::Wasp>,
    /// Base Duel's stats.
    stats: Option<crate::stats::Recorder>,
}

impl Runner {
    pub fn new(mode: &crate::Mode) -> Runner {
        let duel = match &mode.kind {
            crate::ModeKind::BaseDuel(r) => Some(Duel::new(r.clone())),
            _ => None,
        };
        Runner {
            turf: turf::Runner::new(mode),
            stats: duel.as_ref().map(|_| crate::stats::Recorder::default()),
            duel,
            wasp: None,
        }
    }

    /// The same for an arena on `map`, which Killer Wasp reads its regions
    /// from.
    pub fn on_map(mode: &crate::Mode, map: &sim::map::TileMap) -> Runner {
        Runner {
            wasp: match &mode.kind {
                crate::ModeKind::KillerWasp(r) => {
                    Some(crate::wasp::game::Wasp::new(r.clone(), map))
                }
                _ => None,
            },
            ..Runner::new(mode)
        }
    }

    /// The running Killer Wasp game.
    pub fn wasp(&self) -> Option<&crate::wasp::game::Wasp> {
        self.wasp.as_ref()
    }

    pub fn wasp_mut(&mut self) -> Option<&mut crate::wasp::game::Wasp> {
        self.wasp.as_mut()
    }

    /// Run with this tick's world events (once per world tick, after
    /// `World::step`).
    pub fn tick(&mut self, world: &mut World, name: &dyn Fn(u16) -> String) -> Vec<Out> {
        if let Some(w) = &mut self.wasp {
            return w.tick(world, name);
        }
        match &mut self.duel {
            Some(d) => {
                let out = d.tick(world, name);
                if let Some(s) = &mut self.stats {
                    s.tick(world, &out, name);
                }
                out
            }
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
        if let Some(w) = &mut self.wasp {
            return w.command(world, player, text, name);
        }
        self.duel.as_mut()?.command(world, player, text, name)
    }

    /// Base Duel's view for bots (see [`Duel::view`]); `None` for other
    /// modes.
    pub fn duel_view(&self) -> Option<crate::duel::BotView> {
        self.duel.as_ref().map(Duel::view)
    }

    /// Base Duel's stats (rounds and matches); `None` for other modes.
    pub fn stats(&self) -> Option<&crate::stats::Recorder> {
        self.stats.as_ref()
    }

    /// Base Duel's round clock ("MM:SS") while a round is on.
    pub fn round_clock(&self) -> Option<String> {
        if let Some(w) = &self.wasp {
            return w.round_clock();
        }
        self.duel.as_ref()?.round_clock()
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

    /// A turf round for computers that only watch it ([`turf::View`]).
    pub fn view(&self) -> Option<turf::View> {
        self.turf.view()
    }

    pub fn show(&mut self, v: &turf::View) {
        self.turf.show(v);
    }

    pub fn watch(&mut self) {
        // (Killer Wasp over a network comes later.)
        if self.wasp.is_some() {
            return;
        }
        match &mut self.duel {
            Some(d) => d.watch(),
            None => self.turf.watch(),
        }
    }

    /// Base Duel's match for computers that only watch it.
    pub fn duel_shown(&self) -> Option<crate::duel::Show> {
        self.duel.as_ref().map(Duel::shown)
    }

    pub fn missed_warp(&mut self, id: u16) {
        if let Some(d) = &mut self.duel {
            d.missed_warp(id);
        }
    }

    pub fn show_duel(&mut self, s: &crate::duel::Show) {
        if let Some(d) = &mut self.duel {
            d.show(s);
        }
    }

    /// The same for its stats: `which` 0: last match, 1: this match,
    /// 2: last round.
    pub fn show_stats(&mut self, which: u8, table: Option<crate::stats::Table>) {
        if let Some(r) = &mut self.stats {
            match which {
                0 => r.last_match = table,
                1 => r.this_match = table,
                _ => r.last_round = table,
            }
        }
    }

    /// One line for `?time` and the screen.
    pub fn status(&self) -> String {
        if let Some(w) = &self.wasp {
            return w.status();
        }
        match &self.duel {
            Some(d) => d.status(),
            None => self.turf.status(),
        }
    }

    pub fn hold_seconds(&self) -> Option<u32> {
        self.turf.hold_seconds()
    }

    /// The mode's screen pictures a viewer on `viewer_team` sees now.
    pub fn screen_objects(&self, viewer_team: u16) -> Vec<u16> {
        self.turf.screen_objects(viewer_team)
    }
}
