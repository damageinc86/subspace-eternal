//! The window of the hosting programs (Zone Host, Directory Database Host): pages of
//! lines with things to press on them, in the game's look: starfield, pixel
//! font, grey frames, and what can be pressed lights up under the mouse.
//!
//! What a program shows and does is a [`Pages`], which draws nothing itself
//! and so can be tested; [`run`] is everything else. Where a thing goes is
//! worked out in one place, for drawing it and for the mouse alike.

use crate::repeat::KeyRepeat;
use crate::text::{cursor_on, fit_text, input_tail, tallfont, wrap_text, BitmapFont, TextColour};
use crate::widgets::{hover_fill, progress_bar, tube_frame, List, BAR_BLOCKS, BAR_STEP, CHOSEN};
use crate::{stars, view};
use macroquad::prelude::*;

/// A piece of a line: a text, or something to press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece<H> {
    pub text: String,
    pub hit: Option<H>,
    pub colour: TextColour,
    /// In place of the text: so many percent of a bar.
    pub bar: Option<u8>,
}

/// Pieces beside each other, and those at the right end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line<H> {
    pub left: Vec<Piece<H>>,
    pub right: Vec<Piece<H>>,
}

impl<H> Default for Line<H> {
    fn default() -> Self {
        Line {
            left: Vec::new(),
            right: Vec::new(),
        }
    }
}

impl<H> From<Piece<H>> for Line<H> {
    fn from(p: Piece<H>) -> Self {
        Line {
            left: vec![p],
            right: Vec::new(),
        }
    }
}

impl<H> Line<H> {
    pub fn and(mut self, p: Piece<H>) -> Self {
        self.left.push(p);
        self
    }
    pub fn end(mut self, p: Piece<H>) -> Self {
        self.right.push(p);
        self
    }
}

fn piece<H>(t: impl Into<String>, hit: Option<H>, colour: TextColour) -> Piece<H> {
    Piece {
        text: t.into(),
        hit,
        colour,
        bar: None,
    }
}

/// How far something is that takes more than a few seconds, from 0 to 1.
pub fn bar<H>(done: f32) -> Piece<H> {
    let wide = (BAR_BLOCKS as f32 * BAR_STEP / BitmapFont::W).ceil() as usize;
    Piece {
        bar: Some((done.clamp(0.0, 1.0) * 100.0) as u8),
        ..piece(" ".repeat(wide), None, TextColour::Green)
    }
}

pub fn text<H>(t: impl Into<String>) -> Piece<H> {
    piece(t, None, TextColour::Green)
}

pub fn grey<H>(t: impl Into<String>) -> Piece<H> {
    piece(t, None, TextColour::White)
}

pub fn bright<H>(t: impl Into<String>) -> Piece<H> {
    piece(t, None, TextColour::Yellow)
}

pub fn bad<H>(t: impl Into<String>) -> Piece<H> {
    piece(t, None, TextColour::Red)
}

pub fn head<H>(t: impl Into<String>) -> Line<H> {
    piece(t, None, TextColour::Pink).into()
}

pub fn button<H>(t: impl Into<String>, hit: H) -> Piece<H> {
    piece(t, Some(hit), TextColour::Yellow)
}

/// A window in front of everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question<H> {
    pub title: String,
    pub text: String,
    pub answers: Vec<(String, H)>,
}

/// What happened on the keyboard and mouse this frame.
#[derive(Clone, Debug)]
pub struct Input<H> {
    pub letters: Vec<char>,
    pub back: u32,
    pub enter: bool,
    pub esc: bool,
    pub press: Option<H>,
    /// A file was dropped on the window.
    pub dropped: Option<std::path::PathBuf>,
    /// The window's close button.
    pub close: bool,
}

impl<H> Default for Input<H> {
    fn default() -> Self {
        Input {
            letters: Vec::new(),
            back: 0,
            enter: false,
            esc: false,
            press: None,
            dropped: None,
            close: false,
        }
    }
}

