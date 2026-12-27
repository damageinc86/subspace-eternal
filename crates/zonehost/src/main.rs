//! Zone Host: serves a zone on the internet from a public beacon file
//! (owner, 2026-12-25). Design:
//! `docs/superpowers/specs/2026-12-25-internet-play-design.md`.

// No extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
#[cfg(test)]
mod screens;

use app::{App, Hit, Page};
use look::panel::Input;
use macroquad::window::Conf;
use zones::freeze_log::event;

fn window_conf() -> Conf {
    look::panel::conf("Zone Host - Subspace Eternal")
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

fn main() {
    // (Before the window: it may be what doesn't work.)
    let _log = zones::freeze_log::Log::plain("zone-host");
    accounts::official::only();
    look::panel::open(window_conf(), run());
}

async fn run() {
    event(format_args!("graphics: {}", look::panel::graphics()));
    let program = zones::bot_files::program_dir();
    let data = zones::hosted::data_dir().unwrap_or_else(|| program.join("zone host"));
    let mut app = App::new(data, app::places());
    dev(&mut app);
    look::panel::run(&mut app).await;
    event("Zone Host closed");
}
