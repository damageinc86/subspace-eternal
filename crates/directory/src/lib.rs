//! A directory: the list of zones that point to it, for every game that
//! knows its address (`net::directory`). No screen here; the window is
//! `directoryhost`.

pub mod copies;
pub mod list;
pub mod lost;

use accounts::desk::{Desk, Order};
use accounts::mail::Sender;
use accounts::network;
use accounts::pilot::{unix, Found, Talk};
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

pub use list::NO_ZONES;

/// A pilot database's port, if none is typed. (A directory may run beside it.)
pub const DATABASE_PORT: u16 = 7701;
const SETTINGS: &str = "directory.txt";
/// The account recovery codes are sent from.
const MAIL: &str = "mail.txt";
/// Games and zones connected at most.
const MOST: usize = 5000;
/// How often it looks after everybody; and after nobody.
const BUSY: Duration = Duration::from_millis(20);
const QUIET: Duration = Duration::from_millis(100);
const TOLD: Duration = Duration::from_secs(5);

/// Where the pilots of its zones are known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pilots {
    /// Nowhere: names belong to nobody.
    #[default]
    Off,
    /// Here, the same as at other directories ([`Settings::links`]).
    Here,
    /// In that of another directory.
    At(String),
}

impl Pilots {
    /// There is a database in this directory.
    pub fn is_here(&self) -> bool {
        *self == Pilots::Here
    }
}

/// What its owner chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: String,
    pub port: u16,
    /// Others reach it through a relay.
    pub relay: bool,
    /// Where others reach it; empty: they see it themselves.
    pub address: String,
    pub pilots: Pilots,
    /// Other directories whose pilots are the same as ours: their addresses.
    pub links: Vec<String>,
    /// To begin a test network of its own, once, at the next start.
    pub begin: bool,
    /// It lists zones. If not, it is a pilot database and nothing else: it
    /// gives tickets for the doors of zones, and no directory links to it
    /// (owner, 2026-12-31).
    pub zones: bool,
}

/// For tests: how long the first directory may be gone until the next one stands in for it, and
/// until that one leads for good; as in a real network, or so that an owner can watch it.
pub const REAL_TIMES: [Order; 2] = [Order::Wait(network::WAIT), Order::Stay(network::STAY)];
pub const SHORT_TIMES: [Order; 2] = [
    Order::Wait(network::SHORTEST),
    Order::Stay(network::SHORTEST_STAY),
];
/// The first one plays dead: it comes back in time, or (with the short times) too late.
pub const POWER_CUT: Order = Order::Dead(120);
pub const GONE_FOR_GOOD: Order = Order::Dead(360);

/// Addresses of other directories.
pub const MOST_LINKS: usize = 8;

impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: "My directory".into(),
            port: PORT,
            relay: false,
            address: String::new(),
            pilots: Pilots::Off,
            links: Vec::new(),
            begin: false,
            zones: true,
        }
    }
}

impl Settings {
    /// Of a new pilot database.
    pub fn database() -> Settings {
        Settings {
            name: "PFRS".into(),
            port: DATABASE_PORT,
            pilots: Pilots::Here,
            begin: true,
            zones: false,
            ..Settings::default()
        }
    }

    pub fn text(&self) -> String {
        let mut out = format!(
            "; A directory of Directory Database Host (Subspace Eternal)\nname = {}\nport = {}\n",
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
        }
        for l in &self.links {
            out += &format!("link = {l}\n");
        }
        if !self.zones {
            out += "zones = no\n";
        }
        if self.begin {
            out += "network = new test\n";
        }
        out
    }

