//! Pieces every window is made of: the frame, lines that light up under
//! the mouse, lists that scroll and fields to type in.

use crate::rgb;
use macroquad::prelude::*;
use std::ops::Range;

/// The bar of blocks that shows how far something is that takes a while.
pub const BAR_BLOCK: f32 = 8.0;
pub const BAR_STEP: f32 = BAR_BLOCK + 2.0;
pub const BAR_BLOCKS: usize = 30;

/// With its top left there; `done` from 0 to 1.
pub fn progress_bar(x: f32, y: f32, blocks: usize, done: f32) {
    let filled = (blocks as f32 * done.clamp(0.0, 1.0)).round() as usize;
    for i in 0..blocks {
        let colour = if i < filled {
            GREEN
        } else {
            Color::from_rgba(20, 48, 20, 255)
        };
        let x = x + i as f32 * BAR_STEP;
        draw_rectangle(x, y, BAR_BLOCK, BAR_BLOCK, colour);
    }
}

/// The 3-pixel frame "tube", outside to inside.
pub const TUBE: [Color; 3] = [rgb(82, 82, 82), rgb(107, 99, 99), rgb(132, 132, 132)];

/// The band behind a line under the mouse or chosen in a menu list.
pub const HOVER: Color = Color::new(24.0 / 255.0, 57.0 / 255.0, 16.0 / 255.0, 1.0);

/// Whether `mouse` (UI coordinates) is over `r`.
pub fn hovered(r: Rect, mouse: (f32, f32)) -> bool {
    r.contains(vec2(mouse.0, mouse.1))
}

/// The box a clickable `label` drawn at (`x`, `y`) lights up in.
pub fn text_rect(x: f32, y: f32, label: &str) -> Rect {
    Rect::new(
        x - 2.0,
        y - 1.0,
        label.chars().count() as f32 * 8.0 + 4.0,
        14.0,
    )
}

/// Light `r` up when the mouse is over it (owner, 2026-12-16: everything
/// clickable in every menu shows it is ready to be clicked). True if lit.
pub fn hover_fill(r: Rect) -> bool {
    let on = hovered(r, crate::view::ui_mouse());
    if on {
        draw_rectangle(r.x, r.y, r.w, r.h, HOVER);
    }
    on
}

/// The mockup's 3-pixel rounded frame with `fill` inside.
pub fn tube_frame(r: Rect, fill: Color) {
    draw_rectangle(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0, fill);
    for (i, c) in TUBE.iter().enumerate() {
        let i = i as f32;
        // Each ring is a rectangle outline with its corner pixel left out,
        // which gives the rounded look.
        let (x0, y0, x1, y1) = (r.x + i, r.y + i, r.x + r.w - 1.0 - i, r.y + r.h - 1.0 - i);
        draw_rectangle(x0 + 1.0, y0, x1 - x0 - 1.0, 1.0, *c);
        draw_rectangle(x0 + 1.0, y1, x1 - x0 - 1.0, 1.0, *c);
        draw_rectangle(x0, y0 + 1.0, 1.0, y1 - y0 - 1.0, *c);
        draw_rectangle(x1, y0 + 1.0, 1.0, y1 - y0 - 1.0, *c);
    }
}

/// The band under the chosen line of a list.
pub const CHOSEN: Color = Color::new(0.2, 0.9, 0.3, 0.12);
/// The inside of a window.
pub const WINDOW: Color = Color::new(0.03, 0.06, 0.04, 0.88);

/// Where a list longer than its window is scrolled to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct List {
    /// The first row shown.
    pub first: usize,
}

impl List {
    /// The rows to show, of `rows` in a window of `shown`. (Also when the
    /// list has become shorter since.)
    pub fn visible(&mut self, rows: usize, shown: usize) -> Range<usize> {
        self.first = self.first.min(rows.saturating_sub(shown));
        self.first..rows.min(self.first + shown)
    }

    /// The wheel turned: `by` rows down (up when negative).
    pub fn wheel(&mut self, by: i32, rows: usize, shown: usize) {
        self.first = self.first.saturating_add_signed(by as isize);
        self.visible(rows, shown);
    }

    /// Scroll just as far as shows row `i`.
    pub fn show(&mut self, i: usize, rows: usize, shown: usize) {
        if i < self.first {
            self.first = i;
        } else if i >= self.first + shown {
            self.first = i + 1 - shown.max(1);
        }
        self.visible(rows, shown);
    }
}

/// A line of text being typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    pub text: String,
    /// Its longest length.
    pub most: usize,
}

impl TextField {
    pub fn new(text: &str, most: usize) -> TextField {
        TextField {
            text: text.chars().take(most).collect(),
            most,
        }
    }

    /// Letters typed, after `back` letters were taken back. (Only what the
    /// original's font can show.)
    pub fn typed(&mut self, letters: &[char], back: u32) {
        for _ in 0..back {
            self.text.pop();
        }
        for c in letters {
            if (' '..='~').contains(c) && self.text.chars().count() < self.most {
                self.text.push(*c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_stays_inside() {
        let mut l = List::default();
        assert_eq!(l.visible(3, 10), 0..3);
        l.wheel(99, 3, 10);
        assert_eq!(l.first, 0, "all of it shows");
        l.wheel(7, 40, 10);
        assert_eq!(l.visible(40, 10), 7..17);
        l.wheel(999, 40, 10);
        assert_eq!(l.visible(40, 10), 30..40);
        l.wheel(-999, 40, 10);
        assert_eq!(l.visible(40, 10), 0..10);
        l.show(25, 40, 10);
        assert_eq!(l.visible(40, 10), 16..26);
        l.show(20, 40, 10);
        assert_eq!(l.first, 16, "it showed already");
        assert_eq!(l.visible(5, 10), 0..5, "the list has shrunk");
        assert_eq!(l.visible(0, 10), 0..0);
    }

    #[test]
    fn a_field_keeps_its_limit() {
        let mut f = TextField::new("Night", 8);
        f.typed(&['s', '\n', 'é', '!', 'x', 'y'], 0);
        assert_eq!(f.text, "Nights!x");
        f.typed(&['Z'], 2);
        assert_eq!(f.text, "NightsZ");
        f.typed(&[], 99);
        assert_eq!(f.text, "");
    }
}
