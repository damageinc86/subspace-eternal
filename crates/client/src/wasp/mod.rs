//! Killer Wasp on the screen (owner, 2026-12-29): team colours and
//! placeholder pictures, the bar on top, the window where everybody picks a
//! role, and the sounds. Everything is drawn from the mode's
//! [`View`]; other game modes never get here.

mod art;
mod ground;
mod hud;
mod nest;
mod roster;
mod station;

use crate::game::Game;
use crate::sound::{Sfx, Sounds};
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;
use modes::wasp::game::{Phase, PodView, View};
use sim::duty::StrikeKind;

/// Each team's colour, the darker or lighter one with it, and its name.
pub const TEAM: [Color; 2] = [
    Color::new(1.0, 0.43, 0.0, 1.0),
    Color::new(0.27, 0.8, 1.0, 1.0),
];
pub const ACCENT: [Color; 2] = [
    Color::new(1.0, 0.89, 0.7, 1.0),
    Color::new(0.08, 0.37, 1.0, 1.0),
];
pub const NAME: [&str; 2] = ["ORANGE", "BLUE"];

fn faded(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// How loud the freighter is on its rails (owner, 2026-12-30): as hard as it is
/// pushed, and softer with the distance (`near`: 1 beside it, 0 out of earshot).
fn rumble(engines: &[art::Engines; 2], near: f32) -> f32 {
    0.9 * engines[0].power.max(engines[1].power) * near * near
}

/// A round was won, and with it the match.
fn match_won(old: &View, new: &View) -> bool {
    let rounds = |v: &View| v.rounds[0] + v.rounds[1];
    new.phase == Phase::Idle && old.phase != Phase::Idle && rounds(new) > rounds(old)
}

/// Where a nugget has just been knocked away.
fn knocks(old: &View, new: &View) -> Vec<(i64, i64)> {
    let loose = |v: &View| -> Vec<(i64, i64)> {
        v.pods
            .iter()
            .filter_map(|p| match *p {
                PodView::Flying(x, y, true) => Some((x, y)),
                _ => None,
            })
            .collect()
    };
    // (Two pictures of the same one lie close together.)
    let was = loose(old);
    let near = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs().max((a.1 - b.1).abs()) < 64_000;
    let mut now = loose(new);
    now.retain(|&n| !was.iter().any(|&w| near(w, n)));
    now
}

/// Flying nuggets leave a spark every few ticks; old ones go.
fn leave_sparks(sparks: &mut Vec<art::Spark>, v: &View, now: u64) {
    use art::Spark;
    // (The clock starts anew in a new arena.)
    sparks.retain(|s| s.since <= now && now - s.since < Spark::TICKS);
    let since = now - now % Spark::EVERY;
    if sparks.last().is_some_and(|s| s.since == since) {
        return;
    }
    sparks.extend(v.pods.iter().filter_map(|p| match *p {
        PodView::Flying(x, y, _) => Some(Spark {
            x: x as f32 / 1000.0,
            y: y as f32 / 1000.0,
            since,
        }),
        _ => None,
    }));
}

/// What the screen keeps of a Killer Wasp arena.
#[derive(Default)]
pub struct Screen {
    art: Option<art::WaspArt>,
    /// This frame's view; `None` in every other mode.
    view: Option<View>,
    /// The strikes seen on the last frame, by player.
    striking: Vec<bool>,
    /// Since when each player's mace swings.
    swings: Vec<Option<u64>>,
    /// The freighter's, by the team that pushes; and when they were last seen to.
    engines: [art::Engines; 2],
    seen: u64,
    /// Behind thrown nuggets.
    sparks: Vec<art::Spark>,
    /// `.join`: the window with the places is open in a match that is on.
    joining: bool,
    /// Our player id.
    me: u16,
}

/// The line that opens it.
pub fn is_join(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case(".join")
}

impl Screen {
    /// The ship pictures changed: colour them again.
    pub fn forget_pictures(&mut self) {
        self.art = None;
    }

    /// Once a frame, before drawing: read the mode and play what is new.
    pub fn update(&mut self, game: &Game, pictures: &crate::art::Art, sounds: &mut Sounds) {
        let Some(w) = game.mode.wasp().filter(|w| w.layout().is_some()) else {
            self.view = None;
            self.joining = false;
            self.striking.clear();
            self.sparks.clear();
            self.engines = Default::default();
            sounds.hold_at(Sfx::KwRumble, 0.0);
            return;
        };
        if self.art.is_none() {
            self.art = Some(art::WaspArt::new(pictures));
        }
        let new = w.view();
        let seated = new.seats.iter().flatten().any(|s| *s == Some(game.me));
        self.me = game.me;
        self.joining &= !w.may_enter() && !seated;
        if let Some(old) = &self.view {
            for sfx in news(old, &new, game.me) {
                sounds.play(sfx);
            }
            for at in knocks(old, &new) {
                sounds.play_at(Sfx::BallBounce, near_point(game, at));
            }
            for (a, b) in old.nests.iter().flatten().zip(new.nests.iter().flatten()) {
                if let Some(sfx) = nest::news(a.state, b.state) {
                    sounds.play_at(sfx, near_point(game, (b.x, b.y)));
                }
            }
            for (a, b) in old.stations.iter().zip(&new.stations) {
                if let Some(sfx) = station::news(a.inside.as_ref(), b.inside.as_ref()) {
                    sounds.play_at(sfx, near_point(game, (b.x, b.y)));
                }
            }
        }
        let ticks = game.tick.saturating_sub(self.seen);
        self.seen = game.tick;
        for t in 0..2 {
            // Pushed, and nobody blocks.
            let on = new
                .freighter
                .as_ref()
                .is_some_and(|f| f.dock[t].is_some() && f.dock[1 - t].is_none() && f.heat[t] == 0);
            self.engines[t].go(on, ticks);
        }
        sounds.hold_at(
            Sfx::KwRumble,
            new.freighter
                .as_ref()
                .map_or(0.0, |f| rumble(&self.engines, near_point(game, (f.x, f.y)))),
        );
        leave_sparks(&mut self.sparks, &new, game.tick);
        self.view = Some(new);
        let mut striking = vec![false; game.world.players.len()];
        self.swings.resize(striking.len(), None);
        for (i, on) in striking.iter_mut().enumerate() {
            let strike = game.world.duty(i as u16).and_then(|d| d.strike.as_ref());
            *on = strike.is_some();
            if let Some(s) = strike.filter(|s| s.kind == StrikeKind::Mace) {
                self.swings[i] = Some(game.tick.saturating_sub(s.age.into()));
            }
            if let (Some(s), false) = (strike, self.striking.get(i).copied().unwrap_or(false)) {
                let sfx = match s.kind {
                    StrikeKind::Dash => Sfx::KwDash,
                    StrikeKind::Laser => Sfx::KwLaser,
                    StrikeKind::Mace => Sfx::KwMace,
                    StrikeKind::Sword => Sfx::KwSword,
                };
                // The beam is heard wherever it passes.
                let from = strike
                    .and_then(|s| s.beam)
                    .map_or(near(game, i), |b| near_beam(game, b));
                sounds.play_at(sfx, from);
            }
        }
        self.striking = striking;
    }

    /// What lies under the ships.
    pub fn draw_under(&self, game: &Game, font: &BitmapFont, cam: (f32, f32)) {
        if let (Some(v), Some(a), Some(l)) = (
            &self.view,
            &self.art,
            game.mode.wasp().and_then(|w| w.layout()),
        ) {
            a.draw_under(v, l, font, cam, game, &self.sparks, &self.engines);
            a.draw_beams(game, cam);
            for (n, t, at) in nests(v, cam) {
                let queen = v.seats[t].first().copied().flatten();
                let alive = queen
                    .and_then(|id| game.world.players.get(id as usize))
                    .is_some_and(|p| p.in_game && !p.is_dead());
                a.nest.draw_under(a, n, t, at, alive, game.tick);
            }
        }
    }

    /// What lies over the ships: the front of the queens' pods.
    pub fn draw_over(&self, game: &Game, cam: (f32, f32)) {
        if let (Some(v), Some(a)) = (&self.view, &self.art) {
            for (n, t, at) in nests(v, cam) {
                a.nest.draw_over(a, n, t, at, game.tick);
            }
        }
    }

    /// Whether player `id` is a queen still growing in her pod.
    fn unborn(&self, id: u16) -> bool {
        self.view.as_ref().is_some_and(|v| {
            (0..2).any(|t| {
                v.seats[t].first() == Some(&Some(id))
                    && v.nests[t]
                        .iter()
                        .any(|n| matches!(n.state, modes::wasp::game::NestState::Growing(_)))
            })
        })
    }

    /// Player `id`'s ship at (`x`, `y`) on the screen, with all that belongs
    /// to it. False in other modes: draw it as ever.
    pub fn draw_ship(&self, game: &Game, id: u16, x: f32, y: f32) -> bool {
        if self.unborn(id) {
            return true;
        }
        match (&self.view, &self.art) {
            (Some(v), Some(a)) => {
                let swing = self.swings.get(id as usize).copied().flatten();
                let age = swing.map(|since| game.tick.saturating_sub(since));
                a.draw_ship(v, game, id, (x, y), age)
            }
            _ => false,
        }
    }

    /// Whether player `id` is shut in a station: his name isn't shown then.
    pub fn hides(&self, id: u16) -> bool {
        if self.unborn(id) {
            return true;
        }
        let inside = |s: &modes::wasp::game::StationView| s.inside.is_some_and(|i| i.player == id);
        self.view
            .as_ref()
            .is_some_and(|v| v.stations.iter().any(inside))
    }

    /// The bar on top, and the window where roles are picked.
    pub fn draw_hud(&self, game: &Game, font: &BitmapFont) {
        if let (Some(v), Some(a)) = (&self.view, &self.art) {
            if roster::shown(v.phase) {
                roster::draw(v, a, game, font, false);
                return;
            }
            hud::draw(v, a, game, font);
            if self.joining {
                roster::draw(v, a, game, font, true);
            } else if let Some(c) = v.claims.iter().find(|c| c.id == game.me) {
                let who = v.seats[c.team as usize].get(c.seat as usize).copied();
                let who = who
                    .flatten()
                    .map_or("a bot".into(), |id| game.player_name(id));
                let text = format!(
                    "You take {who}'s place for {} after its next death. (.join: another place)",
                    modes::wasp::game::TEAMS[c.team as usize % 2]
                );
                let x = (crate::view::ui_w() - BitmapFont::width(&text)) / 2.0;
                font.draw(&text, x.round(), 104.0, TextColour::Yellow);
            }
        }
    }

    /// The freighter, the stations and the queens on the radar.
    pub fn radar_marks(&self, game: &Game) -> Vec<crate::combat::Mark> {
        let Some(v) = &self.view else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for s in &v.stations {
            let c = s.owner.map_or(GRAY, |t| TEAM[t as usize % 2]);
            out.push(((s.x / 1000, s.y / 1000), c, 3.0));
        }
        if let Some(f) = &v.freighter {
            out.push(((f.x / 1000, f.y / 1000), WHITE, 5.0));
        }
        for t in 0..2 {
            let queen = v.seats[t].first().copied().flatten();
            let at = queen.and_then(|id| game.world.players.get(id as usize));
            if let Some(p) = at.filter(|p| p.in_game && !p.is_dead() && !p.left) {
                let c = TEAM[t];
                out.push(((p.ship.x / 1000, p.ship.y / 1000), c, 4.0));
            }
        }
        out
    }

    /// `.join`, F11 or a ship while watching: the places of the match that is
    /// on. The answer, if there is something to say instead.
    pub fn join(&mut self, game: &mut Game) -> Option<&'static str> {
        let w = game.mode.wasp()?;
        let seated = (w.view().seats.iter().flatten()).any(|s| *s == Some(game.me));
        match w.view().phase {
            Phase::Choosing(_) => Some("Click your role in the window."),
            Phase::Idle if game.spectating() => {
                game.toggle_spectate();
                None
            }
            Phase::Idle => Some("No match is on: type .startkw to start one."),
            _ if seated => Some("You have a role already."),
            _ => {
                self.joining = !self.joining;
                None
            }
        }
    }

    /// Whether the window where roles are picked has the mouse.
    pub fn takes_mouse(&self, mouse: (f32, f32)) -> bool {
        if self.joining {
            return true;
        }
        self.view.as_ref().is_some_and(|v| {
            roster::shown(v.phase) && {
                let l = roster::layout(crate::view::ui_w(), crate::view::ui_h(), v.seats[0].len());
                l.panel.contains(vec2(mouse.0, mouse.1))
            }
        })
    }

    /// What a click there tells the mode.
    pub fn click(&mut self, mouse: (f32, f32)) -> Option<String> {
        let v = self.view.as_ref()?;
        let l = roster::layout(crate::view::ui_w(), crate::view::ui_h(), v.seats[0].len());
        if self.joining {
            use roster::Spot;
            let hit = l.hit(mouse);
            let free = hit.filter(|&(t, s)| {
                let spot = roster::spot(v, self.me, t, s);
                matches!(spot, Spot::Empty | Spot::Bot | Spot::Mine)
            });
            // (Outside the window: closed.)
            self.joining = l.panel.contains(vec2(mouse.0, mouse.1)) && free.is_none();
            return free.map(|(t, s)| format!(".kwjoin {t} {s}"));
        }
        let (team, seat) = l.hit(mouse).filter(|_| roster::open(v.phase))?;
        Some(format!(".kwpick {team} {seat}"))
    }
}

