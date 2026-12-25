//! Zone Host's window: where everything of [`App`]'s page goes, for drawing
//! it and for the mouse alike. The look is the game's: starfield, pixel
//! font, grey frames, and what can be pressed lights up under the mouse.

use crate::app::{App, Ask, Hit, Line, Page, Piece};
use look::text::{cursor_on, fit_text, input_tail, wrap_text, BitmapFont, TextColour};
use look::widgets::{hover_fill, tube_frame, List, CHOSEN};
use look::{stars, view};
use macroquad::prelude::*;

/// Letters in a line of the page.
pub const COLUMNS: usize = 96;
const ROW: f32 = BitmapFont::H + 5.0;
const EDGE: f32 = 16.0;
/// Height of the heading and the pages' names.
const TOP: f32 = 78.0;
const QUESTION: usize = 74;

/// A piece where it is drawn.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub rect: Rect,
    pub text: String,
    pub colour: TextColour,
    pub hit: Option<Hit>,
}

pub fn frame((w, h): (f32, f32)) -> Rect {
    let fw = (COLUMNS as f32 * BitmapFont::W + 2.0 * EDGE).min(w - 8.0);
    Rect::new(((w - fw) / 2.0).floor(), 8.0, fw, h - 16.0)
}

/// Lines of the page that fit.
pub fn rows(size: (f32, f32)) -> usize {
    let f = frame(size);
    // (The last is for what the program has to say.)
    (((f.h - TOP - 14.0) / ROW) as usize)
        .saturating_sub(2)
        .max(1)
}

/// The page's lines, long texts on as many as they need.
fn wrapped(app: &App, columns: usize) -> Vec<Line> {
    let mut out = Vec::new();
    for l in app.lines() {
        match &l.left[..] {
            [p] if p.hit.is_none() && l.right.is_empty() && p.text.chars().count() > columns => {
                for t in wrap_text(&p.text, columns) {
                    out.push(Line::from(Piece {
                        text: t,
                        ..p.clone()
                    }));
                }
            }
            _ => out.push(l),
        }
    }
    out
}

pub fn count(app: &App, size: (f32, f32)) -> usize {
    wrapped(app, BitmapFont::columns(frame(size).w - 2.0 * EDGE)).len()
}

fn rect(x: f32, y: f32, text: &str) -> Rect {
    Rect::new(x, y, BitmapFont::width(text), ROW)
}

/// Everything of the page, from line `list.first` on.
pub fn page(app: &App, list: &mut List, size: (f32, f32)) -> Vec<Drawn> {
    let f = frame(size);
    let mut out = Vec::new();
    let mut x = f.x + EDGE;
    for (label, to) in app.tabs() {
        let on = to == app.page;
        let t = format!("-= {label} =-");
        out.push(Drawn {
            rect: rect(x, f.y + 44.0, &t),
            colour: if on {
                TextColour::White
            } else {
                TextColour::Yellow
            },
            hit: Some(Hit::Go(to)),
            text: t,
        });
        x += BitmapFont::width(label) + 72.0;
    }
    let columns = BitmapFont::columns(f.w - 2.0 * EDGE);
    let lines = wrapped(app, columns);
    let end = f.x + f.w - EDGE;
    for (at, i) in list.visible(lines.len(), rows(size)).enumerate() {
        let y = f.y + TOP + at as f32 * ROW;
        let mut right = end;
        for p in lines[i].right.iter().rev() {
            let w = BitmapFont::width(&p.text);
            right -= w;
            out.push(Drawn {
                rect: rect(right, y, &p.text),
                text: p.text.clone(),
                colour: p.colour,
                hit: p.hit,
            });
            right -= BitmapFont::W;
        }
        let mut x = f.x + EDGE;
        for p in &lines[i].left {
            let room = (right - x).max(0.0);
            // Where it is typed the end of it shows, with the caret.
            let typed =
                matches!((&app.typing, p.hit), (Some((t, _)), Some(Hit::Type(h))) if *t == h);
            let text = if typed {
                input_tail(&p.text, BitmapFont::columns(room), true, cursor_on())
            } else {
                fit_text(&p.text, room).to_owned()
            };
            if !text.is_empty() {
                out.push(Drawn {
                    rect: rect(x, y, &text),
                    colour: p.colour,
                    hit: p.hit.filter(|_| !typed),
                    text,
                });
            }
            x += BitmapFont::width(&p.text);
        }
    }
    out
}

