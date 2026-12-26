//! The game's side: a pilot's accounts on this computer, and everything he
//! does with them. Each of these waits for the database's answers and for
//! slow arithmetic, so they belong on a thread of their own.

use crate::book::{good_name, Book, By, Deed, Entry, Open, Pilot, Signed};
use crate::lock::{key_of_words, new_seed, stretch, weak, work, Seed, Stretched};
use crate::login::{Proving, Setting};
use crate::say::{prove_computer, proven_book, Computer, Say, Secret, Tell};
use net::files::write_whole;
use net::link::{Link, LinkEvent};
use net::msg::{R, W};
use net::player::{Id, Key};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Longest wait for one answer.
const ANSWER: Duration = Duration::from_secs(15);
const LATE: &str = "The pilot database doesn't answer. Try again later.";
const ODD: &str = "The pilot database answered something this game can't read.";
/// What goes to a zone's door at most.
const PASS: usize = 15_000;

/// Seconds since 1970.
pub fn unix() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let t = t.map_or(0, |t| t.as_secs());
    #[cfg(test)]
    let t = t + LATER.with(std::cell::Cell::get);
    t
}

#[cfg(test)]
thread_local! {
    /// So many seconds have passed for this test.
    pub static LATER: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A connection to the database of one book.
pub struct Talk {
    link: Box<dyn Link>,
    pub book: Id,
    /// It can send recovery codes.
    pub mail: bool,
}

/// What answers at a directory.
pub enum Found {
    Here(Talk),
    /// Its zones use the database of another directory.
    Elsewhere(String),
}

fn ask(link: &mut Box<dyn Link>, s: &Say) -> Result<Tell, String> {
    link.send(true, s.encode());
    let began = Instant::now();
    loop {
        match link.poll() {
            Some(LinkEvent::Message(m)) => {
                return match Tell::decode(&m) {
                    Some(Tell::No(why)) => Err(why),
                    Some(t) => Ok(t),
                    None => Err(ODD.into()),
                }
            }
            Some(LinkEvent::Closed(why)) if why.is_empty() => return Err(LATE.into()),
            Some(LinkEvent::Closed(why)) => return Err(why),
            None if began.elapsed() >= ANSWER => return Err(LATE.into()),
            None => std::thread::sleep(Duration::from_millis(3)),
        }
    }
}

impl Talk {
    /// `wanted`: the book it must be.
    pub fn begin(mut link: Box<dyn Link>, wanted: Option<&Id>) -> Result<Found, String> {
        match ask(&mut link, &Say::Which)? {
            Tell::Book { id, proof, mail } => {
                let c = link.connection().ok_or(ODD)?;
                if !proven_book(&id, &c, &proof) {
                    return Err(ODD.into());
                }
                if wanted.is_some_and(|w| *w != id) {
                    return Err(
                        "Another pilot database answers there than the one your pilot is in."
                            .into(),
                    );
                }
                Ok(Found::Here(Talk {
                    link,
                    book: id,
                    mail,
                }))
            }
            Tell::Elsewhere(address) => {
                link.close("");
                Ok(Found::Elsewhere(address))
            }
            _ => Err(ODD.into()),
        }
    }

    fn ask(&mut self, s: &Say) -> Result<Tell, String> {
        ask(&mut self.link, s)
    }

    fn done(&mut self, s: &Say) -> Result<Entry, String> {
        match self.ask(s)? {
            Tell::Done(e) => Ok(e),
            _ => Err(ODD.into()),
        }
    }

    /// `Err`: why not.
    pub fn free(&mut self, name: &str) -> Result<(), String> {
        good_name(name)?;
        self.ask(&Say::Free(name.into())).map(|_| ())
    }

    pub fn own(&mut self, id: &Id) -> Result<Vec<Entry>, String> {
        match self.ask(&Say::Own(*id))? {
            Tell::Own(all) => Ok(all),
            _ => Err(ODD.into()),
        }
    }

    /// A new master key under this password, and what the database is to
    /// keep of both.
    fn new_secret(
        &mut self,
        name: &str,
        id: &Id,
        password: &str,
    ) -> Result<(Seed, Secret), String> {
        let s = stretch(&self.book, name, password)?;
        let master = new_seed()?;
        let locked = s.lock_up(id, &master)?;
        let (setting, request) = Setting::begin(&s.login).ok_or(ODD)?;
        let name = name.to_owned();
        let Tell::Set(answer) = self.ask(&Say::Set { name, request })? else {
            return Err(ODD.into());
        };
        let upload = setting.end(&s.login, &answer).ok_or(ODD)?;
        Ok((master, Secret { upload, locked }))
    }

    /// The master key, with the password: id, locked and open.
    fn log_in(&mut self, name: &str, password: &str) -> Result<(Id, Vec<u8>, Seed), String> {
        let wrong = "Name and password don't fit.";
        let s = stretch(&self.book, name, password)?;
        let (p, request) = Proving::begin(&s.login).ok_or(ODD)?;
        let name = name.to_owned();
        let Tell::Login(answer) = self.ask(&Say::Login { name, request })? else {
            return Err(ODD.into());
        };
        let last = p.end(&s.login, &answer).ok_or(wrong)?;
        let Tell::In { pilot, locked, .. } = self.ask(&Say::LoginEnd(last))? else {
            return Err(ODD.into());
        };
        let master = s.open(&pilot, &locked).ok_or(wrong)?;
        Ok((pilot, locked, master))
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.link.close("");
    }
}

/// A pilot on this computer.
pub struct Account {
    /// Its two files, without their ending.
    file: PathBuf,
    pub book: Id,
    pub id: Id,
    pub name: String,
    /// This computer's.
    pub key: Key,
    /// Locked master keys, by what they open.
    locked: Vec<(Id, Vec<u8>)>,
    entries: Vec<Entry>,
    /// Said to zones too: these requests aren't his.
    stops: Vec<Signed>,
}

/// Files of an account the database hasn't confirmed begin so.
const NEW: &str = "new-";

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where the accounts of one book are, in the folder of online play.
fn folder(dir: &Path, book: &Id) -> PathBuf {
    dir.join("pilots").join(hex(&book[..8]))
}

/// What a zone is given at its door.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
    /// His name, for a zone that doesn't know pilots.
    pub name: String,
    pub entries: Vec<Entry>,
    pub stops: Vec<Signed>,
}

