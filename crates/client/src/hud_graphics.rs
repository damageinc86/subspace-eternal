//! A game mode's screen pictures (its picture pack): drawn in the HUD at
//! their own size, where the pack places them, while the mode's rules
//! switch them on (`modes::turf::Runner::screen_objects`).

use crate::library::PackFiles;
use macroquad::prelude::*;
use modes::pack::Anchor;
use std::collections::BTreeMap;

/// Where the `energy` anchor starts down the screen: Continuum's place
/// just under the energy bar (the timer's digits are 4 below it, at y 27,
/// on the owner's Continuum screenshot).
const ENERGY_Y: f32 = 23.0;

/// The top of a countdown's digits: 4 under the energy anchor, as the
/// Trench Wars pack places them.
pub fn counter_top() -> f32 {
    ENERGY_Y + 4.0
}

/// The point an anchor measures from, in HUD pixels, for a HUD `w` by `h`.
/// Centre-based anchors use the middle column rounded down, as the
/// original client. Anchors for parts of the screen not matched yet
/// (stats box, specials, chat, radar, weapons) measure from the top-left.
pub fn anchor_origin(a: Anchor, w: f32, h: f32) -> (f32, f32) {
    let cx = (w / 2.0).floor();
    match a {
        Anchor::Centre => (cx, (h / 2.0).floor()),
        Anchor::Energy => (cx, ENERGY_Y),
        Anchor::BottomRight => (w, h),
        _ => (0.0, 0.0),
    }
}

/// The team whose view of the mode's pictures a player gets: their own,
/// or for a spectator no team at all (the Trench Wars bot showed watchers
/// the other team's view: blue chevrons, DEFEAT; owner, 2026-12-02).
pub fn viewer_team(p: &sim::player::Player) -> u16 {
    if p.spectating {
        u16::MAX
    } else {
        p.frequency
    }
}

/// Whether a picture switched on at `on_since` still shows at `tick`:
/// `show_time` is in 1/10 s, 0 = until switched off.
pub fn shown(on_since: u64, show_time: u16, tick: u64) -> bool {
    show_time == 0 || tick.saturating_sub(on_since) < show_time as u64 * 10
}

/// The animation frame at `tick` of `frames` frames that take `frame_time`
/// (1/100 s) for one run through, started at `since`.
pub fn frame(frames: u32, frame_time: u16, since: u64, tick: u64) -> u32 {
    if frames <= 1 || frame_time == 0 {
        return 0;
    }
    let t = tick.saturating_sub(since) % frame_time as u64;
    (t * frames as u64 / frame_time as u64) as u32
}

/// The pictures of one pack, ready to draw, and when each number came on.
pub struct HudGraphics {
    /// The pack's library name (to notice a change of zone).
    pub name: Option<String>,
    pack: modes::pack::Pack,
    textures: BTreeMap<String, Texture2D>,
    on_since: BTreeMap<u16, u64>,
}

impl HudGraphics {
    /// No pictures.
    pub fn none() -> Self {
        Self {
            name: None,
            pack: Default::default(),
            textures: BTreeMap::new(),
            on_since: BTreeMap::new(),
        }
    }

    /// Load the pack's pictures (pure black see-through). Returns notices
    /// naming pictures that are missing or can't be read; their numbers
    /// are skipped.
    pub fn new(name: &str, files: &PackFiles) -> (Self, Vec<String>) {
        let mut textures = BTreeMap::new();
        let mut notices = Vec::new();
        for pic in files.pack.pictures() {
            let img = files.files.get(pic).and_then(|b| crate::art::decode(b));
            match img {
                Some(mut img) => {
                    img.black_to_transparent();
                    let t = Texture2D::from_rgba8(img.width as u16, img.height as u16, &img.pixels);
                    t.set_filter(FilterMode::Nearest);
                    textures.insert(pic.to_owned(), t);
                }
                None => notices.push(format!(
                    "Picture pack \"{name}\": the picture {pic} is missing or can't be read."
                )),
            }
        }
        let g = Self {
            name: Some(name.to_owned()),
            pack: files.pack.clone(),
            textures,
            on_since: BTreeMap::new(),
        };
        (g, notices)
    }

    /// The numbers switched on now: remember when each came on.
    pub fn update(&mut self, visible: &[u16], tick: u64) {
        self.on_since.retain(|id, _| visible.contains(id));
        for &id in visible {
            self.on_since.entry(id).or_insert(tick);
        }
    }

    /// Draw what is on (call in the HUD layer), lowest layer first.
    pub fn draw(&self, tick: u64) {
        let (w, h) = (crate::view::ui_w(), crate::view::ui_h());
        let mut objs: Vec<_> = self
            .pack
            .objects
            .iter()
            .filter_map(|o| self.on_since.get(&o.id).map(|&since| (o, since)))
            .filter(|(o, since)| shown(*since, o.show_time, tick))
            .collect();
        objs.sort_by_key(|(o, _)| o.layer);
        for (o, since) in objs {
            let Some(t) = self.textures.get(&o.picture) else {
                continue;
            };
            let (fx, fy) = (o.frames_x.max(1) as f32, o.frames_y.max(1) as f32);
            let (fw, fh) = ((t.width() / fx).floor(), (t.height() / fy).floor());
            let n = frame(
                o.frames_x as u32 * o.frames_y as u32,
                o.frame_time,
                since,
                tick,
            );
            let (col, row) = (n % o.frames_x.max(1) as u32, n / o.frames_x.max(1) as u32);
            let x = anchor_origin(o.x_anchor, w, h).0 + o.x as f32;
            let y = anchor_origin(o.y_anchor, w, h).1 + o.y as f32;
            draw_texture_ex(
                t,
                x,
                y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(col as f32 * fw, row as f32 * fh, fw, fh)),
                    ..Default::default()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_anchor_is_under_the_energy_bar() {
        assert_eq!(anchor_origin(Anchor::Energy, 1024.0, 768.0), (512.0, 23.0));
        assert_eq!(anchor_origin(Anchor::Energy, 1023.0, 768.0), (511.0, 23.0));
        let (x, _) = anchor_origin(Anchor::Centre, 1024.0, 768.0);
        assert_eq!(x - 68.0, 444.0, "the timer's first digit");
        assert_eq!(anchor_origin(Anchor::TopLeft, 1024.0, 768.0), (0.0, 0.0));
        assert_eq!(
            anchor_origin(Anchor::BottomRight, 1024.0, 768.0),
            (1024.0, 768.0)
        );
    }

    #[test]
    fn spectators_see_the_other_team_view() {
        let mut w = sim::world::World::new(sim::map::TileMap::empty());
        let id = w.add_player(sim::settings::ShipKind::Warbird, 1);
        assert_eq!(viewer_team(&w.players[id as usize]), 1);
        w.spectate(id, true);
        assert_eq!(viewer_team(&w.players[id as usize]), u16::MAX);
    }

    #[test]
    fn show_time_and_frames() {
        assert!(shown(100, 50, 599));
        assert!(!shown(100, 50, 600));
        assert!(shown(100, 0, 10_000));
        assert_eq!(frame(2, 100, 0, 49), 0);
        assert_eq!(frame(2, 100, 0, 50), 1);
        assert_eq!(frame(2, 100, 0, 100), 0);
        assert_eq!(frame(1, 0, 0, 77), 0);
    }
}
