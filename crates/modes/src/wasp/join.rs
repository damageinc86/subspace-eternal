//! Coming into a match that is on (owner, 2026-12-31): who enters the arena
//! watches; `.join` shows him the places, and he takes a bot's, once that bot
//! has died and its wait is over, or an empty one at once.

use super::game::{Phase, Role, Wasp, TEAMS};
use super::station::Gear;
use crate::turf::Out;
use sim::world::World;

/// Told to whoever comes into a match that is on.
pub const WATCH: &str = "A match is on: you watch. Type .join to take a bot's place.";

/// Player `id` waits for a bot's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claim {
    pub id: u16,
    pub team: u16,
    pub seat: u8,
}

impl Wasp {
    /// Whether everybody may come in and fly now: no match is on, or its
    /// roles are still being picked.
    pub fn may_enter(&self) -> bool {
        matches!(self.phase, Phase::Idle | Phase::Choosing(_))
    }

    /// The place player `id` waits for.
    pub fn claim_of(&self, id: u16) -> Option<Claim> {
        self.claims.iter().copied().find(|c| c.id == id)
    }

    /// Player `id` clicks a place in the window `.join` opens.
    pub(super) fn claim(
        &mut self,
        world: &World,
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
        let new = Claim {
            id,
            team: team as u16,
            seat: seat as u8,
        };
        let same = |c: &Claim| (c.team, c.seat) == (new.team, new.seat);
        if let Some(c) = self.claims.iter().find(|c| same(c)) {
            if c.id != id {
                return tell(format!("{} waits for that place already.", name(c.id)));
            }
            self.claims.retain(|c| c.id != id);
            return tell("You no longer wait for that place.".into());
        }
        self.claims.retain(|c| c.id != id);
        self.claims.push(new);
        self.log
            .push(format!("{} waits for team {team} seat {seat}", name(id)));
        match who {
            Some(bot) if matches!(self.phase, Phase::Playing(_)) => tell(format!(
                "You take {}'s place for {} after its next death, when its wait is over.",
                name(bot),
                TEAMS[team]
            )),
            _ => Vec::new(),
        }
    }

    /// Who waited long enough gets his place.
    pub(super) fn settle_claims(
        &mut self,
        world: &mut World,
        name: &dyn Fn(u16) -> String,
        out: &mut Vec<Out>,
    ) {
        if self.may_enter() {
            self.claims.clear();
            return;
        }
        for c in self.claims.clone() {
            let p = &world.players[c.id as usize];
            if p.left || !p.spectating {
                self.claims.retain(|k| k.id != c.id);
                continue;
            }
            let who = self.seats[c.team as usize][c.seat as usize];
            let bot = who.filter(|w| self.bots.contains(w));
            if who != bot {
                self.claims.retain(|k| k.id != c.id);
                out.push(Out::Private {
                    player: c.id,
                    text: "Somebody else has that place now: type .join for another.".into(),
                });
                continue;
            }
            // Its wait is over on this very tick; between rounds nobody waits.
            let playing = matches!(self.phase, Phase::Playing(_));
            let back = |b: u16| self.dead[b as usize] && !world.players[b as usize].is_dead();
            if bot.is_none_or(|b| !playing || back(b)) {
                self.claims.retain(|k| k.id != c.id);
                self.come_in(world, c, bot, name, out);
            }
        }
    }

    fn come_in(
        &mut self,
        world: &mut World,
        c: Claim,
        bot: Option<u16>,
        name: &dyn Fn(u16) -> String,
        out: &mut Vec<Out>,
    ) {
        let (i, t) = (c.id as usize, c.team as usize);
        self.seats[t][c.seat as usize] = Some(c.id);
        let queen = c.seat == 0 || bot.is_some() && self.queen[t] == bot;
        if let Some(b) = bot {
            self.release(world, b);
            self.roles[b as usize] = Role::Worker;
            self.gear[b as usize] = Gear::default();
            self.dead[b as usize] = false;
            // On a team that isn't full it stays; else it goes by itself.
            if let Some(free) = self.seats[t].iter_mut().rev().find(|s| s.is_none()) {
                *free = Some(b);
            }
        }
        if queen {
            self.queen[t] = Some(c.id);
        }
        self.teams[i] = Some(c.team);
        self.roles[i] = if queen { Role::Queen } else { Role::Worker };
        self.gear[i] = Gear::default();
        self.dead[i] = false;
        self.safe[i] = 0;
        world.enter(c.id, c.team);
        if let Some(d) = world.duty_mut(c.id) {
            d.protected = true;
        }
        let text = match bot {
            Some(b) => format!("{} takes {}'s place for {}.", name(c.id), name(b), TEAMS[t]),
            None => format!("{} joins {}.", name(c.id), TEAMS[t]),
        };
        self.log.push(format!("{text} (seat {})", c.seat));
        out.push(Out::Message { text, sound: None });
    }
}