impl Pass {
    pub fn encode(&self) -> Vec<u8> {
        let w = W::new(1).text(&self.name);
        let w = w.list(&self.stops, |w, s| s.write(w));
        w.list(&self.entries, |w, e| e.write(w)).0
    }

    pub fn decode(b: &[u8]) -> Option<Pass> {
        let mut r = R(b);
        if r.u8()? != 1 {
            return None;
        }
        Some(Pass {
            name: r.text(64)?,
            stops: r.list(Signed::read)?,
            entries: r.list(Entry::read)?,
        })
    }
}

impl Account {
    fn new(dir: &Path, book: Id, id: Id, name: &str, key: Key) -> Account {
        Account {
            // (In its place once the database has it.)
            file: folder(dir, &book).join(format!("{NEW}{}", hex(&id[..8]))),
            book,
            id,
            name: name.to_owned(),
            key,
            locked: Vec::new(),
            entries: Vec::new(),
            stops: Vec::new(),
        }
    }

    /// The database has it: it takes its place.
    fn move_in(&mut self) -> Result<(), String> {
        let name = self.file.file_name().unwrap_or_default().to_string_lossy();
        let to = self.file.with_file_name(name.trim_start_matches(NEW));
        for e in ["key", "pilot"] {
            std::fs::rename(self.file.with_extension(e), to.with_extension(e))
                .map_err(|e| format!("{} can't be saved ({e})", to.display()))?;
        }
        self.file = to;
        Ok(())
    }

    fn is_new(&self) -> bool {
        let name = self.file.file_name().unwrap_or_default();
        name.to_string_lossy().starts_with(NEW)
    }

    pub fn save(&self) -> Result<(), String> {
        let w = W::new(1).raw(&self.book).raw(&self.id).text(&self.name);
        let w = w.list(&self.locked, |w, (m, l)| w.raw(m).bytes(l));
        let w = w.list(&self.stops, |w, s| s.write(w));
        let w = w.list(&self.entries, |w, e| e.write(w));
        write_whole(&self.file.with_extension("pilot"), &w.0)
    }

