//! Who keeps the book: this computer, or another one whose backup it is.
//! A backup copies everything, goes on when the keeper is gone, and a keeper
//! that finds another in its place becomes its backup.

use super::{hex, Desk, Private, Visitor, JUNK};
use crate::board::{zone_of_line, Board};
use crate::book::{Against, Book, Deed, Entry, Keepers, Signed, Spare, MOST_SPARES};
use crate::login::Lodge;
use crate::say::{prove_spare, proven_book, proven_spare, Say, Tell, PAGE};
use crate::shelf::Shelf;
use crate::talk::{Down, Up};
use net::cert::sha256;
use net::link::{Link, LinkEvent};
use net::msg::{R, W};
use net::player::{random, Id, Key};
use net::veil::{self, Lock};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::Path;

/// Seconds. How often a keeper looks whether another goes on.
const WATCH: u64 = 60;
/// While it hands the book over, how often, and until it gives that up.
const WATCH_HANDING: u64 = 5;
const HANDING: u64 = 180;
/// At the start, before it answers anybody.
const CHECKING: u64 = 10;
/// For one answer.
const PATIENCE: u64 = 20;
/// A backup looks for news.
const NEWS: u64 = 5;
/// A backup tries the next address.
const AGAIN: u64 = 5;
/// The keeper is silent: with most of its zones here, or with anybody at all.
const SILENT: u64 = 180;
const SILENT_LONG: u64 = 600;
/// The second backup waits so much longer than the first.
const RANK: u64 = 300;
/// Who came lately.
const LATELY: u64 = 180;
/// Offers kept, and names of files told at once.
const OFFERS: usize = 20;
const NAMES: usize = 200;
const ZONES: usize = 200;
const PIECE: usize = PAGE / 2;
/// An address that changes by itself is written at most so often.
const MOVES: u64 = 6 * 3600;

/// How another database is reached.
pub type Connect = Box<dyn Fn(&str) -> Result<Box<dyn Link>, String> + Send>;

/// For the owner's eyes: the same on both computers.
pub fn code_of(key: &Id) -> String {
    let h = hex(&sha256(&[b"backup", &key[..]].concat())[..4]).to_uppercase();
    format!("{}-{}", &h[..4], &h[4..])
}

/// How this database is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Looks whether another goes on.
    #[default]
    Checking,
    Keeper,
    /// It hands the book to a backup.
    Handing,
    /// A backup. `whole`: it has everything. `accepted`: its keeper knows it.
    Spare {
        accepted: bool,
        whole: bool,
        /// Seconds since the keeper was heard.
        silent: u64,
    },
}

/// Somebody who wants to be a backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub key: Id,
    pub name: String,
    pub address: String,
    pub code: String,
    you: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub key: Id,
    pub address: String,
    pub code: String,
    /// Seconds since it asked for news last.
    pub ago: Option<u64>,
}

/// Which files changed, in which order.
pub(super) struct Changes {
    run: u64,
    pub(super) last: u64,
    at: HashMap<String, u64>,
    order: BTreeMap<u64, String>,
}

impl Changes {
    fn open(dir: &Path) -> Changes {
        let mut c = Changes {
            // (A new one each time the program starts.)
            run: R(&random().unwrap_or([1; 32])).u64().unwrap_or(1).max(1),
            last: 0,
            at: HashMap::new(),
            order: BTreeMap::new(),
        };
        c.note("passwords.key".into());
        for d in ["pilots", "talk"] {
            for f in std::fs::read_dir(dir.join(d)).into_iter().flatten() {
                let f = f.ok().and_then(|f| f.file_name().into_string().ok());
                let n = format!("{d}/{}", f.unwrap_or_default());
                if is_file(&n) {
                    c.note(n);
                }
            }
        }
        c
    }

    pub(super) fn note(&mut self, name: String) {
        self.last += 1;
        if let Some(old) = self.at.insert(name.clone(), self.last) {
            self.order.remove(&old);
        }
        self.order.insert(self.last, name);
    }

    /// After `since`: names, up to where, and whether there are more.
    fn after(&self, since: u64) -> (Vec<String>, u64, bool) {
        let rest = || self.order.range(since.saturating_add(1)..);
        let some: Vec<_> = rest().take(NAMES).collect();
        let to = some.last().map_or(since, |s| *s.0);
        let more = rest().nth(NAMES).is_some();
        (some.into_iter().map(|s| s.1.clone()).collect(), to, more)
    }
}

/// Only these go from one to the other: no word of anybody leads elsewhere.
fn is_file(n: &str) -> bool {
    let id = |h: &str| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    matches!(n, "passwords.key" | "talk/zones.bin")
        || n.strip_prefix("pilots/").is_some_and(id)
        || n.strip_prefix("talk/").is_some_and(id)
}

