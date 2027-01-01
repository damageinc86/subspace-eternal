//! The game's side: a pilot's accounts on this computer, and everything he
//! does with them. Each of these waits for a directory's answers and for
//! slow arithmetic, so they belong on a thread of their own.

use crate::book::{good_name, By, Deed, Hash, Signed, NAME_TAKEN};
use crate::desk::effort_for;
use crate::lock::{key_of_words, make_code, new_seed, read_code, stretch_with, weak, work, Seed};
use crate::login::{keep, Proving, Setting};
use crate::people::{Parcel, People, Sealed, Word};
use crate::results;
use crate::say::{
    prove_computer, proven_directory, ticket_words, Computer, Mark, Named, Say, Secret, Tell, PAGE,
};
use crate::squads::SquadDeed;
use crate::story::{Face, Step, Story, Told};
use crate::swap::{self, Kind, Mate};
use net::cert::Fingerprint;
use net::link::{Link, LinkEvent};
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, NOBODY};
use net::veil::{self, Lock};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Longest wait for one answer.
const ANSWER: Duration = Duration::from_secs(15);
/// For a copy of all pilots, without anything new.
const QUIET: Duration = Duration::from_secs(15);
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

/// A connection to a directory, about pilots.
pub struct Talk {
    link: Box<dyn Link>,
    /// Which directory, as it proved.
    pub key: Id,
    /// The group of its new pilots, and all it knows.
    pub mark: Id,
    pub marks: Vec<Id>,
    /// It can send recovery codes.
    pub mail: bool,
    /// Other directories it knows.
    pub known: Vec<String>,
    /// The key that checks its tickets; `None`: it gives none.
    pub tickets: Option<Id>,
    /// Its clock when it answered.
    pub now: u64,
}

/// What answers at a directory.
pub enum Found {
    Here(Talk),
    /// Its zones use the pilots of another directory.
    Elsewhere(String),
}

fn ask(link: &mut Box<dyn Link>, s: &Say) -> Result<Tell, String> {
    link.send(true, s.encode());
    let began = Instant::now();
    loop {
        match link.poll() {
            Some(LinkEvent::Message(m)) => match Tell::decode(&m) {
                // (It wants to know what we know: another time.)
                Some(Tell::Swap(_)) => {}
                Some(Tell::No(why)) => return Err(why),
                Some(t) => return Ok(t),
                None => return Err(ODD.into()),
            },
            Some(LinkEvent::Closed(why)) if why.is_empty() => return Err(LATE.into()),
            Some(LinkEvent::Closed(why)) => return Err(why),
            None if began.elapsed() >= ANSWER => return Err(LATE.into()),
            None => std::thread::sleep(Duration::from_millis(3)),
        }
    }
}

impl Talk {
    pub fn begin(mut link: Box<dyn Link>) -> Result<Found, String> {
        match ask(&mut link, &Say::Which)? {
            Tell::Here {
                key,
                proof,
                mark,
                marks,
                mail,
                known,
                now,
                tickets,
                tickets_sig,
                ..
            } => {
                let c = link.connection().ok_or(ODD)?;
                if !proven_directory(&key, &c, &proof) {
                    return Err(ODD.into());
                }
                let gives = tickets != NOBODY;
                if gives && !signed_words(&key, &ticket_words(&tickets), &tickets_sig) {
                    return Err(ODD.into());
                }
                Ok(Found::Here(Talk {
                    tickets: gives.then_some(tickets),
                    now,
                    link,
                    key,
                    mark,
                    marks,
                    mail,
                    known,
                }))
            }
            Tell::Elsewhere(address) => {
                link.close("");
                Ok(Found::Elsewhere(address))
            }
            _ => Err(ODD.into()),
        }
    }

    pub fn connection(&self) -> Option<[u8; 32]> {
        self.link.connection()
    }

    pub(crate) fn ask(&mut self, s: &Say) -> Result<Tell, String> {
        ask(&mut self.link, s)
    }

    fn done(&mut self, s: &Say) -> Result<(), String> {
        match self.ask(s)? {
            Tell::Done => Ok(()),
            _ => Err(ODD.into()),
        }
    }

    /// `Err`: why not.
    pub fn free(&mut self, name: &str) -> Result<(), String> {
        good_name(name)?;
        self.ask(&Say::Free(name.into())).map(|_| ())
    }

    /// Who has this name there, the first one first.
    pub fn who(&mut self, name: &str) -> Result<Vec<Named>, String> {
        match self.ask(&Say::Who(name.trim().into()))? {
            Tell::Are(all) => Ok(all),
            _ => Err(ODD.into()),
        }
    }

    fn pages(&mut self, ask: &dyn Fn(u32) -> Say) -> Result<Vec<u8>, String> {
        let mut all = Vec::new();
        loop {
            let Tell::Story { data, last } = self.ask(&ask(all.len() as u32))? else {
                return Err(ODD.into());
            };
            all.extend(data);
            if last {
                return Ok(all);
            }
            if all.len() > 4 << 20 {
                return Err(ODD.into());
            }
        }
    }

    /// What all zones say of him.
    pub fn records(&mut self, id: &Id) -> Result<results::Told, String> {
        let b = self.pages(&|n| Say::Records(*id, n))?;
        results::Told::read(&b).ok_or_else(|| ODD.into())
    }

    /// One of those games. `None`: it isn't kept there any more.
    pub fn game(&mut self, key: &Id) -> Result<Option<results::Played>, String> {
        let b = self.pages(&|n| Say::Game(*key, n))?;
        if b.is_empty() {
            return Ok(None);
        }
        let g = results::Played::read(&mut net::msg::R(&b));
        let g = g.filter(|g| g.game.key() == *key && g.game.is_real());
        g.map(Some).ok_or_else(|| ODD.into())
    }

    /// What it knows of him.
    pub fn story(&mut self, id: &Id) -> Result<Option<Parcel>, String> {
        let all = self.pages(&|n| Say::Story(*id, n))?;
        if all.is_empty() {
            return Ok(None);
        }
        let p = Parcel::read(&all).filter(|p| p.id() == Some(*id));
        p.map(Some).ok_or_else(|| ODD.into())
    }

