//! "Game mode details" (owner, 2026-12-02): a small text button in the
//! zone opens a window like the F1 help with the zone's game mode, its
//! rules and details (from the mode file's `[Details]`), and the zone's
//! pieces.

use crate::game::Game;
use crate::ui::{tube_frame, wrap_text, BitmapFont, TextColour};
use macroquad::prelude::*;

const LABEL: &str = "Game mode details";
/// Characters per line in the window.
const WIDTH: usize = 64;

/// The window's lines (headings start with "# ").
pub fn lines(game: &Game) -> Vec<String> {
    let mut out = vec![
        format!("# {}", game.zone_name()),
        format!("Game mode: {}", game.mode_info.name),
    ];
    if let Some(z) = &game.zone_arenas {
        out.push(format!("Arena: {}", z.zone.arenas[z.current].name));
    } else if let Some((_, c)) = &game.zone {
        out.push(format!("Map: {}   Ship settings: {}", c.map, c.ships));
    }
    out.push(game.mode.status());
    out.push(String::new());
    let details = game.mode_info.details();
    if details.is_empty() {
        out.push("No extra rules in this zone.".into());
    }
    for d in details {
        out.extend(wrap_text(&d, WIDTH));
    }
    out.push(String::new());
    out.push("Click the button again (or press Esc) to close.".into());
    out
}

/// The button and its window.
#[derive(Default)]
pub struct ModeDetails {
    pub open: bool,
}

impl ModeDetails {
    /// Where the button sits (HUD pixels): just right of the energy bar
    /// at the top, in every game (owner, 2026-12-09).
    pub fn button_rect() -> Rect {
        Self::button_rect_for(crate::view::ui_w())
    }

    /// [`Self::button_rect`] on a HUD `ui_w` pixels wide. The bars are
    /// 35 % of the width, centred (`draw_energy`).
    pub fn button_rect_for(ui_w: f32) -> Rect {
        let w = LABEL.len() as f32 * BitmapFont::W + 10.0;
        let half = (ui_w as u32 / 2) as f32;
        let bar = (ui_w * 0.35) as u32 as f32;
        let right = half + (bar / 2.0).floor();
        Rect::new(right + 8.0, 6.0, w, BitmapFont::H + 6.0)
    }

    /// A click at `p` (HUD pixels): the button opens or closes the window,
    /// a click elsewhere closes it. Returns whether the click was used.
    pub fn click(&mut self, p: (f32, f32)) -> bool {
        if Self::button_rect().contains(vec2(p.0, p.1)) {
            self.open = !self.open;
            return true;
        }
        let was = self.open;
        self.open = false;
        was
    }

    pub fn draw(&self, game: &Game, font: &BitmapFont) {
        let b = Self::button_rect();
        let (mx, my) = crate::view::ui_mouse();
        let lit = self.open || b.contains(vec2(mx, my));
        tube_frame(
            b,
            if lit {
                Color::new(0.10, 0.35, 0.12, 0.95)
            } else {
                Color::new(0.02, 0.08, 0.03, 0.85)
            },
        );
        font.draw(LABEL, b.x + 5.0, b.y + 3.0, TextColour::Green);
        if !self.open {
            return;
        }
        let rows = lines(game);
        let (fw, fh) = (BitmapFont::W, BitmapFont::H);
        let width = rows
            .iter()
            .map(|r| BitmapFont::width(r))
            .fold(WIDTH as f32 * fw, f32::max);
        let ui_width = crate::view::ui_w();
        let w = (width + 12.0).min(ui_width);
        let columns = BitmapFont::columns(w - 12.0);
        let rows: Vec<_> = rows
            .iter()
            .flat_map(|r| {
                let (text, colour) = r
                    .strip_prefix("# ")
                    .map_or((r.as_str(), TextColour::White), |text| {
                        (text, TextColour::Pink)
                    });
                wrap_text(text, columns)
                    .into_iter()
                    .map(move |text| (text, colour))
            })
            .collect();
        let h = (rows.len() as f32 + 1.0) * fh + 8.0;
        let x = ((ui_width - w) / 2.0).floor();
        let y = 60.0;
        tube_frame(Rect::new(x, y, w, h), Color::new(0.02, 0.06, 0.03, 0.95));
        for (n, (text, colour)) in rows.iter().enumerate() {
            let ly = y + 6.0 + n as f32 * fh;
            font.draw(text, x + 6.0, ly, *colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::settings::ShipKind;

    #[test]
    fn the_button_sits_just_right_of_the_energy_bar() {
        // ui 1024 wide: the bars run 35 % of it, centred (to x 691).
        let b = ModeDetails::button_rect_for(1024.0);
        assert_eq!(b.x, 691.0 + 8.0);
        assert!(b.y + b.h <= 24.0, "level with the bar, above the display");
        assert!(
            b.x + b.w <= 1024.0 - 4.0 * 16.0,
            "clear of the energy number"
        );
    }

    #[test]
    fn details_name_the_arena() {
        use crate::zonecrate::{read_zone, write_zone, ArenaSource, ZoneArena};
        let lib = crate::library::Library::builtin();
        let c = read_zone(&write_zone(
            "My zone",
            &[ZoneArena {
                name: "SVS".into(),
                source: ArenaSource::Builtin("svs".into()),
                copy_of: None,
            }],
        ))
        .unwrap();
        let g = Game::from_crate("z", &c, &lib, ShipKind::Warbird, None).unwrap();
        let l = lines(&g);
        assert_eq!(l[0], "# My zone");
        assert_eq!(l[2], "Arena: svs");
    }

    #[test]
    fn game_mode_details_shows_mode_text() {
        let lib = crate::library::Library::builtin();
        let c = crate::zonecrate::parse(&lib.crates["trench"]).unwrap();
        let g = Game::from_crate("trench", &c, &lib, ShipKind::Spider, None).unwrap();
        let l = lines(&g);
        assert_eq!(l[0], "# Trench Wars test zone");
        assert_eq!(l[1], "Game mode: Trench Wars turf");
        assert!(l.iter().any(|x| x.contains("Map: trench")));
        assert!(l.iter().any(|x| x.contains("Terriers")), "{l:?}");
        assert!(l.iter().all(|x| x.len() <= WIDTH), "wrapped");
    }
}
