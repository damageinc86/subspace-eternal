//! Pilot Database: who the pilots of all zones are (owner, 2026-12-31).
//! Design: `docs/superpowers/specs/2026-12-31-pilot-database-and-tickets-design.md`.

// No extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use app::{App, Ask, Hit, Page};
use macroquad::window::Conf;
use zones::freeze_log::event;

fn window_conf() -> Conf {
    look::panel::conf("Pilot Database - Subspace Eternal")
}

/// Developer options for screenshots: SSR_HOST_START=1 starts it,
/// SSR_HOST_SCREEN=emails|log|router.
fn dev(app: &mut App) {
    if std::env::var("SSR_HOST_START").is_ok() {
        app.press(Hit::Start);
        if app.ask == Some(Ask::Firewall) {
            app.press(Hit::Yes);
        }
    }
    match std::env::var("SSR_HOST_SCREEN").as_deref() {
        Ok("emails") => app.press(Hit::Go(Page::Emails)),
        Ok("log") => app.press(Hit::Go(Page::Log)),
        Ok("router") => app.press(Hit::Router),
        _ => {}
    }
}

fn main() {
    // (Before the window: it may be what doesn't work.)
    let _log = zones::freeze_log::Log::plain("pilot-database");
    look::panel::open(window_conf(), run());
}

async fn run() {
    event(format_args!("graphics: {}", look::panel::graphics()));
    let program = zones::bot_files::program_dir();
    let data = zones::hosted::data_dir().unwrap_or_else(|| program.join("pilot database"));
    let mut app = App::new(data);
    dev(&mut app);
    look::panel::run(&mut app).await;
    event("Pilot Database closed");
}
