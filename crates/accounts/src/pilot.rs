//! The game's side: a pilot's accounts on this computer, and everything he
//! does with them. Each of these waits for a directory's answers and for
//! slow arithmetic, so they belong on a thread of their own.

use crate::book::{good_name, Deed, Hash, NAME_TAKEN};
use crate::desk::effort_for;
use crate::lock::{new_seed, stretch, weak, work, Seed};
use crate::login::{keep, Proving, Setting};
use crate::people::{Parcel, People, Sealed, Word};
use crate::results;
use crate::say::{
    email_words, prove_computer, proven_directory, ticket_words, Computer, Mark, Named, Say,
    Secret, Tell, PAGE,
};
use crate::squads::SquadDeed;
pub use crate::story::NEEDS_CODE;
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

mod seat;
pub use crate::desk::sessions::{COPIED, LOGGED_OUT};
#[doc(hidden)]
pub use seat::close_game;

/// What a saved login's file ends with.
const SAVED: &str = "login";

/// Longest wait for one answer.
const ANSWER: Duration = Duration::from_secs(15);
/// For a copy of all pilots, without anything new.
const QUIET: Duration = Duration::from_secs(15);
const LATE: &str = "The PFRS doesn't answer. Try again later.";
const ODD: &str = "The PFRS answered something this game can't read.";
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
    /// What its owner calls it.
    pub name: String,
    /// Whom this connection is logged in as.
    shown: Option<Id>,
}

/// What answers at a directory. (One at a time, and not for long.)
#[allow(clippy::large_enum_variant)]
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
                name,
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
                    name,
                    shown: None,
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

    /// The database's signature under this step, for a code it sent.
    fn vouched(&mut self, code: &str, step: &Step) -> Result<net::player::Proof, String> {
        let s = Say::Code {
            code: code.to_owned(),
            step: step.clone(),
        };
        match self.ask(&s)? {
            Tell::Vouched(p) => Ok(p),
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
    pub(crate) fn give(&mut self, id: Id, p: &Parcel) {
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
        password: &str,
    ) -> Result<(Key, Seed, Sealed), String> {
        let master = new_seed()?;
        let sealed = self.lock_up((mark, root, id), password, &master)?;
        Ok((Key::from_seed(&master), master, sealed))
    }

    /// This master key under this password.
    fn lock_up(
        &mut self,
        (mark, root, id): (&Id, &str, &Id),
        password: &str,
        master: &Seed,
    ) -> Result<Sealed, String> {
        let s = stretch(mark, root, password)?;
        let locked = s.lock_up(id, master)?;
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
        };
        Ok(Sealed::new(id, &Key::from_seed(master), secret))
    }

    /// The master key, with the password; locked too.
    fn log_in(&mut self, who: &Named, password: &str) -> Result<(Sealed, Seed), String> {
        let s = stretch(&who.mark, &who.root, password)?;
        let (p, request) = Proving::begin(&s.login).ok_or(ODD)?;
        let Tell::Login(answer) = self.ask(&Say::Login {
            id: who.id,
            request,
        })?
        else {
            return Err(ODD.into());
        };
        let last = p.end(&s.login, &answer).ok_or(WRONG)?;
        let Tell::In(sealed) = self.ask(&Say::LoginEnd(last))? else {
            return Err(ODD.into());
        };
        let master = s.open(&who.id, &sealed.secret.locked).ok_or(WRONG)?;
        Ok((sealed, master))
    }

    /// The connection itself, for a standing line.
    pub fn into_link(mut self) -> Box<dyn Link> {
        std::mem::replace(&mut self.link, Box::new(net::link::Nobody))
    }
}

const WRONG: &str = "Name and password don't fit.";

impl Drop for Talk {
    fn drop(&mut self) {
        self.link.close("");
    }
}

/// The player's own pilot, at a directory that may never have heard of him or
/// his group (the one he was made at was replaced; owner, 2026-12-28). A game
/// keeps nothing about anybody else. `dir`: the folder of online play.
pub fn bring(dir: &Path, a: &mut Account, t: &mut Talk) -> Result<(), String> {
    if t.tickets.is_some() {
        // (Nothing of his password is kept here.)
        return a.refresh(t).map(|_| ());
    }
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

/// What a pilot may do things with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub master: Id,
    pub devices: Vec<Id>,
    /// An email address is linked.
    pub recovery: bool,
    /// His last new password by email: which step, and when it was known here.
    /// (Not one of this computer's own.)
    pub reset: Option<(Hash, u64)>,
}

