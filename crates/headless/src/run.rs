//! Running what the folder holds until it is told to stop.

use accounts::desk::Linked;
use server::End;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use zones::away::{is_gone, take_in, Kind, Made};
use zones::freeze_log::event;
use zones::{beacon, home, hosted};

/// How it is, in words, for whoever looks into the folder.
const STATUS: &str = "status.txt";
/// Somebody wants it to end (where a program can't be told otherwise).
const STOP: &str = "stop.txt";
const LOOK: Duration = Duration::from_millis(100);
const SIGN: Duration = Duration::from_secs(60);
/// A directory's file says how it is after so long.
const HOW: Duration = Duration::from_secs(10);

/// For the screen, and for [`last`].
pub fn note(root: &Path, text: &str) {
    println!("{text}");
    keep(root, text);
}

fn keep(root: &Path, text: &str) {
    let now = zones::freeze_log::clock();
    let text = format!("{text}\nLast sign of life: {now}\n");
    let _ = hosted::write_whole(&root.join(STATUS), text.as_bytes());
}

/// Says the same again now and then: after a power cut one sees how old it
/// is.
struct Alive<'a> {
    root: &'a Path,
    text: String,
    told: Instant,
}

impl<'a> Alive<'a> {
    fn new(root: &'a Path, text: String) -> Alive<'a> {
        note(root, &text);
        Alive {
            root,
            text,
            told: Instant::now(),
        }
    }

    /// Written only if it is something else.
    fn now(&mut self, text: String) {
        if self.text != text {
            keep(self.root, &text);
            (self.text, self.told) = (text, Instant::now());
        }
    }

    fn tick(&mut self) {
        if self.told.elapsed() >= SIGN {
            self.told = Instant::now();
            keep(self.root, &self.text);
        }
    }
}

/// Once more, longer each time, until it works or it is told to stop. (In
/// one log: started anew each time, the first reason would soon be lost.)
pub fn run_on(root: &Path, quit: &AtomicBool) -> String {
    let mut wait = Duration::from_secs(5);
    loop {
        let began = Instant::now();
        let e = match run(root, quit) {
            Ok(end) => return end,
            Err(e) => e,
        };
        event(format_args!("ERROR {e}"));
        note(root, &format!("ERROR: {e}\nIt tries again by itself."));
        if began.elapsed() > Duration::from_secs(3600) {
            wait = Duration::from_secs(5);
        }
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if told_to_end(root, quit) {
                return "Stopped.".into();
            }
            std::thread::sleep(LOOK);
        }
        wait = (wait * 2).min(Duration::from_secs(300));
    }
}

