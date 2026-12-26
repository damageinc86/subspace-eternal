//! Running what the folder holds until it is told to stop.

use server::End;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use zones::away::{take_in, Kind, Made};
use zones::freeze_log::event;
use zones::{beacon, home, hosted};

/// How it is, in words, for whoever looks into the folder.
const STATUS: &str = "status.txt";
/// Somebody wants it to end (where a program can't be told otherwise).
const STOP: &str = "stop.txt";
const LOOK: Duration = Duration::from_millis(100);

/// For the screen, and for [`last`].
pub fn note(root: &Path, text: &str) {
    println!("{text}");
    let _ = hosted::write_whole(&root.join(STATUS), format!("{text}\n").as_bytes());
}

pub fn last(root: &Path) -> String {
    std::fs::read_to_string(root.join(STATUS))
        .unwrap_or("It hasn't run yet.".into())
        .trim()
        .to_owned()
}

fn told_to_end(root: &Path, quit: &AtomicBool) -> bool {
    let stop = root.join(STOP);
    if stop.is_file() {
        let _ = std::fs::remove_file(stop);
        quit.store(true, Relaxed);
    }
    quit.load(Relaxed)
}

/// The port its settings name.
pub fn port(root: &Path) -> u16 {
    let Ok(m) = Made::open(root) else {
        return server::FIRST_PORT;
    };
    let dir = m.dir(root);
    match m.kind {
        Kind::Directory => directory::Settings::open(&dir).port,
        Kind::Zone => zone(root, &m).map_or(server::FIRST_PORT, |z| z.settings.port),
    }
}

struct Zone {
    beacon: beacon::BeaconFile,
    bytes: Vec<u8>,
    settings: hosted::Settings,
}

fn zone(root: &Path, m: &Made) -> Result<Zone, String> {
    let at = m.dir(root).join(format!("zone.{}", beacon::ENDING));
    let bytes = std::fs::read(&at).map_err(|e| format!("The beacon can't be read ({e})."))?;
    let beacon = beacon::read(&bytes)?;
    let (_, settings) = hosted::open(&root.join("data"), &beacon);
    Ok(Zone {
        beacon,
        bytes,
        settings,
    })
}

/// `Ok`: it ended as it should, and stays so. `Err`: something is wrong.
pub fn run(root: &Path, quit: &AtomicBool) -> Result<String, String> {
    let _ = std::fs::remove_file(root.join(STOP));
    let m = Made::open(root)?;
    match m.kind {
        Kind::Zone => run_zone(root, &m, quit),
        Kind::Directory => run_directory(root, &m, quit),
    }
}

fn run_zone(root: &Path, m: &Made, quit: &AtomicBool) -> Result<String, String> {
    let owner = m.owner.ok_or("This folder doesn't say who its owner is.")?;
    loop {
        let dir = take_in(root, m)?;
        let started = zone(root, m).and_then(|z| {
            hosted::start_on_server(&dir, &z.beacon, &z.bytes, &z.settings, owner)
                .map(|h| (z.settings, h))
        });
        let (settings, h) = match started {
            Ok(s) => s,
            Err(e) if hosted::beacon_before(&dir) => {
                event(format_args!(
                    "ERROR the new beacon doesn't start, back to the one before: {e}"
                ));
                continue;
            }
            Err(e) => return Err(e),
        };
        let port = h.port();
        if port != settings.port {
            event(format_args!("ERROR port {} is in use", settings.port));
        }
        note(
            root,
            &format!("The zone \"{}\" runs on port {port}.", settings.name),
        );
        while !told_to_end(root, quit) && h.running() && !h.stopping() {
            h.write_log();
            std::thread::sleep(LOOK);
        }
        let (asked, why) = (h.stopping(), h.why());
        let failed = !asked && !quit.load(Relaxed);
        h.stop();
        h.write_log();
        drop(h);
        if quit.load(Relaxed) {
            return Ok("Stopped.".into());
        }
        if failed {
            return Err(
                "A part of the zone failed, so it was shut down. Its records are safe.".into(),
            );
        }
        match why {
            End::ShutDown => {
                return Ok("Its owner shut it down from his Zone Host.".into());
            }
            End::Restart => event("starting again, as the owner wants"),
            End::GoHome => {
                note(
                    root,
                    "The zone goes home: waiting for its owner to fetch it.",
                );
                let stop = || told_to_end(root, quit);
                match home::hand_over(&dir, port, &owner, home::PATIENCE, stop) {
                    Ok(true) => return Ok("The zone is at its owner's home again.".into()),
                    Ok(false) if quit.load(Relaxed) => return Ok("Stopped.".into()),
                    Ok(false) => event("its owner didn't fetch it: it runs here again"),
                    Err(e) => event(format_args!("ERROR it can't go home: {e}")),
                }
            }
        }
    }
}

fn run_directory(root: &Path, m: &Made, quit: &AtomicBool) -> Result<String, String> {
    let dir = take_in(root, m)?;
    let settings = directory::Settings::open(&dir);
    let d = directory::start(&dir, &settings)?;
    if d.port() != settings.port {
        event(format_args!("ERROR port {} is in use", settings.port));
    }
    note(
        root,
        &format!(
            "The directory \"{}\" runs on port {}.",
            settings.name,
            d.port()
        ),
    );
    let write = || {
        for l in d.take_log() {
            event(format_args!("directory: {l}"));
        }
    };
    while !told_to_end(root, quit) && d.alive() {
        write();
        std::thread::sleep(LOOK);
    }
    write();
    if quit.load(Relaxed) {
        return Ok("Stopped.".into());
    }
    Err("The directory stopped by itself.".into())
}