pub trait Pages {
    /// A thing that can be pressed.
    type Hit: Copy + PartialEq + std::fmt::Debug;
    /// The program's name.
    fn title(&self) -> &'static str;
    /// The pages to choose from, and which is shown.
    fn tabs(&self) -> Vec<(&'static str, Self::Hit, bool)>;
    fn lines(&self) -> Vec<Line<Self::Hit>>;
    /// The piece with this hit is being typed into.
    fn typing(&self) -> Option<Self::Hit>;
    fn question(&self) -> Option<Question<Self::Hit>>;
    /// The line under the page.
    fn note(&self) -> Option<&str>;
    /// How far that is, from 0 to 1: a bar beside the note.
    fn progress(&self) -> Option<f32> {
        None
    }
    /// Whether the page keeps to its end as lines are added (a log).
    fn follows(&self) -> bool;
    /// A small window in the middle, as high as its lines need, so many letters wide. If not,
    /// it takes the whole height.
    fn small(&self) -> Option<usize> {
        None
    }
    fn update(&mut self, i: Input<Self::Hit>);
    fn done(&self) -> bool;
}

/// Letters in a line of the page.
pub const COLUMNS: usize = 96;
const ROW: f32 = BitmapFont::H + 5.0;
const EDGE: f32 = 16.0;
/// Height of the heading and the pages' names.
const TOP: f32 = 78.0;
const QUESTION: usize = 74;

/// A piece where it is drawn.
#[derive(Clone, Debug)]
pub struct Drawn<H> {
    pub rect: Rect,
    pub text: String,
    pub colour: TextColour,
    pub hit: Option<H>,
    /// The page that is shown (among the names of all).
    chosen: bool,
    bar: Option<u8>,
}

fn frame((w, h): (f32, f32)) -> Rect {
    let fw = (COLUMNS as f32 * BitmapFont::W + 2.0 * EDGE).min(w - 8.0);
    Rect::new(((w - fw) / 2.0).floor(), 8.0, fw, h - 16.0)
}

/// Rows under the page for what the program has to say. (In a small window there is less
/// room beside each other.)
fn under_page<P: Pages>(app: &P) -> usize {
    if app.small().is_some() {
        3
    } else {
        2
    }
}

/// Where the window is.
pub fn frame_of<P: Pages>(app: &P, (w, h): (f32, f32)) -> Rect {
    let Some(columns) = app.small() else {
        return frame((w, h));
    };
    let fw = (columns as f32 * BitmapFont::W + 2.0 * EDGE).min(w - 8.0);
    let n = wrapped(app, BitmapFont::columns(fw - 2.0 * EDGE)).len() + under_page(app);
    let fh = (TOP + 14.0 + n as f32 * ROW).min(h - 16.0);
    Rect::new(((w - fw) / 2.0).floor(), ((h - fh) / 2.0).floor(), fw, fh)
}

/// Lines of the page that fit.
pub fn rows<P: Pages>(app: &P, size: (f32, f32)) -> usize {
    let f = frame_of(app, size);
    // (The last are for what the program has to say. Half a dot more: these are fractions.)
    (((f.h - TOP - 14.0 + 0.5) / ROW) as usize)
        .saturating_sub(under_page(app))
        .max(1)
}

/// The page's lines, long texts on as many as they need.
fn wrapped<P: Pages>(app: &P, columns: usize) -> Vec<Line<P::Hit>> {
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

pub fn count<P: Pages>(app: &P, size: (f32, f32)) -> usize {
    wrapped(app, BitmapFont::columns(frame_of(app, size).w - 2.0 * EDGE)).len()
}

fn rect(x: f32, y: f32, text: &str) -> Rect {
    Rect::new(x, y, BitmapFont::width(text), ROW)
}

/// Everything of the page, from line `list.first` on.
pub fn page<P: Pages>(app: &P, list: &mut List, size: (f32, f32)) -> Vec<Drawn<P::Hit>> {
    let f = frame_of(app, size);
    let mut out = Vec::new();
    let mut x = f.x + EDGE;
    for (label, to, on) in app.tabs() {
        let t = format!("-= {label} =-");
        out.push(Drawn {
            rect: rect(x, f.y + 44.0, &t),
            colour: if on {
                TextColour::White
            } else {
                TextColour::Yellow
            },
            hit: Some(to),
            text: t,
            chosen: on,
            bar: None,
        });
        x += BitmapFont::width(label) + 72.0;
    }
    let columns = BitmapFont::columns(f.w - 2.0 * EDGE);
    let lines = wrapped(app, columns);
    let end = f.x + f.w - EDGE;
    for (at, i) in list.visible(lines.len(), rows(app, size)).enumerate() {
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
                chosen: false,
                bar: p.bar,
            });
            right -= BitmapFont::W;
        }
        let mut x = f.x + EDGE;
        for p in &lines[i].left {
            let room = (right - x).max(0.0);
            // Where it is typed the end of it shows, with the caret.
            let typed = p.hit.is_some() && p.hit == app.typing();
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
                    chosen: false,
                    bar: p.bar,
                });
            }
            x += BitmapFont::width(&p.text);
        }
    }
    out
}