/// How he stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pilot {
    pub id: Id,
    pub name: String,
    pub state: State,
}

/// A pilot on this computer.
pub struct Account {
    /// Its two files, without their ending.
    file: PathBuf,
    /// The group of directories he was made in.
    pub book: Id,
    pub id: Id,
    pub name: String,
    /// His hand here ([`seat`]); at a directory with pilots of its own, this
    /// computer's key. (Anything, while he isn't logged in.)
    pub key: Key,
    /// What he is logged in with.
    seat: Option<std::sync::Arc<seat::Seat>>,
    by_password: bool,
    /// The last new password by email that was his own doing, here.
    reset_here: Option<Hash>,
    /// Locked master keys, by what they open.
    locked: Vec<(Id, Vec<u8>)>,
    /// What his passwords are proven with: a directory may lose it.
    sealed: Vec<Sealed>,
    story: Option<Story>,
    /// In our directory somebody else has his name.
    pub clash: bool,
    /// Our directory says this computer isn't on his list any more. (By our
    /// own clock it may be for a while: whoever was away counts later.)
    off: bool,
    /// His story is as the pilot database has it.
    sure: bool,
    /// Why no code went to the address he gave when he was made.
    pub unsent: Option<String>,
}

/// Files of an account no directory has confirmed begin so.
const NEW: &str = "new-";
/// Locked master keys kept: the one now, and some before.
const MOST_LOCKED: usize = 8;

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where a game keeps the pilots of this group.
pub fn folder(dir: &Path, book: &Id) -> PathBuf {
    dir.join("pilots").join(hex(&book[..8]))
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

/// The story in this file. Its signatures are looked at once for each thing it says: the game
/// opens the same file again and again, also while it draws.
fn known_story(file: &Path, b: &[u8], now: u64) -> Option<Story> {
    type Known = Vec<(PathBuf, Hash, Story)>;
    static KNOWN: Mutex<Known> = Mutex::new(Vec::new());
    let is = net::cert::sha256(b);
    let all = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = all().iter().find(|k| k.0 == file && k.1 == is) {
        return Some(k.2.clone());
    }
    let mut r = R(b);
    let s = Told::read(&mut r)?.story(now).ok()?.0;
    let mut all = all();
    all.retain(|k| k.0 != file);
    if all.len() >= 32 {
        all.remove(0);
    }
    all.push((file.to_owned(), is, s.clone()));
    Some(s)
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
            clash: false,
            off: false,
            sure: false,
            unsent: None,
            seat: None,
            by_password: false,
            reset_here: None,
        }
    }

    /// A directory has it: it takes its place.
    fn move_in(&mut self) -> Result<(), String> {
        let name = self.file.file_name().unwrap_or_default().to_string_lossy();
        let to = self.file.with_file_name(name.trim_start_matches(NEW));
        let all: &[&str] = match self.by_password {
            true => &["pilot"],
            false => &["key", "pilot"],
        };
        for e in all {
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
        let w = W::new(if self.by_password { 7 } else { 6 })
            .raw(&self.book)
            .raw(&self.id)
            .text(&self.name);
        let w = w.list(&self.locked, |w, (m, l)| w.raw(m).bytes(l));
        let w = w.list(&self.sealed, |w, s| s.write(w));
        let w = w.u8(u8::from(self.clash));
        let w = w.u8(u8::from(self.off));
        let w = match self.by_password {
            true => w.raw(&self.reset_here.unwrap_or_default()),
            false => w,
        };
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
        if let Some(o) =
            Account::open(&at).filter(|o| self.by_password || o.key.id() == self.key.id())
        {
            self.reset_here = self.reset_here.or(o.reset_here);
            match (&mut self.story, o.story) {
                // (What the database says isn't undone by what we had.)
                (Some(_), _) if self.sure => {}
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
        if self.by_password {
            // (With these somebody could guess at the password in peace.)
            (self.locked, self.sealed) = (Vec::new(), Vec::new());
        }
        veil::write(&at, Lock::default(), &self.bytes())
    }

    fn open(file: &Path) -> Option<Account> {
        let b = veil::read(file, Lock::default()).ok()?;
        let mut r = R(&b);
        // (Older ones were locked with a pilot code: the test network's.)
        let kind = r.u8()?;
        let seat = seat::of(&file.with_extension(""));
        let key = match (kind, &seat) {
            (6, _) => Key::read(&file.with_extension("key"))?,
            (7, Some(s)) => s.key(),
            (7, None) => Key::from_seed(&*new_seed().ok()?),
            _ => return None,
        };
        let mut a = Account {
            file: file.with_extension(""),
            book: r.take()?,
            id: r.take()?,
            name: r.text(64)?,
            key,
            locked: r.list(|r| Some((r.take()?, r.bytes(1024)?)))?,
            sealed: Vec::new(),
            story: None,
            clash: false,
            off: false,
            sure: false,
            unsent: None,
            seat: seat.filter(|_| kind == 7),
            by_password: kind == 7,
            reset_here: None,
        };
        let now = unix();
        a.sealed = r.list(Sealed::read)?;
        (a.clash, a.off) = (r.flag()?, r.flag()?);
        if a.by_password {
            a.reset_here = Some(r.take()?).filter(|h| *h != [0; 32]);
        }
        if !r.0.is_empty() {
            a.story = Some(known_story(file, r.0, now)?);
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
        seat::leave(&self.file);
        gone(std::fs::remove_dir_all(self.chats()))?;
        for e in [SAVED, "busy", "box", "key", "pilot"] {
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
        match &self.seat {
            // (The same wherever he logs in.)
            Some(s) => Ok((s.letters(), 1)),
            None if self.by_password => Err(LOGGED_OUT.into()),
            None => self.box_here(),
        }
    }

    /// Of this computer alone.
    fn box_here(&self) -> Result<(x25519_dalek::StaticSecret, u64), String> {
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
        let k = self.box_here()?.0;
        Ok(net::cert::sha256(
            &[&b"subspace-eternal: my chats\0"[..], k.as_bytes()].concat(),
        ))
    }

    /// The folder his chats are kept in on this computer.
    pub fn chats(&self) -> PathBuf {
        self.file.with_extension("chats")
    }

    /// How he stands.
    pub fn face(&self) -> Option<Face> {
        self.story.as_ref().map(|s| s.face().clone())
    }

    pub fn pilot(&self) -> Option<Pilot> {
        let f = self.face()?;
        Some(Pilot {
            id: f.id,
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
                reset: (self.story.as_ref().and_then(Story::reset))
                    .filter(|r| r.1 != self.key.id() && self.reset_here != Some(r.0))
                    .map(|r| (r.0, r.2)),
            },
        })
    }

    /// Whether taking this one off his list needs a code from his email.
    pub fn needs_code(&self, device: &Id) -> bool {
        let Some(f) = self.face() else { return false };
        let keep: Vec<Id> = f.devices.iter().copied().filter(|d| d != device).collect();
        let here = f.devices.iter().position(|d| *d == self.key.id());
        f.removes_older(&keep, here.unwrap_or(usize::MAX))
    }

    /// Whether his directory has this computer on his list.
    pub fn is_listed(&self) -> bool {
        !self.off && self.is_in()
    }

    /// Whether this computer may fly him, now.
    pub fn is_in(&self) -> bool {
        if self.by_password && self.seat.is_none() {
            return false;
        }
        let me = self.key.id();
        self.face().is_some_and(|f| f.devices.contains(&me))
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
        let was = (mine.face().last, mine.work, self.clash, self.off);
        let me = self.key.id();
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
                // (The pilot database knows best; what goes on from its end it is told.)
                let sure = t.tickets.is_some();
                self.sure |= sure;
                if sure && (round > 0 || !mine.steps().starts_with(&p.told.steps)) {
                    mine.replace(&p.told.steps, None, now);
                } else {
                    mine.take(&p.told.steps, None, now);
                }
                mine.show_work(p.told.work);
                let there = p.told.story(now).ok().map(|s| s.0.face().clone());
                self.off = there.is_some_and(|f| !f.devices.contains(&me));
                let has = |s: &Sealed| p.sealed.iter().any(|x| x.master == s.master);
                let master = mine.face().master;
                let ours = self.sealed.iter().find(|s| s.master == master);
                lacks = p.told.steps != mine.steps()
                    || p.told.work != mine.work
                    || ours.is_some_and(|s| !has(s));
                // (It heard ours, and stays with its own.)
                if round > 0 {
                    mine.follow(&p.told, now);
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
        let is = (mine.face().last, mine.work, self.clash, self.off);
        if is != was {
            self.save()?;
        }
        // (Another password, set elsewhere.)
        if self.by_password && self.seat.is_some() && t.tickets.is_some() && !self.is_in() {
            self.leave_seat();
        }
        Ok(is != was)
    }

    pub fn computers(&mut self, t: &mut Talk) -> Result<Vec<Computer>, String> {
        self.show(t)?;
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
        self.show(t)?;
        self.refresh(t)?;
        if t.tickets.is_some() && self.seat.is_none() {
            return Err(LOGGED_OUT.into());
        }
        self.ask_ticket(t, zone)
    }

    pub(crate) fn ask_ticket(
        &mut self,
        t: &mut Talk,
        zone: &Fingerprint,
    ) -> Result<Vec<u8>, String> {
        self.show(t)?;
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
            Deed::Reset { .. } | Deed::Register { .. } | Deed::Device(_)
        );
        let listed = self.face().is_some_and(|f| f.devices.contains(&me));
        let hand = (!weak && listed).then_some(&self.key);
        Step::new(&self.book, self.id, last, deed, keys, hand)
    }

    /// The master key with the password: from what this computer has, or, if
    /// the password was changed elsewhere, from the directory. (So nobody who
    /// guesses at it there can hold him up here.)
    fn master(&mut self, t: &mut Talk, password: &str) -> Result<Key, String> {
        if t.tickets.is_some() {
            self.show(t)?;
            return self.prove(t, password).map(|p| Key::from_seed(&p.0));
        }
        self.refresh(t)?;
        let now = self.face().ok_or(ODD)?.master;
        if self.locked.iter().any(|l| l.0 == now) {
            return self.master_here(password);
        }
        let who = Named {
            id: self.id,
            mark: self.book,
            root: self.story.as_ref().ok_or(ODD)?.root().to_owned(),
            name: self.name.clone(),
        };
        let (sealed, seed) = t.log_in(&who, password)?;
        let k = Key::from_seed(&seed);
        if now != k.id() {
            return Err(ODD.into());
        }
        self.keep(&k, sealed);
        self.save()?;
        Ok(k)
    }

    /// Without a directory.
    fn master_here(&self, password: &str) -> Result<Key, String> {
        let s = self.story.as_ref().ok_or(ODD)?;
        let m = s.face().master;
        if let Some((_, l)) = self.locked.iter().find(|l| l.0 == m) {
            let x = stretch(&self.book, s.root(), password)?;
            let k = x.open(&self.id, l).map(|s| Key::from_seed(&s));
            if let Some(k) = k.filter(|k| k.id() == m) {
                return Ok(k);
            }
        }
        Err("That password isn't right.".into())
    }

    fn master_now(&self) -> Option<Id> {
        self.face().map(|f| f.master)
    }

    #[cfg(test)]
    pub fn open_with(&self, s: &crate::lock::Stretched) -> Option<Seed> {
        self.locked.iter().find_map(|l| s.open(&self.id, &l.1))
    }

    fn keep(&mut self, master: &Key, sealed: Sealed) {
        let id = master.id();
        self.locked.retain(|l| l.0 != id);
        self.locked.push((id, sealed.secret.locked.clone()));
        self.sealed.retain(|s| s.master != id);
        self.sealed.push(sealed);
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
        self.save()
    }

    /// The same with a new password, already kept here: a lost answer mustn't
    /// lose it.
    fn act_anew(
        &mut self,
        t: &mut Talk,
        (master, sealed): (&Key, Sealed),
        deed: Deed,
        keys: &[&Key],
        code: Option<&str>,
    ) -> Result<(), String> {
        self.keep(master, sealed.clone());
        self.save()?;
        let mut s = self.sign(deed, keys);
        if let Some(code) = code {
            s.signed.sigs.push(t.vouched(code, &s)?);
        }
        self.act(t, vec![s], Some(sealed), "")
    }

    fn root(&self) -> String {
        let s = self.story.as_ref();
        s.map_or(self.name.clone(), |s| s.root().to_owned())
    }

    /// Another password. The computers stay.
    pub fn change(&mut self, t: &mut Talk, old: &str, new: &str) -> Result<(), String> {
        good_password(new, &self.name)?;
        if t.tickets.is_some() {
            return self.change_by_password(t, old, new);
        }
        let m = self.master(t, old)?;
        let keep = self.face().ok_or(ODD)?.devices;
        self.renew(t, &m, new, keep, None)
    }

    /// Off his list. The password stays. `code`: from his email, if that computer
    /// is longer on the list than this one ([`Account::needs_code`]).
    pub fn remove(
        &mut self,
        t: &mut Talk,
        password: &str,
        device: &Id,
        code: &str,
    ) -> Result<(), String> {
        let m = self.master(t, password)?;
        let needs = self.needs_code(device);
        if needs && code.trim().is_empty() {
            return Err(NEEDS_CODE.into());
        }
        let mut keep = self.face().ok_or(ODD)?.devices;
        keep.retain(|d| d != device);
        self.renew(t, &m, password, keep, needs.then_some(code))
    }

    fn renew(
        &mut self,
        t: &mut Talk,
        m: &Key,
        new: &str,
        keep: Vec<Id>,
        code: Option<&str>,
    ) -> Result<(), String> {
        let who = (&self.book.clone(), &self.root()[..], &self.id.clone());
        let (k, _, sealed) = t.new_secret(who, new)?;
        let master = k.id();
        let deed = Deed::Renew { master, keep };
        self.act_anew(t, (&k, sealed), deed, &[m, &k], code)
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
        self.show(t)?;
        let s = self.sign(Deed::Squad(d), gate.as_slice());
        self.act(t, vec![s], None, "")
    }

    /// Codes go to this address from now on, once [`Account::linked`] says that
    /// one came there. `old`: the one before, if he had one and this isn't the
    /// computer he has longest.
    pub fn link(
        &mut self,
        t: &mut Talk,
        password: &str,
        (email, old): (&str, &str),
    ) -> Result<(), String> {
        let m = self.master(t, password)?;
        self.link_with(t, &m, (email, old))
    }

    fn link_with(
        &mut self,
        t: &mut Talk,
        m: &Key,
        (email, old): (&str, &str),
    ) -> Result<(), String> {
        self.show(t)?;
        let c = t.link.connection().ok_or(ODD)?;
        let mark = mark_of(&self.id, email)?;
        let on = self.face().is_some_and(|f| !f.vouch.is_empty());
        let step = (!on).then(|| Box::new(self.sign(Deed::Vouch(vec![t.key]), &[m])));
        let s = Say::Email {
            device: self.key.id(),
            proof: prove_computer(&self.key, &c),
            sig: m.sign_words(&email_words(&c, &self.id, &mark)),
            mark,
            email: email.trim().to_owned(),
            old: old.trim().to_owned(),
            step,
        };
        match t.ask(&s)? {
            Tell::Sent => Ok(()),
            _ => Err(ODD.into()),
        }
    }

    /// The code came; and the other one, if one went to the old address.
    pub fn linked(&mut self, t: &mut Talk, (code, old): (&str, &str)) -> Result<(), String> {
        self.show(t)?;
        let c = t.link.connection().ok_or(ODD)?;
        t.done(&Say::Linked {
            device: self.key.id(),
            proof: prove_computer(&self.key, &c),
            code: code.to_owned(),
            old: old.to_owned(),
        })?;
        self.refresh(t).map(|_| ())
    }

    #[cfg(test)]
    pub fn story(&self) -> &Story {
        self.story.as_ref().unwrap()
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
    if t.tickets.is_some() {
        return seat::make(dir, t, who, first);
    }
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
            let mut a = enter(dir, t, (name, password), label).map_err(|_| e)?;
            let on = a.face().is_some_and(|f| !f.vouch.is_empty());
            if !on && !email.trim().is_empty() {
                a.unsent = a.link(t, password, (email, "")).err();
            }
            return Ok(a);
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
        // (A slip in it shows before anything is made.)
        to.map(|e| mark_of(&id, e)).transpose()?;
        let (m, _, sealed) = t.new_secret((&mark, name, &id), password)?;
        let deed = Deed::Register {
            name: name.to_owned(),
            master: m.id(),
        };
        let n = work(&effort_for(&mark, &id, name));
        let me = a.key.again();
        let begin = a.sign(deed, &[&m, &me]);
        let now = unix();
        let s = Story::new(mark, n, std::slice::from_ref(&begin), None, now)?.0;
        let steps = vec![begin];
        a.story = Some(s);
        a.keep(&m, sealed.clone());
        a.save()?;
        t.done(&Say::Register {
            mark,
            steps,
            sealed,
            work: n,
            label: label.to_owned(),
        })?;
        Ok(m)
    })();
    match made {
        Ok(m) => {
            a.move_in()?;
            // (He has his pilot, whatever becomes of that: he can link it later.)
            let sent = to.map(|e| a.link_with(t, &m, (e, "")));
            a.unsent = sent.and_then(Result::err);
            Ok(a)
        }
        Err(e) => {
            let _ = a.forget();
            Err(e)
        }
    }
}

/// The account of this pilot that is here already and works.
fn here(dir: &Path, id: &Id) -> Option<Account> {
    let mut all = Account::all(dir).into_iter();
    all.find(|a| a.id == *id && a.is_listed())
}

const HERE: &str = "This pilot is on this computer already.";

/// His pilot on one more computer: this one.
pub fn enter(
    dir: &Path,
    t: &mut Talk,
    (name, password): (&str, &str),
    label: &str,
) -> Result<Account, String> {
    if t.tickets.is_some() {
        return seat::enter(dir, t, (name, password));
    }
    let all = t.who(name)?;
    let mut found = Err(WRONG.to_owned());
    // (Two may have one name, where groups of directories met.)
    for who in &all {
        match t.log_in(who, password) {
            Ok(l) => {
                found = Ok((who, l));
                break;
            }
            Err(e) => found = Err(e),
        }
    }
    let (who, (sealed, seed)) = found?;
    let m = Key::from_seed(&seed);
    if here(dir, &who.id).is_some() {
        return Err(HERE.into());
    }
    let mut a = fresh(dir, t, who)?;
    if a.master_now() != Some(m.id()) {
        let _ = a.forget();
        return Err(ODD.into());
    }
    a.keep(&m, sealed.clone());
    let me = a.key.again();
    let s = a.sign(Deed::Device(me.id()), &[&m, &me]);
    finish(t, a, s, Some(sealed), label)
}

/// An account of this pilot with a key of its own for this computer.
fn fresh(dir: &Path, t: &mut Talk, who: &Named) -> Result<Account, String> {
    let p = t.story(&who.id)?.ok_or(ODD)?;
    let (s, _) = p.told.story(unix())?;
    let key = device(dir, &s.mark, Some(&who.id), None)?;
    let mut a = Account::new(dir, s.mark, who.id, &s.face().name, key);
    a.story = Some(s);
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

/// Ask for a code by email. The answer is the same whether name and address fit
/// or not.
pub fn mail(t: &mut Talk, name: &str, email: &str) -> Result<(), String> {
    if !t.mail {
        return Err("This PFRS sends no emails.".into());
    }
    if let Some(who) = t.who(name)?.into_iter().next() {
        let email = email.trim().to_owned();
        t.ask(&Say::Mail { id: who.id, email })?;
    }
    Ok(())
}

/// With the code: a new password, and this computer, at once. `others`: his other
/// computers stay on his list.
pub fn recover(
    dir: &Path,
    t: &mut Talk,
    (name, code, new): (&str, &str, &str),
    others: bool,
    label: &str,
) -> Result<Account, String> {
    if t.tickets.is_some() {
        return seat::recover(dir, t, (name, code, new));
    }
    good_password(new, name)?;
    let no = "That code isn't right, or it is too old.";
    let who = t.who(name)?.into_iter().next().ok_or(no)?;
    let mut a = match here(dir, &who.id) {
        Some(mut a) => {
            a.refresh(t)?;
            a
        }
        None => fresh(dir, t, &who)?,
    };
    let done = (|| {
        let f = a.face().ok_or(ODD)?;
        if f.vouch.is_empty() {
            return Err(no.to_owned());
        }
        let (k, _, sealed) = t.new_secret((&who.mark, &who.root, &who.id), new)?;
        a.keep(&k, sealed.clone());
        let me = a.key.again();
        let mut keep = f.devices;
        keep.retain(|d| others && *d != me.id());
        let deed = Deed::Reset {
            master: k.id(),
            device: me.id(),
            keep,
        };
        let mut s = a.sign(deed, &[&me, &k]);
        s.signed.sigs.push(t.vouched(code, &s)?);
        Ok((s, sealed))
    })();
    match done {
        Ok((s, sealed)) => finish(t, a, s, Some(sealed), label),
        Err(e) => {
            if a.is_new() {
                let _ = a.forget();
            }
            Err(e)
        }
    }
}
