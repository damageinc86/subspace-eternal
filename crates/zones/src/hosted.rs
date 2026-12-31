//! Hosting a public zone from a beacon file: its folder on the host's
//! computer, and running it. Used by Zone Host's windows and, without them,
//! on a rented machine.
//!
//! `hosted/<zone number>/` in the player's data folder holds the zone's
//! identity (`server.cert`, `server.key`), the beacon it runs
//! (`zone.beacon`), its settings (`zone.txt`) and its records (`scores/`). A
//! newer beacon of the same zone goes on with all of it.

use crate::beacon::{BeaconFile, ENDING};
use crate::freeze_log::event;
use crate::lan::host::Host;
use crate::rights::Rule;
use net::cert::{Fingerprint, Identity};
use net::player::{Id, Key};
use net::veil::{self, Lock};
use server::listing::{directory_address, players_address, Listed};
use server::pilots::Roll;
use server::{About, Beacon, Book, End, Grounds, Owners, Public};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const FOLDER: &str = "hosted";
/// The key the owner's program proves itself to his zones with. Not in a
/// zone's own folder: that may go to a rented machine.
pub const CONTROL_KEY: &str = "control.key";
const SETTINGS: &str = "zone.txt";
/// People in a zone unless its owner says otherwise.
pub const MOST_PLAYERS: u16 = 60;
/// Longest name (as the original's zone lists take) and description.
pub const MOST_NAME: usize = 32;
pub const MOST_DESCRIPTION: usize = 200;
/// What `?getnews` tells.
pub const MOST_NEWS: usize = 1000;

/// What the owner changed about an arena while it ran.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub arena: String,
    /// The line-up it starts with, in place of the beacon's.
    pub start: Option<String>,
    pub rule: Option<Rule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: String,
    pub description: String,
    pub news: String,
    pub port: u16,
    pub most: u16,
    /// Players with the owner's rights in the game.
    pub owners: Vec<Id>,
    pub kept: Vec<Kept>,
    /// Directories it is listed in, and the address players use (empty:
    /// where it is).
    pub directories: Vec<String>,
    pub address: String,
    /// Players without an account may come in.
    pub guests: bool,
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn id_of(s: &str) -> Option<Id> {
    let mut id = [0; 32];
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(id)
}

/// One line without anything odd in it, at most `most` letters.
pub fn plain(s: &str, most: usize) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control()).collect();
    clean.trim().chars().take(most).collect()
}

impl Settings {
    pub fn new(b: &BeaconFile) -> Settings {
        Settings {
            name: plain(&b.name, MOST_NAME),
            description: String::new(),
            news: String::new(),
            port: server::FIRST_PORT,
            most: MOST_PLAYERS,
            owners: Vec::new(),
            kept: Vec::new(),
            directories: Vec::new(),
            address: String::new(),
            guests: true,
        }
    }

    fn kept(&mut self, arena: &str) -> &mut Kept {
        let i = self.kept.iter().position(|k| k.arena == arena);
        let i = i.unwrap_or_else(|| {
            self.kept.push(Kept {
                arena: arena.to_owned(),
                ..Default::default()
            });
            self.kept.len() - 1
        });
        &mut self.kept[i]
    }