    /// What we know of him, which may be more than it does.
    fn give(&mut self, id: Id, p: &Parcel) {
        let b = p.write();
        let n = b.chunks(PAGE).count();
        for (i, some) in b.chunks(PAGE).enumerate() {
            let part = swap::Say::Part {
                id,
                last: i + 1 == n,
                data: some.to_vec(),
            };
            self.link.send(true, Say::Swap(part.encode()).encode());
        }
    }

    /// A new master key under this password, and what directories are to
    /// keep of both. `root`: his first name.
    fn new_secret(
        &mut self,
        (mark, root, id): (&Id, &str, &Id),
        (password, code): (&str, &str),
    ) -> Result<(Key, Sealed), String> {
        let s = stretch_with(mark, root, password, code)?;
        let master = new_seed()?;
        let locked = s.lock_up(id, &master)?;
        let (setting, request) = Setting::begin(&s.login).ok_or(ODD)?;
        let set = Say::Set {
            mark: *mark,
            name: root.to_owned(),
            request,
        };
        let Tell::Set(answer) = self.ask(&set)? else {
            return Err(ODD.into());
        };
        let upload = setting.end(&s.login, &answer).ok_or(ODD)?;
        let secret = Secret {
            upload: keep(&upload).ok_or(ODD)?,
            locked,
            coded: !code.is_empty(),
        };
        let k = Key::from_seed(&master);
        let sealed = Sealed::new(id, &k, secret);
        Ok((k, sealed))
    }

    /// The master key, with the password; locked too.
    fn log_in(
        &mut self,
        who: &Named,
        (password, code): (&str, &str),
    ) -> Result<(Sealed, Seed), String> {
        let wrong = wrong(code);
        let s = stretch_with(&who.mark, &who.root, password, code)?;
        let (p, request) = Proving::begin(&s.login).ok_or(ODD)?;
        let Tell::Login(answer) = self.ask(&Say::Login {
            id: who.id,
            request,
        })?
        else {
            return Err(ODD.into());
        };
        let last = p.end(&s.login, &answer).ok_or(wrong)?;
        let Tell::In(sealed) = self.ask(&Say::LoginEnd(last))? else {
            return Err(ODD.into());
        };
        let master = s.open(&who.id, &sealed.secret.locked).ok_or(wrong)?;
        Ok((sealed, master))
    }

    /// The connection itself, for a standing line.
    pub fn into_link(mut self) -> Box<dyn Link> {
        std::mem::replace(&mut self.link, Box::new(net::link::Nobody))
    }
}

fn wrong(code: &str) -> &'static str {
    if code.is_empty() {
        "Name and password don't fit. If your pilot has a pilot code, type it too."
    } else {
        "Name, password and pilot code don't fit."
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.link.close("");
    }
}

/// The player's own pilot, at a directory that may never have heard of him or
/// his group (the one he was made at was replaced; owner, 2026-12-28). A game
/// keeps nothing about anybody else. `dir`: the folder of online play.
pub fn bring(dir: &Path, a: &mut Account, t: &mut Talk) -> Result<(), String> {
    let to = dir.join("pilots");
    let kept = crate::desk::kept_lodges(&to);
    let has = kept.iter().any(|l| l.0 == a.book);
    if t.marks.contains(&a.book) {
        if !has {
            keep_lodges(&to, &a.book, t)?;
        }
    } else {
        // (Without it his password couldn't be proven there.)
        for (mark, lodge, sig) in kept.into_iter().filter(|l| l.0 == a.book) {
            let l = swap::Say::Lodge { mark, lodge, sig };
            t.link.send(true, Say::Swap(l.encode()).encode());
        }
        if has {
            t.marks.push(a.book);
        }
    }
    a.refresh(t).map(|_| ())
}

/// What passwords of this group are proven with, for the day its directories
/// are gone.
fn keep_lodges(to: &Path, mark: &Id, t: &mut Talk) -> Result<(), String> {
    // (Whoever swaps is told them first.)
    let hello = swap::Say::Times(Vec::new());
    t.link.send(true, Say::Swap(hello.encode()).encode());
    let (began, mut all) = (Instant::now(), Vec::new());
    while began.elapsed() < QUIET {
        match t.link.poll() {
            Some(LinkEvent::Message(m)) => {
                if let Some(Tell::Swap(b)) = Tell::decode(&m) {
                    if let Some(swap::Say::Lodge { mark, lodge, sig }) = swap::Say::decode(&b) {
                        all.push((mark, lodge, sig));
                    }
                }
                if all.iter().any(|l| l.0 == *mark) {
                    all.retain(|l| l.0 == *mark);
                    crate::desk::keep_lodges(to, all);
                    return Ok(());
                }
            }
            Some(LinkEvent::Closed(why)) => return Err(why),
            None => std::thread::sleep(Duration::from_millis(3)),
        }
    }
    Err(LATE.into())
}

/// A copy as every zone keeps one ([`People::open_copy`]), brought to the same
/// as the directory's. How many pilots there are.
pub fn keep_copy(at: &Path, t: &mut Talk) -> Result<usize, String> {
    let (mut all, _) = People::open_copy(at)?;
    let mut mate = Mate::new(Word::Good { from: 0, to: 0 }, Kind::Copy);
    // (A new directory can't take pilots in without that.)
    for (mark, bytes, sig) in crate::desk::kept_lodges(at.parent().unwrap_or(at)) {
        if !t.marks.contains(&mark) {
            mate.lodge(mark, bytes, sig);
        }
    }
    let mut heard = Instant::now();
    loop {
        let now = unix();
        let mut idle = true;
        while t.link.queued() < 1 << 18 {
            let Some(b) = mate.next(&all, now) else {
                break;
            };
            idle = false;
            t.link.send(true, Say::Swap(b).encode());
        }
        match t.link.poll() {
            Some(LinkEvent::Message(m)) => {
                if let Some(Tell::Swap(b)) = Tell::decode(&m) {
                    mate.hear(&b, &mut all, now)?;
                    (idle, heard) = (false, Instant::now());
                }
            }
            Some(LinkEvent::Closed(why)) => {
                return Err(if why.is_empty() { LATE.into() } else { why })
            }
            None => {}
        }
        // (One round is enough: what is still different it can't use.)
        if mate.heard_all() && !mate.busy() {
            if let Some(d) = at.parent() {
                crate::desk::keep_lodges(d, std::mem::take(&mut mate.lodges));
            }
            // (Its answer comes after all we sent: hanging up sooner might
            // lose the last of it.)
            t.ask(&Say::Which)?;
            return Ok(all.len());
        }
        if heard.elapsed() > QUIET {
            return Err(LATE.into());
        }
        if idle {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

/// A request that waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    /// [`Step::link`] of it.
    pub ask: Hash,
    /// It counts from then on.
    pub due: u64,
    pub deed: Deed,
}

/// What a pilot may do things with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub master: Id,
    pub devices: Vec<Id>,
    /// Recovery by email is on.
    pub recovery: bool,
    pub words: Option<Id>,
}

/// How he stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pilot {
    pub id: Id,
    pub name: String,
    pub state: State,
    pub open: Vec<Open>,
}