    /// What can't be read is as in a new one.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            match k.trim() {
                // (What it was called by itself, in earlier builds.)
                "name" if ["Pilot database", "Pilot Flight Reporting System"].contains(&v) => {
                    s.name = "PFRS".into();
                }
                "name" if !v.is_empty() => s.name = plain(v, MAX_NAME),
                "port" => s.port = v.parse().ok().filter(|p| *p >= 1024).unwrap_or(s.port),
                "relay" => s.relay = v == "yes",
                "zones" => s.zones = v != "no",
                "network" => s.begin = v == "new test",
                "pilots" if v == "here" => s.pilots = Pilots::Here,
                "pilots" => {
                    // (Of before directories were equals.)
                    let backup = v.strip_prefix("backup of ");
                    let port = if backup.is_some() {
                        PORT
                    } else {
                        DATABASE_PORT
                    };
                    let a = Target::read(backup.unwrap_or(v), port).map(|a| a.text());
                    s.pilots = match a {
                        Err(_) => Pilots::Off,
                        Ok(a) if backup.is_some() => {
                            s.links.push(a);
                            Pilots::Here
                        }
                        Ok(a) => Pilots::At(a),
                    };
                }
                "link" => {
                    if let Ok(a) = Target::read(v, PORT).map(|a| a.text()) {
                        if s.links.len() < MOST_LINKS && !s.links.contains(&a) {
                            s.links.push(a);
                        }
                    }
                }
                "address" => {
                    let a = Target::read(v, PORT);
                    s.address = a.map_or(String::new(), |a| a.text());
                }
                _ => {}
            }
        }
        s.alone();
        s
    }

    /// A pilot database has no others to keep up with.
    fn alone(&mut self) {
        if !self.zones {
            self.links.clear();
        }
    }

    /// Of the pilot database in `dir`, or of a new one.
    pub fn open_database(dir: &Path) -> Settings {
        let mut s = match dir.join(SETTINGS).exists() {
            true => Settings::open(dir),
            false => Settings::database(),
        };
        (s.zones, s.pilots) = (false, Pilots::Here);
        s.alone();
        s
    }

    pub fn open(dir: &Path) -> Settings {
        let b = veil::read(&dir.join(SETTINGS), Lock::default()).unwrap_or_default();
        Settings::parse(&String::from_utf8_lossy(&b))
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
    read_mail(&String::from_utf8_lossy(&b), Sender::default())
}

/// What is written there; the rest as in `s`.
pub fn read_mail(text: &str, mut s: Sender) -> Sender {
    for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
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
    copy: Arc<AtomicBool>,
    fresh: Arc<AtomicBool>,
    orders: Arc<Mutex<Vec<Order>>>,
    /// The day its pilots go back to.
    back: Arc<Mutex<Option<String>>>,
    failed: Arc<Mutex<Option<String>>>,
    shown: Arc<Mutex<Shown>>,
    /// Somebody looks at it: else it is only put together now and then.
    seen: Arc<AtomicBool>,
    log: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    _lock: std::fs::File,
}

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who answers for pilots, as the settings say. `tickets`: it is a database.
fn keeper(
    dir: &Path,
    p: &Pilots,
    tickets: bool,
    mail: &Arc<Mutex<Sender>>,
) -> Result<Keeper, String> {
    Ok(match p {
        Pilots::Off => Keeper::Off,
        Pilots::At(a) => Keeper::At(a.clone()),
        Pilots::Here => {
            let mail = mail.clone();
            let post = move |to: &str, subject: &str, text: &str| {
                let s = held(&mail).clone();
                s.send(to, subject, text)
            };
            let mut desk = Desk::open(&dir.join("pilots"), Box::new(post), unix())?;
            // (Only an address its owner typed may lead into our own home.)
            desk.connect_by(Box::new(|a, typed| {
                let reach = if typed {
                    Reach::Anywhere
                } else {
                    Reach::Outside
                };
                let l = connect_to(Target::read(a, PORT)?, None, reach)?;
                Ok(Box::new(l) as Box<dyn Link>)
            }));
            if tickets {
                desk.give_tickets()?;
            }
            Keeper::Here(Box::new(desk))
        }
    })
}