    /// One of those the owner types, for the next start.
    pub fn set(&mut self, key: &str, v: &str) -> Result<(), &'static str> {
        match key {
            "name" if plain(v, MOST_NAME).is_empty() => return Err("A zone needs a name."),
            "name" => self.name = plain(v, MOST_NAME),
            "description" => self.description = plain(v, MOST_DESCRIPTION),
            "news" => self.news = plain(v, MOST_NEWS),
            "port" => match v.parse().ok().filter(|p| *p >= 1024) {
                Some(p) => self.port = p,
                None => return Err("A port is a number from 1024 to 65535. Usually 7650."),
            },
            "players" => match v.parse().ok().filter(|n| (1..=128).contains(n)) {
                Some(n) => self.most = n,
                None => return Err("From 1 to 128 players."),
            },
            _ => {}
        }
        Ok(())
    }

    pub fn text(&self) -> String {
        let mut out = format!(
            "; A zone of Zone Host (Subspace Eternal)\nname = {}\ndescription = {}\nport = {}\nplayers = {}\n",
            plain(&self.name, MOST_NAME),
            plain(&self.description, MOST_DESCRIPTION),
            self.port,
            self.most
        );
        if !self.news.is_empty() {
            out += &format!("news = {}\n", plain(&self.news, MOST_NEWS));
        }
        for o in &self.owners {
            out += &format!("owner = {}\n", hex(o));
        }
        for d in &self.directories {
            out += &format!("directory = {d}\n");
        }
        if !self.address.is_empty() {
            out += &format!("address = {}\n", self.address);
        }
        if !self.guests {
            out += "guests = no\n";
        }
        for k in &self.kept {
            out += &format!("\narena = {}\n", k.arena);
            if let Some(r) = &k.rule {
                out += &r.text();
            }
            if let Some(s) = &k.start {
                // (A line-up without a line is one too: no bots.)
                out += "starts = here\n";
                for l in s.lines() {
                    out += &format!("bots = {l}\n");
                }
            }
        }
        out
    }

    /// What can't be read keeps what a new zone has.
    pub fn parse(text: &str, b: &BeaconFile) -> Settings {
        let mut s = Settings::new(b);
        for l in text.lines().filter(|l| !l.starts_with(';')) {
            let Some((k, v)) = l.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match (k, s.kept.last_mut()) {
                ("arena", _) => s.kept.push(Kept {
                    arena: v.to_owned(),
                    ..Default::default()
                }),
                ("starts", Some(a)) => {
                    a.start.get_or_insert_default();
                }
                ("bots", Some(a)) => {
                    let t = a.start.get_or_insert_default();
                    t.push_str(v);
                    t.push('\n');
                }
                (_, Some(a)) => {
                    let mut r = a.rule.clone().unwrap_or_default();
                    if r.line(k, v) {
                        a.rule = Some(r);
                    }
                }
                ("name", _) if !v.is_empty() => s.name = plain(v, MOST_NAME),
                ("description", _) => s.description = plain(v, MOST_DESCRIPTION),
                ("news", _) => s.news = plain(v, MOST_NEWS),
                ("port", _) => s.port = v.parse().ok().filter(|p| *p >= 1024).unwrap_or(s.port),
                ("players", _) => s.most = v.parse().map_or(s.most, |n: u16| n.clamp(1, 128)),
                ("directory", _) => {
                    let d = directory_address(v).ok();
                    let d = d.filter(|d| !s.directories.contains(d));
                    s.directories.extend(d);
                }
                ("address", _) => {
                    // (One that can't be read isn't "none": see `Listing`.)
                    s.address = players_address(v).unwrap_or_else(|_| plain(v, 200));
                }
                ("guests", _) => s.guests = v != "no",
                ("owner", _) => s.owners.extend(id_of(v)),
                _ => {}
            }
        }
        s
    }

    /// How arena `i` of the beacon starts: as the owner kept it, else as the
    /// beacon has it.
    pub fn arena(&self, b: &BeaconFile, i: usize) -> (Option<String>, Rule) {
        let a = &b.arenas[i];
        let k = self.kept.iter().find(|k| k.arena == a.arena);
        (
            k.and_then(|k| k.start.clone()).or(a.start.clone()),
            k.and_then(|k| k.rule.clone()).unwrap_or(a.rule.clone()),
        )
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        veil::write(&dir.join(SETTINGS), Lock::default(), self.text().as_bytes())
    }
}

pub use net::files::write_whole;

/// Where the game's programs keep what belongs to the player, not to one
/// copy of the game (owner, 2026-12-24). SSR_DATA_DIR (developer option)
/// names another place, for two on one computer. `None`: the system names no
/// place.
pub fn data_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    if let Some(d) = var("SSR_DATA_DIR") {
        return Some(d.into());
    }
    if let Some(d) = var("APPDATA") {
        return Some(Path::new(&d).join("Subspace Eternal"));
    }
    var("HOME").map(|d| Path::new(&d).join(".local/share/subspace-eternal"))
}

/// A zone's number as a file's name: a beacon may come from anywhere.
pub fn file_of(number: &str) -> String {
    let ok = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if (1..=64).contains(&number.len()) && number.chars().all(ok) {
        return number.to_lowercase();
    }
    hex(&net::cert::sha256(number.as_bytes())[..16])
}