/// The question in front, if any: its frame, its lines and its answers.
pub fn question<P: Pages>(app: &P, (w, h): (f32, f32)) -> Option<(Rect, Vec<Drawn<P::Hit>>)> {
    let q = app.question()?;
    let (title, text, answers) = (q.title, q.text, q.answers);
    let lines = wrap_text(&text, QUESTION);
    let ww = (QUESTION as f32 * BitmapFont::W + 40.0).min(w - 8.0);
    // (Many answers stand in several rows.)
    let (mut at, mut row) = (0.0, 0.0);
    let mut places = Vec::new();
    for (label, _) in &answers {
        let long = rect(0.0, 0.0, label).w;
        if at > 0.0 && at + long > ww - 40.0 {
            (at, row) = (0.0, row + 1.5);
        }
        places.push((at, row));
        at += long + 24.0;
    }
    let wh = (lines.len() as f32 + 5.0 + row) * ROW + 16.0;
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
        chosen: false,
        bar: None,
    }];
    y += 2.0 * ROW;
    for l in lines {
        out.push(Drawn {
            rect: rect(x, y, &l),
            text: l,
            colour: TextColour::Green,
            hit: None,
            chosen: false,
            bar: None,
        });
        y += ROW;
    }
    for ((label, hit), (at, row)) in answers.into_iter().zip(places) {
        let r = rect(x + at, y + ROW * (1.0 + row), &label);
        out.push(Drawn {
            rect: r,
            text: label,
            colour: TextColour::Yellow,
            hit: Some(hit),
            chosen: false,
            bar: None,
        });
    }
    Some((f, out))
}

