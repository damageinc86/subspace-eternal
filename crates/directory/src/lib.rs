//! A directory: the list of zones that point to it, for every game that
//! knows its address (`net::directory`). No screen here; the window is
//! `directoryhost`.

pub mod list;
pub mod lost;

use accounts::desk::Desk;
use accounts::mail::Sender;
use accounts::pilot::{Found, Talk};
use list::{Info, Keeper, List};
use net::cert::{Fingerprint, Identity};
use net::directory::{plain, MAX_NAME, PORT};
use net::link::Link;
use net::player::Id;
use net::quic::{connect_to, Reach, Server, Target};
use net::veil::{self, Lock};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zones::hosted::lock;

const SETTINGS: &str = "directory.txt";
/// The account recovery codes are sent from.
const MAIL: &str = "mail.txt";
/// Games and zones connected at most.
const MOST: usize = 5000;

/// Where the pilots of its zones are known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pilots {
    /// Nowhere: names belong to nobody.
    #[default]
    Off,
    /// In a database of its own.
    Here,
    /// In that of another directory.
    At(String),
    /// Here too: a copy of that other directory's, which goes on when that
    /// one is gone. (Which of the two is the main one, the book knows.)
    Backup(String),
}

impl Pilots {
    /// There is a database in this directory.
    pub fn is_here(&self) -> bool {
        matches!(self, Pilots::Here | Pilots::Backup(_))
    }
}

/// What its owner wants of the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Accept(Id),
    Refuse(Id),
    Remove(Id),
    HandOver(Id),
}

/// What its owner chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: String,
    pub port: u16,
    /// Zones he doesn't show.
    pub hidden: Vec<Fingerprint>,
    /// Others reach it through a relay.
    pub relay: bool,
    /// Where others reach it; empty: they see it themselves.
    pub address: String,
    pub pilots: Pilots,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: "My directory".into(),
            port: PORT,
            hidden: Vec::new(),
            relay: false,
            address: String::new(),
            pilots: Pilots::Off,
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
        if !self.address.is_empty() {
            out += &format!("address = {}\n", self.address);
        }
        match &self.pilots {
            Pilots::Off => {}
            Pilots::Here => out += "pilots = here\n",
            Pilots::At(a) => out += &format!("pilots = {a}\n"),
            Pilots::Backup(a) => out += &format!("pilots = backup of {a}\n"),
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
                "pilots" if v == "here" => s.pilots = Pilots::Here,
                "pilots" => {
                    let backup = v.strip_prefix("backup of ");
                    let a = Target::read(backup.unwrap_or(v), PORT).map(|a| a.text());
                    s.pilots = match a {
                        Err(_) => Pilots::Off,
                        Ok(a) if backup.is_some() => Pilots::Backup(a),
                        Ok(a) => Pilots::At(a),
                    };
                }
                "address" => {
                    let a = Target::read(v, PORT);
                    s.address = a.map_or(String::new(), |a| a.text());
                }
                "hidden" => s.hidden.extend(unhex(v)),
                _ => {}
            }
        }
        s
    }

    pub fn open(dir: &Path) -> Settings {
        let b = veil::read(&dir.join(SETTINGS), Lock::default()).unwrap_or_default();
        let mut s = Settings::parse(&String::from_utf8_lossy(&b));
        // (There is one set of pilots for everybody.)
        if let (Pilots::Off, Some((_, at))) = (&s.pilots, accounts::official::book()) {
            if !at.is_empty() {
                s.pilots = Pilots::At(at);
            }
        }
        s
    }

    fn write(&self, dir: &Path) -> Result<(), String> {
        veil::write(&dir.join(SETTINGS), Lock::default(), self.text().as_bytes())
    }

    /// Of a directory that isn't running (in another window, say).
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let _lock = lock(dir).map_err(ours)?;
        self.write(dir)
    }
}

/// The account codes are sent from, as kept in `dir`.
pub fn mail_account(dir: &Path) -> Sender {
    let b = veil::read(&dir.join(MAIL), Lock::default()).unwrap_or_default();
    let mut s = Sender::default();
    for (k, v) in String::from_utf8_lossy(&b)
        .lines()
        .filter_map(|l| l.split_once('='))
    {
        let v = v.trim().to_owned();
        match k.trim() {
            "server" => s.server = v,
            "port" => s.port = v.parse().unwrap_or(465),
            "address" => s.address = v,
            "password" => s.password = v,
            _ => {}
        }
    }
    s
}