/// The folder of the beacon's zone, and its settings as they were left (new
/// ones for a zone never hosted here).
pub fn open(data: &Path, b: &BeaconFile) -> (PathBuf, Settings) {
    let dir = data.join(FOLDER).join(file_of(&b.number));
    let text = veil::read(&dir.join(SETTINGS), Lock::default()).unwrap_or_default();
    (dir, Settings::parse(&String::from_utf8_lossy(&text), b))
}

/// Zones hosted on this computer before: the beacon each ran last, and its
/// name; by name.
pub fn before(data: &Path) -> Vec<(PathBuf, String)> {
    let dirs = std::fs::read_dir(data.join(FOLDER)).into_iter().flatten();
    let mut all: Vec<_> = (dirs.flatten())
        .filter_map(|e| {
            let b = e.path().join("zone").with_extension(ENDING);
            let text = veil::read_text(&e.path().join(SETTINGS), Lock::default()).ok()?;
            let name = (text.lines().filter_map(|l| l.split_once('=')))
                .find(|(k, _)| k.trim() == "name")
                .map(|(_, v)| plain(v, MOST_NAME))?;
            b.is_file().then_some((b, name))
        })
        .collect();
    all.sort_by_key(|a| (a.1.to_lowercase(), a.0.clone()));
    all
}

/// A zone that runs in this program.
pub struct Hosted {
    beacon: Beacon,
    pub fingerprint: Fingerprint,
    settings: Arc<Mutex<Settings>>,
    /// Nobody else runs the zone from this folder meanwhile.
    _lock: std::fs::File,
}

/// Nobody else runs the zone in this folder, or changes it, as long as the
/// file is kept.
pub fn lock(dir: &Path) -> Result<std::fs::File, String> {
    let fail = |e: std::io::Error| format!("The zone's folder can't be used ({e}).");
    std::fs::create_dir_all(dir).map_err(fail)?;
    let f = std::fs::File::create(dir.join("lock")).map_err(fail)?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(_) => Err("This zone is already running on this computer.".into()),
    }
}

/// The folder of a zone that is to run somewhere else first: its identity,
/// settings and beacon.
pub fn prepare(dir: &Path, bytes: &[u8], settings: &Settings) -> Result<(), String> {
    let _lock = lock(dir)?;
    Identity::load_or_make(dir)?;
    if !dir.join("server.key").is_file() {
        return Err("The zone's folder can't be written to.".into());
    }
    settings.save(dir)?;
    write_whole(&dir.join("zone").with_extension(ENDING), bytes)
}

/// Save the settings of a zone that isn't running (in another window of
/// Zone Host, say).
pub fn save(dir: &Path, s: &Settings) -> Result<(), String> {
    let _lock = lock(dir)?;
    s.save(dir)
}

/// What an owner far away can do to the zone's folder on its server.
struct Yard {
    dir: PathBuf,
    beacon: Arc<Vec<u8>>,
    number: String,
    settings: Arc<Mutex<Settings>>,
}

impl Grounds for Yard {
    fn beacon(&self) -> Arc<Vec<u8>> {
        self.beacon.clone()
    }

    fn settings(&self) -> Vec<u8> {
        let s = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.text().into_bytes()
    }

    fn change(&mut self, lines: &str) -> Result<(), String> {
        let mut s = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        let mut new = s.clone();
        for (k, v) in lines.lines().filter_map(|l| l.split_once('=')) {
            // (Its owner couldn't reach it any more: firewalls know the old.)
            if k.trim() == "port" {
                return Err("The port of a zone on a server is changed at home.".into());
            }
            new.set(k.trim(), v.trim())?;
        }
        new.save(&self.dir)?;
        *s = new;
        Ok(())
    }

    fn take_beacon(&mut self, data: Vec<u8>) -> Result<(), String> {
        let b = crate::beacon::read(&data)?;
        if b.number != self.number {
            return Err(OTHER_ZONE.into());
        }
        // (If it doesn't start with the new one: see `beacon_before`.)
        write_whole(&self.dir.join(BEFORE), &self.beacon)?;
        write_whole(&self.dir.join("zone").with_extension(ENDING), &data)
    }
}

pub const OTHER_ZONE: &str =
    "That is another zone's beacon. A zone takes only newer beacons of its \
                              own, exported from the same arena or crate.";
/// The beacon it ran before the newest one, until that has started once.
const BEFORE: &str = "zone.before";

/// The newest beacon doesn't start: back to the one before, if there is one.
pub fn beacon_before(dir: &Path) -> bool {
    std::fs::rename(dir.join(BEFORE), dir.join("zone").with_extension(ENDING)).is_ok()
}