/// What is under the mouse. In front of everything: the question.
pub fn under<P: Pages>(
    app: &P,
    list: &mut List,
    size: (f32, f32),
    p: (f32, f32),
) -> Option<P::Hit> {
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

fn put<H>(font: &BitmapFont, all: &[Drawn<H>], lit: bool) {
    for d in all {
        if lit && d.hit.is_some() {
            hover_fill(Rect::new(
                d.rect.x - 2.0,
                d.rect.y - 1.0,
                d.rect.w + 4.0,
                BitmapFont::H + 4.0,
            ));
        }
        match d.bar {
            Some(b) => progress_bar(d.rect.x, d.rect.y + 3.0, BAR_BLOCKS, f32::from(b) / 100.0),
            None => font.draw(&d.text, d.rect.x, d.rect.y + 1.0, d.colour),
        }
    }
}

pub fn draw<P: Pages>(app: &P, list: &mut List, fonts: &Fonts) {
    let size = (view::ui_w(), view::ui_h());
    clear_background(BLACK);
    // (They stand still: owner, 2026-12-27. A program for servers is to be
    // light.)
    stars::draw((4096.0, 4096.0), size);
    let name = concat!("Subspace Eternal ", env!("CARGO_PKG_VERSION"));
    draw_in_front(app, list, &fonts.text, Some(&fonts.heading), 0.88, name);
}

/// The same over whatever is drawn already: a window of the game.
/// `corner`: a few words at the top right.
pub fn draw_in_front<P: Pages>(
    app: &P,
    list: &mut List,
    font: &BitmapFont,
    heading: Option<&Font>,
    opaque: f32,
    corner: &str,
) {
    let size = (view::ui_w(), view::ui_h());
    let f = frame_of(app, size);
    if app.small().is_some() {
        draw_rectangle(0.0, 0.0, size.0, size.1, Color::new(0.0, 0.0, 0.0, 0.4));
    }
    tube_frame(f, Color::new(0.03, 0.06, 0.04, opaque));
    match heading {
        Some(h) => {
            draw_text_ex(
                app.title(),
                f.x + EDGE,
                f.y + 32.0,
                TextParams {
                    font: Some(h),
                    font_size: 28,
                    color: Color::new(0.40, 0.93, 0.35, 1.0),
                    ..Default::default()
                },
            );
        }
        None => {
            font.draw(app.title(), f.x + EDGE, f.y + 18.0, TextColour::Crimson);
        }
    }
    let x = f.x + f.w - EDGE - BitmapFont::width(corner);
    font.draw_faded(corner, x, f.y + 18.0, TextColour::Green, 0.6);
    draw_rectangle(
        f.x + 3.0,
        f.y + TOP - 10.0,
        f.w - 6.0,
        1.0,
        crate::rgb(82, 82, 82),
    );

    let asked = question(app, size);
    let all = page(app, list, size);
    for d in &all {
        if d.chosen {
            draw_rectangle(d.rect.x - 4.0, d.rect.y - 2.0, d.rect.w + 8.0, ROW, CHOSEN);
        }
    }
    put(font, &all, asked.is_none());
    let (n, shown) = (count(app, size), rows(app, size));
    let bottom = f.y + f.h - ROW - 8.0;
    if let Some(note) = app.note().filter(|_| app.small().is_some()) {
        let lines = wrap_text(note, BitmapFont::columns(f.w - 2.0 * EDGE));
        let most = if app.progress().is_some() { 1 } else { 2 };
        for (i, l) in lines.iter().take(most).enumerate() {
            let y = bottom - ROW + i as f32 * ROW;
            font.draw(l, f.x + EDGE, y, TextColour::Yellow);
        }
        if let Some(done) = app.progress() {
            progress_bar(f.x + EDGE, bottom + 2.0, BAR_BLOCKS, done);
        }
    } else if let Some(note) = app.note() {
        let room = f.w - 2.0 * EDGE - 160.0;
        let note = fit_text(note, room);
        font.draw(note, f.x + EDGE, bottom, TextColour::Yellow);
        if let Some(done) = app.progress() {
            let x = f.x + EDGE + BitmapFont::width(note) + 12.0;
            let blocks = ((f.x + f.w - EDGE - x) / BAR_STEP).max(0.0) as usize;
            progress_bar(x, bottom + 2.0, blocks.min(BAR_BLOCKS), done);
        }
    }
    if n > shown {
        let more = format!("{}-{} of {n}", list.first + 1, (list.first + shown).min(n));
        let x = f.x + f.w - EDGE - BitmapFont::width(&more);
        font.draw_faded(&more, x, bottom, TextColour::Green, 0.6);
    }
    if let Some((r, all)) = asked {
        draw_rectangle(0.0, 0.0, size.0, size.1, Color::new(0.0, 0.0, 0.0, 0.5));
        tube_frame(r, Color::new(0.03, 0.06, 0.04, 0.98));
        put(font, &all, true);
    }
}

/// The mouse on it this frame: the wheel moves the page; what was pressed.
pub fn mouse<P: Pages>(app: &P, list: &mut List) -> Option<P::Hit> {
    let size = (view::ui_w(), view::ui_h());
    let shown = rows(app, size);
    let wheel = mouse_wheel().1;
    let n = count(app, size);
    let free = app.question().is_none();
    if wheel != 0.0 && free {
        list.wheel(if wheel < 0.0 { 3 } else { -3 }, n, shown);
    }
    for (key, by) in [(KeyCode::PageDown, 1), (KeyCode::PageUp, -1)] {
        if is_key_pressed(key) && free {
            list.wheel(by * shown as i32, n, shown);
        }
    }
    is_mouse_button_pressed(MouseButton::Left)
        .then(|| under(app, list, size, view::ui_mouse()))
        .flatten()
}

const HEADING: &[u8] = include_bytes!("../../../assets/fonts/SquarishSansCT-RegularSC.ttf");

/// The window as it opens. Developer option SSR_WINDOW=1920x1080 (for
/// screenshots).
pub fn conf(title: &str) -> Conf {
    crate::window::dpi_aware();
    let size = std::env::var("SSR_WINDOW").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    });
    let (w, h) = size.unwrap_or((1024, 768));
    let mut conf = Conf {
        window_title: title.to_owned(),
        window_width: w,
        window_height: h,
        window_resizable: true,
        ..Default::default()
    };
    conf.platform.swap_interval = Some(1);
    conf
}

