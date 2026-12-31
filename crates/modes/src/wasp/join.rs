//! Coming into a match that is on (owner, 2026-12-31): who enters the arena
//! watches; `.join` shows him the places, and he takes a bot's, or an empty
//! one, at once: the bot goes, and nobody waits for anything.

use super::game::{Phase, Role, Wasp, TEAMS};
use super::station::Gear;
use crate::turf::Out;
use sim::world::World;

/// Told to whoever comes into a match that is on.
pub const WATCH: &str = "A match is on: you watch. Type .join to take a bot's place.";
/// Ticks in which who takes a place has come in.
const COMES: u32 = 200;
/// How far under the middle of the queen's first pod she comes in, in tiles.
const UNDER_POD: std::ops::Range<i64> = 5..12;

impl Wasp {
    /// Whether everybody may come in and fly now: no match is on, or its
    /// roles are still being picked.
    pub fn may_enter(&self) -> bool {
        matches!(self.phase, Phase::Idle | Phase::Choosing(_))
    }

    /// Player `id` clicks a place in the window `.join` opens.
    pub(super) fn join(
        &mut self,
        world: &mut World,
        id: u16,
        (team, seat): (usize, usize),
        name: &dyn Fn(u16) -> String,
    ) -> Vec<Out> {
        let tell = |text: String| vec![Out::Private { player: id, text }];
        if self.may_enter() {
            return tell("No match is on: type .startkw to start one.".into());
        }
        if !world.players[id as usize].spectating {
            return tell("You have a role already.".into());
        }
        // (He may have left his own on this very tick.)
        self.unseat(id);
        let Some(who) = self.seats.get(team).and_then(|t| t.get(seat)).copied() else {
            return Vec::new();
        };
        if let Some(who) = who.filter(|w| !self.bots.contains(w)) {
            return tell(format!("{} has that place.", name(who)));
        }
        let (i, f) = (id as usize, team as u16);
        let queen = seat == 0 || who.is_some() && self.queen[team] == who;
        if let Some(b) = who {
            self.release(world, b);
            self.unseat(b);
            self.relieved.push(b);
        }
        self.seats[team][seat] = Some(id);
        if queen {
            self.queen[team] = Some(id);
        }
        self.teams[i] = Some(f);
        self.roles[i] = if queen { Role::Queen } else { Role::Worker };
        self.gear[i] = Gear::default();
        (self.dead[i], self.safe[i]) = (false, 0);
        self.comes.retain(|c| c.0 != id);
        self.comes.push((id, COMES));
        // (Before the ship is there: it appears where this says.)
        let homes = [0, 1].map(|f| self.home(id, f));
        world.enter(id, f);
        if let Some(d) = world.duty_mut(id) {
            (d.protected, d.homes) = (true, homes);
        }
        let text = match who {
            Some(b) => format!(
                "{} takes {}'s place for {}.",
                name(id),
                name(b),
                TEAMS[team]
            ),
            None => format!("{} joins {}.", name(id), TEAMS[team]),
        };
        self.log.push(format!("{text} (seat {seat})"));
        vec![Out::Message { text, sound: None }]
    }

    /// Where a queen who takes over in a round comes in: just outside the pod
    /// that opened first.
    pub(super) fn outside_first_pod(&self, id: u16, f: u16) -> Option<(i64, i64)> {
        if !self.playing() || !self.comes.iter().any(|c| c.0 == id) {
            return None;
        }
        let l = self.layout.as_ref()?;
        let (x, y) = l.pods[f as usize].first()?.seat;
        // (In the hive, and not in one of its walls.)
        UNDER_POD
            .map(|d| (x, y + d))
            .find(|&t| super::has(&l.bases[f as usize], t))
    }

    /// Who has come in needs no such place any more.
    pub(super) fn arrivals(&mut self, world: &World) {
        self.comes.retain_mut(|c| {
            c.1 = c.1.saturating_sub(1);
            let p = &world.players[c.0 as usize];
            c.1 > 0 && !p.left && !p.is_dead()
        });
        self.relieved.retain(|b| self.bots.contains(b));
    }
}