/// Run the zone. `bytes`: the beacon file as it is, to keep.
pub fn start(
    dir: &Path,
    beacon: &BeaconFile,
    bytes: &[u8],
    settings: &Settings,
    control: Id,
) -> Result<Hosted, String> {
    run(dir, beacon, bytes, settings, control, false)
}

/// The same on a server: its owner far away may also change its settings,
/// start it again, give it another beacon and bring it home.
pub fn start_on_server(
    dir: &Path,
    beacon: &BeaconFile,
    bytes: &[u8],
    settings: &Settings,
    control: Id,
) -> Result<Hosted, String> {
    let h = run(dir, beacon, bytes, settings, control, true)?;
    let _ = std::fs::remove_file(dir.join(BEFORE));
    Ok(h)
}

fn run(
    dir: &Path,
    beacon: &BeaconFile,
    bytes: &[u8],
    settings: &Settings,
    control: Id,
    on_server: bool,
) -> Result<Hosted, String> {
    let lock = lock(dir)?;
    let zone = Arc::new(beacon.zone()?);
    // (A new identity that can't be kept would be a new zone every time.)
    let identity = Identity::load_or_make(dir)?;
    if !dir.join("server.key").is_file() {
        return Err("The zone's folder can't be written to.".into());
    }
    settings.save(dir)?;
    write_whole(&dir.join("zone").with_extension(ENDING), bytes)?;
    let shared = Arc::new(Mutex::new(settings.clone()));
    let grounds = on_server.then(|| -> Box<dyn Grounds> {
        Box::new(Yard {
            dir: dir.to_owned(),
            beacon: Arc::new(bytes.to_vec()),
            number: beacon.number.clone(),
            settings: shared.clone(),
        })
    });
    let change = {
        let (shared, dir) = (shared.clone(), dir.to_owned());
        move |f: &mut dyn FnMut(&mut Settings)| {
            let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut s);
            let saved = s.save(&dir);
            if let Err(e) = &saved {
                event(format_args!("ERROR zone: {e}"));
            }
            saved
        }
    };
    let owners = {
        let change = change.clone();
        let changed = Box::new(move |all: &[Id]| {
            let _ = change(&mut |s| s.owners = all.to_vec());
        });
        Arc::new(Owners::new(&settings.owners, changed))
    };
    let sets = Arc::new(beacon.all_sets());
    let arenas = zone.arenas();
    let makers = (0..arenas.len())
        .map(|i| -> server::Maker {
            let (zone, sets, change) = (zone.clone(), sets.clone(), change.clone());
            let (start, rule) = settings.arena(beacon, i);
            let name = arenas[i].clone();
            Box::new(move || {
                let game = zone.host_with(i, start.as_deref())?;
                let keep = Box::new(move |start: Option<String>, rule: &Rule| {
                    change(&mut |s| {
                        let k = s.kept(&name);
                        match &start {
                            Some(t) => k.start = Some(t.clone()),
                            None => k.rule = Some(rule.clone()),
                        }
                    })
                });
                let host = Host::new(game, &zone.version());
                Ok(Box::new(host.public(sets.to_vec(), rule, keep)))
            })
        })
        .collect();
    let about = About {
        zone: zone.key.clone(),
        zone_name: settings.name.clone(),
        host: settings.name.clone(),
        arenas,
        copies: zone.copies(),
        files: zone.files.clone(),
        version: env!("CARGO_PKG_VERSION").into(),
        public: true,
    };
    let (book, note) = Book::open(&dir.join("scores").join("zone.scores"), &settings.name)?;
    if let Some(n) = note {
        event(format_args!("zone: {n}"));
    }
    let places = book.places(&zone.numbered_arenas());
    let (roll, notes) = Roll::open(&dir.join("pilots"), settings.guests);
    for n in notes {
        event(format_args!("zone: {n}"));
    }
    let keep_guests = {
        let change = change.clone();
        Box::new(move |may| change(&mut |s| s.guests = may))
    };
    let bans = Arc::new(server::bans::Bans::open(dir)?);
    let public = Public {
        bans,
        roll: Some((Arc::new(roll), keep_guests)),
        port: settings.port,
        most: settings.most.into(),
        owner: control,
        owners,
        description: settings.description.clone(),
        news: settings.news.clone(),
        listed: Listed {
            directories: settings.directories.clone(),
            address: settings.address.clone(),
            changed: Box::new(move |d, a| {
                change(&mut |s| (s.directories, s.address) = (d.to_vec(), a.to_owned()))
            }),
        },
        grounds,
    };
    let running = Beacon::start_public(
        about,
        &identity,
        makers,
        Some((Arc::new(book), places)),
        public,
    )?;
    event(format_args!(
        "zone \"{}\" runs on port {}, server {}, {} players at most",
        settings.name,
        running.port(),
        net::cert::short(&identity.fingerprint()),
        settings.most
    ));
    Ok(Hosted {
        beacon: running,
        fingerprint: identity.fingerprint(),
        settings: shared,
        _lock: lock,
    })
}