    fn open(file: &Path) -> Option<Account> {
        let b = std::fs::read(file).ok()?;
        let mut r = R(&b);
        if r.u8()? != 1 {
            return None;
        }
        // (Never makes one: a key that is gone is gone.)
        let key = file.with_extension("key");
        let key = key.is_file().then(|| Key::at(&key))?.ok()?;
        Some(Account {
            file: file.with_extension(""),
            book: r.take()?,
            id: r.take()?,
            name: r.text(64)?,
            key,
            locked: r.list(|r| Some((r.take()?, r.bytes(1024)?)))?,
            stops: r.list(Signed::read)?,
            entries: r.list(Entry::read)?,
        })
    }

    /// All accounts on this computer. `dir`: the folder of online play.
    pub fn all(dir: &Path) -> Vec<Account> {
        let books = std::fs::read_dir(dir.join("pilots")).into_iter();
        let books = books.flatten().flatten().map(|e| e.path());
        let files = books.flat_map(|b| std::fs::read_dir(b).into_iter().flatten().flatten());
        let mut all: Vec<Account> = files
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "pilot"))
            .filter(|p| {
                !p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(NEW))
            })
            .filter_map(|p| Account::open(&p))
            .collect();
        all.sort_by_key(|a| (a.name.to_lowercase(), a.id));
        all
    }

    /// Off this computer. (In the database nothing changes.)
    pub fn forget(self) {
        for e in ["pilot", "key"] {
            let _ = std::fs::remove_file(self.file.with_extension(e));
        }
    }

    /// How he stands, by what this computer knows.
    pub fn pilot(&self, now: u64) -> Option<Pilot> {
        let mut b = Book::new(self.book);
        b.bring(&self.entries);
        b.pilot(&self.id, now)
    }

    /// Requests that wait, but for those he stopped.
    pub fn open_requests(&self, now: u64) -> Vec<Open> {
        let Some(p) = self.pilot(now) else {
            return Vec::new();
        };
        let mut open = p.open;
        open.retain(|o| !self.stops.iter().any(|s| s.deed == Deed::Stop(o.ask)));
        open
    }

    /// Whether this computer may fly him, now.
    pub fn is_in(&self, now: u64) -> bool {
        let me = self.key.id();
        self.pilot(now)
            .is_some_and(|p| p.state.devices.contains(&me))
    }

    pub fn pass(&self) -> Pass {
        let mut size = 0;
        let stops: Vec<Signed> = self.stops.iter().rev().take(8).cloned().collect();
        let mut entries: Vec<Entry> = (self.entries.iter().rev())
            .take_while(|e| {
                size += e.write(W(Vec::new())).0.len();
                size <= PASS - 3000
            })
            .cloned()
            .collect();
        entries.reverse();
        Pass {
            name: self.name.clone(),
            entries,
            stops,
        }
    }

    fn add(&mut self, e: Entry) -> Result<(), String> {
        if !self.entries.iter().any(|x| x.number == e.number) {
            self.entries.push(e);
        }
        self.save()
    }

    /// What is new about him. `Ok(true)`: something is.
    pub fn refresh(&mut self, t: &mut Talk) -> Result<bool, String> {
        let all = t.own(&self.id)?;
        // Never less than we have, nor anything the book didn't sign.
        let mut b = Book::new(self.book);
        b.bring(&all);
        let more = all.len() > self.entries.len() && b.pilot(&self.id, 0).is_some();
        if more {
            self.entries = all;
            self.save()?;
        }
        Ok(more)
    }

    pub fn computers(&self, t: &mut Talk) -> Result<Vec<Computer>, String> {
        let c = t.link.connection().ok_or(ODD)?;
        let s = Say::Computers {
            device: self.key.id(),
            proof: prove_computer(&self.key, &c),
        };
        match t.ask(&s)? {
            Tell::Computers(all) => Ok(all),
            _ => Err(ODD.into()),
        }
    }

    fn sign(&self, deed: Deed, keys: &[&Key]) -> Signed {
        let last = self.pilot(unix()).map_or([0; 32], |p| p.last);
        Signed::new(&self.book, self.id, last, deed, keys)
    }

    /// The master key with the password, from the database.
    fn master(&mut self, t: &mut Talk, password: &str) -> Result<Key, String> {
        self.refresh(t)?;
        let (id, locked, seed) = t.log_in(&self.name, password)?;
        let k = Key::from_seed(&seed);
        if id != self.id || self.pilot(unix()).is_none_or(|p| p.state.master != k.id()) {
            return Err(ODD.into());
        }
        self.keep(k.id(), locked);
        self.save()?;
        Ok(k)
    }

    /// The same without it, from what is kept here.
    fn master_here(&self, password: &str) -> Result<Key, String> {
        let s: Stretched = stretch(&self.book, &self.name, password)?;
        let seeds = self.locked.iter().filter_map(|l| s.open(&self.id, &l.1));
        let mut keys = seeds.map(|s| Key::from_seed(&s));
        let p = self.pilot(unix()).ok_or(ODD)?;
        keys.find(|k| k.id() == p.state.master)
            .ok_or_else(|| "That password isn't right.".into())
    }

    fn keep(&mut self, master: Id, locked: Vec<u8>) {
        self.locked.retain(|l| l.0 != master);
        self.locked.push((master, locked));
        let old = self.locked.len().saturating_sub(6);
        self.locked.drain(..old);
    }

    /// Something that needs the password and no new one.
    fn act(&mut self, t: &mut Talk, deed: Deed, keys: &[&Key], email: &str) -> Result<(), String> {
        let s = Say::Do {
            signed: self.sign(deed, keys),
            secret: None,
            email: email.to_owned(),
            label: String::new(),
        };
        let e = t.done(&s)?;
        self.add(e)
    }

    /// The same with a new password.
    fn act_anew(
        &mut self,
        t: &mut Talk,
        (master, secret): (Id, Secret),
        deed: Deed,
        keys: &[&Key],
        label: &str,
    ) -> Result<(), String> {
        self.keep(master, secret.locked.clone());
        // (Before the database has it: or a lost answer would lose it.)
        self.save()?;
        let s = Say::Do {
            signed: self.sign(deed, keys),
            secret: Some(secret),
            email: String::new(),
            label: label.to_owned(),
        };
        let e = t.done(&s)?;
        self.add(e)
    }

    /// Another password. The computers stay.
    pub fn change(&mut self, t: &mut Talk, old: &str, new: &str) -> Result<(), String> {
        good_password(new, &self.name)?;
        let m = self.master(t, old)?;
        let keep = self.pilot(unix()).ok_or(ODD)?.state.devices;
        self.renew(t, &m, new, keep)
    }

    /// Off his list. The password stays.
    pub fn remove(&mut self, t: &mut Talk, password: &str, device: &Id) -> Result<(), String> {
        let m = self.master(t, password)?;
        let mut keep = self.pilot(unix()).ok_or(ODD)?.state.devices;
        keep.retain(|d| d != device);
        self.renew(t, &m, password, keep)
    }

    fn renew(&mut self, t: &mut Talk, m: &Key, new: &str, keep: Vec<Id>) -> Result<(), String> {
        let (seed, secret) = t.new_secret(&self.name, &self.id, new)?;
        let k = Key::from_seed(&seed);
        let master = k.id();
        let deed = Deed::Renew { master, keep };
        self.act_anew(t, (master, secret), deed, &[m, &k], "")
    }

    /// Recovery by email, on (to this address) or off.
    pub fn email(&mut self, t: &mut Talk, password: &str, to: Option<&str>) -> Result<(), String> {
        let m = self.master(t, password)?;
        let deed = Deed::Recovery(to.is_some());
        self.act(t, deed, &[&m], to.unwrap_or(""))
    }

    /// Twelve words from now on (in a week).
    pub fn words(&mut self, t: &mut Talk, password: &str, words: &str) -> Result<(), String> {
        let w = key_of_words(words)?;
        let m = self.master(t, password)?;
        self.act(t, Deed::Words(w.id()), &[&m, &w], "")
    }

    /// The password is forgotten, but this is one of his computers.
    pub fn ask_here(&mut self, t: &mut Talk, new: &str) -> Result<(), String> {
        good_password(new, &self.name)?;
        self.refresh(t)?;
        let (seed, secret) = t.new_secret(&self.name, &self.id, new)?;
        let k = Key::from_seed(&seed);
        let (master, device) = (k.id(), self.key.id());
        let deed = Deed::Ask {
            by: By::Device,
            master,
            device,
        };
        let s = self.sign(deed.clone(), &[&self.key, &k]);
        self.keep(master, secret.locked.clone());
        self.save()?;
        let e = t.done(&Say::Do {
            signed: s,
            secret: Some(secret),
            email: String::new(),
            label: String::new(),
        })?;
        self.add(e)
    }

    /// "That wasn't me." Works without the database too: his game tells
    /// every zone he enters. Whether the database knows it as well.
    pub fn stop(
        &mut self,
        t: Option<&mut Talk>,
        password: &str,
        ask: [u8; 32],
    ) -> Result<bool, String> {
        let mut t = t;
        let m = match self.master_here(password) {
            Ok(m) => m,
            Err(e) => match &mut t {
                Some(t) => self.master(t, password)?,
                None => return Err(e),
            },
        };
        let s = self.sign(Deed::Stop(ask), &[&m]);
        self.stops.push(s.clone());
        self.save()?;
        let Some(t) = t else { return Ok(false) };
        let e = t.done(&Say::Do {
            signed: s,
            secret: None,
            email: String::new(),
            label: String::new(),
        });
        match e {
            Ok(e) => self.add(e).map(|()| true),
            Err(_) => Ok(false),
        }
    }
}