/// The question in front, if any: its frame, its lines and its answers.
pub fn question(app: &App, (w, h): (f32, f32)) -> Option<(Rect, Vec<Drawn>)> {
    let (title, text) = app.question()?;
    let answers = app.ask.as_ref().map_or(&[][..], Ask::answers);
    let lines = wrap_text(&text, QUESTION);
    let ww = (QUESTION as f32 * BitmapFont::W + 40.0).min(w - 8.0);
    let wh = (lines.len() as f32 + 5.0) * ROW + 16.0;
    let f = Rect::new(
        ((w - ww) / 2.0).floor(),
        ((h - wh) / 2.0).max(4.0).floor(),
        ww,
        wh,
    );
    let x = f.x + 20.0;
    let mut y = f.y + 12.0;
    let mut out = vec![Drawn {
        rect: rect(x, y, &title),
        text: title,
        colour: TextColour::Crimson,
        hit: None,
    }];
    y += 2.0 * ROW;
    for l in lines {
        out.push(Drawn {
            rect: rect(x, y, &l),
            text: l,
            colour: TextColour::Green,
            hit: None,
        });
        y += ROW;
    }
    let mut at = x;
    for (label, hit) in answers {
        let r = rect(at, y + ROW, label);
        at += r.w + 24.0;
        out.push(Drawn {
            rect: r,
            text: (*label).to_owned(),
            colour: TextColour::Yellow,
            hit: Some(*hit),
        });
    }
    Some((f, out))
}

/// What is under the mouse. In front of everything: the question.
pub fn under(app: &App, list: &mut List, size: (f32, f32), p: (f32, f32)) -> Option<Hit> {
    let all = match question(app, size) {
        Some((_, all)) => all,
        None => page(app, list, size),
    };
    (all.iter())
        .find(|d| d.hit.is_some() && d.rect.contains(vec2(p.0, p.1)))
        .and_then(|d| d.hit)
}

pub struct Fonts {
    pub text: BitmapFont,
    pub heading: Font,
}

fn put(font: &BitmapFont, all: &[Drawn], lit: bool) {
    for d in all {
        if lit && d.hit.is_some() {
            hover_fill(Rect::new(
                d.rect.x - 2.0,
                d.rect.y - 1.0,
                d.rect.w + 4.0,
                BitmapFont::H + 4.0,
            ));
        }
        font.draw(&d.text, d.rect.x, d.rect.y + 1.0, d.colour);
    }
}