/// Nobody but this user may read it.
fn keep_mail(dir: &Path, s: &Sender) -> Result<(), String> {
    let at = dir.join(MAIL);
    if !s.is_set() {
        let _ = std::fs::remove_file(&at);
        return Ok(());
    }
    let text = format!(
        "; Recovery emails. Keep this file to yourself.\nserver = {}\nport = {}\naddress = \
         {}\npassword = {}\n",
        s.server, s.port, s.address, s.password
    );
    veil::write(&at, Lock::default(), text.as_bytes())
}

/// Of a directory that isn't running.
pub fn save_mail(dir: &Path, s: &Sender) -> Result<(), String> {
    let _lock = lock(dir).map_err(ours)?;
    keep_mail(dir, s)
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
    /// The database, if it has one of its own.
    pub pilots: Option<accounts::desk::Shown>,
    /// Pilots whose name begins as [`Running::look`] was told.
    pub names: Vec<String>,
}

/// A directory that runs in this program.
pub struct Running {
    port: u16,
    pub fingerprint: Fingerprint,
    dir: std::path::PathBuf,
    settings: Arc<Mutex<Settings>>,
    mail: Arc<Mutex<Sender>>,
    look: Arc<Mutex<String>>,
    failed: Arc<Mutex<Option<String>>>,
    orders: Arc<Mutex<Vec<Order>>>,
    shown: Arc<Mutex<Shown>>,
    log: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    _lock: std::fs::File,
}

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn keeper(dir: &Path, p: &Pilots, mail: &Arc<Mutex<Sender>>) -> Result<Keeper, String> {
    Ok(match p {
        Pilots::Off => Keeper::Off,
        Pilots::At(a) => Keeper::At(a.clone()),
        Pilots::Here | Pilots::Backup(_) => {
            let mail = mail.clone();
            let post = move |to: &str, subject: &str, text: &str| {
                let s = held(&mail).clone();
                s.send(to, subject, text)
            };
            let mut desk = Desk::open(&dir.join("pilots"), Box::new(post))?;
            if !accounts::official::is_good(&desk.book.id) {
                return Err(accounts::pilot::STRANGE.into());
            }
            desk.connect_by(Box::new(|a| {
                let l = connect_to(Target::read(a, PORT)?, None, Reach::Anywhere)?;
                Ok(Box::new(l) as Box<dyn Link>)
            }));
            if let Pilots::Backup(a) = p {
                desk.look_at(a);
            }
            Keeper::Here(Box::new(desk))
        }
    })
}

/// Orders in a file, for a server without a window: `backups.txt` beside the
/// settings, with a line such as "accept 1A2B-3C4D", "remove 1A2B-3C4D" or
/// "hand over 1A2B-3C4D". It is deleted once read.
fn written(dir: &Path, k: &Keeper, log: &mut Vec<String>) -> Vec<Order> {
    let at = dir.join("backups.txt");
    let Ok(t) = std::fs::read_to_string(&at) else {
        return Vec::new();
    };
    if std::fs::remove_file(&at).is_err() {
        return Vec::new();
    }
    let Some(s) = k.shown() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let l = l.to_uppercase();
        let (what, code) = l.rsplit_once(' ').unwrap_or((&l, ""));
        let offer = s.offers.iter().find(|o| o.code == code).map(|o| o.key);
        let backup = s.backups.iter().find(|b| b.code == code).map(|b| b.key);
        let o = match what.trim() {
            "ACCEPT" => offer.map(Order::Accept),
            "REMOVE" => backup.map(Order::Remove),
            "HAND OVER" => backup.map(Order::HandOver),
            _ => None,
        };
        match o {
            Some(o) => out.push(o),
            None => log.push(format!(
                "ERROR backups.txt: nothing to do for \"{}\"",
                plain(&l, 60)
            )),
        }
    }
    out
}

/// Which book is kept at this address, and where exactly. (It waits for the
/// answer.)
pub fn book_at(address: &str) -> Result<(Id, String), String> {
    let mut at = Target::read(address, PORT)?.text();
    for _ in 0..2 {
        let l = connect_to(Target::read(&at, PORT)?, None, Reach::Anywhere)?;
        match Talk::begin(Box::new(l), None)? {
            Found::Here(t) => return Ok((t.book, at)),
            Found::Elsewhere(a) => at = Target::read(&a, PORT)?.text(),
        }
    }
    Err("That directory leads nowhere.".into())
}