fn good_password(p: &str, name: &str) -> Result<(), String> {
    weak(p, name).map_or(Ok(()), |w| Err(w.into()))
}

/// A new account's key for this computer. `first`: a copy of that one.
fn device(dir: &Path, book: &Id, id: Option<&Id>, first: Option<&Path>) -> Result<Key, String> {
    let there = folder(dir, book);
    let new = there.join("made.key");
    let fail = |e: std::io::Error| format!("{} can't be written to ({e})", there.display());
    let _ = std::fs::remove_file(&new);
    if let Some(f) = first.filter(|f| f.is_file()) {
        std::fs::create_dir_all(&there).map_err(fail)?;
        std::fs::copy(f, &new).map_err(fail)?;
    }
    let k = Key::at(&new)?;
    let id = id.copied().unwrap_or(k.id());
    std::fs::rename(&new, there.join(format!("{NEW}{}.key", hex(&id[..8])))).map_err(fail)?;
    Ok(k)
}

/// A new pilot. `first`: the key this computer had in public zones so far,
/// if no other pilot has it: what is recorded under it is his then.
pub fn make(
    dir: &Path,
    t: &mut Talk,
    (name, password, email): (&str, &str, &str),
    label: &str,
    first: Option<&Path>,
) -> Result<Account, String> {
    good_password(password, name)?;
    t.free(name)?;
    let key = device(dir, &t.book, None, first)?;
    let id = key.id();
    let mut a = Account::new(dir, t.book, id, name, key);
    let (seed, secret) = t.new_secret(name, &id, password)?;
    let m = Key::from_seed(&seed);
    let deed = Deed::Register {
        name: name.to_owned(),
        master: m.id(),
        recovery: !email.trim().is_empty(),
    };
    a.keep(m.id(), secret.locked.clone());
    a.save()?;
    let signed = Signed::new(&a.book, id, [0; 32], deed, &[&m, &a.key]);
    let e = t.done(&Say::Register {
        signed,
        secret,
        work: work(&m.id()),
        email: email.trim().to_owned(),
        label: label.to_owned(),
    });
    match e {
        Ok(e) => a.add(e).and_then(|()| a.move_in()).map(|()| a),
        Err(e) => {
            a.forget();
            Err(e)
        }
    }
}