/// The pods on the screen: each with its team and place there.
fn nests(
    v: &View,
    cam: (f32, f32),
) -> impl Iterator<Item = (&modes::wasp::game::NestView, usize, Vec2)> {
    let (w, h) = (crate::view::world_w(), crate::view::world_h());
    (0..2)
        .flat_map(|t| v.nests[t].iter().map(move |n| (n, t)))
        .map(move |(n, t)| {
            let at = crate::to_screen(cam, n.x as f32 / 1000.0, n.y as f32 / 1000.0);
            (n, t, Vec2::from(at))
        })
        .filter(move |(_, _, p)| p.x > -90.0 && p.y > -90.0 && p.x < w + 90.0 && p.y < h + 90.0)
}

/// How loud something at player `i` is (as weapons: nothing beyond a screen
/// and a half).
fn near(game: &Game, i: usize) -> f32 {
    let s = &game.world.players[i].ship;
    near_point(game, (s.x, s.y))
}

fn near_point(game: &Game, (x, y): (i64, i64)) -> f32 {
    let a = game.view_ship();
    let d = ((a.x - x) as f32).hypot((a.y - y) as f32) / 1000.0;
    (1.0 - d / 1200.0).clamp(0.0, 1.0)
}

/// The same for the nearest point of a laser beam.
fn near_beam(game: &Game, [a, b]: [(i64, i64); 2]) -> f32 {
    let me = game.view_ship();
    let v = |x: i64, y: i64| vec2(((x - me.x) / 1000) as f32, ((y - me.y) / 1000) as f32);
    let (a, b) = (v(a.0, a.1), v(b.0, b.1));
    let along = b - a;
    let t = (-a.dot(along) / along.length_squared().max(1.0)).clamp(0.0, 1.0);
    (1.0 - (a + along * t).length() / 1200.0).clamp(0.0, 1.0)
}