/// For a server without a window: addresses of other directories, one a line,
/// in `directories.txt` beside the settings ("remove ..." takes one away; "this
/// is the copy" gives a copied folder a key of its own; "new test network"
/// puts the pilots aside and begins anew; "pilot database 203.0.113.7:7701" has the pilots
/// kept there; in a test network "lead" makes this
/// directory the first one, "short times" and "real times" say how long the first one may be
/// gone, "power cut" and "gone for good" let the first one play dead, and "catastrophe" makes it
/// lose all it has, "release NAME" takes a name from the pilot who has it first; "go back to 2026-12-28" takes that day's copy of the pilots). It is deleted
/// once read.
fn written(
    dir: &Path,
    s: &mut Settings,
    (copy, fresh): (&AtomicBool, &AtomicBool),
    (orders, back): (&Mutex<Vec<Order>>, &Mutex<Option<String>>),
    (names, log): (&mut Vec<String>, &mut Vec<String>),
) -> bool {
    let at = dir.join("directories.txt");
    let Ok(t) = std::fs::read_to_string(&at) else {
        return false;
    };
    if std::fs::remove_file(&at).is_err() {
        return false;
    }
    let was = s.clone();
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let begins = |w: &str| l.to_ascii_lowercase().starts_with(w);
        // (A pilot database is nobody's to lead, or to give names with.)
        if !s.zones && !begins("new test network") && !begins("go back to ") {
            log.push("ERROR directories.txt: that isn't for a PFRS".into());
            continue;
        }
        if begins("pilot database ") {
            match Target::read(l["pilot database ".len()..].trim(), DATABASE_PORT) {
                Ok(a) => s.pilots = Pilots::At(a.text()),
                Err(e) => log.push(format!("ERROR directories.txt: {e}")),
            }
            continue;
        }
        if l.eq_ignore_ascii_case("this is the copy") {
            copy.store(true, Relaxed);
            continue;
        }
        if l.eq_ignore_ascii_case("new test network") {
            fresh.store(true, Relaxed);
            continue;
        }
        let low = l.to_ascii_lowercase();
        let all: &[Order] = match &low[..] {
            "lead" => &[Order::Lead],
            "next one leads" => &[Order::Next],
            "short times" => &SHORT_TIMES,
            "real times" => &REAL_TIMES,
            "power cut" => &[POWER_CUT],
            "gone for good" => &[GONE_FOR_GOOD],
            "catastrophe" => &[Order::Lose],
            _ => &[],
        };
        if !all.is_empty() {
            held(orders).extend(all);
            continue;
        }
        if low.starts_with("release ") {
            names.push(plain(&l[8..], MAX_NAME));
            continue;
        }
        if let Some(day) = low.strip_prefix("go back to ") {
            *held(back) = Some(day.trim().to_owned());
            continue;
        }
        let gone = l.strip_prefix("remove ");
        match (Target::read(gone.unwrap_or(l).trim(), PORT), gone) {
            (Ok(a), Some(_)) => s.links.retain(|x| *x != a.text()),
            (Ok(a), None) if s.links.len() < MOST_LINKS => {
                s.pilots = Pilots::Here;
                if !s.links.contains(&a.text()) {
                    s.links.push(a.text());
                }
            }
            _ => log.push(format!(
                "ERROR directories.txt: nothing to do for \"{}\"",
                plain(l, 60)
            )),
        }
    }
    s.alone();
    *s != was
}

/// Which groups of pilots the directory at this address knows, and where
/// exactly it is. (It waits for the answer.)
pub fn marks_at(address: &str) -> Result<(Vec<Id>, String), String> {
    let mut at = Target::read(address, PORT)?.text();
    for _ in 0..2 {
        let l = connect_to(Target::read(&at, PORT)?, None, Reach::Anywhere)?;
        match Talk::begin(Box::new(l))? {
            Found::Here(t) => return Ok((t.marks.clone(), at)),
            Found::Elsewhere(a) => at = Target::read(&a, PORT)?.text(),
        }
    }
    Err("That directory leads nowhere.".into())
}

