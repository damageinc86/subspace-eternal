//! Drawing the Add Zone window, in the arena builder window's style.

use super::{AddZone, Cell, Hit};
use crate::ui::{self, BitmapFont, TextColour};
use macroquad::prelude::*;

const ROW_H: f32 = 12.0;
/// Where the column lists start (below the title and its line).
const TOP: f32 = 28.0;
/// The part of the window below the lists (export, prompt, message).
const BOTTOM: f32 = 64.0;
const ADD_ZONE_TITLE: &str = "-= Zones: Add Zone =-";
const ADD_ZONE_MAX_WIDTH: f32 = 520.0;
const LIST_BOTTOM_PAD: f32 = 4.0;
const FOOTER_PAD: f32 = 8.0;
const OVERWRITE_TEXT: &str =
    "Crate name has not changed.  This will overwrite existing crate. Proceed?";
/// Space between the pieces of a row.
const GAP: f32 = 16.0;

/// A piece of text placed in the window (window pixels).
struct Placed {
    rect: Rect,
    cell: Cell,
}

struct OverwriteDialog {
    rect: Rect,
    lines: Vec<String>,
}

impl OverwriteDialog {
    fn buttons(&self) -> [(Rect, bool, &'static str); 2] {
        confirmation_buttons(self.rect.x + 8.0, self.rect.y + self.rect.h - ROW_H - 8.0)
    }
}

fn confirmation_buttons(x: f32, y: f32) -> [(Rect, bool, &'static str); 2] {
    [
        (Rect::new(x, y, 56.0, ROW_H), true, "[ Yes ]"),
        (Rect::new(x + 72.0, y, 48.0, ROW_H), false, "[ No ]"),
    ]
}

impl AddZone {
    pub fn fit_screen(&mut self, w: f32, h: f32) {
        if self.building {
            let fit = |space: f32, least: f32, all: f32| (space * 0.75).floor().max(least).min(all);
            self.size = (fit(w - 16.0, 600.0, w), fit(h - 40.0, 340.0, h));
            self.rows_visible = (((self.size.1 - TOP - BOTTOM) / ROW_H).floor() as usize).max(1);
            return;
        }

        let [list, _, _] = self.columns();
        let content_width = list
            .iter()
            .fold(BitmapFont::width(ADD_ZONE_TITLE), |width, row| {
                let text_width: f32 = row.iter().map(|cell| BitmapFont::width(&cell.text)).sum();
                width.max(text_width + GAP * row.len().saturating_sub(1) as f32)
            });
        let width = (content_width + 2.0 * FOOTER_PAD)
            .min(ADD_ZONE_MAX_WIDTH)
            .min(w);
        let (footer, _) = self.deploy_footer(width);
        let fixed_height = TOP + LIST_BOTTOM_PAD + 2.0 * FOOTER_PAD + footer.len() as f32 * ROW_H;
        let height_limit = (h * 0.55).max(160.0).min(h);
        let row_limit = ((height_limit - fixed_height) / ROW_H) as usize;
        self.rows_visible = list.len().min(row_limit.max(1));
        self.size = (
            width,
            (fixed_height + self.rows_visible as f32 * ROW_H).min(h),
        );
    }

    fn deploy_footer(&self, width: f32) -> (Vec<String>, TextColour) {
        let (text, colour) = match &self.message {
            Some(message) => (message.as_str(), TextColour::Yellow),
            None => ("Esc closes.", TextColour::Green),
        };
        let room = BitmapFont::columns(width - 2.0 * FOOTER_PAD);
        let mut lines = ui::wrap_text(text, room);
        lines.truncate(4);
        (lines, colour)
    }

    fn origin(&self) -> (f32, f32) {
        (
            ((crate::view::ui_w() - self.size.0) / 2.0).floor().max(0.0),
            ((crate::view::ui_h() - self.size.1) / 2.0).floor().max(0.0),
        )
    }

    /// Left edge and width of column `c` (window pixels).
    fn column(&self, c: usize) -> (f32, f32) {
        let inner = self.size.0 - 16.0;
        if !self.building {
            return (8.0, inner.max(0.0));
        }
        // Leave room for the Create Zone Crate heading and its New action.
        let name = (inner * 0.27).max(200.0_f32.min(inner * 0.45));
        let arenas = (inner - name) * (0.38 / 0.73);
        let widths = [name, arenas, inner - name - arenas];
        let x = 8.0 + widths[..c].iter().sum::<f32>();
        (x.floor(), widths[c].floor() - 8.0)
    }

    /// The export button (window pixels).
    fn export_rect(&self) -> Rect {
        let text = self.export_label();
        Rect::new(
            8.0,
            self.size.1 - BOTTOM + 8.0,
            text.len() as f32 * BitmapFont::W,
            ROW_H,
        )
    }

    fn export_label(&self) -> &'static str {
        "[ Build zone .crate file ]"
    }

    fn delete_buttons(&self) -> [(Rect, bool, &'static str); 2] {
        confirmation_buttons(8.0, self.size.1 - BOTTOM + 8.0 + ROW_H)
    }

    fn overwrite_dialog(&self) -> OverwriteDialog {
        let w = 440.0_f32.min(self.size.0 - 16.0);
        let lines = ui::wrap_text(OVERWRITE_TEXT, BitmapFont::columns(w - 16.0));
        let h = 28.0 + (lines.len() + 1) as f32 * ROW_H;
        let rect = Rect::new(
            ((self.size.0 - w) / 2.0).floor(),
            ((self.size.1 - h) / 2.0).floor(),
            w,
            h,
        );
        OverwriteDialog { rect, lines }
    }

    /// Every piece of text in view, placed.
    fn placed(&self, blink: bool) -> Vec<Placed> {
        let mut out = Vec::new();
        for c in 0..if self.building { 3 } else { 1 } {
            let (cx, cw) = self.column(c);
            for (r, row) in self.visible(c).into_iter().enumerate() {
                let y = TOP + r as f32 * ROW_H;
                let mut x = cx;
                for (i, cell) in row.iter().cloned().enumerate() {
                    // Keep the row action visible even on long names.
                    let reserve = if c == 0 && i == 0 {
                        row[1..]
                            .iter()
                            .map(|action| BitmapFont::width(&action.text) + GAP)
                            .sum()
                    } else {
                        0.0
                    };
                    let room = BitmapFont::columns(cx + cw - x - reserve);
                    let text: String = if cell.name_field {
                        ui::input_tail(
                            &cell.text,
                            room,
                            self.draft_open && self.prompt.is_none(),
                            blink,
                        )
                    } else {
                        cell.text.chars().take(room).collect()
                    };
                    let w = text.chars().count() as f32 * BitmapFont::W;
                    out.push(Placed {
                        rect: Rect::new(x, y, w, ROW_H),
                        cell: Cell { text, ..cell },
                    });
                    x += w + GAP;
                }
            }
        }
        out
    }

    /// The column under window x `x`.
    fn column_at(&self, x: f32) -> usize {
        if self.building {
            (0..3).rev().find(|&c| x >= self.column(c).0).unwrap_or(0)
        } else {
            0
        }
    }

    /// What is under the mouse at screen (HUD) point `x`, `y`.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (ox, oy) = self.origin();
        let p = vec2(x - ox, y - oy);
        if self.overwrite_prompt {
            return self
                .overwrite_dialog()
                .buttons()
                .into_iter()
                .find(|(r, _, _)| r.contains(p))
                .map(|(_, yes, _)| Hit::ConfirmOverwrite(yes));
        }
        if self.delete_prompt.is_some() {
            return self
                .delete_buttons()
                .into_iter()
                .find(|(r, _, _)| r.contains(p))
                .map(|(_, yes, _)| Hit::ConfirmDelete(yes));
        }
        if self.prompt.is_some() {
            return None;
        }
        if self.building && self.export_rect().contains(p) {
            return Some(Hit::Export);
        }
        self.placed(false)
            .into_iter()
            .find(|pl| pl.cell.hit.is_some() && pl.rect.contains(p))
            .and_then(|pl| pl.cell.hit)
    }

    /// The mouse wheel at screen point `x`: scroll the column under it.
    pub fn wheel_at(&mut self, x: f32, rows: i32) {
        if self.overwrite_prompt {
            return;
        }
        let c = self.column_at(x - self.origin().0);
        self.wheel(c, rows);
    }

    pub fn draw(&mut self, font: &BitmapFont) {
        self.fit_screen(crate::view::ui_w(), crate::view::ui_h());
        let (w, h) = self.size;
        let (ox, oy) = self.origin();
        let fill =
            |x: f32, y: f32, fw: f32, fh: f32, c: Color| draw_rectangle(ox + x, oy + y, fw, fh, c);
        let line_c = Color::from_rgba(132, 132, 132, 255);
        let hl = Color::from_rgba(24, 57, 16, 255);
        fill(3.0, 3.0, w, h, BLACK);
        ui::tube_frame(Rect::new(ox, oy, w, h), Color::from_rgba(10, 25, 10, 255));
        let title = if self.building {
            "-= Storage Depot: Zone crate builder =-"
        } else {
            ADD_ZONE_TITLE
        };
        font.draw(
            title,
            ox + ((w - title.len() as f32 * 8.0) / 2.0).floor(),
            oy + 7.0,
            TextColour::Green,
        );
        fill(3.0, 21.0, w - 6.0, 1.0, line_c);
        if self.building {
            for c in 1..3 {
                fill(self.column(c).0 - 5.0, 22.0, 1.0, h - BOTTOM - 22.0, line_c);
            }
        }
        let footer_y = if self.building {
            h - BOTTOM
        } else {
            TOP + ROW_H * self.rows_visible as f32 + LIST_BOTTOM_PAD
        };
        fill(3.0, footer_y, w - 6.0, 1.0, line_c);
        let (mx, my) = crate::view::ui_mouse();
        let mouse = vec2(mx - ox, my - oy);
        let blink = crate::ui::cursor_on();
        for p in self.placed(blink) {
            let selected = matches!(p.cell.hit, Some(Hit::Existing(i)) if self.selected == Some(i));
            if selected || (p.cell.hit.is_some() && p.rect.contains(mouse)) {
                fill(p.rect.x - 2.0, p.rect.y - 1.0, p.rect.w + 4.0, ROW_H, hl);
            }
            font.draw(&p.cell.text, ox + p.rect.x, oy + p.rect.y, p.cell.colour);
        }
        let room = BitmapFont::columns(w - 16.0);
        if !self.building {
            let (lines, colour) = self.deploy_footer(w);
            for (i, line) in lines.iter().enumerate() {
                font.draw(
                    line,
                    ox + FOOTER_PAD,
                    oy + footer_y + FOOTER_PAD + ROW_H * i as f32,
                    colour,
                );
            }
            return;
        }
        // Bottom: the build button, or the file name being typed.
        let b = self.export_rect();
        if let Some(name) = self.delete_name() {
            font.draw(
                &format!("Delete {name}.crate permanently?"),
                ox + b.x,
                oy + b.y,
                TextColour::Yellow,
            );
            for (r, yes, label) in self.delete_buttons() {
                font.draw(
                    label,
                    ox + r.x,
                    oy + r.y,
                    if yes {
                        TextColour::Red
                    } else {
                        TextColour::Yellow
                    },
                );
            }
            return;
        }
        match &self.prompt {
            None => {
                if self.can_export() && b.contains(mouse) {
                    fill(b.x - 2.0, b.y - 1.0, b.w + 4.0, ROW_H, hl);
                }
                let alpha = if self.can_export() { 1.0 } else { 0.45 };
                font.draw_faded(
                    self.export_label(),
                    ox + b.x,
                    oy + b.y,
                    TextColour::Green,
                    alpha,
                );
            }
            Some(p) => {
                let label = "Zone file name: ";
                let filename = ui::input_tail(p, room.saturating_sub(label.len()), true, blink);
                font.draw(
                    &format!("{label}{filename}"),
                    ox + b.x,
                    oy + b.y,
                    TextColour::Yellow,
                );
                font.draw(
                    "(Enter saves, Esc exits)",
                    ox + b.x,
                    oy + b.y + ROW_H,
                    TextColour::White,
                );
            }
        }
        let (text, colour) = match &self.message {
            Some(m) => (m.clone(), TextColour::Yellow),
            None => (
                "Build and store crates here. Deploy them from Zones > Add Zone. Esc closes."
                    .to_owned(),
                TextColour::Green,
            ),
        };
        for (i, l) in crate::chat::wrap(&text, room).iter().take(2).enumerate() {
            font.draw(l, ox + 8.0, oy + b.y + ROW_H * (2 + i) as f32, colour);
        }
        if self.overwrite_prompt {
            let dialog = self.overwrite_dialog();
            let r = dialog.rect;
            ui::tube_frame(
                Rect::new(ox + r.x, oy + r.y, r.w, r.h),
                Color::from_rgba(10, 25, 10, 255),
            );
            for (i, line) in dialog.lines.iter().enumerate() {
                font.draw(
                    line,
                    ox + r.x + 8.0,
                    oy + r.y + 8.0 + i as f32 * ROW_H,
                    TextColour::Yellow,
                );
            }
            for (r, yes, label) in dialog.buttons() {
                if r.contains(mouse) {
                    fill(r.x - 2.0, r.y - 1.0, r.w + 4.0, ROW_H, hl);
                }
                font.draw(
                    label,
                    ox + r.x,
                    oy + r.y,
                    if yes {
                        TextColour::Red
                    } else {
                        TextColour::Yellow
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::add_zone::Existing;
    use std::path::Path;

    fn deployment_window(names: impl IntoIterator<Item = String>) -> AddZone {
        let mut window = AddZone::open(Path::new("."), true);
        window.building = false;
        window.existing = names
            .into_iter()
            .map(|file| Existing {
                file,
                path: Default::default(),
                packaged: false,
                zone: Err("Test crate".into()),
            })
            .collect();
        window
    }

    #[test]
    fn add_zone_fits_a_short_list_and_wraps_its_footer() {
        let mut window =
            deployment_window(["Lunar Strain", "Redstar", "Sniper_1996"].map(str::to_owned));
        window.fit_screen(1420.0, 723.0);
        assert_eq!(window.rows_visible, 4);
        let (width, height) = window.size;
        assert!(width < 300.0 && height < 120.0);

        window.message = Some("This test message is long enough to wrap inside the window.".into());
        window.fit_screen(1420.0, 723.0);
        let (lines, _) = window.deploy_footer(width);
        assert!(lines.len() > 1);
        assert_eq!(window.size.1, height + (lines.len() - 1) as f32 * ROW_H);
    }

    #[test]
    fn add_zone_caps_its_size_and_keeps_scrolled_actions_visible() {
        let mut window = deployment_window(
            (0..100).map(|i| format!("Long crate name {} {i:02}", "x".repeat(55))),
        );
        window.fit_screen(360.0, 340.0);
        assert!(window.size.0 <= 360.0 && window.size.1 <= 340.0 * 0.55);
        assert!(window.rows_visible < 100);
        window.wheel(0, 100);
        let placements = window.placed(false);
        let deploy = placements
            .iter()
            .find(|cell| cell.cell.hit == Some(Hit::Deploy(99)))
            .unwrap();
        assert_eq!(deploy.cell.text, "Deploy");
        assert!(deploy.rect.x + deploy.rect.w <= window.size.0 - 8.0);
    }
}
