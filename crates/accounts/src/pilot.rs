//! The game's side: a pilot's accounts on this computer, and everything he
//! does with them. Each of these waits for the database's answers and for
//! slow arithmetic, so they belong on a thread of their own.

use crate::book::{
    good_name, Against, Book, By, Copy, Deed, Entry, Hash, Keepers, Open, Pilot, Signed, Who,
    NAME_TAKEN,
};
use crate::desk::effort_for;
use crate::lock::{key_of_words, make_code, new_seed, read_code, stretch_with, weak, work, Seed};
use crate::login::{Proving, Setting};
use crate::say::{prove_computer, proven_book, Computer, Mark, Say, Secret, Tell};
use net::link::{Link, LinkEvent};
use net::msg::{R, W};
use net::player::{Id, Key};
use net::veil::{self, Lock};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Longest wait for one answer.
const ANSWER: Duration = Duration::from_secs(15);
const LATE: &str = "The pilot database doesn't answer. Try again later.";
const ODD: &str = "The pilot database answered something this game can't read.";
/// What goes to a zone's door at most.
const PASS: usize = 15_000;

/// Two parts of a program (or two programs) with the same account don't
/// undo each other's news.
static FOLDER: Mutex<()> = Mutex::new(());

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
    /// Who keeps it, as it told and proved.
    pub keepers: Keepers,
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

/// The book it must be: who keeps it as far as we know, and since when nobody
/// who does could be reached.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub keepers: Keepers,
    pub missing: Option<u64>,
}

impl Wanted {
    /// Only which book, and nothing of who keeps it.
    pub fn new(book: Id) -> Wanted {
        Wanted {
            keepers: Keepers::new(book),
            missing: Some(0),
        }
    }
}

impl Wanted {
    /// Everybody who kept it was looked for in vain for long enough.
    pub fn is_gone(&self, now: u64) -> bool {
        self.missing.is_some_and(|t| now >= t.saturating_add(GONE))
    }
}

/// So long nobody heard of any keeper: then anybody may carry on.
pub const GONE: u64 = 30 * 24 * 3600;

pub const STRANGE: &str =
    "Other pilots than the game's are kept there. This game doesn't take them.";
const ANOTHER: &str = "Another pilot database answers there than the one your pilot is in.";
pub const WAITS: &str =
    "The pilot database can't be reached, and its backup takes over in a few minutes. Try \
                     again then.";

/// Whether whoever answers may be believed to keep the book.
pub fn believed(wanted: &Wanted, now: &Keepers, time: u64) -> Result<(), String> {
    match wanted.keepers.against(now) {
        Against::Same | Against::Newer(_) => Ok(()),
        Against::Revived(_) if wanted.is_gone(time) => Ok(()),
        Against::Revived(_) => Err(
            "Somebody new carries on the pilot database there. That counts once \
                                    the old one was away for 30 days."
                .into(),
        ),
        Against::Older => {
            Err("An older pilot database answers there: another has taken its place.".into())
        }
        Against::No if wanted.keepers.book != now.book => Err(ANOTHER.into()),
        Against::No => {
            Err("ERROR The pilot database there contradicts what is known of it here.".into())
        }
    }
}

