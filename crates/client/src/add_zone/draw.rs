//! Drawing the Add Zone window, in the arena builder window's style.

use super::{AddZone, Cell, Hit};
use crate::ui::{self, BitmapFont, TextColour};
use macroquad::prelude::*;

const ROW_H: f32 = 12.0;
/// Where the column lists start (below the title and its line).
const TOP: f32 = 28.0;
/// The part of the window below the lists (export, prompt, message).
const BOTTOM: f32 = 64.0;
/// Each column's share of the width: name, arenas, packs.
const SHARES: [f32; 3] = [0.27, 0.38, 0.35];
/// Space between the pieces of a row.
const GAP: f32 = 16.0;

/// A piece of text placed in the window (window pixels).
struct Placed {
    rect: Rect,
    cell: Cell,
}

impl AddZone {
    /// 75 % of the screen each way (as the arena builder's window), never
    /// below 600 x 340.
    pub fn fit_screen(&mut self, w: f32, h: f32) {
        let fit = |space: f32, least: f32, all: f32| (space * 0.75).floor().max(least).min(all);
        self.size = (fit(w - 16.0, 600.0, w), fit(h - 40.0, 340.0, h));
        self.rows_visible = (((self.size.1 - TOP - BOTTOM) / ROW_H).floor() as usize).max(1);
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
        let x = 8.0 + SHARES[..c].iter().sum::<f32>() * inner;
        (x.floor(), (SHARES[c] * inner).floor() - 8.0)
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
        let y = self.size.1 - BOTTOM + 8.0 + ROW_H;
        [
            (Rect::new(8.0, y, 56.0, ROW_H), true, "[ Yes ]"),
            (Rect::new(80.0, y, 48.0, ROW_H), false, "[ No ]"),
        ]
    }

    /// Every piece of text in view, placed.
    fn placed(&self) -> Vec<Placed> {
        let mut out = Vec::new();
        for c in 0..if self.building { 3 } else { 1 } {
            let (cx, cw) = self.column(c);
            for (r, row) in self.visible(c).into_iter().enumerate() {
                let y = TOP + r as f32 * ROW_H;
                let mut x = cx;
                for (i, cell) in row.iter().cloned().enumerate() {
                    // Keep the row action visible even on long names.
                    let reserve = if c == 0 && i == 0 && row.len() == 2 {
                        row[1].text.chars().count() as f32 * BitmapFont::W + GAP
                    } else {
                        0.0
                    };
                    let room = ((cx + cw - x - reserve) / BitmapFont::W).floor().max(0.0) as usize;
                    let text: String = cell.text.chars().take(room).collect();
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
        if self.delete_prompt.is_some() {
            return self
                .delete_buttons()
                .into_iter()
                .find(|(r, _, _)| r.contains(p))
                .map(|(_, yes, _)| Hit::ConfirmDelete(yes));
        }
        if self.building && self.export_rect().contains(p) && self.prompt.is_none() {
            return Some(Hit::Export);
        }
        self.placed()
            .into_iter()
            .find(|pl| pl.cell.hit.is_some() && pl.rect.contains(p))
            .and_then(|pl| pl.cell.hit)
    }

    /// The mouse wheel at screen point `x`: scroll the column under it.
    pub fn wheel_at(&mut self, x: f32, rows: i32) {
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
            "-= Zones: Add Zone =-"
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
        fill(3.0, h - BOTTOM, w - 6.0, 1.0, line_c);
        let (mx, my) = crate::view::ui_mouse();
        let mouse = vec2(mx - ox, my - oy);
        for p in self.placed() {
            if p.cell.hit.is_some() && p.rect.contains(mouse) {
                fill(p.rect.x - 2.0, p.rect.y - 1.0, p.rect.w + 4.0, ROW_H, hl);
            }
            font.draw(&p.cell.text, ox + p.rect.x, oy + p.rect.y, p.cell.colour);
        }
        let room = BitmapFont::columns(w - 16.0);
        if !self.building {
            let (text, colour) = match &self.message {
                Some(message) => (message.as_str(), TextColour::Yellow),
                None => ("Esc closes.", TextColour::Green),
            };
            for (i, line) in ui::wrap_text(text, room).iter().take(4).enumerate() {
                font.draw(
                    line,
                    ox + 8.0,
                    oy + h - BOTTOM + 8.0 + ROW_H * i as f32,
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
            Some(p) => font.draw(
                &format!("Zone file name: {p}_   (Enter saves, Esc cancels)"),
                ox + b.x,
                oy + b.y,
                TextColour::Yellow,
            ),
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
    }
}
