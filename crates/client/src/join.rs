//! The join screen, after Continuum's (C nullspace `Game::RenderJoin`,
//! read for facts): black space with moving stars, the ship in the middle,
//! one line of blue text at 80 % of the height: "Connecting to server",
//! "Downloading level: N%" (only when there is a level to download),
//! "Entering arena". Ours (owner, 2026-11-29): the ship that just left the
//! hangar, with its engine trail, and stars streaking past with a faint
//! glowing trail.

use crate::art::{self, Art, Effect};
use crate::ui::{BitmapFont, TextColour};
use macroquad::prelude::*;
use sim::settings::ShipKind;

/// Phase lengths for the local zone (frames).
const CONNECTING: u32 = 60;
const DOWNLOADING: u32 = 80;
const ENTERING: u32 = 60;
/// The join screen fades in over the hangar (hundredths of a second).
pub const FADE_TICKS: u32 = 50;

/// The ship's speed through space on this screen (pixels per update).
const FLIGHT_SPEED: f32 = 1.5;

pub struct Join {
    ship: ShipKind,
    /// The zone being joined (index in the zone list).
    zone: usize,
    tick: u32,
    /// How far the ship has flown (up the screen).
    flown: f32,
    /// Exhaust puffs as in the game: (x, y in the ship's flight, speed
    /// down, updates left). y grows downward; the ship is at `-flown`.
    pub puffs: Vec<(f32, f32, f32, u32)>,
    puff_cooldown: u32,
    /// Going to the ship settings editor with this set (name, file)
    /// instead of a zone.
    ship_settings: Option<(String, std::path::PathBuf)>,
    /// Going into the arena builder with this (Engineering > Arena builder).
    arena: Option<Box<crate::arena_builder::Start>>,
    /// Going to a game mode or arena graphics workspace.
    mode_workspace: Option<crate::mode_builder::Workspace>,
    /// Which arena of a zone of several arenas (0: the main arena).
    arena_index: usize,
    /// Into a LAN beacon; true until it has let us in.
    lan: Option<bool>,
    /// Said instead of our own line (a LAN zone's download).
    pub line: Option<String>,
    /// How far that is, from 0 to 1.
    pub bar: Option<f32>,
    /// To another arena of the zone we're in.
    arena_change: bool,
    /// Time for the stars, which never wait.
    sky: u32,
}

impl Join {
    /// Joining the local test zone: the map and settings "load" from disk
    /// in a blink, so each line is held long enough to be seen.
    pub fn local(ship: ShipKind, zone: usize) -> Self {
        Self {
            ship,
            zone,
            tick: 0,
            flown: 0.0,
            puffs: Vec::new(),
            puff_cooldown: 0,
            ship_settings: None,
            arena: None,
            arena_index: 0,
            mode_workspace: None,
            lan: None,
            line: None,
            bar: None,
            arena_change: false,
            sky: 0,
        }
    }

    /// Joining a LAN beacon: "Connecting to server" until it lets us in.
    pub fn lan(ship: ShipKind) -> Self {
        Self {
            lan: Some(true),
            ..Self::local(ship, 0)
        }
    }

    pub fn is_lan(&self) -> bool {
        self.lan.is_some()
    }

    /// The beacon let us in (what there was to download is here).
    pub fn connected(&mut self) {
        self.lan = Some(false);
        self.tick = CONNECTING + DOWNLOADING;
    }

    /// Going to a workspace that starts with our ship on an empty map.
    pub fn mode_workspace(ship: ShipKind, workspace: crate::mode_builder::Workspace) -> Self {
        Self {
            mode_workspace: Some(workspace),
            ..Self::local(ship, 0)
        }
    }

    pub fn workspace(&self) -> Option<crate::mode_builder::Workspace> {
        self.mode_workspace
    }