pub fn draw(app: &App, list: &mut List, fonts: &Fonts) {
    let size = (view::ui_w(), view::ui_h());
    clear_background(BLACK);
    // The stars drift by slowly.
    stars::draw((get_time() as f32 * 12.0, 4096.0), size);
    let f = frame(size);
    tube_frame(f, Color::new(0.03, 0.06, 0.04, 0.88));
    draw_text_ex(
        "Zone Host",
        f.x + EDGE,
        f.y + 32.0,
        TextParams {
            font: Some(&fonts.heading),
            font_size: 28,
            color: Color::new(0.40, 0.93, 0.35, 1.0),
            ..Default::default()
        },
    );
    let name = concat!("Subspace Eternal ", env!("CARGO_PKG_VERSION"));
    let x = f.x + f.w - EDGE - BitmapFont::width(name);
    (fonts.text).draw_faded(name, x, f.y + 18.0, TextColour::Green, 0.6);
    draw_rectangle(
        f.x + 3.0,
        f.y + TOP - 10.0,
        f.w - 6.0,
        1.0,
        look::rgb(82, 82, 82),
    );

    let asked = question(app, size);
    let all = page(app, list, size);
    for d in &all {
        if matches!(d.hit, Some(Hit::Go(p)) if p == app.page && d.rect.y < f.y + TOP) {
            draw_rectangle(d.rect.x - 4.0, d.rect.y - 2.0, d.rect.w + 8.0, ROW, CHOSEN);
        }
    }
    put(&fonts.text, &all, asked.is_none());
    let (n, shown) = (count(app, size), rows(size));
    let bottom = f.y + f.h - ROW - 8.0;
    if let Some(note) = app.note() {
        let room = f.w - 2.0 * EDGE - 160.0;
        let note = fit_text(note, room);
        fonts
            .text
            .draw(note, f.x + EDGE, bottom, TextColour::Yellow);
    }
    if n > shown {
        let more = format!("{}-{} of {n}", list.first + 1, (list.first + shown).min(n));
        let x = f.x + f.w - EDGE - BitmapFont::width(&more);
        fonts
            .text
            .draw_faded(&more, x, bottom, TextColour::Green, 0.6);
    }
    if let Some((r, all)) = asked {
        draw_rectangle(0.0, 0.0, size.0, size.1, Color::new(0.0, 0.0, 0.0, 0.5));
        tube_frame(r, Color::new(0.03, 0.06, 0.04, 0.98));
        put(&fonts.text, &all, true);
    }
}

/// Whether the page keeps to its end as lines are added.
pub fn follows(p: Page) -> bool {
    p == Page::Log
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Input;
    use zones::lan::testzone;

    /// Everything on every page fits, beside each other, and can be pressed
    /// where it is seen, in small windows and large ones.
    #[test]
    fn what_is_seen_can_be_pressed() {
        let base = testzone::folder("screens");
        testzone::build(&base);
        let bytes = zones::beacon::export(&base, "warzone night", &[]).unwrap();
        let file = base.join("x.beacon");
        std::fs::write(&file, bytes).unwrap();
        let mut a = App::new(base.join("data"), Vec::new());
        a.load(&file);
        for size in [(800.0, 600.0), (1024.0, 768.0), (1920.0, 1080.0)] {
            for p in [Page::Start, Page::Zone, Page::Bots] {
                a.page = p;
                let mut list = List::default();
                let mut seen = Vec::new();
                for _ in 0..20 {
                    let f = frame(size);
                    let all = page(&a, &mut list, size);
                    for (i, d) in all.iter().enumerate() {
                        let r = d.rect;
                        assert!(
                            r.x >= f.x && r.x + r.w <= f.x + f.w && r.y + r.h <= f.y + f.h,
                            "{p:?} {size:?} {d:?}"
                        );
                        for e in &all[i + 1..] {
                            let e_end = e.rect.x + e.rect.w;
                            let over = r.x + 0.5 < e_end && e.rect.x + 0.5 < r.x + r.w;
                            let same_line = (r.y - e.rect.y).abs() < 1.0;
                            assert!(!(over && same_line), "{p:?} {size:?} {d:?} {e:?}");
                        }
                        if d.hit.is_some() {
                            let c = r.center();
                            assert_eq!(under(&a, &mut list, size, (c.x, c.y)), d.hit);
                            seen.push(d.hit);
                        }
                    }
                    list.wheel(3, count(&a, size), rows(size));
                }
                let last = a.lines().iter().rev().find_map(|l| l.right.last()?.hit);
                assert!(last.is_none() || seen.contains(&last), "{p:?}: {last:?}");
            }
        }
        // A question is in front of the page.
        a.press(Hit::Stop);
        let size = (1024.0, 768.0);
        let (_, all) = question(&a, size).unwrap();
        let yes = all.iter().find(|d| d.hit == Some(Hit::Yes)).unwrap().rect;
        let mut list = List::default();
        let c = yes.center();
        assert_eq!(under(&a, &mut list, size, (c.x, c.y)), Some(Hit::Yes));
        a.update(Input {
            esc: true,
            ..Default::default()
        });
        assert!(question(&a, size).is_none());
    }
}
