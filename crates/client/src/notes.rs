//! Short messages over the game, as SubSpace and Continuum show them (owner,
//! 2026-12-31): who killed whom, in yellow if it was about us; why a key did
//! nothing ("Not enough energy to attach."), in yellow; what a green was.
//!
//! The words are Continuum's own. Place, time, colours and the choice of the
//! line follow nullspace's `NotificationSystem` and
//! `PlayerManager::OnPlayerDeath` (MIT licence, Copyright (c) 2021
//! plushmonkey). `?kill`, `?enter` and `?leave` say where their messages go:
//! "in chat area, center, or neither" (Continuum's help).

use crate::chat::Chat;
use crate::commands::Place;
use crate::game::Game;
use crate::ui::{BitmapFont, TextColour};
use sim::world::Event;

const LINES: usize = 7;
/// Seconds a line stays.
const STAYS: f64 = 5.0;

#[derive(Clone)]
struct Note {
    text: String,
    colour: TextColour,
    until: f64,
}

#[derive(Default)]
pub struct Notes([Option<Note>; LINES]);

/// The line of a kill, as it is now.
fn line(game: &Game, player: u16, killer: u16) -> String {
    let (bounty, flags) = (game.world.players.get(player as usize))
        .map_or((0, 0), |p| (p.bounty_at_death, p.flags_at_death));
    let (dead, by) = (game.player_name(player), game.player_name(killer));
    if flags > 0 {
        format!("{dead}({bounty}:{flags}) killed by: {by}")
    } else {
        format!("{dead}({bounty}) killed by: {by}")
    }
}

impl Notes {
    /// What happened in this frame, at `now` (seconds). `kills`: where their
    /// messages go.
    pub fn see(&mut self, game: &Game, kills: Place, chat: &mut Chat, now: f64) {
        let me = game.me;
        for (text, colour) in std::mem::take(&mut chat.middle) {
            self.add(text, colour, now);
        }
        for e in &game.events {
            match e {
                Event::Killed { player, killer } => {
                    let text = line(game, *player, *killer);
                    let colour = match *player == me || *killer == me {
                        true => TextColour::Yellow,
                        false => TextColour::Green,
                    };
                    chat.place(kills, text, colour);
                }
                Event::Notice { player, text } if *player == me => {
                    chat.place(Place::Middle, text.clone(), TextColour::Yellow);
                }
                // (Continuum's words.)
                Event::AntiwarpEngaged { player, by } if *player == me => {
                    let text = format!("AntiWarp engaged by: {}", game.player_name(*by));
                    chat.place(Place::Middle, text, TextColour::Yellow);
                }
                // Why F7 didn't attach.
                Event::AttachRefused { player, reason }
                    if *player == me && !reason.message().is_empty() =>
                {
                    let text = reason.message().to_owned();
                    chat.place(Place::Middle, text, TextColour::Yellow);
                }
                Event::PrizeTaken {
                    player,
                    prize,
                    negative,
                    at_limit,
                    ..
                } if *player == me => {
                    let text = prize.message(*negative);
                    if !text.is_empty() {
                        let limit = match (at_limit, negative) {
                            (true, false) => " MAX",
                            (true, true) => " MIN",
                            _ => "",
                        };
                        chat.place(Place::Middle, format!("{text}{limit}"), TextColour::Green);
                    }
                }
                _ => {}
            }
        }
        for (text, colour) in std::mem::take(&mut chat.middle) {
            self.add(text, colour, now);
        }
    }

    /// On the first line that is free, else in place of the oldest.
    fn add(&mut self, text: String, colour: TextColour, now: f64) {
        let until = |n: &Option<Note>| n.as_ref().map_or(0.0, |n| n.until);
        let free = self.0.iter().position(|n| until(n) <= now);
        let oldest = || (0..LINES).min_by(|a, b| until(&self.0[*a]).total_cmp(&until(&self.0[*b])));
        if let Some(i) = free.or_else(oldest) {
            self.0[i] = Some(Note {
                text,
                colour,
                until: now + STAYS,
            });
        }
    }

    /// The lines to be seen: which one, its text, its colour.
    fn shown(&self, now: f64) -> impl Iterator<Item = (usize, &str, TextColour)> {
        (self.0.iter().enumerate())
            .filter_map(|(i, n)| Some((i, n.as_ref()?)))
            .filter(move |(_, n)| n.until > now)
            .map(|(i, n)| (i, &n.text[..], n.colour))
    }