    /// Joining arena `arena` of zone `zone` (a zone of several arenas).
    pub fn local_arena(ship: ShipKind, zone: usize, arena: usize) -> Self {
        Self {
            arena_index: arena,
            arena_change: true,
            ..Self::local(ship, zone)
        }
    }

    /// The arena to go to, when it is another one of the zone we're in.
    pub fn other_arena(&self) -> Option<usize> {
        self.arena_change.then_some(self.arena_index)
    }

    /// Which arena of the zone this joins.
    pub fn arena_index(&self) -> usize {
        self.arena_index
    }

    /// Going to the ship settings editor's preview arena for set `name`.
    pub fn ship_settings(ship: ShipKind, name: String, file: std::path::PathBuf) -> Self {
        Self {
            ship_settings: Some((name, file)),
            ..Self::local(ship, 0)
        }
    }

    /// Going into the arena builder with `start`.
    pub fn arena(ship: ShipKind, start: crate::arena_builder::Start) -> Self {
        Self {
            arena: Some(Box::new(start)),
            ..Self::local(ship, 0)
        }
    }

    /// What the arena builder starts with, if this goes there.
    pub fn arena_start(&self) -> Option<&crate::arena_builder::Start> {
        self.arena.as_deref()
    }

    /// The set being opened, if this goes to the ship settings editor.
    pub fn ship_settings_file(&self) -> Option<(&str, &std::path::Path)> {
        self.ship_settings
            .as_ref()
            .map(|(n, f)| (n.as_str(), f.as_path()))
    }

    pub fn ship(&self) -> ShipKind {
        self.ship
    }

    pub fn zone(&self) -> usize {
        self.zone
    }

    /// `ticks` hundredths of a second have passed; true when the zone has
    /// been entered.
    pub fn update(&mut self, ticks: u32) -> bool {
        use crate::combat::{PUFF_COOLDOWN, PUFF_DURATION, PUFF_MOVE, PUFF_TICKS_PER_FRAME};
        // Engine trail, the game's own rules (`Effects::exhaust`): a puff
        // every 8 updates behind the ship, pushed back and slowing, while
        // the ship flies on.
        for _ in 0..ticks.min(2000) {
            self.flown += FLIGHT_SPEED;
            for p in &mut self.puffs {
                p.3 = p.3.saturating_sub(1);
                let elapsed = PUFF_DURATION - p.3;
                if elapsed < PUFF_MOVE && p.3 % PUFF_TICKS_PER_FRAME == 0 {
                    p.1 += p.2 * PUFF_TICKS_PER_FRAME as f32;
                    p.2 /= 2.0;
                }
            }
            self.puffs.retain(|p| p.3 > 0);
            self.puff_cooldown = self.puff_cooldown.saturating_sub(1);
            if self.puff_cooldown == 0 {
                self.puff_cooldown = PUFF_COOLDOWN;
                // Behind the ship; pushed back at 3.2, plus the ship's own
                // speed (forward, i.e. up).
                self.puffs
                    .push((0.0, -self.flown + 15.0, 3.2 - FLIGHT_SPEED, PUFF_DURATION));
            }
        }
        self.tick += ticks;
        self.sky += ticks;
        if self.lan == Some(true) {
            self.tick = self.tick.min(CONNECTING - 1);
        }
        self.tick >= CONNECTING + DOWNLOADING + ENTERING
    }

    /// How far the screen has faded in (0 to 1).
    pub fn fade(&self) -> f32 {
        (self.tick as f32 / FADE_TICKS as f32).min(1.0)
    }

    /// The line of text under the ship.
    pub fn text(&self) -> Option<String> {
        if self.line.is_some() {
            return self.line.clone();
        }
        let t = self.tick;
        Some(if t < CONNECTING {
            "Connecting to server".to_owned()
        } else if t < CONNECTING + DOWNLOADING {
            let p = (t - CONNECTING) * 100 / (DOWNLOADING - 1);
            format!("Downloading level: {}%", p.min(100))
        } else {
            "Entering arena".to_owned()
        })
    }

