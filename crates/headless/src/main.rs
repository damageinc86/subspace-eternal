//! The server program: runs the zone or the directory whose folder it lies
//! in (`zones::away`), without a window, on a rented computer or any other.
//!
//! `--version`, `--port` (the port its players use) and `--last` (how it went
//! last) are for the start script.

use headless::run;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use zones::freeze_log::event;

fn main() -> std::process::ExitCode {
    let root = zones::bot_files::program_dir();
    match std::env::args().nth(1).as_deref() {
        None => serve(&root),
        Some("--version") => {
            println!(
                "Subspace Eternal server, version {} (network {})",
                env!("CARGO_PKG_VERSION"),
                net::msg::PROTOCOL
            );
            0.into()
        }
        Some("--port") => {
            println!("{}", run::port(&root));
            0.into()
        }
        Some("--last") => {
            println!("{}", run::last(&root));
            0.into()
        }
        Some(_) => {
            eprintln!("Run it without anything behind its name. See \"START HERE.txt\".");
            2.into()
        }
    }
}

fn serve(root: &Path) -> std::process::ExitCode {
    let _log = zones::freeze_log::Log::plain("server");
    let quit = Arc::<AtomicBool>::default();
    let q = quit.clone();
    // The computer shuts down, or somebody pressed Ctrl+C.
    if let Err(e) = ctrlc::set_handler(move || q.store(true, Relaxed)) {
        event(format_args!("ERROR no goodbye when it is ended: {e}"));
    }
    match run::run(root, &quit) {
        Ok(why) => {
            run::note(root, &why);
            0.into()
        }
        // (The system starts it again after a while.)
        Err(why) => {
            event(format_args!("ERROR {why}"));
            run::note(root, &format!("ERROR: {why}"));
            1.into()
        }
    }
}