/// A port that is taken is no other one: nobody would find it there.
fn wait_for(port: u16) -> Result<(), String> {
    for _ in 0..100 {
        if net::quic::is_free(port) {
            return Ok(());
        }
        std::thread::sleep(LOOK);
    }
    Err(format!(
        "Port {port} is used by something else on this computer, perhaps another zone. Give this one \
         another port at home, make its folder again and copy it over this one."
    ))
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

const GONE: &str =
    "This was brought home, so it doesn't run here any more. To run it here again, make a \
                    new server folder at home and copy it over this one.";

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
    let mut now = m.clone();
    loop {
        // (Another folder may have been copied over this one meanwhile.)
        if let Some(new) = Made::open(root).ok().filter(|n| n.kind == Kind::Zone) {
            now = new;
        }
        let m = &now;
        if is_gone(root, m) {
            return Ok(GONE.into());
        }
        let owner = m.owner.ok_or("This folder doesn't say who its owner is.")?;
        let (dir, warning) = take_in(root, m)?;
        wait_for(port(root))?;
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
        let mut text = format!("The zone \"{}\" runs on port {port}.", settings.name);
        if let Some(w) = warning {
            event(format_args!("ERROR {w}"));
            text += &format!("\n{w}");
        }
        let mut alive = Alive::new(root, text);
        while !told_to_end(root, quit) && h.running() && !h.stopping() {
            h.write_log();
            alive.tick();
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

/// This folder becomes a new directory with pilots; `other`: the address of
/// one in the network it is to join, or nothing: a test network of its own.
pub fn new_directory(root: &Path, name: &str, other: &str) -> Result<String, String> {
    let mut s = directory::Settings {
        pilots: directory::Pilots::Here,
        ..Default::default()
    };
    let name = net::directory::plain(name, net::directory::MAX_NAME);
    if !name.trim().is_empty() {
        s.name = name.trim().to_owned();
    }
    if !other.trim().is_empty() {
        let at = net::quic::Target::read(other.trim(), net::directory::PORT)
            .map_err(|e| format!("\"{}\" is no address ({e}). Start again.", other.trim()))?;
        s.links.push(at.text());
    }
    s.begin = s.links.is_empty();
    zones::away::begin_directory(root, &s.name, |dir| directory::prepare(dir, &s))?;
    Ok(format!("The directory \"{}\" is made.", s.name))
}

/// For `status.txt`: who is there, and how it is with the other directories.
fn how(s: &directory::Shown) -> String {
    let mut out = format!("Zones: {}. Games: {}.", s.zones.len(), s.games);
    if let Some(p) = &s.pilots {
        out += &format!("\nPilots: {}, {} of them online.", p.pilots, p.online);
        out += &match &p.network {
            Some(n) => {
                let kind = if n.test { "Test network" } else { "Network" };
                let place = n.line.iter().position(|m| m.here);
                let place = place.map_or("not in its line yet".into(), |i| {
                    format!("number {} of {} in line", i + 1, n.line.len())
                });
                format!(
                    "\n{kind} {}: {}\nThis directory is {place}. Leads: {}.",
                    n.short,
                    n.health.text(),
                    match n.who_leads() {
                        (who, None) => who,
                        (who, Some(more)) => format!("{who}. {}", more.trim_end_matches('.')),
                    }
                ) + &n.dead.map_or(String::new(), |t| {
                    format!("\nA test: this directory plays dead for {t} seconds more.")
                }) + &match &n.released[..] {
                    [] => String::new(),
                    all => format!("\nGiven up by their first pilots: {}.", all.join(", ")),
                }
            }
            None => "\nIn no network yet: it waits for the other directory.".into(),
        };
        for m in p.network.iter().flat_map(|n| &n.line) {
            if let Some(b) = m.bad {
                out += &format!("\n\"{}\": {}", m.name, b.text());
                if m.here {
                    out += " (Was the folder copied? Then write \"this is the copy\" to directories.txt.)";
                }
            }
        }
        for l in &p.links {
            let state = match l.linked {
                Linked::Same => "the same pilots".into(),
                Linked::Busy => "catching up...".into(),
                Linked::But(n) => accounts::desk::but(n),
                Linked::No => "not reached now".into(),
            };
            let at = match &l.address[..] {
                "" => "(it calls this one)",
                a => a,
            };
            let name = match &l.name[..] {
                "" => String::new(),
                n => format!(" \"{n}\""),
            };
            out += &format!("\nOther directory{name}, {at}: {state}");
        }
        if let Some(t) = &p.trouble {
            out += &format!("\nERROR {t}");
        }
    }
    out
}

fn run_directory(root: &Path, m: &Made, quit: &AtomicBool) -> Result<String, String> {
    let (dir, warning) = take_in(root, m)?;
    if let Some(w) = warning {
        event(format_args!("ERROR {w}"));
    }
    let settings = directory::Settings::open(&dir);
    wait_for(settings.port)?;
    let d = directory::start(&dir, &settings)?;
    if d.port() != settings.port {
        event(format_args!("ERROR port {} is in use", settings.port));
    }
    let first = format!(
        "The directory \"{}\" runs on port {}.",
        settings.name,
        d.port()
    );
    let mut alive = Alive::new(root, first.clone());
    let mut looked = Instant::now();
    let write = || {
        for l in d.take_log() {
            event(format_args!("directory: {l}"));
        }
    };
    while !told_to_end(root, quit) && d.alive() {
        write();
        if looked.elapsed() >= HOW {
            looked = Instant::now();
            alive.now(format!("{first}\n{}", how(&d.shown())));
        }
        alive.tick();
        std::thread::sleep(LOOK);
    }
    write();
    if quit.load(Relaxed) {
        return Ok("Stopped.".into());
    }
    Err("The directory stopped by itself.".into())
}