    /// Draw (HUD pixels, after `view::ui_layer()`).
    pub fn draw(
        &self,
        art: &Art,
        ships_tex: &Texture2D,
        nightwasp_tex: &Texture2D,
        effect_tex: &[Texture2D],
        font: &BitmapFont,
    ) {
        let (w, h) = (crate::view::ui_w(), crate::view::ui_h());
        let fade = self.fade();
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, fade));
        // Stars streaking down past the ship, each with a fading trail and
        // a faint glow.
        for i in 0..140u32 {
            let hash = i.wrapping_mul(2_654_435_761);
            let speed = 1.0 + (hash % 7) as f32 * 0.9;
            let x = (hash % 10_007) as f32 / 10_007.0 * w;
            let y0 = ((hash >> 8) % 10_007) as f32 / 10_007.0 * h;
            let y = (y0 + speed * self.sky as f32 * 1.6) % (h + 40.0) - 20.0;
            let b = 0.35 + (hash % 5) as f32 * 0.12;
            let trail = 6.0 + speed * 2.4;
            for k in 0..trail as u32 {
                let a = b * (1.0 - k as f32 / trail) * 0.5;
                draw_rectangle(
                    x.round(),
                    (y - k as f32).round(),
                    1.0,
                    1.0,
                    Color::new(0.6, 0.7, 1.0, a),
                );
            }
            draw_rectangle(
                x.round() - 1.0,
                y.round() - 1.0,
                3.0,
                3.0,
                Color::new(0.5, 0.6, 1.0, b * 0.18 * fade),
            );
            draw_rectangle(
                x.round(),
                y.round(),
                1.0,
                1.0,
                Color::new(b, b, b + 0.1, fade),
            );
        }
        // The ship in the middle, facing up, with exhaust puffs behind.
        let (cx, cy) = ((w / 2.0).round(), (h / 2.0).round());
        let ex = art.effect(Effect::Exhaust);
        let ei = Effect::ALL
            .iter()
            .position(|e| *e == Effect::Exhaust)
            .unwrap();
        for &(px, py, _, remaining) in &self.puffs {
            use crate::combat::{PUFF_DURATION, PUFF_MOVE, PUFF_TICKS_PER_FRAME};
            let elapsed = PUFF_DURATION - remaining;
            let moved = elapsed.min(PUFF_MOVE) as f32 / PUFF_MOVE as f32;
            let spread = 3.0 + moved * 4.0;
            let frame = (elapsed / PUFF_TICKS_PER_FRAME).min(18);
            let (sx, sy, sw, sh) = ex.frame_rect(frame);
            let y = cy + py + self.flown;
            for x in [cx + px - spread, cx + px + spread] {
                draw_texture_ex(
                    &effect_tex[ei],
                    (x - sw as f32 / 2.0).trunc(),
                    (y - sh as f32 / 2.0).trunc(),
                    Color::new(1.0, 1.0, 1.0, fade),
                    DrawTextureParams {
                        source: Some(Rect::new(sx as f32, sy as f32, sw as f32, sh as f32)),
                        ..Default::default()
                    },
                );
            }
        }
        let index = ShipKind::ALL
            .iter()
            .position(|k| *k == self.ship)
            .unwrap_or(0) as u32;
        let (tex, (sx, sy, sw, sh)) = if self.ship == ShipKind::Nightwasp {
            let f = (art.nightwasp.width / 10).max(1);
            (nightwasp_tex, (0, 0, f, f))
        } else {
            (ships_tex, art::ship_rect(art.ship_frame().max(1), index, 0))
        };
        draw_texture_ex(
            tex,
            cx - 18.0,
            cy - 18.0,
            Color::new(1.0, 1.0, 1.0, fade),
            DrawTextureParams {
                source: Some(Rect::new(sx as f32, sy as f32, sw as f32, sh as f32)),
                dest_size: Some(vec2(36.0, 36.0)),
                ..Default::default()
            },
        );
        if let Some(t) = self.text() {
            let x = (w / 2.0 - t.len() as f32 * BitmapFont::W / 2.0).round();
            font.draw_faded(&t, x, (h * 0.8).round(), TextColour::Blue, fade);
            if let Some(done) = self.bar {
                use look::widgets::{progress_bar, BAR_BLOCKS, BAR_STEP};
                let x = (w - BAR_BLOCKS as f32 * BAR_STEP) / 2.0;
                progress_bar(x.round(), (h * 0.8).round() + 18.0, BAR_BLOCKS, done);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ship_settings_join_keeps_the_file() {
        let p = std::path::PathBuf::from("conf/x/x.conf");
        let j = Join::ship_settings(ShipKind::Warbird, "x".into(), p.clone());
        assert_eq!(j.ship_settings_file(), Some(("x", p.as_path())));
        assert_eq!(j.ship(), ShipKind::Warbird);
        assert_eq!(Join::local(ShipKind::Shark, 1).ship_settings_file(), None);
    }

    #[test]
    fn local_phases_in_order() {
        let mut j = Join::local(ShipKind::Warbird, 0);
        let mut texts: Vec<String> = Vec::new();
        let mut last_percent = 0;
        let mut ticks = 0;
        loop {
            let t = j.text().unwrap();
            if let Some(p) = t
                .strip_prefix("Downloading level: ")
                .and_then(|r| r.trim_end_matches('%').parse::<u32>().ok())
            {
                assert!(p >= last_percent, "percent went down");
                last_percent = p;
            }
            if texts.last() != Some(&t) {
                texts.push(t);
            }
            ticks += 1;
            if j.update(1) {
                break;
            }
            assert!(ticks < 1000);
        }
        assert_eq!(ticks, 200);
        assert_eq!(texts.first().unwrap(), "Connecting to server");
        assert_eq!(texts[1], "Downloading level: 0%");
        assert!(texts.contains(&"Downloading level: 100%".to_owned()));
        assert_eq!(texts.last().unwrap(), "Entering arena");
        assert_eq!(j.ship(), ShipKind::Warbird);
    }

    #[test]
    fn engine_trail_like_the_game() {
        // Puffs are left behind at the game's rate and fall away behind
        // the ship (down the screen) as it flies on.
        let mut j = Join::local(ShipKind::Warbird, 0);
        j.update(1);
        assert_eq!(j.puffs.len(), 1);
        j.update(crate::combat::PUFF_COOLDOWN * 3);
        assert!(j.puffs.len() >= 3);
        let (first, last) = (j.puffs[0].1, j.puffs[j.puffs.len() - 1].1);
        assert!(first > last, "older puffs are further behind");
        j.update(1000);
        assert!(
            j.puffs.len()
                <= (crate::combat::PUFF_DURATION / crate::combat::PUFF_COOLDOWN + 1) as usize
        );
    }

    #[test]
    fn fades_in() {
        let mut j = Join::local(ShipKind::Warbird, 0);
        assert_eq!(j.fade(), 0.0);
        j.update(FADE_TICKS / 2);
        assert_eq!(j.fade(), 0.5);
        j.update(FADE_TICKS);
        assert_eq!(j.fade(), 1.0);
    }

    #[test]
    fn counts_time_not_frames() {
        let mut j = Join::local(ShipKind::Warbird, 0);
        assert!(!j.update(0));
        assert!(!j.update(199));
        assert!(j.update(1));
    }

    #[test]
    fn a_lan_beacon_is_waited_for() {
        let mut j = Join::lan(ShipKind::Warbird);
        assert!(!j.update(5000));
        assert_eq!(j.text().as_deref(), Some("Connecting to server"));
        j.connected();
        assert_eq!(j.text().as_deref(), Some("Entering arena"));
        assert!(!j.update(1));
        assert!(j.update(ENTERING));
    }
}