    pub fn draw(&self, font: &BitmapFont, (w, h): (f32, f32), now: f64) {
        for (i, text, colour) in self.shown(now) {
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
        let mut n = Notes::default();
        let kill = |g: &mut Game, n: &mut Notes, dead: u16, by: u16, now| {
            g.world.events.clear();
            g.world.kill(dead as usize, by);
            g.events = g.world.events.clone();
            n.see(g, Place::Middle, &mut Chat::default(), now);
        };
        kill(&mut g, &mut n, a, b, 1.0);
        kill(&mut g, &mut n, b, me, 2.0);
        kill(&mut g, &mut n, me, a, 3.0);
        let all: Vec<_> = n.shown(3.0).collect();
        assert_eq!(all[0], (0, "Ann(12) killed by: Bob", TextColour::Green));
        // (His kill had raised his bounty by six.)
        let second = format!("Bob(36:2) killed by: {my_name}");
        assert_eq!(all[1], (1, &second[..], TextColour::Yellow));
        // (Ours, too.)
        let third = format!("{my_name}(13) killed by: Ann");
        assert_eq!(all[2], (2, &third[..], TextColour::Yellow));
        // Five seconds each; the others don't move up.
        assert_eq!(n.shown(6.5).map(|l| l.0).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(n.shown(8.0).count(), 0);
    }

    #[test]
    fn a_free_line_is_taken_first_then_the_oldest() {
        let mut n = Notes::default();
        for i in 0..LINES {
            n.add(format!("{i}"), TextColour::Green, i as f64 * 0.1);
        }
        n.add("new".into(), TextColour::Yellow, 1.0);
        let first = n.shown(1.0).next().unwrap();
        assert_eq!(first, (0, "new", TextColour::Yellow), "the oldest goes");
        // At 5.25 lines 1 and 2 are free again.
        n.add("next".into(), TextColour::Green, 5.25);
        assert_eq!(n.shown(5.25).find(|l| l.1 == "next").unwrap().0, 1);
    }

    /// Owner, 2026-12-31: notices are here, not in the chat.
    #[test]
    fn notices_and_greens_are_shown_over_the_game() {
        let mut g = Game::new(sim::map::TileMap::empty());
        let (me, other) = (g.me, g.world.add_player(ShipKind::Javelin, 1));
        let refused = |player| Event::AttachRefused {
            player,
            reason: sim::attach::AttachRefusal::LowEnergy,
        };
        let green = Event::PrizeTaken {
            player: me,
            prize: sim::prize::Prize::Repel,
            negative: false,
            at_limit: true,
            shared: false,
        };
        g.names.push((other, "Ann".into()));
        let warp = Event::AntiwarpEngaged {
            player: me,
            by: other,
        };
        // (Attaching: that says it already.)
        let attach = Event::AttachRefused {
            player: me,
            reason: sim::attach::AttachRefusal::Antiwarped,
        };
        g.events = vec![refused(other), refused(me), green, warp, attach];
        let (mut n, mut chat) = (Notes::default(), Chat::default());
        n.see(&g, Place::Middle, &mut chat, 1.0);
        let all: Vec<_> = n.shown(1.0).map(|l| (l.1, l.2)).collect();
        assert_eq!(all[0], ("Not enough energy to attach.", TextColour::Yellow));
        assert!(all[1].0.ends_with(" MAX") && all[1].1 == TextColour::Green);
        assert_eq!(all[2], ("AntiWarp engaged by: Ann", TextColour::Yellow));
        assert_eq!((all.len(), chat.messages.len()), (3, 0));
    }

    /// `?kill`: in the chat, in the middle, or nowhere.
    #[test]
    fn kills_go_where_they_are_wanted() {
        let mut g = Game::new(sim::map::TileMap::empty());
        let a = g.world.add_player(ShipKind::Javelin, 1);
        g.events = vec![Event::Killed {
            player: a,
            killer: g.me,
        }];
        for (place, middle, lines) in [
            (Place::Middle, 1, 0),
            (Place::Chat, 0, 1),
            (Place::Nowhere, 0, 0),
        ] {
            let (mut n, mut chat) = (Notes::default(), Chat::default());
            n.see(&g, place, &mut chat, 1.0);
            assert_eq!((n.shown(1.0).count(), chat.messages.len()), (middle, lines));
        }
    }
}
