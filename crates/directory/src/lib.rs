//! A directory: the list of zones that point to it, for every game that
//! knows its address (`net::directory`). No screen here; the window is
//! `directoryhost`.

pub mod list;

use list::{Info, List};
use net::cert::{Fingerprint, Identity};
use net::directory::{plain, MAX_NAME, PORT};
use net::quic::Server;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zones::hosted::{lock, write_whole};

const SETTINGS: &str = "directory.txt";
/// Games and zones connected at most.
const MOST: usize = 1500;

/// What its owner chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: String,
    pub port: u16,
    /// Zones he doesn't show.
    pub hidden: Vec<Fingerprint>,
    /// Others reach it through a relay.
    pub relay: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: "My directory".into(),
            port: PORT,
            hidden: Vec::new(),
            relay: false,
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(t: &str) -> Option<Fingerprint> {
    let mut out = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

impl Settings {
    pub fn text(&self) -> String {
        let mut out = format!(
            "; A directory of Directory Host (Subspace Eternal)\nname = {}\nport = {}\n",
            plain(&self.name, MAX_NAME),
            self.port
        );
        if self.relay {
            out += "relay = yes\n";
        }
        for h in &self.hidden {
            out += &format!("hidden = {}\n", hex(h));
        }
        out
    }

    /// What can't be read is as in a new one.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            match k.trim() {
                "name" if !v.is_empty() => s.name = plain(v, MAX_NAME),
                "port" => s.port = v.parse().ok().filter(|p| *p >= 1024).unwrap_or(s.port),
                "relay" => s.relay = v == "yes",
                "hidden" => s.hidden.extend(unhex(v)),
                _ => {}
            }
        }
        s
    }

    pub fn open(dir: &Path) -> Settings {
        let b = std::fs::read(dir.join(SETTINGS)).unwrap_or_default();
        Settings::parse(&String::from_utf8_lossy(&b))
    }

    fn write(&self, dir: &Path) -> Result<(), String> {
        write_whole(&dir.join(SETTINGS), self.text().as_bytes())
    }

    /// Of a directory that isn't running (in another window, say).
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let _lock = lock(dir).map_err(ours)?;
        self.write(dir)
    }
}

fn ours(e: String) -> String {
    if e.contains("already running") {
        return "This directory is already running on this computer.".into();
    }
    e.replace("The zone's folder", "The directory's folder")
}

/// How it is, for its window.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub zones: Vec<Info>,
    /// Games that look at the list now.
    pub games: usize,
}

/// A directory that runs in this program.
pub struct Running {
    port: u16,
    pub fingerprint: Fingerprint,
    dir: std::path::PathBuf,
    settings: Arc<Mutex<Settings>>,
    shown: Arc<Mutex<Shown>>,
    log: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    _lock: std::fs::File,
}

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start(dir: &Path, settings: &Settings) -> Result<Running, String> {
    let lock = lock(dir).map_err(ours)?;
    let id = Identity::load_or_make(dir)?;
    if !dir.join("server.key").is_file() {
        return Err("The directory's folder can't be written to.".into());
    }
    settings.write(dir)?;
    let server = Server::start_for(&id, settings.port, MOST)?;
    let port = server.port();
    let mut list = List::new(Box::new(server), id.fingerprint(), &settings.name);
    list.hidden.clone_from(&settings.hidden);
    list.relay = settings.relay;
    let settings = Arc::new(Mutex::new(settings.clone()));
    let (shown, log) = (Arc::<Mutex<Shown>>::default(), Arc::default());
    let stop = Arc::<AtomicBool>::default();
    let thread = {
        let (settings, shown, stop) = (settings.clone(), shown.clone(), stop.clone());
        let log: Arc<Mutex<Vec<String>>> = Arc::clone(&log);
        std::thread::Builder::new()
            .name(format!("directory-{port}"))
            .spawn(move || {
                let began = Instant::now();
                while !stop.load(Relaxed) {
                    {
                        let s = held(&settings);
                        if list.hidden != s.hidden {
                            list.hidden.clone_from(&s.hidden);
                        }
                        list.relay = s.relay;
                        if list.name != s.name {
                            list.name.clone_from(&s.name);
                        }
                    }
                    list.tick(began.elapsed().as_millis() as u64);
                    *held(&shown) = Shown {
                        zones: list.infos(),
                        games: list.games(),
                    };
                    held(&log).append(&mut list.log);
                    std::thread::sleep(Duration::from_millis(20));
                }
                list.shut_down();
            })
            .map_err(|e| e.to_string())?
    };
    Ok(Running {
        port,
        fingerprint: id.fingerprint(),
        dir: dir.to_owned(),
        settings,
        shown,
        log,
        stop,
        thread: Some(thread),
        _lock: lock,
    })
}

impl Running {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn alive(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    pub fn shown(&self) -> Shown {
        held(&self.shown).clone()
    }

    pub fn settings(&self) -> Settings {
        held(&self.settings).clone()
    }

    /// Something else from now on, and kept.
    pub fn change(&self, f: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut s = held(&self.settings);
        let mut new = s.clone();
        f(&mut new);
        new.write(&self.dir)?;
        *s = new;
        Ok(())
    }

    pub fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut held(&self.log))
    }
}

/// Everybody is told it is over.
impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