/// The account of this pilot that is here already and works.
fn here(dir: &Path, book: &Id, id: &Id) -> Option<Account> {
    let mut all = Account::all(dir).into_iter();
    all.find(|a| a.book == *book && a.id == *id && a.is_in(unix()))
}

const HERE: &str = "This pilot is on this computer already.";

/// His pilot on one more computer: this one.
pub fn enter(
    dir: &Path,
    t: &mut Talk,
    (name, password): (&str, &str),
    label: &str,
) -> Result<Account, String> {
    let (id, locked, seed) = t.log_in(name, password)?;
    let m = Key::from_seed(&seed);
    if here(dir, &t.book, &id).is_some() {
        return Err(HERE.into());
    }
    let mut a = fresh(dir, t, id, name)?;
    if a.pilot(unix()).is_none_or(|p| p.state.master != m.id()) {
        return Err(ODD.into());
    }
    a.keep(m.id(), locked);
    let s = Say::Do {
        signed: a.sign(Deed::Device(a.key.id()), &[&m, &a.key]),
        secret: None,
        email: String::new(),
        label: label.to_owned(),
    };
    finish(t, a, &s)
}

/// An account of this pilot with a key of its own for this computer.
fn fresh(dir: &Path, t: &mut Talk, id: Id, name: &str) -> Result<Account, String> {
    let entries = t.own(&id)?;
    let key = device(dir, &t.book, Some(&id), None)?;
    let mut a = Account::new(dir, t.book, id, name, key);
    a.entries = entries;
    match a.pilot(unix()) {
        Some(p) => a.name = p.name,
        None => return Err(ODD.into()),
    }
    Ok(a)
}

