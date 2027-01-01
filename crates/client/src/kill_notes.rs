//! Who killed whom, over the game, as SubSpace and Continuum show it (owner,
//! 2026-12-31): "Name(bounty) killed by: Name", yellow if we killed or were
//! killed, green for the others.
//!
//! The words are Continuum's own, with its second form for who carried flags.
//! Place, time and the choice of the line follow nullspace's
//! `NotificationSystem` and `PlayerManager::OnPlayerDeath` (MIT licence,
//! Copyright (c) 2021 plushmonkey).

use crate::game::Game;
use crate::ui::{BitmapFont, TextColour};
use sim::world::Event;

const LINES: usize = 7;
/// Seconds a line stays.
const STAYS: f64 = 5.0;

#[derive(Clone)]
struct Note {
    text: String,
    ours: bool,
    until: f64,
}

#[derive(Default)]
pub struct KillNotes([Option<Note>; LINES]);

/// The line of a kill, as it is now.
pub fn line(game: &Game, player: u16, killer: u16) -> String {
    let (bounty, flags) = (game.world.players.get(player as usize))
        .map_or((0, 0), |p| (p.bounty_at_death, p.flags_at_death));
    let (dead, by) = (game.player_name(player), game.player_name(killer));
    if flags > 0 {
        format!("{dead}({bounty}:{flags}) killed by: {by}")
    } else {
        format!("{dead}({bounty}) killed by: {by}")
    }
}

impl KillNotes {
    /// The kills of this frame, at `now` (seconds).
    pub fn see(&mut self, game: &Game, now: f64) {
        for e in &game.events {
            if let Event::Killed { player, killer } = *e {
                let ours = player == game.me || killer == game.me;
                self.add(line(game, player, killer), ours, now);
            }
        }
    }

    /// On the first line that is free, else in place of the oldest.
    fn add(&mut self, text: String, ours: bool, now: f64) {
        let until = |n: &Option<Note>| n.as_ref().map_or(0.0, |n| n.until);
        let free = self.0.iter().position(|n| until(n) <= now);
        let oldest = || (0..LINES).min_by(|a, b| until(&self.0[*a]).total_cmp(&until(&self.0[*b])));
        if let Some(i) = free.or_else(oldest) {
            self.0[i] = Some(Note {
                text,
                ours,
                until: now + STAYS,
            });
        }
    }

    /// The lines to be seen: which one, its text, whether it is ours.
    fn shown(&self, now: f64) -> impl Iterator<Item = (usize, &str, bool)> {
        (self.0.iter().enumerate())
            .filter_map(|(i, n)| Some((i, n.as_ref()?)))
            .filter(move |(_, n)| n.until > now)
            .map(|(i, n)| (i, &n.text[..], n.ours))
    }

    pub fn draw(&self, font: &BitmapFont, (w, h): (f32, f32), now: f64) {
        for (i, text, ours) in self.shown(now) {
            let colour = if ours {
                TextColour::Yellow
            } else {
                TextColour::Green
            };
            let y = (h * 0.6).floor() + i as f32 * BitmapFont::H;
            font.draw(text, (w * 0.2).floor(), y, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::settings::ShipKind;

    #[test]
    fn kills_are_told_as_continuum_does() {
        let mut g = Game::new(sim::map::TileMap::empty());
        let a = g.world.add_player(ShipKind::Javelin, 1);
        let b = g.world.add_player(ShipKind::Spider, 2);
        g.names
            .extend([(a, "Ann".to_owned()), (b, "Bob".to_owned())]);
        let me = g.me;
        let my_name = g.player_name(me);
        for (id, bounty, flags) in [(a, 12, 0), (b, 30, 2), (me, 7, 0)] {
            let s = &mut g.world.players[id as usize].ship;
            (s.bounty, s.flags) = (bounty, flags);
        }
        let mut n = KillNotes::default();
        let kill = |g: &mut Game, n: &mut KillNotes, dead: u16, by: u16, now| {
            g.world.events.clear();
            g.world.kill(dead as usize, by);
            g.events = g.world.events.clone();
            n.see(g, now);
        };
        kill(&mut g, &mut n, a, b, 1.0);
        kill(&mut g, &mut n, b, me, 2.0);
        kill(&mut g, &mut n, me, a, 3.0);
        let all: Vec<_> = n.shown(3.0).collect();
        assert_eq!(all[0], (0, "Ann(12) killed by: Bob", false));
        // (His kill had raised his bounty by six.)
        let second = format!("Bob(36:2) killed by: {my_name}");
        assert_eq!(all[1], (1, &second[..], true));
        // (Ours, too.)
        let third = format!("{my_name}(13) killed by: Ann");
        assert_eq!(all[2], (2, &third[..], true));
        // Five seconds each; the others don't move up.
        assert_eq!(n.shown(6.5).map(|l| l.0).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(n.shown(8.0).count(), 0);
    }

    #[test]
    fn a_free_line_is_taken_first_then_the_oldest() {
        let mut n = KillNotes::default();
        for i in 0..LINES {
            n.add(format!("{i}"), false, i as f64 * 0.1);
        }
        n.add("new".into(), true, 1.0);
        let first = n.shown(1.0).next().unwrap();
        assert_eq!(first, (0, "new", true), "the oldest goes");
        // At 5.25 lines 1 and 2 are free again.
        n.add("next".into(), false, 5.25);
        assert_eq!(n.shown(5.25).find(|l| l.1 == "next").unwrap().0, 1);
    }
}
