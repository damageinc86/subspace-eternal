//! Directory Host: the list of zones that players see (owner, 2026-12-25).
//! Design: `docs/superpowers/specs/2026-12-25-internet-play-design.md`.

// No extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use app::{App, Hit, Page};
use look::panel::Input;
use macroquad::window::Conf;
use zones::freeze_log::event;

fn window_conf() -> Conf {
    look::panel::conf("Directory Host - Subspace Eternal")
}

/// Developer options for screenshots: SSR_HOST_START=1 starts it,
/// SSR_HOST_SCREEN=zones|pilots|emails|log|router|quit.
fn dev(app: &mut App) {
    if std::env::var("SSR_HOST_START").is_ok() {
        app.press(Hit::Start);
        if app.ask == Some(app::Ask::Firewall) {
            app.press(Hit::Yes);
        }
    }
    match std::env::var("SSR_HOST_SCREEN").as_deref() {
        Ok("zones") => app.press(Hit::Go(Page::Zones)),
        Ok("pilots") => app.press(Hit::Go(Page::Pilots)),
        Ok("emails") => app.press(Hit::Go(Page::Emails)),
        Ok("log") => app.press(Hit::Go(Page::Log)),
        Ok("router") => app.press(Hit::Router),
        Ok("quit") => app.update(Input {
            close: true,
            ..Default::default()
        }),
        _ => {}
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    accounts::official::only();
    let _log = zones::freeze_log::Log::plain("directory-host");
    let program = zones::bot_files::program_dir();
    let data = zones::hosted::data_dir().unwrap_or_else(|| program.join("directory host"));
    let mut app = App::new(data);
    dev(&mut app);
    look::panel::run(&mut app).await;
    event("Directory Host closed");
}