/// A pilot on this computer.
pub struct Account {
    /// Its two files, without their ending.
    file: PathBuf,
    /// The group of directories he was made in.
    pub book: Id,
    pub id: Id,
    pub name: String,
    /// This computer's.
    pub key: Key,
    /// Locked master keys, by what they open; and the pilot code that is in
    /// the password.
    locked: Vec<(Id, Vec<u8>, String)>,
    /// What his passwords are proven with: a directory may lose it.
    sealed: Vec<Sealed>,
    story: Option<Story>,
    /// The last step a directory had too, as far as we know.
    there: Hash,
    /// In our directory somebody else has his name.
    pub clash: bool,
    /// Our directory says this computer isn't on his list any more. (By our
    /// own clock it may be for a while: whoever was away counts later.)
    off: bool,
    /// The pilot code as he types it, if this computer doesn't know it.
    typed: String,
}

/// Files of an account no directory has confirmed begin so.
const NEW: &str = "new-";
/// Locked master keys kept: the one now, those asked for, some before.
const MOST_LOCKED: usize = 8;

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where a game keeps the pilots of this group.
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
    /// His name, for a zone that doesn't know pilots.
    pub name: String,
    /// His story; it proves itself. (None: too long, the zone knows it.)
    pub told: Option<Told>,
    /// For this zone ([`crate::ticket`]).
    pub ticket: Option<Vec<u8>>,
}

impl Pass {
    pub fn encode(&self) -> Vec<u8> {
        let w = W::new(4).text(&self.name);
        let w = w.bytes(self.ticket.as_deref().unwrap_or_default());
        let w = w.u8(u8::from(self.told.is_some()));
        match &self.told {
            Some(t) => t.write(w),
            None => w,
        }
        .0
    }

    pub fn decode(b: &[u8]) -> Option<Pass> {
        let mut r = R(b);
        if r.u8()? != 4 {
            return None;
        }
        Some(Pass {
            name: r.text(64)?,
            ticket: Some(r.bytes(crate::ticket::LONGEST)?).filter(|t| !t.is_empty()),
            told: match r.flag()? {
                true => Some(Told::read(&mut r)?),
                false => None,
            },
        })
    }
}

impl Account {
    fn new(dir: &Path, book: Id, id: Id, name: &str, key: Key) -> Account {
        Account {
            // (In its place once a directory has it.)
            file: folder(dir, &book).join(format!("{NEW}{}", hex(&id[..8]))),
            book,
            id,
            name: name.to_owned(),
            key,
            locked: Vec::new(),
            sealed: Vec::new(),
            story: None,
            there: [0; 32],
            clash: false,
            off: false,
            typed: String::new(),
        }
    }

