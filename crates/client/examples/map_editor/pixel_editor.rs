//! In-memory pixel-art draft. The atlas is modified only on Apply.
use super::{button, GREEN, PANEL, TEAL};
use image::{Rgba, RgbaImage};
use macroquad::prelude::*;

pub struct Editor {
    pub id: u16,
    pub image: RgbaImage,
    brush: [u8; 4],
    undo: Vec<RgbaImage>,
    redo: Vec<RgbaImage>,
    stroke: Option<RgbaImage>,
    last: Option<(u32, u32)>,
}

#[derive(PartialEq, Eq)]
pub enum Action {
    Continue,
    Apply,
    Cancel,
}

impl Editor {
    pub fn new(id: u16, image: RgbaImage) -> Self {
        Self {
            id,
            image,
            brush: [255, 255, 255, 255],
            undo: Vec::new(),
            redo: Vec::new(),
            stroke: None,
            last: None,
        }
    }

    fn finish_stroke(&mut self) {
        if let Some(before) = self.stroke.take() {
            if before != self.image {
                self.undo.push(before);
                self.redo.clear();
            }
        }
        self.last = None;
    }

    fn paint(&mut self, x: u32, y: u32, erase: bool) {
        if self.stroke.is_none() {
            self.stroke = Some(self.image.clone());
        }
        let color = Rgba(if erase { [0; 4] } else { self.brush });
        let (mut px, mut py) = self.last.unwrap_or((x, y));
        while (px, py) != (x, y) {
            self.image.put_pixel(px, py, color);
            px = if px < x {
                px + 1
            } else if px > x {
                px - 1
            } else {
                px
            };
            py = if py < y {
                py + 1
            } else if py > y {
                py - 1
            } else {
                py
            };
        }
        self.image.put_pixel(x, y, color);
        self.last = Some((x, y));
    }

    fn fill(&mut self, x: u32, y: u32) {
        self.finish_stroke();
        let target = *self.image.get_pixel(x, y);
        let color = Rgba(self.brush);
        if target == color {
            return;
        }
        self.stroke = Some(self.image.clone());
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            if *self.image.get_pixel(x, y) != target {
                continue;
            }
            self.image.put_pixel(x, y, color);
            if x > 0 {
                stack.push((x - 1, y));
            }
            if x < 15 {
                stack.push((x + 1, y));
            }
            if y > 0 {
                stack.push((x, y - 1));
            }
            if y < 15 {
                stack.push((x, y + 1));
            }
        }
        self.finish_stroke();
    }

    pub fn frame(&mut self) -> Action {
        clear_background(PANEL);
        draw_text(
            &format!("TILE {} / PIXEL EDITOR", self.id),
            24.0,
            38.0,
            26.0,
            GREEN,
        );
        if is_key_pressed(KeyCode::Escape) || button(24.0, 52.0, 90.0, "Cancel", false) {
            return Action::Cancel;
        }
        if is_key_pressed(KeyCode::Enter) || button(124.0, 52.0, 90.0, "Apply", false) {
            self.finish_stroke();
            return Action::Apply;
        }
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let undo = button(224.0, 52.0, 80.0, "Undo", false) || (ctrl && is_key_pressed(KeyCode::Z));
        let redo = button(314.0, 52.0, 80.0, "Redo", false) || (ctrl && is_key_pressed(KeyCode::Y));
        if undo || redo {
            self.finish_stroke();
            if undo {
                if let Some(before) = self.undo.pop() {
                    self.redo.push(std::mem::replace(&mut self.image, before));
                }
            } else if let Some(after) = self.redo.pop() {
                self.undo.push(std::mem::replace(&mut self.image, after));
            }
        }
        let size = ((screen_height() - 165.0) / 16.0).floor().clamp(8.0, 28.0);
        let panel_x = 44.0 + size * 16.0;
        let (mx, my) = mouse_position();
        let canvas = Rect::new(24.0, 100.0, size * 16.0, size * 16.0);
        if canvas.contains(vec2(mx, my)) {
            let x = ((mx - canvas.x) / size) as u32;
            let y = ((my - canvas.y) / size) as u32;
            if is_mouse_button_pressed(MouseButton::Middle) {
                self.brush = self.image.get_pixel(x, y).0;
            } else if is_key_pressed(KeyCode::F) {
                self.fill(x, y);
            } else if is_mouse_button_down(MouseButton::Left)
                || is_mouse_button_down(MouseButton::Right)
            {
                self.paint(x, y, is_mouse_button_down(MouseButton::Right));
            } else {
                self.finish_stroke();
            }
        } else {
            self.finish_stroke();
        }
        for y in 0..16 {
            for x in 0..16 {
                let px = canvas.x + x as f32 * size;
                let py = canvas.y + y as f32 * size;
                draw_rectangle(
                    px,
                    py,
                    size,
                    size,
                    if (x + y) % 2 == 0 { GRAY } else { DARKGRAY },
                );
                let [r, g, b, a] = self.image.get_pixel(x, y).0;
                draw_rectangle(px, py, size, size, Color::from_rgba(r, g, b, a));
                draw_rectangle_lines(px, py, size, size, 1.0, Color::new(0.0, 0.0, 0.0, 0.25));
            }
        }
        draw_rectangle_lines(canvas.x, canvas.y, canvas.w, canvas.h, 2.0, TEAL);
        let fine = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let step = if fine { 1 } else { 16 };
        for (i, name) in ["Red", "Green", "Blue", "Alpha"].iter().enumerate() {
            let y = 108.0 + i as f32 * 38.0;
            if button(panel_x, y, 40.0, "-", false) {
                self.brush[i] = self.brush[i].saturating_sub(step);
            }
            if button(panel_x + 45.0, y, 40.0, "+", false) {
                self.brush[i] = self.brush[i].saturating_add(step);
            }
            draw_text(
                &format!("{name}: {}", self.brush[i]),
                panel_x + 95.0,
                y + 20.0,
                17.0,
                WHITE,
            );
        }
        let [r, g, b, a] = self.brush;
        draw_rectangle(panel_x, 278.0, 64.0, 48.0, GRAY);
        draw_rectangle(panel_x, 278.0, 64.0, 48.0, Color::from_rgba(r, g, b, a));
        if button(panel_x + 78.0, 278.0, 112.0, "Clear tile", false) {
            self.finish_stroke();
            self.stroke = Some(self.image.clone());
            self.image = RgbaImage::new(16, 16);
            self.finish_stroke();
        }
        draw_text(
            "Left paint / right erase / middle sample / F fill",
            24.0,
            screen_height() - 42.0,
            16.0,
            GREEN,
        );
        draw_text(
            "Shift: fine RGBA adjustment. Apply saves one atlas history entry.",
            24.0,
            screen_height() - 20.0,
            16.0,
            WHITE,
        );
        Action::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_and_stroke_preserve_exact_pixel_data() {
        let mut editor = Editor::new(256, RgbaImage::new(16, 16));
        editor.brush = [1, 2, 3, 128];
        editor.fill(0, 0);
        assert_eq!(editor.image.get_pixel(15, 15).0, [1, 2, 3, 128]);
        editor.paint(1, 1, true);
        editor.paint(4, 1, true);
        editor.finish_stroke();
        assert_eq!(editor.image.get_pixel(3, 1).0, [0; 4]);
        assert_eq!(editor.undo.len(), 2);
        assert_eq!(editor.undo[1].get_pixel(3, 1).0, [1, 2, 3, 128]);
    }
}
