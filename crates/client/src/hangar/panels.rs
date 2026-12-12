//! The small windows that open in the hangar: a station's menu (its
//! tools; those not built yet say "Coming soon."), the Local VS. note, and
//! "Quit game?".

use crate::ui::{self, BitmapFont, MenuKeys, TextColour};
use macroquad::prelude::*;

/// What each station holds (owner, 2026-12-01: Workshop and Map Making
/// are part of Engineering), in the layout's station order.
pub fn station_entries(station: usize) -> &'static [&'static str] {
    const ENTRIES: [&[&str]; 4] = [
        &[
            "Ship settings editor",
            "Arena builder",
            "Game mode builder",
            "Game mode editor",
            "Bot set editor",
            "Map editor",
            "Tileset editor",
            "Pictures and objects",
            "Sectors",
            "Ship set importer and builder",
            "Sound pack importer and builder",
        ],
        &[
            "Pilot records",
            "Stats",
            "Screenshots",
            "Save recent gameplay video archive",
        ],
        &["Zone crate builder"],
        &["Live deployment", "Export beacon"],
    ];
    ENTRIES.get(station).copied().unwrap_or(&[])
}

/// An open hangar window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// A station's menu; `soon` shows "Coming soon." under the line.
    Station {
        index: usize,
        line: usize,
        soon: bool,
    },
    LocalVs,
    Quit {
        yes: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelResult {
    Stay,
    Close,
    QuitGame,
    /// Engineering > Bot set editor was chosen.
    OpenBotEditor,
    /// Engineering > Ship settings editor was chosen.
    OpenShipSettings,
    /// Engineering > Game mode editor was chosen.
    OpenModeEditor,
    /// Engineering > Arena builder was chosen.
    OpenArenaBuilder,
    /// Engineering > Game mode builder was chosen.
    OpenModeBuilder,
    /// Storage Depot > Zone crate builder.
    OpenZoneCrateBuilder,
}

/// Whether an entry opens a real tool (not "Coming soon.").
fn opens_bot_editor(station: usize, line: usize) -> bool {
    station == 0 && line == 4
}

/// Whether an entry is Engineering > Game mode builder (owner, 2026-12-10:
/// under Arena builder).
fn opens_mode_builder(station: usize, line: usize) -> bool {
    station == 0 && line == 2
}

/// Whether an entry is Engineering > Arena builder (owner, 2026-12-09:
/// above the Game mode editor).
fn opens_arena_builder(station: usize, line: usize) -> bool {
    station == 0 && line == 1
}

/// Whether an entry is Engineering > Game mode editor (owner, 2026-12-09:
/// directly under the settings editor).
fn opens_mode_editor(station: usize, line: usize) -> bool {
    station == 0 && line == 3
}

/// Whether an entry is Engineering > Ship settings editor.
fn opens_ship_settings(station: usize, line: usize) -> bool {
    station == 0 && line == 0
}

const NOTE_LOCAL_VS: &str = "Will be for LAN play.";
const SOON: &str = "Coming soon.";

impl Panel {
    pub fn station(index: usize) -> Self {
        Panel::Station {
            index,
            line: 0,
            soon: false,
        }
    }

    /// The mouse wheel moves a station's chosen line `rows` down
    /// (negative: up), as the arrow keys do (owner, 2026-12-09).
    pub fn wheel(&mut self, rows: i32) {
        if let Panel::Station { index, line, soon } = self {
            let n = station_entries(*index).len() as i64;
            let to = (*line as i64 + rows as i64).clamp(0, n - 1) as usize;
            if to != *line {
                *line = to;
                *soon = false;
            }
        }
    }

    /// One frame of keys.
    pub fn update(&mut self, k: &MenuKeys) -> PanelResult {
        if k.menu || k.back {
            return PanelResult::Close;
        }
        match self {
            Panel::Station { index, line, soon } => {
                let n = station_entries(*index).len();
                if k.up && *line > 0 {
                    *line -= 1;
                    *soon = false;
                }
                if k.down && *line + 1 < n {
                    *line += 1;
                    *soon = false;
                }
                if k.enter {
                    if *index == 2 && *line == 0 {
                        return PanelResult::OpenZoneCrateBuilder;
                    }
                    if opens_bot_editor(*index, *line) {
                        return PanelResult::OpenBotEditor;
                    }
                    if opens_ship_settings(*index, *line) {
                        return PanelResult::OpenShipSettings;
                    }
                    if opens_mode_editor(*index, *line) {
                        return PanelResult::OpenModeEditor;
                    }
                    if opens_mode_builder(*index, *line) {
                        return PanelResult::OpenModeBuilder;
                    }
                    if opens_arena_builder(*index, *line) {
                        return PanelResult::OpenArenaBuilder;
                    }
                    *soon = !*soon;
                }
                PanelResult::Stay
            }
            Panel::LocalVs => {
                if k.enter {
                    PanelResult::Close
                } else {
                    PanelResult::Stay
                }
            }
            Panel::Quit { yes } => {
                if k.left || k.right {
                    *yes = !*yes;
                }
                match (k.enter, *yes) {
                    (true, true) => PanelResult::QuitGame,
                    (true, false) => PanelResult::Close,
                    _ => PanelResult::Stay,
                }
            }
        }
    }

    /// A click on line `clicked` (as Enter on it would): a station's
    /// entry, or "Quit game?"'s Yes (0) / No (1).
    pub fn click_line(&mut self, clicked: usize) -> PanelResult {
        match self {
            Panel::Station { index, line, soon } => {
                if *index == 2 && clicked == 0 {
                    return PanelResult::OpenZoneCrateBuilder;
                }
                if opens_bot_editor(*index, clicked) {
                    return PanelResult::OpenBotEditor;
                }
                if opens_ship_settings(*index, clicked) {
                    return PanelResult::OpenShipSettings;
                }
                if opens_mode_editor(*index, clicked) {
                    return PanelResult::OpenModeEditor;
                }
                if opens_mode_builder(*index, clicked) {
                    return PanelResult::OpenModeBuilder;
                }
                if opens_arena_builder(*index, clicked) {
                    return PanelResult::OpenArenaBuilder;
                }
                if clicked < station_entries(*index).len() {
                    *soon = *line != clicked || !*soon;
                    *line = clicked;
                }
                PanelResult::Stay
            }
            Panel::Quit { .. } if clicked == 0 => PanelResult::QuitGame,
            Panel::Quit { .. } => PanelResult::Close,
            Panel::LocalVs => PanelResult::Close,
        }
    }

    /// Where "Quit game?"'s Yes (0) and No (1) sit, for mouse clicks.
    pub fn answer_rect(area: Rect, i: usize) -> Rect {
        let r = Self::line_rect(area, 0);
        let x = area.x + 20.0 + i as f32 * 6.0 * BitmapFont::W - 4.0;
        Rect::new(x, r.y, 4.0 * BitmapFont::W, r.h)
    }

    /// The window's size in screen pixels, for `title`.
    pub fn size(&self, title: &str) -> (f32, f32) {
        let lines: Vec<&str> = match self {
            Panel::Station { index, .. } => station_entries(*index).to_vec(),
            Panel::LocalVs => vec![NOTE_LOCAL_VS],
            Panel::Quit { .. } => vec!["Yes   No"],
        };
        let widest = lines
            .iter()
            .map(|l| l.len())
            .chain([title.len(), SOON.len() + 4])
            .max()
            .unwrap_or(10);
        let rows = lines.len() + 3;
        (
            widest as f32 * BitmapFont::W + 40.0,
            rows as f32 * (BitmapFont::H + 6.0) + 24.0,
        )
    }

    /// Where line `i` sits, for mouse clicks.
    pub fn line_rect(area: Rect, i: usize) -> Rect {
        Rect::new(
            area.x + 14.0,
            area.y + 14.0 + (i as f32 + 2.0) * (BitmapFont::H + 6.0) - 3.0,
            area.w - 28.0,
            BitmapFont::H + 6.0,
        )
    }

    /// Draw in the Settings window's style: dark see-through inside a
    /// grey tube frame, a heading, the lines with the chosen one lit.
    pub fn draw(&self, font: &BitmapFont, area: Rect, title: &str) {
        ui::tube_frame(area, Color::new(0.03, 0.06, 0.04, 0.88));
        let x = area.x + 20.0;
        let row = |i: usize| area.y + 14.0 + i as f32 * (BitmapFont::H + 6.0);
        font.draw(title, x, row(0), TextColour::Crimson);
        match self {
            Panel::Station { index, line, soon } => {
                for (i, entry) in station_entries(*index).iter().enumerate() {
                    let y = row(i + 2);
                    if i == *line {
                        let r = Self::line_rect(area, i);
                        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.2, 0.9, 0.3, 0.12));
                        font.draw(entry, x, y, TextColour::Green);
                    } else {
                        font.draw_faded(entry, x, y, TextColour::Green, 0.6);
                    }
                }
                if *soon {
                    let n = station_entries(*index).len();
                    font.draw(SOON, x + 16.0, row(n + 2), TextColour::Yellow);
                }
            }
            Panel::LocalVs => font.draw(NOTE_LOCAL_VS, x, row(2), TextColour::Green),
            Panel::Quit { yes } => {
                let (on, off) = (TextColour::Green, TextColour::White);
                font.draw("Yes", x, row(2), if *yes { on } else { off });
                font.draw(
                    "No",
                    x + 6.0 * BitmapFont::W,
                    row(2),
                    if *yes { off } else { on },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(f: impl FnOnce(&mut MenuKeys)) -> MenuKeys {
        let mut k = MenuKeys::default();
        f(&mut k);
        k
    }

    #[test]
    fn engineering_order_settings_arena_modes_bots() {
        assert_eq!(
            &station_entries(0)[..5],
            [
                "Ship settings editor",
                "Arena builder",
                "Game mode builder",
                "Game mode editor",
                "Bot set editor"
            ]
        );
        let mut p = Panel::station(0);
        p.update(&keys(|k| k.down = true));
        p.update(&keys(|k| k.down = true));
        assert_eq!(
            p.update(&keys(|k| k.enter = true)),
            PanelResult::OpenModeBuilder
        );
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(2), PanelResult::OpenModeBuilder);
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(3), PanelResult::OpenModeEditor);
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(4), PanelResult::OpenBotEditor);
    }

    #[test]
    fn arena_builder_entry_opens_it() {
        let mut p = Panel::station(0);
        p.update(&keys(|k| k.down = true));
        assert_eq!(
            p.update(&keys(|k| k.enter = true)),
            PanelResult::OpenArenaBuilder
        );
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(1), PanelResult::OpenArenaBuilder);
    }

    #[test]
    fn bot_editor_entry_opens_editor() {
        let mut p = Panel::station(0);
        for _ in 0..4 {
            p.update(&keys(|k| k.down = true));
        }
        assert_eq!(
            p.update(&keys(|k| k.enter = true)),
            PanelResult::OpenBotEditor
        );
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(4), PanelResult::OpenBotEditor);
        // Other entries still say "Coming soon."
        let mut p = Panel::station(0);
        for _ in 0..5 {
            p.update(&keys(|k| k.down = true));
        }
        assert_eq!(p.update(&keys(|k| k.enter = true)), PanelResult::Stay);
    }

    #[test]
    fn engineering_ship_settings_opens_editor() {
        let mut p = Panel::station(0);
        assert_eq!(
            p.update(&keys(|k| k.enter = true)),
            PanelResult::OpenShipSettings
        );
        let mut p = Panel::station(0);
        assert_eq!(p.click_line(0), PanelResult::OpenShipSettings);
        // Line 0 of other stations doesn't.
        let mut p = Panel::station(1);
        assert_eq!(p.click_line(0), PanelResult::Stay);
    }

    #[test]
    fn entries_match_spec() {
        assert_eq!(station_entries(0).len(), 11, "Engineering holds every tool");
        assert!(
            (0..4)
                .flat_map(station_entries)
                .all(|e| !e.contains("Stellar")),
            "Stellar Frontier set aside (owner, 2026-12-01)"
        );
        assert_eq!(station_entries(0)[2], "Game mode builder");
        assert_eq!(station_entries(0)[3], "Game mode editor");
        assert_eq!(station_entries(0)[4], "Bot set editor");
        assert_eq!(station_entries(0)[5], "Map editor");
        assert_eq!(station_entries(1)[0], "Pilot records");
        assert_eq!(station_entries(1)[3], "Save recent gameplay video archive");
        assert_eq!(station_entries(2), ["Zone crate builder"]);
        assert_eq!(station_entries(3), ["Live deployment", "Export beacon"]);
        assert!(station_entries(4).is_empty());
    }

    #[test]
    fn storage_depot_opens_crate_builder_by_key_or_mouse() {
        let mut p = Panel::station(2);
        assert_eq!(
            p.update(&keys(|k| k.enter = true)),
            PanelResult::OpenZoneCrateBuilder
        );
        assert_eq!(p.click_line(0), PanelResult::OpenZoneCrateBuilder);
    }

    #[test]
    fn enter_shows_soon_then_clears() {
        let mut p = Panel::station(1);
        assert_eq!(p.update(&keys(|k| k.down = true)), PanelResult::Stay);
        assert_eq!(p.update(&keys(|k| k.enter = true)), PanelResult::Stay);
        assert_eq!(
            p,
            Panel::Station {
                index: 1,
                line: 1,
                soon: true
            }
        );
        p.update(&keys(|k| k.enter = true));
        assert_eq!(
            p,
            Panel::Station {
                index: 1,
                line: 1,
                soon: false
            }
        );
    }

    #[test]
    fn lines_stop_at_the_ends() {
        let mut p = Panel::station(4);
        p.update(&keys(|k| k.down = true));
        p.update(&keys(|k| k.up = true));
        p.update(&keys(|k| k.up = true));
        assert_eq!(
            p,
            Panel::Station {
                index: 4,
                line: 0,
                soon: false
            }
        );
    }

    #[test]
    fn quit_yes_quits_no_closes() {
        let mut p = Panel::Quit { yes: false };
        assert_eq!(p.update(&keys(|k| k.enter = true)), PanelResult::Close);
        let mut p = Panel::Quit { yes: false };
        p.update(&keys(|k| k.left = true));
        assert_eq!(p, Panel::Quit { yes: true });
        assert_eq!(p.update(&keys(|k| k.enter = true)), PanelResult::QuitGame);
    }

    #[test]
    fn menu_key_closes() {
        for mut p in [Panel::station(0), Panel::LocalVs, Panel::Quit { yes: true }] {
            assert_eq!(p.update(&keys(|k| k.menu = true)), PanelResult::Close);
        }
        assert_eq!(
            Panel::LocalVs.update(&keys(|k| k.back = true)),
            PanelResult::Close
        );
    }

    #[test]
    fn the_mouse_wheel_moves_a_station_list() {
        let mut p = Panel::station(0);
        p.wheel(3);
        assert_eq!(
            p,
            Panel::Station {
                index: 0,
                line: 3,
                soon: false
            }
        );
        p.wheel(-9);
        assert!(matches!(p, Panel::Station { line: 0, .. }));
        p.wheel(99);
        let n = station_entries(0).len();
        assert!(matches!(p, Panel::Station { line, .. } if line == n - 1));
    }
}