    /// A directory has it: it takes its place.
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
        let w = W::new(5).raw(&self.book).raw(&self.id).text(&self.name);
        let w = w.list(&self.locked, |w, (m, l, c)| w.raw(m).bytes(l).text(c));
        let w = w.list(&self.sealed, |w, s| s.write(w));
        let w = w.raw(&self.there).u8(u8::from(self.clash));
        let w = w.u8(u8::from(self.off));
        // (It can be long.)
        match &self.story {
            Some(s) => s.told().write(w),
            None => w,
        }
        .0
    }

    /// What another part of the game learned meanwhile is kept.
    pub fn save(&mut self) -> Result<(), String> {
        let _one = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
        let at = self.file.with_extension("pilot");
        if let Some(o) = Account::open(&at).filter(|o| o.key.id() == self.key.id()) {
            match (&mut self.story, o.story) {
                (Some(s), Some(o)) => {
                    s.take(o.steps(), Some(o.seen()), u64::MAX >> 1);
                    s.show_work(o.work);
                }
                (s @ None, o) => *s = o,
                _ => {}
            }
            for l in o.locked {
                if !self.locked.iter().any(|x| x.0 == l.0) {
                    self.locked.insert(0, l);
                }
            }
            for s in o.sealed {
                if !self.sealed.iter().any(|x| x.master == s.master) {
                    self.sealed.insert(0, s);
                }
            }
        }
        let old = self.locked.len().saturating_sub(MOST_LOCKED);
        self.locked.drain(..old);
        let old = self.sealed.len().saturating_sub(MOST_LOCKED);
        self.sealed.drain(..old);
        veil::write(&at, Lock::default(), &self.bytes())
    }

    fn open(file: &Path) -> Option<Account> {
        let b = veil::read(file, Lock::default()).ok()?;
        let mut r = R(&b);
        let kind = r.u8()?;
        if !(2..=5).contains(&kind) {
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
                let code = if kind >= 4 {
                    r.text(16)?
                } else {
                    String::new()
                };
                Some((m, l, code))
            })?,
            sealed: Vec::new(),
            story: None,
            there: [0; 32],
            clash: false,
            off: false,
            typed: String::new(),
        };
        let now = unix();
        if kind == 5 {
            a.sealed = r.list(Sealed::read)?;
            (a.there, a.clash, a.off) = (r.take()?, r.flag()?, r.flag()?);
            if !r.0.is_empty() {
                a.story = Some(Told::read(&mut r)?.story(now).ok()?.0);
            }
            return Some(a);
        }
        // From before directories were equals.
        use crate::old::Entry;
        let stops = r.list(Signed::read)?;
        let seen: Vec<(Hash, u64)> = r.list(|r| Some((r.take()?, r.u64()?)))?;
        r.list(Entry::read)?;
        if kind >= 3 {
            r.list(Entry::read)?;
            r.u64()?;
        }
        let mut all = Vec::new();
        for _ in 0..r.u32()? {
            let mut e = Entry::read(&mut r)?;
            let link = e.signed.link();
            e.time = seen.iter().find(|s| s.0 == link).map_or(e.time, |s| s.1);
            all.push(e);
        }
        let (mut s, _) = crate::old::told(a.book, &all).story(now).ok()?;
        for x in stops {
            // (One that came to nothing is refused.)
            let _ = s.add(&Step::old(x), now);
        }
        a.story = Some(s);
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
        self.letter_box().map(|b| b.0)
    }

    /// And when it was made.
    pub fn letter_box(&self) -> Result<(x25519_dalek::StaticSecret, u64), String> {
        let _one = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
        let at = self.file.with_extension("box");
        match veil::read(&at, Lock::default()) {
            Ok(b) => {
                let mut r = R(&b);
                if let Some(k) = r.take::<32>() {
                    // (Of before, without it.)
                    return Ok((k.into(), r.u64().unwrap_or(0)));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // There is one: with another, letters that wait were lost.
            Err(e) => return Err(format!("{} can't be read ({e})", at.display())),
        }
        let (new, made) = (net::player::random()?, unix());
        let b = W(Vec::new()).raw(&new).u64(made).0;
        veil::write(&at, Lock::default(), &b)?;
        Ok((new.into(), made))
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

    /// How he stands, by this computer's clock.
    pub fn face(&self, now: u64) -> Option<Face> {
        self.story.as_ref().map(|s| s.view(now))
    }

    pub fn pilot(&self, now: u64) -> Option<Pilot> {
        let f = self.face(now)?;
        Some(Pilot {
            id: f.id,
            open: self.open_requests(now),
            name: f.name,
            state: State {
                master: f.master,
                devices: match self.off {
                    true => f
                        .devices
                        .into_iter()
                        .filter(|d| *d != self.key.id())
                        .collect(),
                    false => f.devices,
                },
                recovery: !f.vouch.is_empty(),
                words: f.words,
            },
        })
    }

    /// Requests that wait.
    pub fn open_requests(&self, now: u64) -> Vec<Open> {
        let Some(s) = &self.story else {
            return Vec::new();
        };
        let open = s.view(now).open;
        open.into_iter()
            .map(|o| Open {
                ask: o.ask,
                due: s.due(&o),
                deed: o.deed,
            })
            .collect()
    }

    /// A directory has to hear of something yet.
    pub fn must_tell(&self) -> bool {
        self.story
            .as_ref()
            .is_some_and(|s| s.face().last != self.there)
    }

    /// Whether his directory has this computer on his list.
    pub fn is_listed(&self, now: u64) -> bool {
        !self.off && self.is_in(now)
    }

    /// Whether this computer may fly him, now.
    pub fn is_in(&self, now: u64) -> bool {
        let me = self.key.id();
        self.face(now).is_some_and(|f| f.devices.contains(&me))
    }

    /// A zone hands on his story as it knows it: there may be requests in it
    /// that no directory told us. Whether something is news.
    pub fn hear(&mut self, told: &[u8]) -> Result<bool, String> {
        let Some(t) = Told::read(&mut R(told)).filter(|t| t.mark == self.book) else {
            return Ok(false);
        };
        let Some(s) = &mut self.story else {
            return Ok(false);
        };
        let news = s.take(&t.steps, None, unix()).news > 0;
        if news {
            self.save()?;
        }
        Ok(news)
    }

    pub fn pass(&self) -> Pass {
        let told = self.story.as_ref().map(|s| Told {
            seen: None,
            ..s.told()
        });
        Pass {
            name: self.name.clone(),
            told: told.filter(|t| t.write(W(Vec::new())).0.len() <= PASS),
            ticket: None,
        }
    }

    /// What we know of him, to be handed on.
    fn parcel(&self) -> Option<Parcel> {
        Some(Parcel {
            sealed: self.sealed.clone(),
            ..Parcel::only(self.story.as_ref()?.told())
        })
    }

    /// What is new about him; and the directory hears what it doesn't know.
    /// `Ok(true)`: something is new.
    pub fn refresh(&mut self, t: &mut Talk) -> Result<bool, String> {
        let now = unix();
        let mine = self.story.as_mut().ok_or(ODD)?;
        let was = (
            mine.face().last,
            mine.work,
            self.clash,
            self.there,
            self.off,
        );
        // What he asked for here counts now: said once, so that all know.
        let me = self.key.id();
        let due = (mine.face().open.iter()).find(|o| {
            let ours = match &o.deed {
                Deed::Ask { device, .. } => *device == me,
                _ => mine.face().devices.contains(&me),
            };
            ours && mine.due(o) <= now
        });
        if let Some(ask) = due.map(|o| o.ask) {
            let last = mine.face().last;
            let s = Step::new(
                &self.book,
                self.id,
                last,
                Deed::Count(ask),
                &[&self.key],
                None,
            );
            let _ = mine.add(&s, now);
        }
        for round in 0..2 {
            let theirs = t.story(&self.id)?;
            let mine = self.story.as_mut().ok_or(ODD)?;
            // (A directory that has him does that itself: [`crate::desk`].)
            if theirs.is_none() && !mine.has_work() {
                let n = work(&effort_for(&self.book, &self.id, mine.root()));
                mine.show_work(n);
            }
            let mut lacks = true;
            if let Some(p) = &theirs {
                let took = mine.take(&p.told.steps, None, now);
                mine.show_work(p.told.work);
                let there = p.told.story(now).ok().map(|s| s.0.view(now));
                self.off = there.is_some_and(|f| !f.devices.contains(&me));
                let has = |s: &Sealed| p.sealed.iter().any(|x| x.master == s.master);
                let master = mine.face().master;
                let ours = self.sealed.iter().find(|s| s.master == master);
                lacks = p.told.steps != mine.steps()
                    || p.told.work != mine.work
                    || ours.is_some_and(|s| !has(s));
                // (It has a step more, which must wait a while here.)
                if took.waits.is_some() && p.told.steps.starts_with(mine.steps()) {
                    lacks = false;
                }
                // (It heard ours, and stays with its own.)
                if round > 0 {
                    mine.follow(&p.told, now);
                }
                if p.told.steps == mine.steps() {
                    self.there = mine.face().last;
                }
            }
            if !lacks || round > 0 {
                break;
            }
            let p = self.parcel().ok_or(ODD)?;
            t.give(self.id, &p);
        }
        let first = self.story.as_ref().map(|s| s.face().name.clone());
        self.name = first.unwrap_or_default();
        let named = t.who(&self.name)?;
        self.clash = named.first().is_some_and(|n| n.id != self.id);
        let mine = self.story.as_ref().ok_or(ODD)?;
        let is = (
            mine.face().last,
            mine.work,
            self.clash,
            self.there,
            self.off,
        );
        if is != was {
            self.save()?;
        }
        Ok(is != was)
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

    /// For the door of this zone ([`crate::ticket`]). What is new about him
    /// comes first: the zone must know his story as far as the ticket does.
    pub fn ticket(&mut self, t: &mut Talk, zone: &Fingerprint) -> Result<Vec<u8>, String> {
        self.refresh(t)?;
        self.ask_ticket(t, zone)
    }

    pub(crate) fn ask_ticket(&self, t: &mut Talk, zone: &Fingerprint) -> Result<Vec<u8>, String> {
        let c = t.link.connection().ok_or(ODD)?;
        let s = Say::Ticket {
            device: self.key.id(),
            proof: prove_computer(&self.key, &c),
            zone: *zone,
        };
        match t.ask(&s)? {
            Tell::Ticket(b) => Ok(b),
            _ => Err(ODD.into()),
        }
    }

    /// The next step in his hand. Those the password signs are signed by this
    /// computer too.
    fn sign(&self, deed: Deed, keys: &[&Key]) -> Step {
        let f = self.story.as_ref().map(Story::face);
        let last = f.map_or([0; 32], |f| f.last);
        let me = self.key.id();
        let weak = matches!(
            deed,
            Deed::Ask { .. } | Deed::Register { .. } | Deed::Count(_) | Deed::Device(_)
        );
        let listed = self.face(unix()).is_some_and(|f| f.devices.contains(&me));
        let hand = (!weak && listed).then_some(&self.key);
        Step::new(&self.book, self.id, last, deed, keys, hand)
    }

    /// The master key with the password: from what this computer has, or, if
    /// the password was changed elsewhere, from the directory. (So nobody who
    /// guesses at it there can hold him up here.)
    fn master(&mut self, t: &mut Talk, password: &str) -> Result<Key, String> {
        self.refresh(t)?;
        let now = self.face(unix()).ok_or(ODD)?.master;
        if self.locked.iter().any(|l| l.0 == now) {
            return self.master_here(password);
        }
        let code = match self.code_is_unknown() {
            true => self.typed.clone(),
            false => self.code().to_owned(),
        };
        let who = Named {
            id: self.id,
            mark: self.book,
            root: self.story.as_ref().ok_or(ODD)?.root().to_owned(),
            name: self.name.clone(),
        };
        let (sealed, seed) = t.log_in(&who, (password, &code))?;
        let k = Key::from_seed(&seed);
        if now != k.id() {
            return Err(ODD.into());
        }
        self.keep(&k, sealed, &code);
        self.save()?;
        Ok(k)
    }

    /// Without a directory.
    fn master_here(&self, password: &str) -> Result<Key, String> {
        let s = self.story.as_ref().ok_or(ODD)?;
        // (Whoever is to be stopped may count by the clock already.)
        for m in [s.view(unix()).master, s.face().master] {
            let Some((_, l, code)) = self.locked.iter().find(|l| l.0 == m) else {
                continue;
            };
            let x = stretch_with(&self.book, s.root(), password, code)?;
            let k = x.open(&self.id, l).map(|s| Key::from_seed(&s));
            if let Some(k) = k.filter(|k| k.id() == m) {
                return Ok(k);
            }
        }
        Err("That password isn't right.".into())
    }

    fn master_now(&self) -> Option<Id> {
        self.face(unix()).map(|f| f.master)
    }

    /// His pilot code; empty if he is from before there were codes.
    pub fn code(&self) -> &str {
        let now = self.master_now();
        let of = |m: &Id| self.locked.iter().find(|l| l.0 == *m);
        // (After a new password on another computer: it stayed the same.)
        let l = now.as_ref().and_then(of).or(self.locked.last());
        l.map_or("", |l| &l.2)
    }

    /// He got his first one on another computer: only there it is shown.
    pub fn code_is_unknown(&self) -> bool {
        let now = self.master_now();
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

    #[cfg(test)]
    pub fn open_with(&self, s: &crate::lock::Stretched) -> Option<Seed> {
        self.locked.iter().find_map(|l| s.open(&self.id, &l.1))
    }

    /// As a pilot was before there were codes: another password without one.
    /// What it is proven with only his directory has.
    #[cfg(test)]
    pub fn drop_code(&mut self, t: &mut Talk, password: &str) -> (Id, Secret) {
        let m = self.master(t, password).unwrap();
        let who = (&self.book.clone(), &self.root()[..], &self.id.clone());
        let (k, sealed) = t.new_secret(who, (password, "")).unwrap();
        let deed = Deed::Renew {
            master: k.id(),
            keep: self.face(unix()).unwrap().devices,
        };
        let secret = sealed.secret.clone();
        self.act_anew(t, (&k, sealed, ""), deed, &[&m, &k], "")
            .unwrap();
        self.locked.retain(|l| l.0 == k.id());
        self.sealed.clear();
        std::fs::remove_file(self.file.with_extension("pilot")).unwrap();
        self.save().unwrap();
        (k.id(), secret)
    }

    /// (From before there were codes, it may come without a signature: with
    /// the master key we give it one, if there is a code.)
    fn keep(&mut self, master: &Key, sealed: Sealed, code: &str) {
        let id = master.id();
        self.locked.retain(|l| l.0 != id);
        let locked = sealed.secret.locked.clone();
        self.locked.push((id, locked, code.to_owned()));
        if sealed.secret.coded {
            let good = match sealed.is_real(&self.id) {
                true => sealed,
                false => Sealed::new(&self.id, master, sealed.secret),
            };
            self.sealed.retain(|s| s.master != id);
            self.sealed.push(good);
        }
    }

    /// These steps, at a directory; then here.
    fn act(
        &mut self,
        t: &mut Talk,
        steps: Vec<Step>,
        sealed: Option<Sealed>,
        label: &str,
    ) -> Result<(), String> {
        let story = self.story.as_ref().ok_or(ODD)?;
        t.done(&Say::Do {
            id: self.id,
            steps: steps.clone(),
            sealed,
            work: story.work,
            label: label.to_owned(),
        })?;
        let now = unix();
        let story = self.story.as_mut().ok_or(ODD)?;
        for s in &steps {
            story.add(s, now)?;
        }
        self.there = story.face().last;
        self.save()
    }

    /// The same with a new password, already kept here: a lost answer mustn't
    /// lose it.
    fn act_anew(
        &mut self,
        t: &mut Talk,
        (master, sealed, code): (&Key, Sealed, &str),
        deed: Deed,
        keys: &[&Key],
        label: &str,
    ) -> Result<(), String> {
        self.keep(master, sealed.clone(), code);
        self.save()?;
        let s = self.sign(deed, keys);
        self.act(t, vec![s], Some(sealed), label)
    }

    fn root(&self) -> String {
        let s = self.story.as_ref();
        s.map_or(self.name.clone(), |s| s.root().to_owned())
    }

    /// Another password. The computers stay.
    pub fn change(&mut self, t: &mut Talk, old: &str, new: &str) -> Result<(), String> {
        good_password(new, &self.name)?;
        let m = self.master(t, old)?;
        let keep = self.face(unix()).ok_or(ODD)?.devices;
        self.renew(t, &m, new, keep)
    }

    /// He is from before there were codes: he gets one, with the password he has.
    /// (Not while something waits: a new lock would end that.)
    pub fn get_code(&mut self, t: &mut Talk, password: &str) -> Result<(), String> {
        let m = self.master(t, password)?;
        let face = self.face(unix()).ok_or(ODD)?;
        if !self.code().is_empty() {
            return Ok(());
        }
        if !face.open.is_empty() {
            return Err("Something you asked for still waits. Get the code when it counts.".into());
        }
        self.renew(t, &m, password, face.devices)
    }

    /// Off his list. The password stays.
    pub fn remove(&mut self, t: &mut Talk, password: &str, device: &Id) -> Result<(), String> {
        let m = self.master(t, password)?;
        let mut keep = self.face(unix()).ok_or(ODD)?.devices;
        keep.retain(|d| d != device);
        self.renew(t, &m, password, keep)
    }

    fn renew(&mut self, t: &mut Talk, m: &Key, new: &str, keep: Vec<Id>) -> Result<(), String> {
        let code = self.code_or_new()?;
        let who = (&self.book.clone(), &self.root()[..], &self.id.clone());
        let (k, sealed) = t.new_secret(who, (new, &code))?;
        let master = k.id();
        let deed = Deed::Renew { master, keep };
        self.act_anew(t, (&k, sealed, &code), deed, &[m, &k], "")
    }

    /// Another name, while somebody else has his. Password and all stay.
    pub fn rename(&mut self, t: &mut Talk, password: &str, name: &str) -> Result<(), String> {
        let m = self.master(t, password)?;
        t.free(name)?;
        let n = work(&effort_for(&self.book, &self.id, name));
        let deed = Deed::Rename {
            name: name.to_owned(),
            work: n,
        };
        let s = self.sign(deed, &[&m]);
        self.act(t, vec![s], None, "")?;
        (self.name, self.clash) = (name.to_owned(), false);
        self.save()
    }

    /// Something about squads ([`crate::squads::command`]). `gate`: the key
    /// a squad's password opened.
    pub(crate) fn do_squad(
        &mut self,
        t: &mut Talk,
        d: SquadDeed,
        gate: Option<&Key>,
    ) -> Result<(), String> {
        let s = self.sign(Deed::Squad(d), gate.as_slice());
        self.act(t, vec![s], None, "")
    }

    /// Recovery by email, on (to this address) or off. `second`: another
    /// directory. Then neither of them alone can say it was him.
    pub fn email(
        &mut self,
        t: &mut Talk,
        second: Option<&mut Talk>,
        password: &str,
        to: Option<&str>,
    ) -> Result<(), String> {
        let m = self.master(t, password)?;
        let mark = to.map(|a| mark_of(&self.id, a)).transpose()?;
        let mut both = vec![t];
        both.extend(second.filter(|_| mark.is_some()));
        both.dedup_by_key(|t| t.key);
        let named = match mark {
            Some(_) if both.iter().any(|t| !t.mail) => {
                return Err(
                    "This directory sends no recovery emails: leave the address empty.".into(),
                )
            }
            Some(_) => both.iter().map(|t| t.key).collect(),
            None => Vec::new(),
        };
        let s = self.sign(Deed::Vouch(named), &[&m]);
        self.act(both[0], vec![s], None, "")?;
        for t in &mut both {
            if t.story(&self.id)?
                .is_none_or(|p| p.told.steps.len() < self.steps())
            {
                let p = self.parcel().ok_or(ODD)?;
                t.give(self.id, &p);
            }
            self.tell_mark(t, mark)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn story(&self) -> &Story {
        self.story.as_ref().unwrap()
    }

    fn steps(&self) -> usize {
        self.story.as_ref().map_or(0, |s| s.steps().len())
    }

    /// The address, scrambled, only for a directory he named.
    fn tell_mark(&self, t: &mut Talk, mark: Option<Mark>) -> Result<(), String> {
        let c = t.link.connection().ok_or(ODD)?;
        t.done(&Say::Email {
            device: self.key.id(),
            proof: prove_computer(&self.key, &c),
            mark,
        })
    }

    /// Twelve words from now on (in a week).
    pub fn words(&mut self, t: &mut Talk, password: &str, words: &str) -> Result<(), String> {
        let w = key_of_words(words)?;
        let m = self.master(t, password)?;
        let s = self.sign(Deed::Words(w.id()), &[&m, &w]);
        self.act(t, vec![s], None, "")
    }

    /// The password is forgotten, but this is one of his computers.
    pub fn ask_here(&mut self, t: &mut Talk, new: &str) -> Result<(), String> {
        good_password(new, &self.name)?;
        self.refresh(t)?;
        let code = self.code_or_new()?;
        let who = (&self.book.clone(), &self.root()[..], &self.id.clone());
        let (k, sealed) = t.new_secret(who, (new, &code))?;
        let deed = Deed::Ask {
            by: By::Device,
            master: k.id(),
            device: self.key.id(),
        };
        let me = self.key.again();
        self.act_anew(t, (&k, sealed, &code), deed, &[&me, &k], "")
    }

    /// "That wasn't me." Works without a directory too: his game tells every
    /// zone he enters, and a directory as soon as it can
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
        let story = self.story.as_mut().ok_or(ODD)?;
        if story.add(&s, unix()).is_err() {
            // (It isn't open any more.)
            return Ok(Stopped::TooLate);
        }
        self.save()?;
        let known = match t {
            Ok(mut t) => self.refresh(&mut t).is_ok(),
            Err(_) => false,
        };
        // (Somewhere it counted already, and that stands.)
        let story = self.story.as_ref().ok_or(ODD)?;
        Ok(if !story.steps().contains(&s) {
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
    who: (&str, &str, &str),
    label: &str,
    first: Option<&Path>,
) -> Result<Account, String> {
    match make_with(dir, t, who, label, first) {
        // (Some pilot has it, though none on this computer: made here once, say.)
        Err(e) if first.is_some() && e == crate::story::THAT_NUMBER => {
            make_with(dir, t, who, label, None)
        }
        r => r,
    }
}

fn make_with(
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
            let code = Coming::of(dir, name).code;
            let done = enter(dir, t, (name, password, &code), label);
            return done.map_err(|_| e);
        }
        r => r?,
    }
    let to = match email.trim() {
        "" => None,
        _ if !t.mail => {
            return Err("This directory sends no recovery emails: leave the address empty.".into())
        }
        e => Some(e),
    };
    let mark = t.mark;
    let key = device(dir, &mark, None, first)?;
    let id = key.id();
    let mut a = Account::new(dir, mark, id, name, key);
    let made = (|| {
        let to = to.map(|e| mark_of(&id, e)).transpose()?;
        let coming = Coming::begin(dir, name)?;
        let (m, sealed) = t.new_secret((&mark, name, &id), (password, &coming.code))?;
        let deed = Deed::Register {
            name: name.to_owned(),
            master: m.id(),
            recovery: false,
        };
        let n = work(&effort_for(&mark, &id, name));
        let me = a.key.again();
        let begin = a.sign(deed, &[&m, &me]);
        let now = unix();
        let mut s = Story::new(mark, n, std::slice::from_ref(&begin), None, now)?.0;
        let mut steps = vec![begin];
        if to.is_some() {
            let v = Deed::Vouch(vec![t.key]);
            let v = Step::new(&mark, id, s.face().last, v, &[&m], Some(&me));
            s.add(&v, now)?;
            steps.push(v);
        }
        (a.there, a.story) = (s.face().last, Some(s));
        a.keep(&m, sealed.clone(), &coming.code);
        a.save()?;
        t.done(&Say::Register {
            mark,
            steps,
            sealed,
            work: n,
            label: label.to_owned(),
        })?;
        Ok((to, coming))
    })();
    match made {
        Ok((to, coming)) => {
            a.move_in()?;
            if to.is_some() {
                a.tell_mark(t, to)?;
            }
            Ok(coming.arrived(a))
        }
        Err(e) => {
            let _ = a.forget();
            Err(e)
        }
    }
}

/// The pilot code of a password that is just being set: on the disk before a
/// directory has it. If its answer got lost, he couldn't know his code.
struct Coming {
    at: PathBuf,
    code: String,
}

impl Coming {
    fn of(dir: &Path, name: &str) -> Coming {
        let name = net::cert::sha256(name.trim().to_ascii_lowercase().as_bytes());
        let at = dir.join("pilots").join(format!("{}.code", hex(&name[..8])));
        let b = veil::read(&at, Lock::default()).unwrap_or_default();
        let code = String::from_utf8(b).unwrap_or_default();
        Coming { at, code }
    }

    fn begin(dir: &Path, name: &str) -> Result<Coming, String> {
        let mut c = Coming::of(dir, name);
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
fn here(dir: &Path, id: &Id) -> Option<Account> {
    let mut all = Account::all(dir).into_iter();
    all.find(|a| a.id == *id && a.is_listed(unix()))
}

const HERE: &str = "This pilot is on this computer already.";

/// His pilot on one more computer: this one.
pub fn enter(
    dir: &Path,
    t: &mut Talk,
    (name, password, code): (&str, &str, &str),
    label: &str,
) -> Result<Account, String> {
    let code = read_code(code)?;
    let coming = Coming::of(dir, name);
    let all = t.who(name)?;
    let mut codes = vec![code.clone()];
    if code.is_empty() && !coming.code.is_empty() {
        // (Given to him, but the answer that he has it got lost; or it never
        // was.)
        codes.insert(0, coming.code.clone());
    }
    let mut found = Err(wrong(&code).to_owned());
    // (Two may have one name, where groups of directories met.)
    'all: for who in &all {
        for code in &codes {
            match t.log_in(who, (password, code)) {
                Ok(l) => {
                    found = Ok((who, code.clone(), l));
                    break 'all;
                }
                Err(e) => found = Err(e),
            }
        }
    }
    let (who, code, (sealed, seed)) = found?;
    let m = Key::from_seed(&seed);
    if here(dir, &who.id).is_some() {
        return Err(HERE.into());
    }
    let mut a = fresh(dir, t, who)?;
    if a.master_now() != Some(m.id()) {
        let _ = a.forget();
        return Err(ODD.into());
    }
    a.keep(&m, sealed, &code);
    let me = a.key.again();
    let s = a.sign(Deed::Device(me.id()), &[&m, &me]);
    // (With a signature now, if it had none.)
    let sealed = a.sealed.last().cloned();
    finish(t, a, s, sealed, label).map(|a| coming.arrived(a))
}

/// An account of this pilot with a key of its own for this computer.
fn fresh(dir: &Path, t: &mut Talk, who: &Named) -> Result<Account, String> {
    let p = t.story(&who.id)?.ok_or(ODD)?;
    let (s, _) = p.told.story(unix())?;
    let key = device(dir, &s.mark, Some(&who.id), None)?;
    let mut a = Account::new(dir, s.mark, who.id, &s.face().name, key);
    (a.there, a.story) = (s.face().last, Some(s));
    Ok(a)
}

fn finish(
    t: &mut Talk,
    mut a: Account,
    s: Step,
    sealed: Option<Sealed>,
    label: &str,
) -> Result<Account, String> {
    a.save()?;
    match a.act(t, vec![s], sealed, label) {
        Ok(()) if a.is_new() => a.move_in().map(|()| a),
        Ok(()) => Ok(a),
        Err(e) => {
            if a.is_new() {
                let _ = a.forget();
            }
            Err(e)
        }
    }
}

/// Who is meant, and which directories may say that he asked by email.
fn named(t: &mut Talk, name: &str) -> Result<Option<(Named, Vec<Id>)>, String> {
    let Some(who) = t.who(name)?.into_iter().next() else {
        return Ok(None);
    };
    let p = t.story(&who.id)?.ok_or(ODD)?;
    let (s, _) = p.told.story(unix())?;
    Ok(Some((who, s.face().vouch.clone())))
}

/// Ask for a code by email; if two directories have to say so, for one from
/// each. The answer is the same whether they fit or not; how many codes.
pub fn mail(all: &mut [Talk], name: &str, email: &str) -> Result<usize, String> {
    let first = all.first_mut().ok_or(LATE)?;
    let Some((who, vouch)) = named(first, name)? else {
        return Ok(1);
    };
    // (All or none: a second email makes the first code worthless.)
    if !vouch.iter().all(|v| all.iter().any(|t| t.key == *v)) {
        return Err(AWAY.into());
    }
    let mut asked = 0;
    for v in &vouch {
        let t = all.iter_mut().find(|t| t.key == *v).ok_or(AWAY)?;
        let email = email.trim().to_owned();
        t.ask(&Say::Mail { id: who.id, email })?;
        asked += 1;
    }
    Ok(asked.max(1))
}

const AWAY: &str = "A directory that has to confirm this pilot's email can't be reached now. Try \
                    again later, or use the 12 words.";

/// With the code (or both): a new password, and this computer, in a week.
pub fn recover(
    dir: &Path,
    all: &mut [Talk],
    (name, codes, new): (&str, &str, &str),
    label: &str,
) -> Result<Account, String> {
    good_password(new, name)?;
    let first = all.first_mut().ok_or(LATE)?;
    let (who, vouch) = named(first, name)?.ok_or("That code isn't right, or it is too old.")?;
    if here(dir, &who.id).is_some() {
        return Err(HERE.into());
    }
    let mut a = fresh(dir, first, &who)?;
    let coming = Coming::begin(dir, &a.name)?;
    let done = (|| {
        let (k, sealed) =
            all[0].new_secret((&who.mark, &who.root, &who.id), (new, &coming.code))?;
        a.keep(&k, sealed.clone(), &coming.code);
        let deed = Deed::Ask {
            by: By::Email,
            master: k.id(),
            device: a.key.id(),
        };
        let mut s = a.sign(deed, &[&a.key, &k]);
        if vouch.is_empty() {
            return Err("That code isn't right, or it is too old.".into());
        }
        let digits: String = codes.chars().filter(char::is_ascii_digit).collect();
        let codes: Vec<&str> = (0..digits.len().div_ceil(8))
            .map(|i| &digits[8 * i..(8 * i + 8).min(digits.len())])
            .collect();
        if codes.len() < vouch.len() {
            return Err(format!(
                "{} emails came, from two directories: type both codes, one after the other.",
                vouch.len()
            ));
        }
        let mut sigs = Vec::new();
        for v in &vouch {
            let t = all.iter_mut().find(|t| t.key == *v).ok_or(AWAY)?;
            let mut said = Err(String::new());
            for c in &codes {
                said = t.ask(&Say::Code {
                    code: (*c).to_owned(),
                    step: s.clone(),
                });
                if said.is_ok() {
                    break;
                }
            }
            match said? {
                Tell::Vouched(p) => sigs.push(p),
                _ => return Err(ODD.into()),
            }
        }
        s.signed.sigs.extend(sigs);
        Ok((s, sealed))
    })();
    match done {
        Ok((s, sealed)) => {
            let t = all.first_mut().ok_or(LATE)?;
            finish(t, a, s, Some(sealed), label).map(|a| coming.arrived(a))
        }
        Err(e) => {
            let _ = a.forget();
            Err(e)
        }
    }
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
    let no = "These aren't the words of that pilot.";
    let now = unix();
    let mut found = None;
    for who in t.who(name)? {
        let Some(p) = t.story(&who.id)? else {
            continue;
        };
        if p.told.story(now)?.0.view(now).words == Some(w.id()) {
            found = Some(who);
            break;
        }
    }
    let who = found.ok_or(no)?;
    let mut a = match here(dir, &who.id) {
        Some(mut a) => {
            a.refresh(t)?;
            a
        }
        None => fresh(dir, t, &who)?,
    };
    let coming = Coming::begin(dir, &a.name)?;
    let (k, sealed) = t.new_secret((&who.mark, &who.root, &who.id), (new, &coming.code))?;
    a.keep(&k, sealed.clone(), &coming.code);
    let deed = Deed::ByWords {
        master: k.id(),
        device: a.key.id(),
    };
    let me = a.key.again();
    let s = a.sign(deed, &[&w, &k, &me]);
    finish(t, a, s, Some(sealed), label).map(|a| coming.arrived(a))
}