/// Which book is in this folder, if it isn't that of its own key.
pub fn which(dir: &Path) -> Result<Option<Id>, String> {
    match veil::read(&dir.join("which.bin"), Lock::default()) {
        Ok(b) => b.try_into().map(Some).map_err(|_| "which.bin".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("which.bin".into()),
    }
}

fn is_empty(dir: &Path) -> bool {
    !dir.join("book.bin").exists() && !dir.join("which.bin").exists()
}

/// This folder is to be a backup of that book.
pub fn prepare_spare(dir: &Path, book: &Id) -> Result<(), String> {
    if !is_empty(dir) {
        return match which(dir) {
            Ok(Some(b)) if b == *book => Ok(()),
            _ => Err("This directory has a pilot database of its own already.".into()),
        };
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    veil::write(&dir.join("which.bin"), Lock::default(), book)
}

/// Everybody is gone: somebody goes on with these entries, in an empty
/// folder. Passwords must be set again; computers stay signed in.
pub fn revive(dir: &Path, book: &Id, all: &[Entry], address: &str, now: u64) -> Result<(), String> {
    if !is_empty(dir) {
        return Err("This directory has a pilot database of its own already.".into());
    }
    let mut b = Book::new(*book);
    for e in all {
        b.add(e)?;
    }
    if all.is_empty() {
        return Err("That copy is empty.".into());
    }
    let key = Key::at(&dir.join("book.key"))?;
    let deed = Deed::Take {
        address: address.into(),
        revived: true,
    };
    let e = b.write_keepers(&key, deed, now)?;
    let all = [all, &[e]].concat();
    veil::write(
        &dir.join("passwords.key"),
        Lock::default(),
        &Lodge::default().bytes(),
    )?;
    veil::write(&dir.join("which.bin"), Lock::default(), book)?;
    Shelf::rewrite(&dir.join("book.bin"), &all)
}

/// A question to another database: who keeps the book?
struct Look {
    link: Box<dyn Link>,
    until: u64,
}

enum Step {
    Which,
    Offer,
    Entries,
    Again,
    Changed,
    File(String, Vec<u8>),
    Rest(u64),
}

struct Peer {
    link: Box<dyn Link>,
    address: String,
    step: Step,
    since: u64,
}

/// A backup's work.
#[derive(Default)]
pub(super) struct Mirror {
    peer: Option<Peer>,
    next: usize,
    again: u64,
    /// The keeper was heard last.
    heard: u64,
    /// Addresses tried in vain since then.
    tried: usize,
    accepted: bool,
    /// What the keeper told us of its files, and how far we have them.
    run: u64,
    pub(super) have: u64,
    told: u64,
    names: VecDeque<String>,
    more: bool,
    /// The keeper stands still for us: once more round, then we go on.
    yours: bool,
    ready: bool,
    /// Zones the keeper had; those that came to us; anybody.
    zones: Vec<Id>,
    came: HashMap<Id, u64>,
    visited: u64,
}

pub(super) enum Role {
    Checking(Option<u64>),
    Keeper,
    Spare(Box<Mirror>),
}

pub(super) struct Keep {
    pub(super) role: Role,
    pub(super) changes: Changes,
    /// Everything was copied once.
    whole: bool,
    pub(super) early: Vec<(Box<dyn Link>, SocketAddr, Vec<u8>)>,
    looks: Vec<Look>,
    looked: u64,
    offers: Vec<Offer>,
    asked: HashMap<Id, u64>,
    handing: Option<(Id, u64)>,
    moved: u64,
    /// Written here while another went on: he is to have it.
    orphans: VecDeque<(Signed, Vec<u8>)>,
    said: Option<String>,
    connect: Option<Connect>,
    /// Where others reach this computer, if its owner says so; the port; the
    /// directory's name; and where a backup finds its keeper at first.
    pub address: String,
    pub port: u16,
    pub name: String,
    pub first: String,
}

impl Keep {
    pub(super) fn open(dir: &Path, book: &Book, key: &Key) -> Keep {
        let role = if book.keepers.keeper() != key.id() {
            Role::Spare(Box::default())
        } else if book.keepers.addresses().len() > usize::from(!book.keepers.address.is_empty()) {
            Role::Checking(None)
        } else {
            Role::Keeper
        };
        let b = veil::read(&dir.join("orphans.bin"), Lock::default()).unwrap_or_default();
        let mut r = R(&b);
        let mut orphans = VecDeque::new();
        while !r.0.is_empty() {
            let (Some(s), Some(p)) = (Signed::read(&mut r), r.bytes(usize::MAX)) else {
                break;
            };
            orphans.push_back((s, p));
        }
        Keep {
            role,
            changes: Changes::open(dir),
            whole: dir.join("complete").exists(),
            early: Vec::new(),
            looks: Vec::new(),
            looked: 0,
            offers: Vec::new(),
            asked: HashMap::new(),
            handing: None,
            moved: 0,
            orphans,
            said: None,
            connect: None,
            address: String::new(),
            port: 0,
            name: String::new(),
            first: String::new(),
        }
    }

    /// Somebody looks for the database here.
    pub(super) fn visited(&mut self, now: u64) {
        if let Role::Spare(m) = &mut self.role {
            m.visited = now;
        }
    }
}

impl Desk {
    /// How it reaches others. Without it, it neither is nor has a backup.
    pub fn connect_by(&mut self, c: Connect) {
        self.keep.connect = Some(c);
    }

    /// Where others reach this computer (empty: they see it themselves).
    pub fn is_at(&mut self, address: &str, port: u16, name: &str) {
        if self.keep.address != address {
            self.keep.moved = 0;
        }
        address.clone_into(&mut self.keep.address);
        name.clone_into(&mut self.keep.name);
        self.keep.port = port;
    }

    /// Where a backup finds the keeper before it knows more.
    pub fn look_at(&mut self, address: &str) {
        address.clone_into(&mut self.keep.first);
    }

    pub(super) fn is_checking(&self) -> bool {
        matches!(self.keep.role, Role::Checking(_))
    }

    pub(super) fn is_spare(&self) -> bool {
        matches!(self.keep.role, Role::Spare(_))
    }

    pub(super) fn may_write(&self) -> bool {
        matches!(self.keep.role, Role::Keeper) && self.keep.handing.is_none()
    }

    pub(super) fn state(&self) -> State {
        match &self.keep.role {
            Role::Checking(_) => State::Checking,
            Role::Keeper if self.keep.handing.is_some() => State::Handing,
            Role::Keeper => State::Keeper,
            Role::Spare(m) => State::Spare {
                accepted: m.accepted,
                whole: self.keep.whole,
                silent: crate::pilot::unix().saturating_sub(m.heard),
            },
        }
    }

    pub(super) fn offers(&self) -> Vec<Offer> {
        self.keep.offers.clone()
    }

    pub(super) fn backups(&self) -> Vec<Backup> {
        let now = crate::pilot::unix();
        (self.book.keepers.spares.iter())
            .map(|s| Backup {
                key: s.key,
                address: s.address.clone(),
                code: code_of(&s.key),
                ago: self.keep.asked.get(&s.key).map(|t| now.saturating_sub(*t)),
            })
            .collect()
    }

    /// Once is enough of the same.
    fn say_once(&mut self, line: String) {
        if self.keep.said.as_ref() != Some(&line) {
            self.log.push(line.clone());
            self.keep.said = Some(line);
        }
    }

    /// An entry about keepers, into the book and on the disk.
    fn write_deed(&mut self, deed: Deed, now: u64) -> Result<(), String> {
        if let Some(why) = &self.broken {
            return Err(why.clone());
        }
        let e = self.book.write_keepers(&self.key, deed, now)?;
        self.shelve(&[e])
    }

    /// These are in the book; now the rest.
    fn shelve(&mut self, all: &[Entry]) -> Result<(), String> {
        if let Err(why) = self.shelf.add(all) {
            self.log.push(format!("ERROR {why}"));
            self.shown.trouble = Some(why.clone());
            self.broken = Some(why.clone());
            return Err(why);
        }
        for e in all {
            if !e.signed.deed.is_of_keepers() {
                self.own.entry(e.signed.pilot).or_default().push(e.number);
            }
            self.all.push(e.clone());
        }
        Ok(())
    }

    fn set_spares(&mut self, address: String, spares: Vec<Spare>, now: u64) -> Result<(), String> {
        if !self.may_write() {
            return Err("Only the main database can do that.".into());
        }
        self.write_deed(Deed::Keep { address, spares }, now)?;
        self.board.tell_games(&Down::Keepers);
        Ok(())
    }

    /// The owner takes somebody as a backup.
    pub fn accept(&mut self, key: &Id, now: u64) -> Result<(), String> {
        let i = self.keep.offers.iter().position(|o| o.key == *key);
        let o = i.map(|i| self.keep.offers[i].clone());
        let o = o.ok_or("That computer doesn't ask any more.")?;
        let mut spares = self.book.keepers.spares.clone();
        spares.retain(|s| s.key != *key);
        if spares.len() >= MOST_SPARES {
            return Err(format!("{MOST_SPARES} backups at most."));
        }
        spares.push(Spare {
            key: *key,
            address: o.address.clone(),
        });
        let address = match (&self.keep.address, &self.book.keepers.address) {
            (a, _) if !a.is_empty() => a.clone(),
            (_, a) if !a.is_empty() => a.clone(),
            _ => o.you.clone(),
        };
        self.set_spares(address, spares, now)?;
        self.keep.offers.retain(|o| o.key != *key);
        self.log
            .push(format!("backup {} was accepted", code_of(key)));
        Ok(())
    }

    pub fn refuse(&mut self, key: &Id) {
        self.keep.offers.retain(|o| o.key != *key);
    }

    /// It isn't a backup any more. (What it has it has.)
    pub fn remove(&mut self, key: &Id, now: u64) -> Result<(), String> {
        let mut spares = self.book.keepers.spares.clone();
        spares.retain(|s| s.key != *key);
        self.set_spares(self.book.keepers.address.clone(), spares, now)?;
        self.log
            .push(format!("backup {} was removed", code_of(key)));
        Ok(())
    }

    /// That backup is to be the main one from now on.
    pub fn hand_over(&mut self, key: &Id, now: u64) -> Result<(), String> {
        if !self.may_write() {
            return Err("Only the main database can do that.".into());
        }
        let lately = |t: &u64| now < *t + LATELY;
        if !self.book.keepers.is_spare(key) || !self.keep.asked.get(key).is_some_and(lately) {
            return Err("That backup isn't there just now.".into());
        }
        self.hang_up_all("The pilot database moves to another computer.");
        self.keep.handing = Some((*key, now + HANDING));
        self.log
            .push(format!("the pilots are handed to backup {}", code_of(key)));
        Ok(())
    }

    /// Everybody on a standing line; what they changed is on the disk.
    fn hang_up_all(&mut self, why: &str) {
        for v in std::mem::take(&mut self.visitors) {
            if v.line {
                let mut v = v;
                v.link.close(why);
                self.board.gone(v.number, crate::pilot::unix());
            } else {
                self.visitors.push(v);
            }
        }
        self.board.save_all();
        for f in self.board.written.drain(..) {
            self.keep.changes.note(f);
        }
    }

    pub(super) fn see_to_keeping(&mut self, now: u64) {
        match &mut self.keep.role {
            Role::Checking(until) => {
                if until.is_none() {
                    *until = Some(now + CHECKING);
                    self.look_around(now);
                }
                self.hear_looks(now);
                let Role::Checking(Some(until)) = &self.keep.role else {
                    return;
                };
                if self.keep.looks.is_empty() || now >= *until {
                    self.keep.role = Role::Keeper;
                    self.keep.looked = now;
                    self.let_in(now);
                }
            }
            Role::Keeper => {
                if self.keep.handing.is_some_and(|h| now >= h.1) {
                    self.keep.handing = None;
                    self.log
                        .push("ERROR the backup didn't take the pilots; they stay here".into());
                }
                let often = if self.keep.handing.is_some() {
                    WATCH_HANDING
                } else {
                    WATCH
                };
                if self.keep.looks.is_empty() && now >= self.keep.looked + often {
                    self.look_around(now);
                }
                self.hear_looks(now);
                let k = &self.keep;
                if self.may_write()
                    && !k.address.is_empty()
                    && k.address != self.book.keepers.address
                    && now >= k.moved + WATCH
                {
                    let (a, s) = (k.address.clone(), self.book.keepers.spares.clone());
                    self.keep.moved = now;
                    if let Err(e) = self.set_spares(a, s, now) {
                        self.say_once(format!("ERROR {e}"));
                    }
                }
            }
            Role::Spare(_) => {
                self.let_in(now);
                self.mirror(now);
            }
        }
    }

    fn let_in(&mut self, now: u64) {
        for (l, from, m) in std::mem::take(&mut self.keep.early) {
            self.meet(l, from, &m, now);
        }
    }

    /// Does any backup go on with the book?
    fn look_around(&mut self, now: u64) {
        self.keep.looked = now;
        let Some(connect) = &self.keep.connect else {
            return;
        };
        for s in &self.book.keepers.spares {
            if s.address.is_empty() || s.address == self.book.keepers.address {
                continue;
            }
            if let Ok(mut link) = connect(&s.address) {
                link.send(true, Say::Which.encode());
                let until = now + CHECKING;
                self.keep.looks.push(Look { link, until });
            }
        }
    }

    fn hear_looks(&mut self, now: u64) {
        for mut l in std::mem::take(&mut self.keep.looks) {
            match l.link.poll() {
                None if now < l.until => self.keep.looks.push(l),
                Some(LinkEvent::Message(m)) => {
                    let c = l.link.connection().unwrap_or_default();
                    l.link.close("");
                    let Some((k, _)) = whose(&m, &c, &self.book.id) else {
                        continue;
                    };
                    match self.book.keepers.against(&k) {
                        Against::Newer(cut) if k.keeper() != self.key.id() => {
                            if let Err(e) = self.give_way(cut, now) {
                                self.say_once(format!("ERROR {e}"));
                            }
                            self.keep.looks.clear();
                            return;
                        }
                        Against::No | Against::Revived(_) => self.say_once(
                            "ERROR another computer goes on with these pilots, and what it says \
                             contradicts what we know"
                                .into(),
                        ),
                        _ => {}
                    }
                }
                _ => l.link.close(""),
            }
        }
    }

    /// Another keeps the book now: we are its backup. What we wrote after it
    /// took over it gets from us.
    fn give_way(&mut self, cut: u32, now: u64) -> Result<(), String> {
        self.log
            .push("another computer keeps the pilots now; this one is its backup".into());
        self.hang_up_all("The pilot database moved to another computer.");
        self.cut(cut)?;
        self.keep.handing = None;
        self.keep.offers.clear();
        self.keep.role = Role::Spare(Box::new(Mirror {
            heard: now,
            ..Default::default()
        }));
        Ok(())
    }

    /// Only the entries before this one stay; the others are kept to be
    /// handed on.
    fn cut(&mut self, cut: u32) -> Result<(), String> {
        let cut = cut as usize;
        if cut >= self.all.len() {
            return Ok(());
        }
        // (Of a backup's copy nothing is its own: the old keeper hands it on.)
        if !self.is_spare() {
            let late: Vec<Signed> = (self.all[cut..].iter())
                .filter(|e| !e.signed.deed.is_of_keepers())
                .map(|e| e.signed.clone())
                .collect();
            for s in late {
                let p = self.private(&s.pilot)?.bytes();
                self.keep.orphans.push_back((s, p));
            }
            self.save_orphans()?;
        }
        let at = self.dir.join("book.bin");
        // (As it was, for whoever wants to look.)
        let _ = std::fs::copy(&at, at.with_extension("before"));
        Shelf::rewrite(&at, &self.all[..cut])?;
        let (shelf, book, all, _) = Shelf::open(&at, self.book.id, Some(&self.key))?;
        (self.shelf, self.book, self.all) = (shelf, book, all);
        self.own.clear();
        for e in &self.all {
            if !e.signed.deed.is_of_keepers() {
                self.own.entry(e.signed.pilot).or_default().push(e.number);
            }
        }
        Ok(())
    }

    fn save_orphans(&self) -> Result<(), String> {
        let at = self.dir.join("orphans.bin");
        if self.keep.orphans.is_empty() {
            let _ = std::fs::remove_file(at);
            return Ok(());
        }
        let all = self.keep.orphans.iter();
        let w = all.fold(W(Vec::new()), |w, (s, p)| s.write(w).bytes(p));
        veil::write(&at, Lock::default(), &w.0)
    }
}

/// Who keeps the book by this answer, and whether the one who gives it only
/// waits. (Proven.)
fn whose(m: &[u8], connection: &[u8; 32], book: &Id) -> Option<(Keepers, bool)> {
    let Tell::Book {
        id,
        key,
        proof,
        spare,
        keepers,
        ..
    } = Tell::decode(m)?
    else {
        return None;
    };
    let k = Keepers::read(&id, &keepers)?;
    let good = id == *book && proven_book(&key, connection, &proof);
    (good && (spare || k.keeper() == key)).then_some((k, spare))
}

/// The keeper's side: what a backup asks.
impl Desk {
    pub(super) fn answer_spare(
        &mut self,
        v: &mut Visitor,
        s: Say,
        now: u64,
    ) -> Result<Tell, String> {
        let c = v.link.connection().unwrap_or_default();
        match s {
            Say::Offer {
                key,
                proof,
                address,
                port,
                you,
                name,
            } => {
                if !proven_spare(&key, &c, &proof) || key == self.key.id() {
                    return Err(JUNK.into());
                }
                let ip = v.at.ip().to_canonical();
                let given = !address.is_empty();
                if !given && (self.relay || ip.is_loopback()) {
                    return Err(
                        "The main directory can't see where you are: type the address \
                                others reach this computer at."
                            .into(),
                    );
                }
                let address = if given {
                    net::quic::Target::read(&address, port)?.text()
                } else {
                    SocketAddr::from((ip, port)).to_string()
                };
                let spares = &self.book.keepers.spares;
                if let Some(i) = spares.iter().position(|s| s.key == key) {
                    self.keep.asked.insert(key, now);
                    if spares[i].address != address && (given || now >= self.keep.moved + MOVES) {
                        self.keep.moved = now;
                        let mut new = spares.clone();
                        new[i].address = address;
                        self.set_spares(self.book.keepers.address.clone(), new, now)?;
                    }
                    return Ok(Tell::Sent);
                }
                let o = Offer {
                    key,
                    name,
                    address,
                    code: code_of(&key),
                    you,
                };
                match self.keep.offers.iter().position(|o| o.key == key) {
                    Some(i) => self.keep.offers[i] = o,
                    None if self.keep.offers.len() >= OFFERS => {
                        return Err("Too many computers ask to be a backup there.".into())
                    }
                    None => {
                        if self.home_over("offer", v.from, super::DAY, 20, now) {
                            return Err(super::SLOWLY.into());
                        }
                        self.log
                            .push(format!("computer {} asks to be a backup", o.code));
                        self.keep.offers.push(o);
                    }
                }
                Ok(Tell::Sent)
            }
            Say::Changed {
                key,
                proof,
                run,
                since,
            } => {
                if self.is_spare()
                    || !self.book.keepers.is_spare(&key)
                    || !proven_spare(&key, &c, &proof)
                {
                    return Err("The main directory hasn't accepted this backup.".into());
                }
                self.keep.asked.insert(key, now);
                v.spare = true;
                let ch = &self.keep.changes;
                let since = if run == ch.run { since } else { 0 };
                let (names, since, more) = ch.after(since);
                let mut zones = self.board.zones();
                zones.truncate(ZONES);
                Ok(Tell::Changed {
                    run: ch.run,
                    since,
                    names,
                    more,
                    yours: self.keep.handing.is_some_and(|h| h.0 == key),
                    zones,
                })
            }
            Say::File { name, from } => {
                if !v.spare || !is_file(&name) {
                    return Err(JUNK.into());
                }
                // (What isn't there any more is empty.)
                let b = match veil::read(&self.dir.join(&name), Lock::default()) {
                    Ok(b) => b,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                    Err(_) => return Err(format!("The file {name} can't be read there.")),
                };
                let rest = b.get(from as usize..).unwrap_or_default();
                let data = rest[..rest.len().min(PIECE)].to_vec();
                Ok(Tell::File {
                    last: data.len() == rest.len(),
                    data,
                })
            }
            Say::Again {
                key,
                proof,
                signed,
                private,
            } => {
                if !self.book.keepers.is_spare(&key) || !proven_spare(&key, &c, &proof) {
                    return Err(JUNK.into());
                }
                self.again(signed, &private, now).map(Tell::Done)
            }
            _ => Err(JUNK.into()),
        }
    }

    /// Something a former keeper wrote while we did, into our book.
    fn again(&mut self, s: Signed, private: &[u8], now: u64) -> Result<Entry, String> {
        let id = s.pilot;
        if s.deed.is_of_keepers() {
            return Err(JUNK.into());
        }
        // (Asked twice: the answer got lost.)
        let n = self.own.get(&id).into_iter().flatten();
        if let Some(e) = n.map(|n| &self.all[*n as usize]).find(|e| e.signed == s) {
            return Ok(e.clone());
        }
        self.book.check(&s, now)?;
        let theirs = Private::read(private).ok_or(JUNK)?;
        let p = self.private(&id)?;
        for x in theirs.secrets {
            if !p.secrets.iter().any(|y| y.0 == x.0) {
                p.secrets.push(x);
            }
        }
        for x in theirs.computers {
            if !p.computers.iter().any(|y| y.key == x.key) {
                p.computers.push(x);
            }
        }
        if matches!(&s.deed, Deed::Recovery(true) | Deed::Register { .. }) {
            p.mark = theirs.mark;
        }
        self.write_marked(s, None, None, "", now)
    }

    /// A line to a backup: only zones are heard, and only that they came.
    pub(super) fn waits_with_us(
        &mut self,
        v: &mut Visitor,
        up: &[u8],
        connection: &[u8; 32],
        now: u64,
    ) -> bool {
        self.keep.visited(now);
        let zone = Up::decode(up).and_then(|u| zone_of_line(&u, connection));
        if let (Some(z), Role::Spare(m)) = (zone, &mut self.keep.role) {
            if m.came.len() < 5000 || m.came.contains_key(&z) {
                m.came.insert(z, now);
            }
            return true;
        }
        v.link.close(crate::pilot::WAITS);
        false
    }
}

/// The backup's side.
impl Desk {
    fn mirror(&mut self, now: u64) {
        let role = std::mem::replace(&mut self.keep.role, Role::Keeper);
        let Role::Spare(mut m) = role else {
            self.keep.role = role;
            return;
        };
        if m.heard == 0 {
            m.heard = now;
        }
        self.keep.role = Role::Spare(Box::default());
        let r = self.mirror_with(&mut m, now);
        self.keep.role = Role::Spare(m);
        match r {
            Ok(false) => {}
            Ok(true) => {
                if let Err(e) = self.take_over(now) {
                    self.say_once(format!("ERROR {e}"));
                }
            }
            Err(why) => {
                if !why.is_empty() {
                    self.say_once(why);
                }
                if let Role::Spare(m) = &mut self.keep.role {
                    if let Some(mut p) = m.peer.take() {
                        p.link.close("");
                    }
                    m.names.clear();
                    (m.again, m.yours, m.ready) = (now + AGAIN, false, false);
                }
            }
        }
    }

    /// `Ok(true)`: we go on with the book from here.
    fn mirror_with(&mut self, m: &mut Mirror, now: u64) -> Result<bool, String> {
        if self.broken.is_some() {
            return Ok(false);
        }
        if m.peer.is_none() {
            if self.is_our_turn(m, now) {
                return Ok(true);
            }
            if now < m.again {
                return Ok(false);
            }
            let mut all = self.book.keepers.addresses();
            all.push(self.keep.first.clone());
            all.retain(|a| !a.is_empty() && *a != self.keep.address);
            let own = |s: &&Spare| s.key == self.key.id();
            if let Some(s) = self.book.keepers.spares.iter().find(own) {
                all.retain(|a| *a != s.address);
            }
            all.dedup();
            let (Some(connect), false) = (&self.keep.connect, all.is_empty()) else {
                m.tried += 1;
                m.again = now + AGAIN;
                return Ok(false);
            };
            let address = all[m.next % all.len()].clone();
            m.next = (m.next + 1) % all.len();
            let mut link = connect(&address).map_err(|_| {
                m.tried += 1;
                String::new()
            })?;
            link.send(true, Say::Which.encode());
            m.peer = Some(Peer {
                link,
                address,
                step: Step::Which,
                since: now,
            });
        }
        for _ in 0..50 {
            let Some(p) = &mut m.peer else {
                return Ok(false);
            };
            match p.link.poll() {
                Some(LinkEvent::Message(b)) => {
                    let t = Tell::decode(&b).ok_or("the main directory has another version")?;
                    p.since = now;
                    if self.told(m, t, &b, now)? {
                        return Ok(true);
                    }
                }
                Some(LinkEvent::Closed(_)) => {
                    m.tried += 1;
                    return Err(String::new());
                }
                None => {
                    if let Step::Rest(until) = p.step {
                        if now >= until {
                            self.ask_entries(m);
                            continue;
                        }
                    } else if now >= p.since + PATIENCE {
                        m.tried += 1;
                        return Err(String::new());
                    }
                    return Ok(false);
                }
            }
        }
        Ok(false)
    }

    /// The keeper is gone, and enough others say so.
    fn is_our_turn(&self, m: &Mirror, now: u64) -> bool {
        let k = &self.book.keepers;
        let me = self.key.id();
        let Some(rank) = k.spares.iter().position(|s| s.key == me) else {
            return false;
        };
        if !self.keep.whole || m.tried < k.addresses().len().max(1) {
            return false;
        }
        let silent = now
            .saturating_sub(m.heard)
            .saturating_sub(rank as u64 * RANK);
        let lately = |t: &u64| now < *t + LATELY;
        let here = m
            .zones
            .iter()
            .filter(|z| m.came.get(*z).is_some_and(lately));
        silent >= SILENT && here.count() * 2 > m.zones.len()
            || silent >= SILENT_LONG && lately(&m.visited)
    }

    fn take_over(&mut self, now: u64) -> Result<(), String> {
        let b = veil::read(&self.dir.join("passwords.key"), Lock::default());
        let b = b.ok().and_then(|b| Lodge::from_bytes(&b));
        self.lodge = b.ok_or("this backup has no whole copy: it can't go on")?;
        let own = |s: &&Spare| s.key == self.key.id();
        let known = self.book.keepers.spares.iter().find(own);
        let address = match known {
            Some(s) if self.keep.address.is_empty() => s.address.clone(),
            _ => self.keep.address.clone(),
        };
        let deed = Deed::Take {
            address,
            revived: false,
        };
        self.write_deed(deed, now)?;
        self.private.clear();
        self.board = Board::open(&self.dir);
        self.keep.changes = Changes::open(&self.dir);
        self.keep.role = Role::Keeper;
        self.keep.looked = now;
        self.keep.asked.clear();
        self.keep.said = None;
        for v in &mut self.visitors {
            // (They ask again, and find us.)
            v.link.close("");
        }
        self.visitors.clear();
        self.log
            .push("the main directory is gone: this one keeps the pilots now".into());
        // What we once wrote ourselves and could hand to nobody.
        for (s, p) in std::mem::take(&mut self.keep.orphans) {
            if let Err(e) = self.again(s, &p, now) {
                self.log
                    .push(format!("ERROR a change from before was lost: {e}"));
            }
        }
        self.save_orphans()
    }

    fn send(m: &mut Mirror, s: &Say, step: Step) {
        if let Some(p) = &mut m.peer {
            p.link.send(true, s.encode());
            p.step = step;
        }
    }

    fn ask_entries(&self, m: &mut Mirror) {
        Self::send(m, &Say::Entries(self.book.count()), Step::Entries);
    }

    /// Our proof on this connection.
    fn proof(&self, m: &Mirror) -> net::player::Proof {
        let c = m.peer.as_ref().and_then(|p| p.link.connection());
        prove_spare(&self.key, &c.unwrap_or_default())
    }

    fn ask_changed(&self, m: &mut Mirror) {
        let s = Say::Changed {
            key: self.key.id(),
            proof: self.proof(m),
            run: m.run,
            since: m.have,
        };
        Self::send(m, &s, Step::Changed);
    }

    /// The next orphan, or what changed.
    fn ask_next(&self, m: &mut Mirror) {
        match self.keep.orphans.front() {
            Some((s, p)) if m.accepted => {
                let s = Say::Again {
                    key: self.key.id(),
                    proof: self.proof(m),
                    signed: s.clone(),
                    private: p.clone(),
                };
                Self::send(m, &s, Step::Again);
            }
            _ => self.ask_changed(m),
        }
    }

    fn ask_file(&self, m: &mut Mirror) {
        match m.names.pop_front() {
            Some(n) => {
                let s = Say::File {
                    name: n.clone(),
                    from: 0,
                };
                Self::send(m, &s, Step::File(n, Vec::new()));
            }
            None => {
                m.have = m.told;
                if m.more {
                    self.ask_changed(m);
                } else {
                    self.ask_entries(m);
                }
            }
        }
    }

    fn told(&mut self, m: &mut Mirror, t: Tell, raw: &[u8], now: u64) -> Result<bool, String> {
        let Some(p) = &mut m.peer else {
            return Ok(false);
        };
        match (t, &mut p.step) {
            (Tell::Book { .. }, Step::Which) => {
                let c = p.link.connection().unwrap_or_default();
                let you = p.address.clone();
                let (k, spare) = whose(raw, &c, &self.book.id)
                    .ok_or("ERROR that directory doesn't keep the pilots this is a backup of")?;
                if spare || k.keeper() == self.key.id() {
                    m.tried += 1;
                    return Err(String::new());
                }
                match self.book.keepers.against(&k) {
                    Against::Same => {}
                    Against::Newer(cut) => self.cut(cut)?,
                    Against::Older => {
                        // (It finds out by itself.)
                        m.tried += 1;
                        return Err(String::new());
                    }
                    Against::Revived(_) | Against::No => {
                        m.tried += 1;
                        return Err(
                            "ERROR another computer goes on with these pilots, and what it \
                                    says contradicts what we know"
                                .into(),
                        );
                    }
                }
                let s = Say::Offer {
                    key: self.key.id(),
                    proof: prove_spare(&self.key, &c),
                    address: self.keep.address.clone(),
                    port: self.keep.port,
                    you,
                    name: self.keep.name.clone(),
                };
                Self::send(m, &s, Step::Offer);
            }
            (Tell::No(why), Step::Offer) => return Err(why),
            (Tell::Sent, Step::Offer) => self.ask_entries(m),
            (Tell::Entries { all, more }, Step::Entries) => {
                (m.heard, m.tried) = (now, 0);
                for (i, e) in all.iter().enumerate() {
                    if let Err(why) = self.book.add(e) {
                        self.shelve(&all[..i])?;
                        return Err(format!("ERROR the main directory's book is wrong: {why}"));
                    }
                }
                self.shelve(&all)?;
                m.ready &= all.is_empty();
                if self.book.keepers.keeper() == self.key.id() {
                    return Err(String::new());
                }
                if more && !all.is_empty() {
                    self.ask_entries(m);
                } else {
                    self.ask_next(m);
                }
            }
            (t @ (Tell::Done(_) | Tell::No(_)), Step::Again) => {
                if let Tell::No(why) = t {
                    self.log.push(format!(
                        "ERROR a change made here meanwhile doesn't fit any more and is lost: {why}"
                    ));
                }
                self.keep.orphans.pop_front();
                self.save_orphans()?;
                self.ask_next(m);
            }
            (Tell::No(_), Step::Changed) => {
                // Not accepted (yet).
                m.accepted = false;
                p.step = Step::Rest(now + NEWS);
            }
            (
                Tell::Changed {
                    run,
                    since,
                    names,
                    more,
                    yours,
                    zones,
                },
                Step::Changed,
            ) => {
                m.heard = now;
                let first = !std::mem::replace(&mut m.accepted, true);
                (m.run, m.told, m.more, m.zones) = (run, since, more, zones);
                if !names.is_empty() {
                    m.ready = false;
                    m.names = names.into_iter().filter(|n| is_file(n)).collect();
                    self.ask_file(m);
                    return Ok(false);
                }
                m.have = since;
                if first && !self.keep.orphans.is_empty() {
                    self.ask_next(m);
                    return Ok(false);
                }
                if !self.keep.whole {
                    std::fs::write(self.dir.join("complete"), b"").map_err(|e| e.to_string())?;
                    self.keep.whole = true;
                    self.log.push("this backup has everything now".into());
                }
                m.yours = yours;
                if yours && m.ready {
                    return Ok(true);
                }
                if yours {
                    m.ready = true;
                    self.ask_entries(m);
                } else if let Some(p) = &mut m.peer {
                    p.step = Step::Rest(now + NEWS);
                }
            }
            (Tell::File { data, last }, Step::File(name, got)) => {
                m.heard = now;
                got.extend(data);
                if !last {
                    let s = Say::File {
                        name: name.clone(),
                        from: got.len() as u32,
                    };
                    p.link.send(true, s.encode());
                    return Ok(false);
                }
                if !got.is_empty() {
                    veil::write(&self.dir.join(&*name), Lock::default(), got)?;
                }
                self.private.clear();
                self.ask_file(m);
            }
            (Tell::Elsewhere(_), _) => {
                m.tried += 1;
                return Err("ERROR that directory keeps no pilots itself".into());
            }
            (Tell::No(why), _) => return Err(format!("ERROR the main directory says: {why}")),
            _ => return Err("ERROR the main directory answered something odd".into()),
        }
        Ok(false)
    }
}