impl Talk {
    /// `wanted`: the book it must be.
    pub fn begin(mut link: Box<dyn Link>, wanted: Option<&Wanted>) -> Result<Found, String> {
        match ask(&mut link, &Say::Which)? {
            Tell::Book {
                id,
                key,
                proof,
                mail,
                spare,
                keepers,
                ..
            } => {
                let c = link.connection().ok_or(ODD)?;
                let k = Keepers::read(&id, &keepers).ok_or(ODD)?;
                if !proven_book(&key, &c, &proof) {
                    return Err(ODD.into());
                }
                if !crate::official::is_good(&id) {
                    return Err(STRANGE.into());
                }
                if let Some(w) = wanted {
                    if w.keepers.book != id {
                        return Err(ANOTHER.into());
                    }
                }
                if spare {
                    return Err(WAITS.into());
                }
                if k.keeper() != key {
                    return Err(ODD.into());
                }
                if let Some(w) = wanted {
                    believed(w, &k, unix())?;
                }
                Ok(Found::Here(Talk {
                    link,
                    book: id,
                    keepers: k,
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

    /// His entries, but for the first `have`.
    pub fn own(&mut self, id: &Id, have: usize) -> Result<Vec<Entry>, String> {
        let mut out = Vec::new();
        loop {
            let from = (have + out.len()) as u32;
            match self.ask(&Say::Own(*id, from))? {
                Tell::Own { all, more } => {
                    let end = !more || all.is_empty();
                    out.extend(all);
                    if end || out.len() > 100_000 {
                        return Ok(out);
                    }
                }
                _ => return Err(ODD.into()),
            }
        }
    }

    /// The whole book from entry `from` on, as every game and zone may have it.
    pub fn book(&mut self, from: u32) -> Result<Vec<Entry>, String> {
        let mut out: Vec<Entry> = Vec::new();
        loop {
            match self.ask(&Say::Entries(from + out.len() as u32))? {
                Tell::Entries { all, more } => {
                    let end = !more || all.is_empty();
                    out.extend(all);
                    if end {
                        return Ok(out);
                    }
                }
                _ => return Err(ODD.into()),
            }
        }
    }

    /// A new master key under this password, and what the database is to
    /// keep of both.
    fn new_secret(
        &mut self,
        name: &str,
        id: &Id,
        (password, code): (&str, &str),
    ) -> Result<(Seed, Secret), String> {
        let s = stretch_with(&self.book, name, password, code)?;
        let master = new_seed()?;
        let locked = s.lock_up(id, &master)?;
        let (setting, request) = Setting::begin(&s.login).ok_or(ODD)?;
        let name = name.to_owned();
        let Tell::Set(answer) = self.ask(&Say::Set { name, request })? else {
            return Err(ODD.into());
        };
        let upload = setting.end(&s.login, &answer).ok_or(ODD)?;
        let secret = Secret {
            upload,
            locked,
            coded: !code.is_empty(),
        };
        Ok((master, secret))
    }

    /// The master key, with the password: id, locked and open.
    fn log_in(
        &mut self,
        name: &str,
        (password, code): (&str, &str),
    ) -> Result<(Id, Vec<u8>, Seed), String> {
        let wrong = if code.is_empty() {
            "Name and password don't fit. If your pilot has a pilot code, type it too."
        } else {
            "Name, password and pilot code don't fit."
        };
        let s = stretch_with(&self.book, name, password, code)?;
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

impl Talk {
    /// The connection itself, for a standing line.
    pub fn into_link(mut self) -> Box<dyn Link> {
        std::mem::replace(&mut self.link, Box::new(net::link::Nobody))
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
    /// Locked master keys, by what they open; and the pilot code that is in
    /// the password.
    locked: Vec<(Id, Vec<u8>, String)>,
    entries: Vec<Entry>,
    /// Said to zones too: these requests aren't his.
    stops: Vec<Signed>,
    /// When this computer first heard of each request.
    seen: Vec<(Hash, u64)>,
    /// Requests a zone told us of. The database may not have.
    heard: Vec<Entry>,
    /// Who keeps the book, and since when he is looked for in vain (0: he
    /// isn't).
    keepers: Keepers,
    missing: u64,
    /// The pilot code as he types it, if this computer doesn't know it.
    typed: String,
}

/// Files of an account the database hasn't confirmed begin so.
const NEW: &str = "new-";
/// Locked master keys kept: the one now, those asked for, some before.
const MOST_LOCKED: usize = 8;

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where the accounts of one book are, in the folder of online play.
/// Where a game keeps what belongs to this book.
pub fn folder(dir: &Path, book: &Id) -> PathBuf {
    dir.join("pilots").join(hex(&book[..8]))
}

/// What came of [`Account::stop`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    Everywhere,
    /// The database doesn't know yet.
    NotThereYet,
    /// It counts there already: only zones that heard of it late still take
    /// him.
    TooLate,
}

/// What a zone is given at its door.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
    /// Who keeps the book, as far as his game knows.
    pub keepers: Vec<Entry>,
    /// His name, for a zone that doesn't know pilots.
    pub name: String,
    pub entries: Vec<Entry>,
    pub stops: Vec<Signed>,
}

impl Pass {
    pub fn encode(&self) -> Vec<u8> {
        let w = W::new(2).text(&self.name);
        let w = w.list(&self.keepers, |w, e| e.write(w));
        let w = w.list(&self.stops, |w, s| s.write(w));
        w.list(&self.entries, |w, e| e.write(w)).0
    }

    pub fn decode(b: &[u8]) -> Option<Pass> {
        let mut r = R(b);
        if r.u8()? != 2 {
            return None;
        }
        Some(Pass {
            name: r.text(64)?,
            keepers: r.list(Entry::read)?,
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
            seen: Vec::new(),
            heard: Vec::new(),
            keepers: Keepers::new(book),
            missing: 0,
            typed: String::new(),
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

    fn bytes(&self) -> Vec<u8> {
        let w = W::new(4).raw(&self.book).raw(&self.id).text(&self.name);
        let w = w.list(&self.locked, |w, (m, l, c)| w.raw(m).bytes(l).text(c));
        let w = w.list(&self.stops, |w, s| s.write(w));
        let w = w.list(&self.seen, |w, (h, t)| w.raw(h).u64(*t));
        let w = w.list(&self.heard, |w, e| e.write(w));
        let w = w.list(self.keepers.entries(), |w, e| e.write(w));
        let w = w.u64(self.missing);
        // (These can be many.)
        let w = w.u32(self.entries.len() as u32);
        self.entries.iter().fold(w, |w, e| e.write(w)).0
    }

    /// What another part of the game learned meanwhile is kept.
    pub fn save(&mut self) -> Result<(), String> {
        let _one = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
        let at = self.file.with_extension("pilot");
        if let Some(o) = Account::open(&at).filter(|o| o.key.id() == self.key.id()) {
            let mine = self.keepers.takes();
            if o.keepers.takes() > mine {
                self.entries.clone_from(&o.entries);
            } else if o.keepers.takes() == mine && o.entries.len() > self.entries.len() {
                self.entries = o.entries;
            }
            if o.keepers.entries().len() > self.keepers.entries().len() && o.keepers.takes() >= mine
            {
                self.keepers = o.keepers;
            }
            for l in o.locked {
                if !self.locked.iter().any(|x| x.0 == l.0) {
                    self.locked.insert(0, l);
                }
            }
            for s in o.stops {
                if !self.stops.iter().any(|x| x.deed == s.deed) {
                    self.stops.push(s);
                }
            }
            for s in o.seen {
                if !self.seen.iter().any(|x| x.0 == s.0) {
                    self.seen.push(s);
                }
            }
            for e in o.heard {
                if !self.heard.contains(&e) {
                    self.heard.push(e);
                }
            }
        }
        let old = self.locked.len().saturating_sub(MOST_LOCKED);
        self.locked.drain(..old);
        veil::write(&at, Lock::default(), &self.bytes())
    }

    fn open(file: &Path) -> Option<Account> {
        let b = veil::read(file, Lock::default()).ok()?;
        let mut r = R(&b);
        let kind = r.u8()?;
        if !(2..=4).contains(&kind) {
            return None;
        }
        let key = Key::read(&file.with_extension("key"))?;
        let mut a = Account {
            file: file.with_extension(""),
            book: r.take()?,
            id: r.take()?,
            name: r.text(64)?,
            key,
            locked: r.list(|r| {
                let (m, l) = (r.take()?, r.bytes(1024)?);
                Some((
                    m,
                    l,
                    if kind >= 4 {
                        r.text(16)?
                    } else {
                        String::new()
                    },
                ))
            })?,
            stops: r.list(Signed::read)?,
            seen: r.list(|r| Some((r.take()?, r.u64()?)))?,
            heard: r.list(Entry::read)?,
            entries: Vec::new(),
            keepers: Keepers::new([0; 32]),
            missing: 0,
            typed: String::new(),
        };
        a.keepers = Keepers::new(a.book);
        if kind >= 3 {
            a.keepers = Keepers::read(&a.book, &r.list(Entry::read)?)?;
            a.missing = r.u64()?;
        }
        for _ in 0..r.u32()? {
            a.entries.push(Entry::read(&mut r)?);
        }
        Some(a)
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

    /// Off this computer, his chats too. (In the database nothing changes.)
    pub fn forget(self) -> Result<(), String> {
        let _one = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
        let gone = |r: std::io::Result<()>| match r {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("The pilot's files can't be deleted ({e})."))
            }
            _ => Ok(()),
        };
        // (What makes him a pilot here goes last: should something fail, he
        // is still in the list, and it can be tried again.)
        gone(std::fs::remove_dir_all(self.chats()))?;
        for e in ["box", "key", "pilot"] {
            gone(std::fs::remove_file(self.file.with_extension(e)))?;
        }
        Ok(())
    }

    /// What letters to this computer are opened with; made on first use.
    pub fn letter_key(&self) -> Result<x25519_dalek::StaticSecret, String> {
        let _one = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
        let at = self.file.with_extension("box");
        match veil::read(&at, Lock::default()) {
            Ok(b) => {
                if let Ok(b) = <[u8; 32]>::try_from(&b[..]) {
                    return Ok(b.into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // There is one: with another, letters that wait were lost.
            Err(e) => return Err(format!("{} can't be read ({e})", at.display())),
        }
        let new = net::player::random()?;
        veil::write(&at, Lock::default(), &new)?;
        Ok(new.into())
    }

    /// What his files on this computer are locked with.
    pub fn file_lock(&self) -> Result<[u8; 32], String> {
        let k = self.letter_key()?;
        Ok(net::cert::sha256(
            &[&b"subspace-eternal: my chats\0"[..], k.as_bytes()].concat(),
        ))
    }

    /// The folder his chats are kept in on this computer.
    pub fn chats(&self) -> PathBuf {
        self.file.with_extension("chats")
    }

    /// How he stands, by what the database told this computer.
    pub fn pilot(&self, now: u64) -> Option<Pilot> {
        let mut b = self.empty();
        b.chain(&self.entries);
        b.pilot(&self.id, now)
    }

    /// The same as a zone sees it: this computer counts 7 days by itself,
    /// and knows what he stopped.
    fn copy(&self, now: u64) -> Copy {
        let mut b = self.empty();
        b.chain(&self.entries);
        Copy::of_one(b, &self.entries, &self.seen, &self.stops, now)
    }

    /// Requests that wait, but for those he stopped.
    pub fn open_requests(&self, now: u64) -> Vec<Open> {
        let c = self.copy(now);
        let mut open = c.open(&self.id, now);
        for e in &self.heard {
            let ask = e.signed.link();
            let since = self.seen.iter().find(|s| s.0 == ask).map_or(now, |s| s.1);
            let due = since.max(e.time).saturating_add(crate::book::WAIT);
            let known = open.iter().any(|o| o.ask == ask) || self.entries.contains(e);
            if !known && !c.is_stopped(&ask) && now < due {
                open.push(Open {
                    ask,
                    entry: e.hash(),
                    due,
                    deed: e.signed.deed.clone(),
                });
            }
        }
        open
    }

    /// Requests he stopped that the database still counts.
    fn untold(&self, now: u64) -> Vec<Signed> {
        let open = self.pilot(now).map_or(Vec::new(), |p| p.open);
        let mut all = self.stops.clone();
        all.retain(|s| open.iter().any(|o| s.deed == Deed::Stop(o.ask)));
        all
    }

    /// The database has to hear of a stop yet.
    pub fn must_tell(&self) -> bool {
        !self.untold(unix()).is_empty()
    }

    /// Whether the database has this computer on his list.
    pub fn is_listed(&self, now: u64) -> bool {
        let me = self.key.id();
        self.pilot(now)
            .is_some_and(|p| p.state.devices.contains(&me))
    }

    /// Whether this computer may fly him, now.
    pub fn is_in(&self, now: u64) -> bool {
        matches!(self.copy(now).who(&self.key.id(), now), Who::Pilot { .. })
    }

    /// A zone hands on requests about him that it knows of. Whether one is
    /// news.
    pub fn hear(&mut self, asks: &[Entry]) -> Result<bool, String> {
        let now = unix();
        let mut news = false;
        for e in asks.iter().take(8) {
            let his = e.signed.pilot == self.id && matches!(e.signed.deed, Deed::Ask { .. });
            let known = self.entries.contains(e) || self.heard.contains(e);
            if his && !known && self.heard.len() < 50 && e.is_by(&self.keepers.at(e.number)) {
                self.seen.push((e.signed.link(), now));
                self.heard.push(e.clone());
                news = true;
            }
        }
        if news {
            self.save()?;
        }
        Ok(news)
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
            keepers: self.keepers.entries().to_vec(),
            name: self.name.clone(),
            entries,
            stops,
        }
    }

    /// The database wrote this for him.
    fn add(&mut self, t: &mut Talk, e: Entry) -> Result<(), String> {
        if self.learn(t).is_err()
            && self
                .pilot(0)
                .is_some_and(|p| [p.last, p.last_entry].contains(&e.signed.after))
        {
            self.take(vec![e]);
        }
        self.save()
    }

    /// Anew, though he was known here before.
    fn take_known(&mut self, all: Vec<Entry>, old: &[Entry]) {
        let now = unix();
        for e in &all {
            let link = e.signed.link();
            let ask = matches!(e.signed.deed, Deed::Ask { .. });
            if ask && !self.seen.iter().any(|s| s.0 == link) {
                self.seen
                    .push((link, if old.is_empty() { e.time } else { now }));
            }
        }
        self.entries = all;
    }

    fn take(&mut self, more: Vec<Entry>) {
        let now = unix();
        // (What was there before we came we can't judge.)
        let new = self.entries.is_empty();
        for e in more {
            if matches!(e.signed.deed, Deed::Ask { .. }) {
                let hash = e.signed.link();
                if !self.seen.iter().any(|s| s.0 == hash) {
                    self.seen.push((hash, if new { e.time } else { now }));
                }
            }
            self.entries.push(e);
        }
    }

    /// The book without anybody in it.
    fn empty(&self) -> Book {
        let mut b = Book::new(self.book);
        b.keepers = self.keepers.clone();
        b
    }

    /// Whom his game may believe to keep the book.
    pub fn wanted(&self) -> Wanted {
        Wanted {
            keepers: self.keepers.clone(),
            missing: (self.missing > 0).then_some(self.missing),
        }
    }

    /// Another keeper goes on, perhaps from before what we have.
    fn follow(&mut self, k: &Keepers) {
        if let Against::Newer(from) | Against::Revived(from) = self.keepers.against(k) {
            self.entries.retain(|e| e.number < from);
        }
        self.keepers = k.clone();
        self.missing = 0;
    }

    /// Nobody who keeps the book could be reached.
    pub fn missed(&mut self) -> Result<(), String> {
        if self.missing > 0 {
            return Ok(());
        }
        self.missing = unix();
        self.save()
    }

    fn learn(&mut self, t: &mut Talk) -> Result<bool, String> {
        let takes = self.keepers.takes();
        let old = (self.keepers.clone(), self.entries.clone());
        self.follow(&t.keepers);
        if takes != self.keepers.takes() {
            // (What he did while two kept the book stands elsewhere now.)
            let all = t.own(&self.id, 0)?;
            let lost = all.is_empty() && !old.1.is_empty();
            if lost || self.empty().chain(&all) < all.len() {
                (self.keepers, self.entries) = old;
                return Err(if lost {
                    "The pilot database doesn't know this pilot (yet): another computer keeps it \
                     now. If that stays so, somebody else took the name at the same time."
                        .into()
                } else {
                    ODD.into()
                });
            }
            let news = all != old.1;
            self.entries.clear();
            self.take_known(all, &old.1);
            return Ok(news);
        }
        let more = t.own(&self.id, self.entries.len())?;
        // Nothing the book didn't sign, or that doesn't follow.
        let mut b = self.empty();
        b.chain(&self.entries);
        let good = b.chain(&more);
        let news = good > 0;
        self.take(more.into_iter().take(good).collect());
        Ok(news)
    }

    /// What is new about him; and the database hears of what he stopped
    /// while it was away. `Ok(true)`: something is new.
    pub fn refresh(&mut self, t: &mut Talk) -> Result<bool, String> {
        let before = (self.keepers.clone(), self.missing);
        let news = self.learn(t)?;
        if news || before != (self.keepers.clone(), self.missing) {
            self.save()?;
        }
        let mut told = false;
        for s in self.untold(unix()) {
            // (If it is refused, it stays untold: [`Account::must_tell`].)
            let e = t.done(&Say::Do {
                signed: s,
                secret: None,
                mark: None,
                label: String::new(),
            });
            told |= e.is_ok();
        }
        if told {
            self.learn(t)?;
            self.save()?;
        }
        Ok(news || told)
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

    /// The master key with the password: from what this computer has, or, if
    /// the password was changed elsewhere, from the database. (So nobody who
    /// guesses at it there can hold him up here.)
    fn master(&mut self, t: &mut Talk, password: &str) -> Result<Key, String> {
        self.refresh(t)?;
        let now = self.pilot(unix()).ok_or(ODD)?.state.master;
        if self.locked.iter().any(|l| l.0 == now) {
            return self.master_here(password);
        }
        let code = match self.code_is_unknown() {
            true => self.typed.clone(),
            false => self.code().to_owned(),
        };
        let (id, locked, seed) = t.log_in(&self.name, (password, &code))?;
        let k = Key::from_seed(&seed);
        if id != self.id || now != k.id() {
            return Err(ODD.into());
        }
        self.keep(k.id(), locked, &code);
        self.save()?;
        Ok(k)
    }

    /// Without the database. What this computer doubts may be a thief's: the
    /// key before that counts.
    fn master_here(&self, password: &str) -> Result<Key, String> {
        let now = unix();
        let believed = self.copy(now).state(&self.id, now).ok_or(ODD)?.master;
        let told = self.pilot(now).ok_or(ODD)?.state.master;
        for m in [believed, told] {
            let Some((_, l, code)) = self.locked.iter().find(|l| l.0 == m) else {
                continue;
            };
            let s = stretch_with(&self.book, &self.name, password, code)?;
            let k = s.open(&self.id, l).map(|s| Key::from_seed(&s));
            if let Some(k) = k.filter(|k| k.id() == m) {
                return Ok(k);
            }
        }
        Err("That password isn't right.".into())
    }

    /// His pilot code; empty if he is from before there were codes.
    pub fn code(&self) -> &str {
        let now = self.pilot(unix()).map(|p| p.state.master);
        let of = |m: &Id| self.locked.iter().find(|l| l.0 == *m);
        // (After a new password on another computer: it stayed the same.)
        let l = now.as_ref().and_then(of).or(self.locked.last());
        l.map_or("", |l| &l.2)
    }

    /// He got his first one on another computer: only there it is shown.
    pub fn code_is_unknown(&self) -> bool {
        let now = self.pilot(unix()).map(|p| p.state.master);
        let here = now.is_none_or(|m| self.locked.iter().any(|l| l.0 == m));
        !here && self.code().is_empty()
    }

    /// Then he types it.
    pub fn type_code(&mut self, typed: &str) -> Result<(), String> {
        self.typed = read_code(typed)?;
        Ok(())
    }

    /// The code of a new password that doesn't count yet, if it is another.
    pub fn next_code(&self) -> Option<&str> {
        let l = self.locked.last().map(|l| &l.2[..])?;
        (l != self.code()).then_some(l)
    }

    /// The same for a new password; a new one if he has none.
    fn code_or_new(&self) -> Result<String, String> {
        match self.code() {
            "" => make_code(),
            c => Ok(c.to_owned()),
        }
    }

    /// As a pilot was before there were codes.
    #[cfg(test)]
    pub fn drop_code(&mut self, t: &mut Talk, password: &str) -> Result<(), String> {
        let m = self.master(t, password)?;
        let (seed, secret) = t.new_secret(&self.name, &self.id, (password, ""))?;
        let k = Key::from_seed(&seed);
        let (master, keep) = (k.id(), self.pilot(unix()).ok_or(ODD)?.state.devices);
        let deed = Deed::Renew { master, keep };
        self.act_anew(t, (master, secret, String::new()), deed, &[&m, &k], "")?;
        self.locked.retain(|l| l.0 == master);
        std::fs::remove_file(self.file.with_extension("pilot")).map_err(|e| e.to_string())?;
        self.save()
    }

    #[cfg(test)]
    pub fn open_with(&self, s: &crate::lock::Stretched) -> Option<Seed> {
        self.locked.iter().find_map(|l| s.open(&self.id, &l.1))
    }

    fn keep(&mut self, master: Id, locked: Vec<u8>, code: &str) {
        self.locked.retain(|l| l.0 != master);
        self.locked.push((master, locked, code.to_owned()));
        let old = self.locked.len().saturating_sub(MOST_LOCKED);
        self.locked.drain(..old);
    }

    /// Something that needs the password and no new one.
    fn act(
        &mut self,
        t: &mut Talk,
        deed: Deed,
        keys: &[&Key],
        mark: Option<Mark>,
    ) -> Result<(), String> {
        let s = Say::Do {
            signed: self.sign(deed, keys),
            secret: None,
            mark,
            label: String::new(),
        };
        let e = t.done(&s)?;
        self.add(t, e)
    }

    /// The same with a new password.
    fn act_anew(
        &mut self,
        t: &mut Talk,
        (master, secret, code): (Id, Secret, String),
        deed: Deed,
        keys: &[&Key],
        label: &str,
    ) -> Result<(), String> {
        self.keep(master, secret.locked.clone(), &code);
        // (Before the database has it: or a lost answer would lose it.)
        self.save()?;
        let s = Say::Do {
            signed: self.sign(deed, keys),
            secret: Some(secret),
            mark: None,
            label: label.to_owned(),
        };
        let e = t.done(&s)?;
        self.add(t, e)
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
        let code = self.code_or_new()?;
        let (seed, secret) = t.new_secret(&self.name, &self.id, (new, &code))?;
        let k = Key::from_seed(&seed);
        let master = k.id();
        let deed = Deed::Renew { master, keep };
        self.act_anew(t, (master, secret, code), deed, &[m, &k], "")
    }

    /// Recovery by email, on (to this address) or off.
    pub fn email(&mut self, t: &mut Talk, password: &str, to: Option<&str>) -> Result<(), String> {
        let m = self.master(t, password)?;
        let mark = to.map(|a| mark_of(&self.id, a)).transpose()?;
        self.act(t, Deed::Recovery(to.is_some()), &[&m], mark)
    }

    /// Twelve words from now on (in a week).
    pub fn words(&mut self, t: &mut Talk, password: &str, words: &str) -> Result<(), String> {
        let w = key_of_words(words)?;
        let m = self.master(t, password)?;
        self.act(t, Deed::Words(w.id()), &[&m, &w], None)
    }

    /// The password is forgotten, but this is one of his computers.
    pub fn ask_here(&mut self, t: &mut Talk, new: &str) -> Result<(), String> {
        good_password(new, &self.name)?;
        self.refresh(t)?;
        let code = self.code_or_new()?;
        let (seed, secret) = t.new_secret(&self.name, &self.id, (new, &code))?;
        let k = Key::from_seed(&seed);
        let (master, device) = (k.id(), self.key.id());
        let deed = Deed::Ask {
            by: By::Device,
            master,
            device,
        };
        let s = self.sign(deed.clone(), &[&self.key, &k]);
        self.keep(master, secret.locked.clone(), &code);
        self.save()?;
        let e = t.done(&Say::Do {
            signed: s,
            secret: Some(secret),
            mark: None,
            label: String::new(),
        })?;
        self.add(t, e)
    }

    /// "That wasn't me." Works without the database too: his game tells
    /// every zone he enters, and the database as soon as it can
    /// ([`Account::refresh`]).
    pub fn stop(
        &mut self,
        t: Result<Talk, String>,
        password: &str,
        ask: Hash,
    ) -> Result<Stopped, String> {
        let mut t = t;
        let m = match self.master_here(password) {
            Ok(m) => m,
            Err(e) => match &mut t {
                Ok(t) => self.master(t, password)?,
                Err(_) => return Err(e),
            },
        };
        let s = self.sign(Deed::Stop(ask), &[&m]);
        if !self.stops.iter().any(|x| x.deed == s.deed) {
            self.stops.push(s);
        }
        self.save()?;
        let known = match t {
            Ok(mut t) => self.refresh(&mut t).is_ok(),
            Err(_) => false,
        };
        let through = self.pilot(unix()).map_or(Vec::new(), |p| p.turns);
        Ok(if through.iter().any(|t| t.was.ask == ask) {
            Stopped::TooLate
        } else if known && !self.must_tell() {
            Stopped::Everywhere
        } else {
            Stopped::NotThereYet
        })
    }
}

/// An email address, scrambled here.
fn mark_of(pilot: &Id, address: &str) -> Result<Mark, String> {
    let a = crate::mail::clean_address(address).ok_or("That isn't an email address.")?;
    crate::lock::mark(pilot, &a)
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
    match t.free(name) {
        // Made already, but the answer got lost on the way.
        Err(e) if e == NAME_TAKEN => {
            let code = Coming::of(dir, &t.book, name).code;
            let done = enter(dir, t, (name, password, &code), label);
            return done.map_err(|_| e);
        }
        r => r?,
    }
    let key = device(dir, &t.book, None, first)?;
    let id = key.id();
    let mut a = Account::new(dir, t.book, id, name, key);
    a.follow(&t.keepers);
    let coming = Coming::begin(dir, &t.book, name)?;
    let (seed, secret) = t.new_secret(name, &id, (password, &coming.code))?;
    let m = Key::from_seed(&seed);
    let deed = Deed::Register {
        name: name.to_owned(),
        master: m.id(),
        recovery: !email.trim().is_empty(),
    };
    let mark = match email.trim() {
        "" => None,
        e => Some(mark_of(&id, e)?),
    };
    a.keep(m.id(), secret.locked.clone(), &coming.code);
    a.save()?;
    let signed = Signed::new(&a.book, id, [0; 32], deed, &[&m, &a.key]);
    let e = t.done(&Say::Register {
        signed,
        secret,
        work: work(&effort_for(&a.book, &id, name)),
        mark,
        label: label.to_owned(),
    });
    match e {
        Ok(e) => (a.add(t, e).and_then(|()| a.move_in())).map(|()| coming.arrived(a)),
        Err(e) => {
            let _ = a.forget();
            Err(e)
        }
    }
}

/// The pilot code of a password that is just being set: on the disk before the
/// database has it. If its answer got lost, he couldn't know his code.
struct Coming {
    at: PathBuf,
    code: String,
}

impl Coming {
    fn of(dir: &Path, book: &Id, name: &str) -> Coming {
        let name = net::cert::sha256(name.trim().to_ascii_lowercase().as_bytes());
        let at = folder(dir, book).join(format!("{}.code", hex(&name[..8])));
        let b = veil::read(&at, Lock::default()).unwrap_or_default();
        let code = String::from_utf8(b).unwrap_or_default();
        Coming { at, code }
    }

    fn begin(dir: &Path, book: &Id, name: &str) -> Result<Coming, String> {
        let mut c = Coming::of(dir, book, name);
        if c.code.is_empty() {
            c.code = make_code()?;
            veil::write(&c.at, Lock::default(), c.code.as_bytes())?;
        }
        Ok(c)
    }

    /// His account has it now.
    fn arrived(self, a: Account) -> Account {
        let _ = std::fs::remove_file(self.at);
        a
    }
}

/// The account of this pilot that is here already and works.
fn here(dir: &Path, book: &Id, id: &Id) -> Option<Account> {
    let mut all = Account::all(dir).into_iter();
    all.find(|a| a.book == *book && a.id == *id && a.is_listed(unix()))
}

const HERE: &str = "This pilot is on this computer already.";

/// His pilot on one more computer: this one.
pub fn enter(
    dir: &Path,
    t: &mut Talk,
    (name, password, code): (&str, &str, &str),
    label: &str,
) -> Result<Account, String> {
    let mut code = read_code(code)?;
    let coming = Coming::of(dir, &t.book, name);
    let mut first = None;
    if code.is_empty() && !coming.code.is_empty() {
        // (Given to him, but the answer that he has it got lost; or it never
        // was.)
        first = t.log_in(name, (password, &coming.code)).ok();
        if first.is_some() {
            code.clone_from(&coming.code);
        }
    }
    let (id, locked, seed) = match first {
        Some(f) => f,
        None => t.log_in(name, (password, &code))?,
    };
    let m = Key::from_seed(&seed);
    if here(dir, &t.book, &id).is_some() {
        return Err(HERE.into());
    }
    let mut a = fresh(dir, t, id, name)?;
    if a.pilot(unix()).is_none_or(|p| p.state.master != m.id()) {
        return Err(ODD.into());
    }
    a.keep(m.id(), locked, &code);
    let s = Say::Do {
        signed: a.sign(Deed::Device(a.key.id()), &[&m, &a.key]),
        secret: None,
        mark: None,
        label: label.to_owned(),
    };
    finish(t, a, &s).map(|a| coming.arrived(a))
}

/// An account of this pilot with a key of its own for this computer.
fn fresh(dir: &Path, t: &mut Talk, id: Id, name: &str) -> Result<Account, String> {
    let entries = t.own(&id, 0)?;
    let key = device(dir, &t.book, Some(&id), None)?;
    let mut a = Account::new(dir, t.book, id, name, key);
    a.follow(&t.keepers);
    a.take(entries);
    match a.pilot(unix()) {
        Some(p) => a.name = p.name,
        None => return Err(ODD.into()),
    }
    Ok(a)
}

fn finish(t: &mut Talk, mut a: Account, s: &Say) -> Result<Account, String> {
    a.save()?;
    match t.done(s) {
        Ok(e) if a.is_new() => a.add(t, e).and_then(|()| a.move_in()).map(|()| a),
        Ok(e) => a.add(t, e).map(|()| a),
        Err(e) => {
            if a.is_new() {
                let _ = a.forget();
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
    let coming = Coming::begin(dir, &t.book, &a.name)?;
    let (seed, secret) = t.new_secret(&a.name, &id, (new, &coming.code))?;
    let k = Key::from_seed(&seed);
    a.keep(k.id(), secret.locked.clone(), &coming.code);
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
    finish(t, a, &s).map(|a| coming.arrived(a))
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
            let _ = a.forget();
        }
        return Err("These aren't the words of that pilot.".into());
    }
    let coming = Coming::begin(dir, &t.book, &a.name)?;
    let (seed, secret) = t.new_secret(&a.name, &id, (new, &coming.code))?;
    let k = Key::from_seed(&seed);
    a.keep(k.id(), secret.locked.clone(), &coming.code);
    let deed = Deed::ByWords {
        master: k.id(),
        device: a.key.id(),
    };
    let s = Say::Do {
        signed: a.sign(deed, &[&w, &k, &a.key]),
        secret: Some(secret),
        mark: None,
        label: label.to_owned(),
    };
    finish(t, a, &s).map(|a| coming.arrived(a))
}
