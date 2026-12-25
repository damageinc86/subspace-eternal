//! Zone Host: serves a zone on the internet from a public beacon file
//! (owner, 2026-12-25). Design:
//! `docs/superpowers/specs/2026-12-25-internet-play-design.md`.

// No extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod screens;

use app::{App, Hit, Input, Page};
use look::repeat::KeyRepeat;
use look::text::{tallfont, BitmapFont};
use look::view;
use look::widgets::List;
use macroquad::prelude::*;
use zones::freeze_log::event;

const HEADING: &[u8] = include_bytes!("../../../assets/fonts/SquarishSansCT-RegularSC.ttf");

fn window_conf() -> Conf {
    look::window::dpi_aware();
    // Developer option SSR_WINDOW=1920x1080 (for screenshots).
    let size = std::env::var("SSR_WINDOW").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    });
    let (w, h) = size.unwrap_or((1024, 768));
    let mut conf = Conf {
        window_title: "Zone Host - Subspace Eternal".to_owned(),
        window_width: w,
        window_height: h,
        window_resizable: true,
        ..Default::default()
    };
    conf.platform.swap_interval = Some(1);
    conf
}

/// Developer options for screenshots: SSR_HOST_BEACON=<file> loads it,
/// SSR_HOST_START=1 starts it, SSR_HOST_SCREEN=bots|players|log|router|quit.
fn dev(app: &mut App) {
    let var = |k: &str| std::env::var(k).ok();
    if let Some(p) = var("SSR_HOST_BEACON") {
        app.load(std::path::Path::new(&p));
    }
    if var("SSR_HOST_START").is_some() {
        app.press(Hit::Start);
        if app.ask == Some(app::Ask::Firewall) {
            app.press(Hit::Yes);
        }
    }
    match var("SSR_HOST_SCREEN").as_deref() {
        Some("bots") => app.press(Hit::Go(Page::Bots)),
        Some("players") => app.press(Hit::Go(Page::Players)),
        Some("log") => app.press(Hit::Go(Page::Log)),
        Some("router") => app.press(Hit::Router),
        Some("quit") => app.update(Input {
            close: true,
            ..Default::default()
        }),
        _ => {}
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let _log = zones::freeze_log::Log::plain("zone-host");
    prevent_quit();
    let program = zones::bot_files::program_dir();
    let data = zones::hosted::data_dir().unwrap_or_else(|| program.join("zone host"));
    let mut app = App::new(data, app::places());
    dev(&mut app);
    let heading = load_ttf_font_from_bytes(HEADING).expect("built-in font is valid");
    let fonts = screens::Fonts {
        text: BitmapFont::new(&tallfont()),
        heading,
    };
    let screenshot = std::env::var("SSR_SCREENSHOT").ok().and_then(|v| {
        let (path, frames) = v.rsplit_once(',')?;
        Some((path.to_owned(), frames.parse::<u32>().ok()?))
    });
    let (mut list, mut page, mut back) = (List::default(), app.page, KeyRepeat::default());
    let mut frame = 0;
    while !app.done {
        let scale = view::auto_ui_scale(screen_height());
        view::set(1.0, scale);
        let size = (view::ui_w(), view::ui_h());
        let shown = screens::rows(size);
        let wheel = mouse_wheel().1;
        let n = screens::count(&app, size);
        // At the end of the log, new lines keep it there.
        let at_end = list.first + shown >= n;
        if wheel != 0.0 && app.ask.is_none() {
            list.wheel(if wheel < 0.0 { 3 } else { -3 }, n, shown);
        }
        for (key, by) in [(KeyCode::PageDown, 1), (KeyCode::PageUp, -1)] {
            if is_key_pressed(key) && app.ask.is_none() {
                list.wheel(by * shown as i32, n, shown);
            }
        }
        let press = is_mouse_button_pressed(MouseButton::Left)
            .then(|| screens::under(&app, &mut list, size, view::ui_mouse()))
            .flatten();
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
        let n = screens::count(&app, size);
        if app.page != page {
            page = app.page;
            list.first = if screens::follows(page) { n } else { 0 };
        } else if at_end && wheel >= 0.0 && screens::follows(page) {
            list.first = n;
        }
        view::ui_layer();
        screens::draw(&app, &mut list, &fonts);
        frame += 1;
        if let Some((path, _)) = screenshot.as_ref().filter(|s| s.1 == frame) {
            get_screen_data().export_png(path);
            break;
        }
        next_frame().await;
    }
    event("Zone Host closed");
}