/// The sounds of what changed between two frames, for player `me`.
fn news(old: &View, new: &View, me: u16) -> Vec<Sfx> {
    let mut out = Vec::new();
    let was = |p: fn(&Phase) -> bool| p(&old.phase);
    if matches!(new.phase, Phase::Confirmed(_)) && !was(|p| matches!(p, Phase::Confirmed(_))) {
        out.push(Sfx::KwStart);
    }
    if matches!(new.phase, Phase::Playing(_)) && was(|p| matches!(p, Phase::Countdown(..))) {
        out.push(Sfx::KwGo);
    }
    if match_won(old, new) {
        out.push(Sfx::KwBell);
    }
    let rounds = |v: &View| v.rounds[0] + v.rounds[1];
    if matches!(new.phase, Phase::Between(_)) && rounds(new) > rounds(old) {
        out.push(Sfx::KwRound);
    }
    if !matches!(new.phase, Phase::Playing(_)) || !was(|p| matches!(p, Phase::Playing(_))) {
        return out;
    }
    let mine = |v: &View| v.pods.contains(&PodView::Carried(me));
    let inside = |v: &View| {
        v.stations
            .iter()
            .find_map(|s| s.inside.filter(|i| i.player == me))
    };
    if mine(new) && !mine(old) {
        out.push(Sfx::Prize);
    }
    // Left or right: only he needs to hear it.
    if let (Some(a), Some(b)) = (inside(old), inside(new)) {
        if a.pick != b.pick {
            out.push(Sfx::KwPick);
        }
    }
    let full = |v: &View| v.filled.iter().flatten().filter(|f| **f).count();
    if full(new) > full(old) {
        out.push(Sfx::Flag);
    }
    if old
        .stations
        .iter()
        .zip(&new.stations)
        .any(|(a, b)| a.owner != b.owner)
    {
        out.push(Sfx::MultiOn);
    }
    if let (Some(a), Some(b)) = (&old.freighter, &new.freighter) {
        for t in 0..2 {
            if a.dock[t].is_none() && b.dock[t].is_some() {
                out.push(Sfx::Catch);
            }
            // The coil starts to glow.
            if a.heat[t] == 0 && b.heat[t] > 0 {
                out.push(Sfx::Alarm);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> View {
        View {
            phase: Phase::Playing(1),
            filled: [vec![false; 12], vec![false; 12]],
            ..View::default()
        }
    }

    #[test]
    fn the_guitar_plays_once_when_the_roster_is_complete() {
        let at = |phase| View {
            phase,
            ..View::default()
        };
        let (a, b, c) = (
            at(Phase::Choosing(5)),
            at(Phase::Confirmed(350)),
            at(Phase::Confirmed(349)),
        );
        assert_eq!(news(&a, &b, 0), [Sfx::KwStart]);
        assert!(news(&b, &c, 0).is_empty());
    }

    #[test]
    fn a_won_round_has_its_own_sound() {
        let a = playing();
        let mut b = playing();
        (b.phase, b.rounds) = (Phase::Between(300), [1, 0]);
        assert_eq!(news(&a, &b, 0), [Sfx::KwRound]);
        assert!(news(&b, &b.clone(), 0).is_empty());
        // Nobody's round doesn't.
        b.rounds = [0, 0];
        assert!(news(&a, &b, 0).is_empty());
        (b.phase, b.rounds) = (Phase::Idle, [3, 0]);
        // The match's last one rings the bell; given up, nothing does.
        assert_eq!(news(&a, &b, 0), [Sfx::KwBell]);
        assert!(news(&b, &b.clone(), 0).is_empty());
        b.rounds = a.rounds;
        assert!(news(&a, &b, 0).is_empty());
    }

    #[test]
    fn the_freighter_rumbles_while_pushed_and_near_by() {
        let mut e: [art::Engines; 2] = Default::default();
        assert_eq!(rumble(&e, 1.0), 0.0);
        e[1].go(true, 20);
        let starting = rumble(&e, 1.0);
        e[1].go(true, 200);
        let full = rumble(&e, 1.0);
        assert!(0.0 < starting && starting < full && full <= 0.9);
        assert!(rumble(&e, 0.5) < full / 2.0 && rumble(&e, 0.0) == 0.0);
        e[1].go(false, 300);
        assert_eq!(rumble(&e, 1.0), 0.0);
    }

    #[test]
    fn what_happens_is_heard() {
        let a = playing();
        let mut b = playing();
        b.pods.push(PodView::Carried(3));
        b.filled[1][4] = true;
        assert_eq!(news(&a, &b, 3), [Sfx::Prize, Sfx::Flag]);
        // A knocked nugget once, where it is.
        let mut c = playing();
        c.pods.push(PodView::Flying(500_000, 500_000, false));
        assert!(knocks(&a, &c).is_empty());
        let mut d = playing();
        d.pods.push(PodView::Flying(498_000, 500_000, true));
        assert_eq!(knocks(&c, &d), [(498_000, 500_000)]);
        assert!(knocks(&d, &d.clone()).is_empty());
        // Somebody else's pod isn't.
        assert_eq!(news(&a, &b, 2), [Sfx::Flag]);
        assert!(news(&b, &b.clone(), 3).is_empty());
        // A new round clears the map with no sound but its own.
        let mut idle = b.clone();
        idle.phase = Phase::Countdown(500, false);
        assert_eq!(news(&idle, &a, 3), [Sfx::KwGo]);
    }
}