/// Show it until it is done. Developer option SSR_SCREENSHOT=file,frames.
pub async fn run<P: Pages>(app: &mut P) {
    prevent_quit();
    let fonts = Fonts {
        text: BitmapFont::new(&tallfont()),
        heading: load_ttf_font_from_bytes(HEADING).expect("built-in font is valid"),
    };
    let screenshot = std::env::var("SSR_SCREENSHOT").ok().and_then(|v| {
        let (path, frames) = v.rsplit_once(',')?;
        Some((path.to_owned(), frames.parse::<u32>().ok()?))
    });
    let shown_now = |app: &P| app.tabs().iter().position(|t| t.2);
    let (mut list, mut page, mut back) = (List::default(), None, KeyRepeat::default());
    let mut frame = 0;
    let slow = drawn_by_processor();
    let mut moved = (mouse_position(), get_time());
    while !app.done() {
        let scale = view::auto_ui_scale(screen_height());
        view::set(1.0, scale);
        let size = (view::ui_w(), view::ui_h());
        let shown = rows(app, size);
        let wheel = mouse_wheel().1;
        let n = count(app, size);
        // At the end of the log, new lines keep it there.
        let at_end = list.first + shown >= n;
        let press = mouse(app, &mut list);
        let gone = back.update(
            is_key_pressed(KeyCode::Backspace),
            is_key_down(KeyCode::Backspace),
            get_frame_time(),
        );
        app.update(Input {
            letters: std::iter::from_fn(get_char_pressed).collect(),
            back: gone,
            enter: is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter),
            esc: is_key_pressed(KeyCode::Escape),
            press,
            dropped: get_dropped_files().into_iter().find_map(|f| f.path),
            close: is_quit_requested(),
        });
        let n = count(app, size);
        if shown_now(app) != page {
            page = shown_now(app);
            list.first = if app.follows() { n } else { 0 };
        } else if at_end && wheel >= 0.0 && app.follows() {
            list.first = n;
        }
        view::ui_layer();
        draw(app, &mut list, &fonts);
        frame += 1;
        if let Some((path, _)) = screenshot.as_ref().filter(|s| s.1 == frame) {
            get_screen_data().export_png(path);
            break;
        }
        // Nothing moves by itself here, and these programs run all day beside
        // others: once a second is enough until somebody touches the window.
        let mouse = mouse_position();
        if mouse != moved.0 || wheel != 0.0 || press_or_key() {
            moved = (mouse, get_time());
        }
        if screenshot.is_some() {
        } else if get_time() - moved.1 >= 1.0 {
            crate::window::rest(1000, true);
        } else if slow {
            crate::window::rest(30, false);
        }
        next_frame().await;
    }
}

fn press_or_key() -> bool {
    get_last_key_pressed().is_some() || is_mouse_button_down(MouseButton::Left)
}

/// No graphics card: Mesa draws with the processor (the Windows download for
/// servers brings it along).
fn drawn_by_processor() -> bool {
    graphics().contains("llvmpipe")
}

/// (miniquad has no name for it.)
const GL_RENDERER: u32 = 0x1F01;

/// What draws here, for the log.
pub fn graphics() -> String {
    let name = unsafe {
        let p = miniquad::gl::glGetString(GL_RENDERER);
        if p.is_null() {
            String::new()
        } else {
            let p = std::ffi::CStr::from_ptr(p as *const _);
            p.to_string_lossy().into_owned()
        }
    };
    let gl = unsafe { get_internal_gl() };
    format!("{name}, {}", gl.quad_context.info().gl_version_string)
}

/// Runs a program's window. If this computer can't open one, the player is
/// told why. (The log must be open before: it says more.)
pub fn open(conf: Conf, main: impl std::future::Future<Output = ()> + 'static) {
    let name = conf.window_title.clone();
    // Where Mesa lies next to us it is to draw with the processor. By itself it
    // takes Windows' Direct3D 12 first, and that ended the program at its first
    // picture (seen on a server, 2026-12-26).
    if cfg!(windows) && std::env::var_os("GALLIUM_DRIVER").is_none() {
        std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
        // (A window with some text needs no more, and sharing it out costs.)
        std::env::set_var("LP_NUM_THREADS", "1");
    }
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        macroquad::Window::from_config(conf, main);
    }));
    if done.is_err() {
        crate::window::say(
            &name,
            "This program had to stop.\n\nIf its window never opened, this computer has no graphics \
             support, as many rented servers. Use the download for Windows servers instead (its name \
             ends with \"no-graphics-card\"): it brings its own.\n\nThe newest file in the folder \
             \"logs\" next to the program says more.",
        );
        std::process::exit(1);
    }
}
