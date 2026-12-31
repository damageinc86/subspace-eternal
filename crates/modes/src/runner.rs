//! The running game mode: the turf rounds or Base Duel, behind one face.

use crate::duel::Duel;
use crate::king::{self, King};
use crate::turf::{self, Out};
use crate::versus::Versus;
use sim::world::World;

/// A running mode.
#[derive(Clone, Debug)]
pub struct Runner {
    turf: turf::Runner,
    duel: Option<Duel>,
    wasp: Option<crate::wasp::game::Wasp>,
    versus: Option<Versus>,
    /// Base Duel's stats.
    stats: Option<crate::stats::Recorder>,
    /// Crowns: King of the Hill, or switched on beside another mode
    /// (owner, 2026-12-30).
    king: Option<King>,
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
            versus: match &mode.kind {
                crate::ModeKind::TeamVersus(r) => Some(Versus::new(r.clone())),
                _ => None,
            },
            king: matches!(mode.kind, crate::ModeKind::King).then(King::new),
        }
    }

    /// Switch crowns on or off beside a mode that has none of its own. Off:
    /// all crowns go and nobody wins.
    pub fn set_crowns(&mut self, on: bool) {
        if on != self.king.is_some() {
            self.king = on.then(King::new);
        }
    }

    /// The crowns, where there are any.
    pub fn king(&self) -> Option<&King> {
        self.king.as_ref()
    }

    pub fn has_crown(&self, id: u16) -> bool {
        self.king.as_ref().is_some_and(|k| k.has_crown(id))
    }

    /// `?resetkoth` (ASSS): the crown round begins anew. `None`: no crowns
    /// here.
    pub fn restart_king(&mut self, world: &World) -> Option<Vec<Out>> {
        let k = self.king.as_mut()?;
        (world.arena.king.expire_time > 0).then(|| k.restart(world))
    }

    /// The host's crowns, shown to player `me`; `None`: there are none.
    pub fn show_king(&mut self, me: u16, s: Option<&king::Show>) {
        self.set_crowns(s.is_some());
        if let (Some(k), Some(s)) = (&mut self.king, s) {
            k.show(me, s);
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

    /// Team versus, where it is played.
    pub fn versus(&self) -> Option<&Versus> {
        self.versus.as_ref()
    }

    pub fn versus_mut(&mut self) -> Option<&mut Versus> {
        self.versus.as_mut()
    }

    /// Run with this tick's world events (once per world tick, after
    /// `World::step`).
    pub fn tick(&mut self, world: &mut World, name: &dyn Fn(u16) -> String) -> Vec<Out> {
        let mut out = match (&mut self.wasp, &mut self.versus, &mut self.duel) {
            (Some(w), ..) => w.tick(world, name),
            (_, Some(v), _) => v.tick(world, name),
            (.., Some(d)) => {
                let out = d.tick(world, name);
                if let Some(s) = &mut self.stats {
                    s.tick(world, &out, name);
                }
                out
            }
            _ => self.turf.tick(world, name),
        };
        if let Some(k) = &mut self.king {
            out.extend(k.tick(world, name));
        }
        out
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
        if let Some(v) = &mut self.versus {
            return v.command(world, player, text, name);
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

    /// One tick on a computer that only watches; `me`: its player.
    pub fn watch(&mut self, world: &mut World, me: u16) {
        match (&mut self.wasp, &mut self.versus, &mut self.duel) {
            (Some(w), ..) => w.watch(world),
            (_, Some(v), _) => v.watch(),
            (.., Some(d)) => d.watch(),
            _ => self.turf.watch(),
        }
        if let Some(k) = &mut self.king {
            k.watch(world, me);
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

    /// The same for modes whose tables have their own bytes; none: no table.
    pub fn show_table(&mut self, which: u8, data: &[u8], here: &dyn Fn(u16) -> Option<u16>) {
        if let Some(v) = &mut self.versus {
            let table = crate::versus_stats::Table::hear(data, here);
            match which {
                _ if table.is_none() && !data.is_empty() => {}
                0 => v.stats.last_match = table,
                1 => v.stats.this_match = table,
                _ => {}
            }
        }
        if let Some(w) = &mut self.wasp {
            let table = crate::wasp::stats::Table::hear(data, here);
            if table.is_none() && !data.is_empty() {
                return;
            }
            match which {
                0 => w.stats.last_match = table,
                1 => w.stats.this_match = table,
                _ => w.stats.last_round = table,
            }
        }
    }

    /// One line for `?time` and the screen.
    pub fn status(&self) -> String {
        if let Some(w) = &self.wasp {
            return w.status();
        }
        if let Some(v) = &self.versus {
            return v.status();
        }
        match (&self.duel, &self.king) {
            (Some(d), _) => d.status(),
            // (A turf round's own line goes first.)
            (None, Some(k)) if !self.turf.has_rules() => k.status(),
            (None, _) => self.turf.status(),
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