fn finish(t: &mut Talk, mut a: Account, s: &Say) -> Result<Account, String> {
    a.save()?;
    match t.done(s) {
        Ok(e) if a.is_new() => a.add(e).and_then(|()| a.move_in()).map(|()| a),
        Ok(e) => a.add(e).map(|()| a),
        Err(e) => {
            if a.is_new() {
                a.forget();
            }
            Err(e)
        }
    }
}

/// Ask for a code by email. The answer is the same whether they fit or not.
pub fn mail(t: &mut Talk, name: &str, email: &str) -> Result<(), String> {
    let (name, email) = (name.trim().to_owned(), email.trim().to_owned());
    t.ask(&Say::Mail { name, email }).map(|_| ())
}

fn id_of(t: &mut Talk, name: &str) -> Result<Id, String> {
    match t.ask(&Say::Who(name.trim().to_owned()))? {
        Tell::Is(id) => Ok(id),
        _ => Err(ODD.into()),
    }
}

/// With that code: a new password, and this computer, in a week.
pub fn recover(
    dir: &Path,
    t: &mut Talk,
    (name, code, new): (&str, &str, &str),
    label: &str,
) -> Result<Account, String> {
    good_password(new, name)?;
    let id = id_of(t, name)?;
    if here(dir, &t.book, &id).is_some() {
        return Err(HERE.into());
    }
    let mut a = fresh(dir, t, id, name)?;
    let (seed, secret) = t.new_secret(&a.name, &id, new)?;
    let k = Key::from_seed(&seed);
    a.keep(k.id(), secret.locked.clone());
    let deed = Deed::Ask {
        by: By::Email,
        master: k.id(),
        device: a.key.id(),
    };
    let s = Say::Code {
        code: code.trim().chars().take(16).collect(),
        signed: a.sign(deed, &[&a.key, &k]),
        secret,
        label: label.to_owned(),
    };
    finish(t, a, &s)
}

/// With his twelve words: a new password at once, and this computer only.
pub fn recover_by_words(
    dir: &Path,
    t: &mut Talk,
    (name, words, new): (&str, &str, &str),
    label: &str,
) -> Result<Account, String> {
    good_password(new, name)?;
    let w = key_of_words(words)?;
    let id = id_of(t, name)?;
    let mut a = match here(dir, &t.book, &id) {
        Some(mut a) => {
            a.refresh(t)?;
            a
        }
        None => fresh(dir, t, id, name)?,
    };
    if a.pilot(unix()).and_then(|p| p.state.words) != Some(w.id()) {
        if a.is_new() {
            a.forget();
        }
        return Err("These aren't the words of that pilot.".into());
    }
    let (seed, secret) = t.new_secret(&a.name, &id, new)?;
    let k = Key::from_seed(&seed);
    a.keep(k.id(), secret.locked.clone());
    let deed = Deed::ByWords {
        master: k.id(),
        device: a.key.id(),
    };
    let s = Say::Do {
        signed: a.sign(deed, &[&w, &k, &a.key]),
        secret: Some(secret),
        email: String::new(),
        label: label.to_owned(),
    };
    finish(t, a, &s)
}