impl Hosted {
    pub fn port(&self) -> u16 {
        self.beacon.port()
    }

    pub fn players(&self) -> usize {
        self.beacon.players()
    }

    /// Whether every part of it still runs.
    pub fn running(&self) -> bool {
        self.beacon.running()
    }

    /// Start shutting down; dropping it waits for the goodbyes.
    pub fn stop(&self) {
        self.beacon.stop();
    }

    pub fn stopping(&self) -> bool {
        self.beacon.stopping()
    }

    /// Why it ended.
    pub fn why(&self) -> End {
        self.beacon.why()
    }

    /// Its settings now, with what was kept while it ran.
    pub fn settings(&self) -> Settings {
        let s = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        s.clone()
    }

    /// Its log goes into this program's.
    pub fn write_log(&self) {
        for l in self.beacon.take_log() {
            event(format_args!("zone: {l}"));
        }
    }
}

/// The owner's key, made on first use.
pub fn control_key(data: &Path) -> Result<Key, String> {
    Key::at(&data.join(CONTROL_KEY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beacon;
    use crate::lan::testzone::{build, folder};
    use crate::rights::Who;
    use net::control::{Order, Remote};
    use std::time::{Duration, Instant};

    fn made(name: &str) -> (PathBuf, Vec<u8>, BeaconFile) {
        let base = folder(name);
        build(&base);
        let bytes = beacon::export(&base, "warzone night", &[]).unwrap();
        let b = beacon::read(&bytes).unwrap();
        (base.join("data"), bytes, b)
    }

    fn run(data: &Path, bytes: &[u8], b: &BeaconFile) -> Result<Hosted, String> {
        let (dir, mut s) = open(data, b);
        s.port = 48350;
        start(&dir, b, bytes, &s, control_key(data)?.id())
    }

    fn controls(data: &Path, h: &Hosted) -> Remote {
        let to = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, h.port()));
        Remote::connect(to, Some(h.fingerprint), control_key(data).unwrap()).unwrap()
    }

    fn until(r: &mut Remote, f: impl Fn(&Remote) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !f(r) {
            r.poll().unwrap();
            assert!(Instant::now() < end, "never happens");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn settings_survive_and_junk_does_no_harm() {
        let (_, _, b) = made("hosted-text");
        let mut s = Settings::new(&b);
        assert_eq!((&s.name[..], s.port, s.most), ("Warzone Night", 7650, 60));
        s.description = "Flag war = fun; all welcome".into();
        s.news = "Cup on Friday = 8 pm; come early".into();
        s.owners = vec![[7; 32], [0xab; 32]];
        s.directories = vec!["dir.example.com:7700".into(), "192.0.2.7:9000".into()];
        s.address = "a.ply.gg:41000".into();
        s.kept = vec![
            Kept {
                arena: "svs".into(),
                start: Some("Deploy=on\nBot=Ace, Spider, 0, Normal, Pub\n".into()),
                rule: None,
            },
            Kept {
                arena: "myduel".into(),
                start: Some(String::new()),
                rule: Some(Rule {
                    who: Who::Everyone,
                    sets: vec!["A".into()],
                    pilots: vec![("Dave".into(), Some([9; 32]))],
                    most: 7,
                }),
            },
        ];
        assert_eq!(Settings::parse(&s.text(), &b), s);
        let junk = "port = 80\nplayers = 9999\nowner = xyz\nowner = é\nname =\n=\nbots = x\nfoo";
        let j = Settings::parse(junk, &b);
        assert_eq!((j.port, j.most, &j.name[..]), (7650, 128, "Warzone Night"));
        assert!(j.owners.is_empty() && j.kept.is_empty());
        // A zone's number never leads out of the folder.
        for bad in ["../../x", "", "a/b", "C:\\x", "con."] {
            let f = file_of(bad);
            assert!(
                f.len() == 32 && f.chars().all(|c| c.is_ascii_hexdigit()),
                "{f}"
            );
        }
        assert_eq!(file_of("svs"), "svs");
    }

    /// What the owner orders while it runs is there after a restart, also
    /// with a newer beacon; the zone is known by the same identity.
    #[test]
    fn a_zone_goes_on_after_a_restart_and_with_a_newer_beacon() {
        let (data, bytes, b) = made("hosted-again");
        let h = run(&data, &bytes, &b).unwrap();
        let id = h.fingerprint;
        let mut r = controls(&data, &h);
        until(&mut r, |r| {
            r.ready() && r.arenas.iter().all(|a| !a.1.rule.is_empty())
        });
        assert_eq!(r.arenas.len(), 3);
        let everyone = Rule {
            who: Who::Everyone,
            sets: vec!["Aces".into()],
            pilots: Vec::new(),
            most: 11,
        };
        r.order(&Order::Rule {
            arena: 0,
            rule: everyone.text(),
        });
        let mut l = bots::lineup::Lineup::default();
        l.add_set(&bots::set::builtin_sets()[0]);
        let bots = crate::lan::orders::message(&l, Some);
        r.order_bots(2, bots.clone());
        until(&mut r, |r| {
            !r.arenas[2].1.as_started && r.arenas[2].1.bots.bots.len() > 3
        });
        r.order(&Order::KeepBots { arena: 2 });
        until(&mut r, |r| r.arenas[2].1.as_started);
        // Changed again, but not kept.
        let none = bots::lineup::Lineup::default();
        r.order_bots(2, crate::lan::orders::message(&none, Some));
        until(&mut r, |r| {
            r.arenas[2].1.bots.bots.is_empty() && !r.arenas[2].1.as_started
        });
        r.order(&Order::StartingBots { arena: 2 });
        until(&mut r, |r| r.arenas[2].1.bots.bots.len() == bots.bots.len());
        assert_eq!(h.settings().kept.len(), 2);
        r.leave();
        drop(h);

        // Edited in the arena builder meanwhile, and exported again.
        let mut newer = b.clone();
        newer.arenas[1].rule.most = 33;
        newer.arenas[2].start = None;
        let bytes = beacon::write(&newer);
        let newer = beacon::read(&bytes).unwrap();
        let h = run(&data, &bytes, &newer).unwrap();
        assert_eq!(h.fingerprint, id);
        let mut r = controls(&data, &h);
        until(&mut r, |r| {
            r.ready() && r.arenas.iter().all(|a| !a.1.rule.is_empty())
        });
        assert_eq!(Rule::parse(&r.arenas[0].1.rule), everyone, "kept");
        assert_eq!(
            Rule::parse(&r.arenas[1].1.rule).most,
            33,
            "the newer beacon's"
        );
        assert_eq!(r.arenas[2].1.bots.bots.len(), bots.bots.len(), "kept");
        let there = before(&data);
        assert_eq!(there.len(), 1);
        assert_eq!(there[0].1, "Warzone Night");
        assert_eq!(std::fs::read(&there[0].0).unwrap(), bytes);
    }

    #[test]
    fn a_second_host_is_refused_but_not_after_the_first_is_gone() {
        let (data, bytes, b) = made("hosted-twice");
        let h = run(&data, &bytes, &b).unwrap();
        let e = run(&data, &bytes, &b).err().unwrap();
        assert_eq!(e, "This zone is already running on this computer.");
        assert!(h.running());
        drop(h);
        // (A lock file is still there, as after a crash.)
        assert!(open(&data, &b).0.join("lock").is_file());
        assert!(run(&data, &bytes, &b).is_ok());
    }

    /// The same file on two computers makes two zones; two zones on one
    /// computer get two ports.
    #[test]
    fn two_hosts_are_two_zones() {
        let (data, bytes, b) = made("hosted-two");
        let one = run(&data, &bytes, &b).unwrap();
        let two = run(&data.join("elsewhere"), &bytes, &b).unwrap();
        assert_ne!(one.fingerprint, two.fingerprint);
        assert_ne!(one.port(), two.port());
    }
}