/// Does this directory's folder have pilots? Of which group?
pub fn own_mark(dir: &Path) -> Option<Option<Id>> {
    let d = dir.join("pilots");
    if !d.join("people.bin").exists() && !d.join("book.bin").exists() {
        return None;
    }
    let b = veil::read(&d.join("which.bin"), Lock::default());
    let mark = b.ok().and_then(|b| b.try_into().ok());
    Some(mark.or_else(|| net::player::Key::read(&d.join("book.key")).map(|k| k.id())))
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
    list.relay = settings.relay;
    list.lists = settings.zones;
    let tickets = !settings.zones;
    let mail = Arc::new(Mutex::new(mail_account(dir)));
    list.pilots = keeper(dir, &settings.pilots, tickets, &mail)?;
    let was = settings.pilots.clone();
    let settings = Arc::new(Mutex::new(settings.clone()));
    let (shown, log) = (Arc::<Mutex<Shown>>::default(), Arc::default());
    let seen = Arc::new(AtomicBool::new(true));
    let stop = Arc::<AtomicBool>::default();
    let look = Arc::<Mutex<String>>::default();
    let copy = Arc::<AtomicBool>::default();
    let fresh = Arc::<AtomicBool>::default();
    let orders = Arc::<Mutex<Vec<Order>>>::default();
    let back = Arc::<Mutex<Option<String>>>::default();
    let failed = Arc::<Mutex<Option<String>>>::default();
    let thread = {
        let (settings, shown, stop) = (settings.clone(), shown.clone(), stop.clone());
        let (mail, dir, mut was) = (mail.clone(), dir.to_owned(), was);
        let (look, failed, copy) = (look.clone(), failed.clone(), copy.clone());
        let (fresh, orders, back) = (fresh.clone(), orders.clone(), back.clone());
        let log: Arc<Mutex<Vec<String>>> = Arc::clone(&log);
        let seen = seen.clone();
        std::thread::Builder::new()
            .name(format!("directory-{port}"))
            .spawn(move || {
                let (began, mut looked, mut linked) = (Instant::now(), None, None);
                let (mut told, mut names) = (None, Vec::<String>::new());
                // (Not in the first minute: much goes on then.)
                let mut kept = unix().saturating_sub(540);
                while !stop.load(Relaxed) {
                    let wanted = held(&settings).pilots.clone();
                    if wanted != was {
                        match keeper(&dir, &wanted, tickets, &mail) {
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
                        (was, linked) = (wanted, None);
                    }
                    // (As if its disk had died: only the addresses of others are left, as
                    // its owner would type one again.)
                    let lost = match &mut list.pilots {
                        Keeper::Here(d) => d.is_to_lose_all().then(|| d.others()),
                        _ => None,
                    };
                    let anew = fresh.swap(false, Relaxed);
                    if (anew || lost.is_some()) && was.is_here() {
                        // (Its files are let go of first.)
                        list.pilots.shut_down();
                        list.pilots = Keeper::Off;
                        let done = put_aside(&dir);
                        let mut s = held(&settings);
                        if done.is_ok() {
                            let why = match lost {
                                Some(others) if !anew => {
                                    for a in others {
                                        if s.links.len() < MOST_LINKS && !s.links.contains(&a) {
                                            s.links.push(a);
                                        }
                                    }
                                    s.begin = false;
                                    "all are gone (put aside), as in a catastrophe; the others \
                                     bring them back"
                                }
                                _ => {
                                    (s.links, s.begin) = (Vec::new(), true);
                                    "put aside, for a new test network"
                                }
                            };
                            let _ = s.write(&dir);
                            list.log.push(format!("pilots: {why}"));
                        }
                        drop(s);
                        let new = done.and_then(|()| keeper(&dir, &was, tickets, &mail));
                        match new.or_else(|e| {
                            *held(&failed) = Some(e.clone());
                            list.log.push(format!("ERROR {e}"));
                            keeper(&dir, &was, tickets, &mail)
                        }) {
                            Ok(k) => list.pilots = k,
                            Err(e) => *held(&failed) = Some(e),
                        }
                        linked = None;
                    }
                    let day = held(&back).take().filter(|_| was.is_here());
                    if let Some(day) = day {
                        list.pilots.shut_down();
                        list.pilots = Keeper::Off;
                        match copies::go_back(&dir, &day) {
                            Ok(()) => list.log.push(format!(
                                "pilots: as they were on {day}; those of now are kept in a folder \
                                 \"pilots-old\""
                            )),
                            Err(e) => {
                                list.log.push(format!("ERROR {e}"));
                                *held(&failed) = Some(e);
                            }
                        }
                        match keeper(&dir, &was, tickets, &mail) {
                            Ok(k) => list.pilots = k,
                            Err(e) => *held(&failed) = Some(e),
                        }
                        linked = None;
                    }
                    let now = unix();
                    if was.is_here() && now >= kept + 600 {
                        kept = now;
                        let (dir, log) = (dir.clone(), log.clone());
                        // (It may take a while: many pilots, an old disk.)
                        std::thread::spawn(move || {
                            if let Some(done) = copies::make(&dir, now) {
                                held(&log).push(match done {
                                    Ok(day) => format!("pilots: a copy of {day} is kept"),
                                    Err(e) => format!("ERROR {e}"),
                                });
                            }
                        });
                    }
                    let mails = held(&mail).is_set();
                    if let Keeper::Here(d) = &mut list.pilots {
                        let mut s = held(&settings);
                        if s.begin {
                            s.begin = false;
                            d.begin_test();
                            let _ = s.write(&dir);
                        }
                        d.is_at(&s.address, port, &s.name);
                        if d.title != s.name {
                            d.title.clone_from(&s.name);
                        }
                        if copy.swap(false, Relaxed) {
                            if let Err(e) = d.is_the_copy() {
                                *held(&failed) = Some(e);
                            }
                        }
                        for name in names.drain(..) {
                            d.release(&name);
                        }
                        for o in held(&orders).drain(..) {
                            d.order(o);
                        }
                        if linked.as_ref() != Some(&s.links) {
                            d.link_to(&s.links);
                            linked = Some(s.links.clone());
                        }
                    }
                    if looked.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(3)) {
                        looked = Some(Instant::now());
                        let mut s = held(&settings);
                        if written(
                            &dir,
                            &mut s,
                            (&copy, &fresh),
                            (&orders, &back),
                            (&mut names, &mut list.log),
                        ) {
                            let _ = s.write(&dir);
                        }
                    }
                    list.pilots.tick(mails);
                    {
                        let s = held(&settings);
                        list.relay = s.relay;
                        if list.name != s.name {
                            list.name.clone_from(&s.name);
                        }
                    }
                    list.tick(began.elapsed().as_millis() as u64);
                    let old = told.is_none_or(|t: Instant| t.elapsed() >= TOLD);
                    if seen.swap(false, Relaxed) || old {
                        told = Some(Instant::now());
                        *held(&shown) = Shown {
                            zones: list.infos(),
                            games: list.games(),
                            pilots: list.pilots.shown(),
                            names: list.pilots.names(&held(&look)),
                        };
                    }
                    list.pilots.take_log(&mut list.log);
                    held(&log).append(&mut list.log);
                    // (Nobody there: he who comes waits a moment longer.)
                    std::thread::sleep(if list.is_quiet() { QUIET } else { BUSY });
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
        copy,
        fresh,
        orders,
        back,
        failed,
        shown,
        seen,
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
        self.seen.store(true, Relaxed);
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

    /// This folder was copied from another directory's: it becomes one of its
    /// own.
    pub fn is_the_copy(&self) {
        self.copy.store(true, Relaxed);
    }

    /// Its pilots are put aside, and a new test network begins here.
    pub fn begin_anew(&self) {
        self.fresh.store(true, Relaxed);
    }

    /// In a test network: who leads, and when the next one takes over.
    pub fn order(&self, o: Order) {
        held(&self.orders).push(o);
    }

    /// Its pilots as they were on that day ([`copies::all`]).
    pub fn go_back(&self, day: &str) {
        *held(&self.back) = Some(day.to_owned());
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

#[cfg(test)]
mod names {
    use super::Settings;

    /// A PFRS that still has the name earlier builds gave it by themselves.
    #[test]
    fn the_old_names_it_got_by_itself_are_gone() {
        let name = |t: &str| Settings::parse(&format!("name = {t}")).name;
        assert_eq!(name("Pilot database"), "PFRS");
        assert_eq!(name("Pilot Flight Reporting System"), "PFRS");
        assert_eq!(name("Ace League"), "Ace League");
    }
}