/// Does this directory's folder have pilots of its own? (Which?)
pub fn own_book(dir: &Path) -> Option<Option<Id>> {
    let d = dir.join("pilots");
    if d.join("which.bin").exists() {
        return Some(accounts::desk::which(&d).ok().flatten());
    }
    if !d.join("book.bin").exists() {
        return None;
    }
    Some(net::player::Key::read(&d.join("book.key")).map(|k| k.id()))
}

/// The pilots that are in this folder are kept beside, and count no more.
/// (The directory doesn't use them now.)
pub fn put_aside(dir: &Path) -> Result<(), String> {
    let from = dir.join("pilots");
    let to = (1..).map(|n| dir.join(format!("pilots-old-{n}")));
    let to = to.into_iter().find(|t| !t.exists()).expect("some number");
    std::fs::rename(&from, &to).map_err(|e| format!("The old pilots can't be put aside ({e})."))
}

/// The folder of a directory that is to run somewhere else first.
pub fn prepare(dir: &Path, settings: &Settings) -> Result<(), String> {
    let _lock = lock(dir).map_err(ours)?;
    Identity::load_or_make(dir)?;
    if !dir.join("server.key").is_file() {
        return Err("The directory's folder can't be written to.".into());
    }
    settings.write(dir)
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
    let mail = Arc::new(Mutex::new(mail_account(dir)));
    list.pilots = keeper(dir, &settings.pilots, &mail)?;
    let was = settings.pilots.clone();
    let settings = Arc::new(Mutex::new(settings.clone()));
    let (shown, log) = (Arc::<Mutex<Shown>>::default(), Arc::default());
    let stop = Arc::<AtomicBool>::default();
    let look = Arc::<Mutex<String>>::default();
    let failed = Arc::<Mutex<Option<String>>>::default();
    let orders = Arc::<Mutex<Vec<Order>>>::default();
    let thread = {
        let (settings, shown, stop) = (settings.clone(), shown.clone(), stop.clone());
        let (mail, dir, mut was) = (mail.clone(), dir.to_owned(), was);
        let (look, failed, orders) = (look.clone(), failed.clone(), orders.clone());
        let log: Arc<Mutex<Vec<String>>> = Arc::clone(&log);
        std::thread::Builder::new()
            .name(format!("directory-{port}"))
            .spawn(move || {
                let (began, mut looked) = (Instant::now(), None);
                while !stop.load(Relaxed) {
                    let wanted = held(&settings).pilots.clone();
                    if wanted != was {
                        match keeper(&dir, &wanted, &mail) {
                            Ok(k) => {
                                list.pilots.shut_down();
                                list.pilots = k;
                            }
                            Err(e) => {
                                list.log.push(format!("ERROR {e}"));
                                // (As it was, and it shows so.)
                                let mut s = held(&settings);
                                s.pilots = was.clone();
                                let _ = s.write(&dir);
                                *held(&failed) = Some(e);
                                continue;
                            }
                        }
                        was = wanted;
                    }
                    let mails = held(&mail).is_set();
                    if let Keeper::Here(d) = &mut list.pilots {
                        let s = held(&settings);
                        d.is_at(&s.address, port, &s.name);
                    }
                    let mut todo = std::mem::take(&mut *held(&orders));
                    if looked.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(3)) {
                        looked = Some(Instant::now());
                        todo.extend(written(&dir, &list.pilots, &mut list.log));
                    }
                    for o in todo {
                        if let Err(e) = list.pilots.obey(o) {
                            list.log.push(format!("ERROR {e}"));
                            *held(&failed) = Some(e);
                        }
                    }
                    list.pilots.tick(mails);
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
                        pilots: list.pilots.shown(),
                        names: list.pilots.names(&held(&look)),
                    };
                    list.pilots.take_log(&mut list.log);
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
        mail,
        look,
        failed,
        orders,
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

    /// To the database. What goes wrong: [`Running::take_failed`].
    pub fn order(&self, o: Order) {
        held(&self.orders).push(o);
    }

    /// What the database couldn't do, once.
    pub fn take_failed(&self) -> Option<String> {
        held(&self.failed).take()
    }

    pub fn look(&self, start: &str) {
        start.clone_into(&mut held(&self.look));
    }

    pub fn mail(&self) -> Sender {
        held(&self.mail).clone()
    }

    /// Codes are sent from this account from now on.
    pub fn set_mail(&self, s: Sender) -> Result<(), String> {
        keep_mail(&self.dir, &s)?;
        *held(&self.mail) = s;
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
