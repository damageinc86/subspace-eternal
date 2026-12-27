//! Who keeps the book: this computer, or another one whose backup it is.
//! A backup copies everything, goes on when the keeper is gone, and a keeper
//! that finds another in its place becomes its backup.
//!
//! Anybody may copy the pilots, without asking (owner, 2026-12-27: the old
//! billing server was closed, and with it everything would have been lost).
//! What only the keeper and backups he accepted may know is left out
//! ([`for_all`]).
//!
//! What somebody has signed counts for ever, but where it stands in the book
//! may change when two kept it at the same time.

use super::{hex, Desk, Private, Visitor, JUNK};
use crate::board::{with_our_letters, without_letters, zone_of_line, Board};
use crate::book::LONGEST_ADDRESS;
use crate::book::{Against, Book, Deed, Entry, Keepers, Signed, Spare, MOST_SPARES};
use crate::login::Lodge;
use crate::pilot::unix;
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
/// What one home that isn't an accepted backup may read in ten seconds: files
/// and pieces of 64 KB.
const COPYING: u32 = 1200;
const PIECE: usize = PAGE / 2;
/// An address that changes by itself is written at most so often.
const MOVES: u64 = 6 * 3600;

/// An offer that isn't renewed goes.
const OFFER_LASTS: u64 = 600;
/// How often we look whether one that offers can be reached.
const PROBE: u64 = 10;
/// A copy older than this goes on only after so long without the keeper.
const OLD: u64 = 24 * 3600;
/// How often it is written down that all was copied.
const STAMP: u64 = 600;

/// How another database is reached.
pub type Connect = Box<dyn Fn(&str) -> Result<Box<dyn Link>, String> + Send>;

/// For the owner's eyes: the same on both computers.
pub fn code_of(key: &Id) -> String {
    let h = hex(&sha256(&[b"backup", &key[..]].concat())[..6]).to_uppercase();
    format!("{}-{}-{}", &h[..4], &h[4..8], &h[8..])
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
    /// A copy. `whole`: it has everything. `accepted`: it goes on by itself.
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
    /// We reach it there too: without that it is no use.
    pub reached: bool,
    you: String,
    /// It asked last.
    seen: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub key: Id,
    pub address: String,
    pub code: String,
    /// Seconds since it asked for news last.
    pub ago: Option<u64>,
    /// We reach it at its address.
    pub reached: bool,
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

const OTHER_BUILD: &str = "ERROR the main directory is another build of Subspace Eternal: update \
                           both. Until then this backup copies nothing";

/// Only these go from one to the other: no word of anybody leads elsewhere.
fn is_file(n: &str) -> bool {
    let id = |h: &str| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    matches!(n, "passwords.key" | "talk/zones.bin")
        || n.strip_prefix("pilots/").is_some_and(id)
        || n.strip_prefix("talk/").is_some_and(id)
}

/// A file as anybody may have it: no marks of email addresses, no names of
/// computers, no letters, and no password without a pilot code in it (that
/// could be guessed). `None`: it can't be read.
fn for_all(name: &str, b: Vec<u8>) -> Option<Vec<u8>> {
    if name.starts_with("pilots/") && !b.is_empty() {
        let mut p = Private::read(&b)?;
        p.mark = None;
        p.computers.clear();
        p.secrets.retain(|s| s.1.coded);
        return Some(p.bytes());
    }
    if name.starts_with("talk/") && name != "talk/zones.bin" && !b.is_empty() {
        return without_letters(&b);
    }
    Some(b)
}

/// Such a file for a copy that had more once: what isn't in it stays.
fn over_ours(name: &str, theirs: &[u8], ours: &[u8]) -> Option<Vec<u8>> {
    if name.starts_with("pilots/") {
        let (mut p, o) = (Private::read(theirs)?, Private::read(ours)?);
        p.mark = p.mark.or(o.mark);
        if p.computers.is_empty() {
            p.computers = o.computers;
        }
        for s in o.secrets {
            if !p.secrets.iter().any(|x| x.0 == s.0) {
                p.secrets.push(s);
            }
        }
        return Some(p.bytes());
    }
    if name.starts_with("talk/") && name != "talk/zones.bin" {
        return with_our_letters(theirs, ours);
    }
    None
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
        // (Also the computer that kept it first, back again.)
        let own = Key::read(&dir.join("book.key")).map(|k| k.id());
        return match which(dir).map(|w| w.or(own)) {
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
    address: String,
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
    /// Entries that aren't in our book yet: first come the files that belong
    /// to them.
    held: Vec<Entry>,
    /// Our last entries aren't the keeper's: so far we look back.
    back: u32,
    /// Everything was copied since we started.
    synced: bool,
    /// Accepted just now: what isn't for everybody is still coming.
    filling: bool,
    /// The main one can't take us as a backup, and told us why.
    refused: bool,
    /// The keeper stands still for us: once more round, then we go on.
    yours: bool,
    ready: bool,
    /// Zones the keeper had; those that came to us; anybody.
    zones: Vec<Id>,
    came: HashMap<Id, u64>,
    visited: u64,
}

#[cfg(test)]
impl Mirror {
    /// It waits until there may be news.
    pub(super) fn rests(&self) -> bool {
        (self.peer.as_ref()).is_some_and(|p| matches!(p.step, Step::Rest(_)))
    }
}

pub(super) enum Role {
    Checking(Option<u64>),
    Keeper,
    Spare(Box<Mirror>),
}

pub(super) struct Keep {
    pub(super) role: Role,
    pub(super) changes: Changes,
    /// When everything was copied last; 0: never.
    whole: u64,
    pub(super) early: Vec<(Box<dyn Link>, SocketAddr, Vec<u8>)>,
    looks: Vec<Look>,
    looked: u64,
    offers: Vec<Offer>,
    asked: HashMap<Id, u64>,
    handing: Option<(Id, u64)>,
    /// Where each of the others was reached, and when.
    pub(super) reached: HashMap<Id, (String, u64)>,
    /// Told something, and to be closed then.
    closing: Vec<(Box<dyn Link>, u64)>,
    /// Somebody showed us that another keeps the book.
    follow: Option<u32>,
    /// Some backup has more than we do.
    behind: bool,
    probed: u64,
    moved: u64,
    /// Written here while another went on: he is to have it.
    pub(super) orphans: VecDeque<(Signed, Vec<u8>)>,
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
            whole: std::fs::read_to_string(dir.join("complete"))
                .map_or(0, |t| t.trim().parse().unwrap_or(1)),
            early: Vec::new(),
            looks: Vec::new(),
            looked: 0,
            offers: Vec::new(),
            asked: HashMap::new(),
            handing: None,
            reached: HashMap::new(),
            closing: Vec::new(),
            follow: None,
            behind: false,
            probed: 0,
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
                whole: self.keep.whole > 0,
                silent: unix().saturating_sub(m.heard),
            },
        }
    }

    /// For its owner, while it waits.
    pub(super) fn why(&self) -> Option<String> {
        let waits = matches!(&self.keep.role, Role::Spare(m) if !m.accepted);
        let said = self.keep.said.as_ref().filter(|_| waits)?;
        Some(said.trim_start_matches("ERROR ").to_owned())
    }

    pub(super) fn offers(&self) -> Vec<Offer> {
        let mut all = self.keep.offers.clone();
        for o in &mut all {
            o.reached = self.is_reached(&o.key, &o.address, OFFER_LASTS);
        }
        all
    }

    /// Within that time, at that address.
    fn is_reached(&self, key: &Id, address: &str, within: u64) -> bool {
        let r = self.keep.reached.get(key);
        r.is_some_and(|r| r.0 == address && unix() < r.1.saturating_add(within))
    }

    pub(super) fn backups(&self) -> Vec<Backup> {
        let now = unix();
        (self.book.keepers.spares.iter())
            .map(|s| Backup {
                key: s.key,
                address: s.address.clone(),
                code: code_of(&s.key),
                ago: self.keep.asked.get(&s.key).map(|t| now.saturating_sub(*t)),
                reached: self.is_reached(&s.key, &s.address, 3 * WATCH),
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
        let reached = self.keep.reached.get(key);
        if !reached.is_some_and(|r| r.0 == o.address) {
            return Err(unreached(&o.address));
        }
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
        self.keep.asked.remove(key);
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
        let to = self.book.keepers.spares.iter().find(|s| s.key == *key);
        let to = to.map_or(String::new(), |s| s.address.clone());
        let reached = self.keep.reached.get(key);
        if !reached.is_some_and(|r| r.0 == to && now < r.1 + 3 * WATCH) {
            return Err(unreached(&to));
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
                self.board.gone(v.number, unix());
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
        (self.keep.closing).retain_mut(|(l, t)| {
            let stays = now < *t && !matches!(l.poll(), Some(LinkEvent::Closed(_)));
            if !stays {
                l.close("");
            }
            stays
        });
        if let Some(cut) = self.keep.follow.take() {
            if !self.is_spare() {
                self.give_way_or_say(cut, now);
            }
        }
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
                // (A backup that has more than we was told to go on: we look
                // again.)
                let until = *until;
                if self.keep.looks.is_empty() && self.keep.behind && now < until {
                    if now >= self.keep.looked + 2 {
                        self.look_around(now);
                    }
                } else if self.keep.looks.is_empty() || now >= until {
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
                if !self.is_spare() {
                    self.probe(now);
                }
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

    fn look(&mut self, address: &str, now: u64) {
        let Some(connect) = &self.keep.connect else {
            return;
        };
        if let Ok(mut link) = connect(address) {
            link.send(true, Say::Look.encode());
            self.keep.looks.push(Look {
                link,
                until: now + CHECKING,
                address: address.to_owned(),
            });
        }
    }

    /// Does any backup go on with the book?
    fn look_around(&mut self, now: u64) {
        self.keep.looked = now;
        for s in self.book.keepers.spares.clone() {
            if !s.address.is_empty() && s.address != self.book.keepers.address {
                self.look(&s.address, now);
            }
        }
    }

    /// Those that offer: is there anybody at their address?
    fn probe(&mut self, now: u64) {
        (self.keep.offers).retain(|o| now < o.seen.saturating_add(OFFER_LASTS));
        if now < self.keep.probed + PROBE {
            return;
        }
        self.keep.probed = now;
        for o in self.keep.offers.clone() {
            if !(self.keep.reached.get(&o.key)).is_some_and(|r| r.0 == o.address) {
                self.look(&o.address, now);
            }
        }
    }

    fn hear_looks(&mut self, now: u64) {
        for mut l in std::mem::take(&mut self.keep.looks) {
            let m = match l.link.poll() {
                None if now < l.until => {
                    self.keep.looks.push(l);
                    continue;
                }
                Some(LinkEvent::Message(m)) => m,
                _ => {
                    l.link.close("");
                    continue;
                }
            };
            let c = l.link.connection().unwrap_or_default();
            let o = whose(&m, &c, &self.book.id);
            let Some(o) = o.filter(|o| o.key != self.key.id()) else {
                l.link.close("");
                continue;
            };
            self.keep.reached.insert(o.key, (l.address, now));
            let mut say = None;
            match self.book.keepers.against(&o.keepers) {
                Against::Newer(cut) if o.keepers.keeper() != self.key.id() => {
                    l.link.close("");
                    self.keep.looks.clear();
                    self.give_way_or_say(cut, now);
                    return;
                }
                Against::Older if !o.spare => {
                    say = Some(Say::Follow(self.book.keepers.entries().to_vec()));
                }
                Against::Same if o.spare && self.book.keepers.is_spare(&o.key) => {
                    let behind = o.count > self.book.count();
                    self.keep.behind |= behind;
                    if behind {
                        say = Some(Say::GoOn {
                            key: self.key.id(),
                            proof: prove_spare(&self.key, &c),
                        });
                    }
                }
                Against::No | Against::Revived(_) => self.say_once(
                    "ERROR another computer goes on with these pilots, and what it says \
                     contradicts what we know"
                        .into(),
                ),
                _ => {}
            }
            match say {
                Some(s) => {
                    l.link.send(true, s.encode());
                    self.keep.closing.push((l.link, now + 5));
                }
                None => l.link.close(""),
            }
        }
    }

    fn give_way_or_say(&mut self, cut: u32, now: u64) {
        if let Err(e) = self.give_way(cut, now) {
            self.say_once(format!("ERROR {e}"));
        }
    }

    /// Another keeps the book now: we are its backup. What we wrote after it
    /// took over it gets from us.
    fn give_way(&mut self, cut: u32, now: u64) -> Result<(), String> {
        self.log
            .push("another computer keeps the pilots now; this one is its backup".into());
        self.hang_up_all("The pilot database moved to another computer.");
        for v in &mut self.visitors {
            // (Also who copies from us: he is to find the other.)
            v.link.close("");
        }
        self.visitors.clear();
        self.cut_at(cut as usize)?;
        self.keep.handing = None;
        self.keep.behind = false;
        self.keep.offers.clear();
        self.keep.role = Role::Spare(Box::new(Mirror {
            heard: now,
            ..Default::default()
        }));
        Ok(())
    }

    /// Only the entries before this one stay; the others are kept to be
    /// handed on. (Somebody else may do that too: twice does no harm.)
    fn cut_at(&mut self, cut: usize) -> Result<(), String> {
        if cut >= self.all.len() {
            return Ok(());
        }
        let late: Vec<Signed> = (self.all[cut..].iter())
            .filter(|e| !e.signed.deed.is_of_keepers())
            .map(|e| e.signed.clone())
            .collect();
        // (Only a copy: it had them from a keeper, who hands them on himself.)
        let ours = !self.is_spare() || self.book.keepers.is_spare(&self.key.id());
        for s in late.into_iter().filter(|_| ours) {
            // (Without his file his change still counts.)
            let p = self.private(&s.pilot).map(|p| p.bytes());
            if !self.keep.orphans.iter().any(|o| o.0 == s) {
                self.keep.orphans.push_back((s, p.unwrap_or_default()));
            }
        }
        self.save_orphans()?;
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

/// What another database says of itself.
struct Other {
    keepers: Keepers,
    key: Id,
    /// It only waits.
    spare: bool,
    count: u32,
    head: [u8; 32],
}

/// (Proven.)
fn whose(m: &[u8], connection: &[u8; 32], book: &Id) -> Option<Other> {
    let Tell::Book {
        id,
        key,
        proof,
        spare,
        keepers,
        count,
        head,
        ..
    } = Tell::decode(m)?
    else {
        return None;
    };
    let keepers = Keepers::read(&id, &keepers)?;
    let good = id == *book && proven_book(&key, connection, &proof);
    (good && (spare || keepers.keeper() == key)).then_some(Other {
        keepers,
        key,
        spare,
        count,
        head,
    })
}

fn unreached(address: &str) -> String {
    format!(
        "Nobody answers at {address}, where players and zones would look for that backup. Is its \
         port open on its router? Set \"Its address\" there, wait a minute, and try again."
    )
}

/// An address as it may stand in the book.
fn written(address: &str, port: u16) -> Result<String, String> {
    let a = net::quic::Target::read(address, port)?.text();
    if a.len() > LONGEST_ADDRESS {
        return Err("That address is too long.".into());
    }
    Ok(a)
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
                    if self.book.keepers.is_spare(&key) {
                        // (As it stands in the book.)
                        self.keep.asked.insert(key, now);
                        return Ok(Tell::Sent);
                    }
                    return Err(
                        "The main directory can't see where you are: type the address \
                                others reach this computer at."
                            .into(),
                    );
                }
                let address = if given {
                    written(&address, port)?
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
                let you = match &you[..] {
                    "" => you,
                    y => written(y, net::directory::PORT)?,
                };
                let o = Offer {
                    reached: false,
                    seen: now,
                    key,
                    name,
                    address,
                    code: code_of(&key),
                    you,
                };
                match self.keep.offers.iter().position(|o| o.key == key) {
                    Some(i) => self.keep.offers[i] = o,
                    None => {
                        if self.keep.offers.len() >= OFFERS {
                            // (One nobody can reach makes room.)
                            let there = |o: &Offer| self.keep.reached.contains_key(&o.key);
                            let i = self.keep.offers.iter().position(|o| !there(o));
                            let i = i.ok_or("Too many computers copy the pilots there.")?;
                            self.keep.offers.remove(i);
                        }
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
                if let Some(o) = self.keep.offers.iter_mut().find(|o| o.key == key) {
                    o.seen = now;
                }
                if self.is_spare() || !proven_spare(&key, &c, &proof) {
                    return Err(JUNK.into());
                }
                if self.book.keepers.is_spare(&key) {
                    self.keep.asked.insert(key, now);
                }
                v.spare = Some(key);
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
                let Some(who) = v.spare.filter(|_| is_file(&name)) else {
                    return Err(JUNK.into());
                };
                let trusted = self.book.keepers.is_spare(&who);
                if from == 0 {
                    // (What isn't there any more is empty.)
                    let b = match veil::read(&self.dir.join(&name), Lock::default()) {
                        Ok(b) => b,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                        Err(_) => return Err(format!("The file {name} can't be read there.")),
                    };
                    let work = 1 + b.len() / 65536;
                    let slowly = |d: &mut Desk| d.home_over("copy", v.from, 10, COPYING, now);
                    if !trusted && (0..work).any(|_| slowly(self)) {
                        return Err(super::SLOWLY.into());
                    }
                    let b = if trusted {
                        b
                    } else {
                        for_all(&name, b).ok_or("That file can't be read there.")?
                    };
                    v.file = Some((name, b, trusted));
                } else if v.file.as_ref().is_none_or(|f| f.0 != name) {
                    return Err(JUNK.into());
                }
                let (whole, full) = v.file.as_ref().map_or((&[][..], false), |f| (&f.1, f.2));
                let rest = whole.get(from as usize..).ok_or(JUNK)?;
                let data = rest[..rest.len().min(PIECE)].to_vec();
                let last = data.len() == rest.len();
                if last {
                    v.file = None;
                }
                Ok(Tell::File { last, data, full })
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
                // (Also while we hand the book over: he who gets it asks
                // until nothing new comes.)
                if !matches!(self.keep.role, Role::Keeper) {
                    return Err(crate::pilot::WAITS.into());
                }
                self.again(signed, &private, now)
            }
            Say::GoOn { key, proof } => {
                let keeper = key == self.book.keepers.keeper() && proven_spare(&key, &c, &proof);
                let listed = self.book.keepers.is_spare(&self.key.id());
                if !keeper || !self.is_spare() || !listed || self.keep.whole == 0 {
                    return Err(JUNK.into());
                }
                self.log
                    .push("the main directory has an older copy than this one".into());
                self.take_over(false, now)?;
                Ok(Tell::Sent)
            }
            Say::Follow(all) => {
                let k = Keepers::read(&self.book.id, &all).ok_or(JUNK)?;
                if let Against::Newer(cut) = self.book.keepers.against(&k) {
                    if !self.is_spare() && k.keeper() != self.key.id() {
                        self.keep.follow = Some(cut);
                    }
                }
                Ok(Tell::Sent)
            }
            _ => Err(JUNK.into()),
        }
    }

    /// Something a former keeper wrote while we did, into our book. `Err`:
    /// not now.
    fn again(&mut self, s: Signed, private: &[u8], now: u64) -> Result<Tell, String> {
        let id = s.pilot;
        if s.deed.is_of_keepers() {
            return Ok(Tell::Never(JUNK.into()));
        }
        // (Asked twice: the answer got lost, or two hand it on.)
        let n = self.own.get(&id).into_iter().flatten();
        if let Some(e) = n.map(|n| &self.all[*n as usize]).find(|e| e.signed == s) {
            return Ok(Tell::Done(e.clone()));
        }
        if let Err(why) = self.book.check(&s, now) {
            return Ok(Tell::Never(why));
        }
        let theirs = Private::read(private).unwrap_or_default();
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
        // (Nothing is thrown out: his next change, which needs it, may be on
        // its way.)
        self.enter(s, None, None, "", false, now).map(Tell::Done)
    }

    /// It can't be put in again: kept for whoever wants to look.
    fn lose(&mut self, s: &Signed, p: &[u8], why: &str) {
        let name = self.book.pilot(&s.pilot, 0).map(|p| p.name);
        let name = match (&s.deed, name) {
            (Deed::Register { name, .. }, _) => name.clone(),
            (_, Some(n)) => n,
            _ => "?".into(),
        };
        self.log.push(format!(
            "ERROR a change to \"{}\", made while two kept the pilots, doesn't fit any more: {why}",
            net::directory::plain(&name, 40)
        ));
        let at = self.dir.join("lost.bin");
        let mut b = veil::read(&at, Lock::default()).unwrap_or_default();
        b.extend(s.write(W(Vec::new())).bytes(p).0);
        let _ = veil::write(&at, Lock::default(), &b);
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
            m.accepted = self.book.keepers.is_spare(&self.key.id());
            m.heard = now;
        }
        self.keep.role = Role::Spare(Box::default());
        let r = self.mirror_with(&mut m, now);
        self.keep.role = Role::Spare(m);
        match r {
            Ok(false) => {}
            Ok(true) => {
                if let Err(e) = self.take_over(false, now) {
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
                    m.held.clear();
                    m.back = 0;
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
            link.send(true, Say::Look.encode());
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
                    let Some(t) = Tell::decode(&b) else {
                        m.heard = now;
                        return Err(OTHER_BUILD.into());
                    };
                    p.since = now;
                    if self.told(m, t, &b, now)? {
                        return Ok(true);
                    }
                }
                Some(LinkEvent::Closed(why)) => {
                    // (It lives, but one of us is older.)
                    if why.contains("another version") {
                        m.heard = now;
                        return Err(OTHER_BUILD.into());
                    }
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
        if self.keep.whole == 0 || m.filling || m.tried < k.addresses().len().max(1) {
            return false;
        }
        // An old copy waits long: perhaps the main one is only being started.
        if !m.synced && now.saturating_sub(self.keep.whole) >= OLD {
            return now.saturating_sub(m.heard) >= OLD && now < m.visited + LATELY;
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

    /// Its owner doesn't wait any longer for the main one. Not accepted by
    /// that one, it is believed once the others are looked for in vain for
    /// 30 days.
    pub fn carry_on(&mut self, now: u64) -> Result<(), String> {
        let State::Spare { whole, silent, .. } = self.state() else {
            return Err("This directory is the main one already.".into());
        };
        if !whole {
            return Err("This copy isn't whole: it can't go on.".into());
        }
        if silent < SILENT_LONG {
            return Err("The main directory was there a moment ago.".into());
        }
        let revived = !self.book.keepers.is_spare(&self.key.id());
        if revived && self.keep.address.is_empty() {
            return Err(
                "First set \"Its address\": where players and zones reach this computer. \
                        Nobody knows it yet."
                    .into(),
            );
        }
        self.take_over(revived, now)
    }

    fn take_over(&mut self, revived: bool, now: u64) -> Result<(), String> {
        let b = veil::read(&self.dir.join("passwords.key"), Lock::default());
        let b = b.ok().and_then(|b| Lodge::from_bytes(&b));
        self.lodge = b.ok_or("this backup has no whole copy: it can't go on")?;
        let own = |s: &&Spare| s.key == self.key.id();
        let known = self.book.keepers.spares.iter().find(own);
        let address = match known {
            Some(s) if self.keep.address.is_empty() => s.address.clone(),
            _ => self.keep.address.clone(),
        };
        let deed = Deed::Take { address, revived };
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
            .push("this directory is the main one now: it keeps the pilots".into());
        // What we once wrote ourselves and could hand to nobody.
        for (s, p) in std::mem::take(&mut self.keep.orphans) {
            match self.again(s.clone(), &p, now) {
                Ok(Tell::Never(why)) => self.lose(&s, &p, &why),
                Ok(_) => {}
                Err(_) => self.keep.orphans.push_back((s, p)),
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
        let from = match m.back {
            0 => self.book.count() + m.held.len() as u32,
            b => self.book.count().saturating_sub(b),
        };
        Self::send(m, &Say::Entries(from), Step::Entries);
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

    /// The next orphan, or the next round.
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
            // (What was handed on, or came meanwhile.)
            _ => self.ask_entries(m),
        }
    }

    fn ask_file(&mut self, m: &mut Mirror, now: u64) -> Result<(), String> {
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
                    return Ok(());
                }
                self.put_held(m, now)?;
                self.ask_next(m);
            }
        }
        Ok(())
    }

    /// The files that belong to them are here: now the entries.
    fn put_held(&mut self, m: &mut Mirror, now: u64) -> Result<(), String> {
        let all = std::mem::take(&mut m.held);
        for (i, e) in all.iter().enumerate() {
            if let Err(why) = self.book.add(e) {
                self.shelve(&all[..i])?;
                return Err(format!("ERROR the main directory's book is wrong: {why}"));
            }
        }
        if !all.is_empty() {
            self.shelve(&all)?;
        }
        let listed = self.book.keepers.is_spare(&self.key.id());
        if listed && !m.accepted {
            // (Now also what isn't for everybody: all files again.)
            (m.run, m.have) = (0, 0);
        }
        m.filling = listed && (!m.accepted || m.filling && m.have == 0);
        m.accepted = listed;
        m.synced = true;
        if now >= self.keep.whole.saturating_add(STAMP) || now < self.keep.whole {
            std::fs::write(self.dir.join("complete"), now.to_string())
                .map_err(|e| e.to_string())?;
            if self.keep.whole == 0 {
                self.log.push("this copy has everything now".into());
            }
            self.keep.whole = now;
        }
        Ok(())
    }

    /// The keeper's entries from `from` on, beside ours: ours go from the
    /// first other one.
    fn find_common(&mut self, m: &mut Mirror, from: usize, all: &[Entry]) -> Result<(), String> {
        let ours = &self.all[from.min(self.all.len())..];
        let same = ours.iter().zip(all).take_while(|(a, b)| a == b).count();
        if same == 0 && from > 0 {
            let fits = match (all.first(), self.all.get(from - 1)) {
                (Some(e), Some(l)) => e.before == l.hash(),
                _ => false,
            };
            if !fits {
                m.back = m.back.saturating_mul(8).max(8);
                return Ok(());
            }
        }
        m.back = 0;
        self.log
            .push("this copy went another way than the main one: it follows".into());
        self.cut_at(from + same)
    }

    fn told(&mut self, m: &mut Mirror, t: Tell, raw: &[u8], now: u64) -> Result<bool, String> {
        let Some(p) = &mut m.peer else {
            return Ok(false);
        };
        match (t, &mut p.step) {
            (Tell::Book { .. }, Step::Which) => {
                let c = p.link.connection().unwrap_or_default();
                let you = p.address.clone();
                let o = whose(raw, &c, &self.book.id)
                    .ok_or("ERROR that directory doesn't keep the pilots this is a backup of")?;
                let k = o.keepers;
                if o.spare || o.key == self.key.id() {
                    m.tried += 1;
                    return Err(String::new());
                }
                match self.book.keepers.against(&k) {
                    Against::Same => {}
                    Against::Newer(cut) => {
                        let cut = k.cut_of(&self.all, cut);
                        // (0: not even before that. We look where, below.)
                        if cut > 0 {
                            self.cut_at(cut)?;
                        }
                    }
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
                let ours = self.book.count();
                if ours > o.count || ours == o.count && self.book.head() != o.head {
                    m.back = ours - o.count + 1;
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
            // (It may copy all the same.)
            (Tell::No(why), Step::Offer) => {
                m.refused = true;
                self.say_once(format!("ERROR {why}"));
                self.ask_entries(m);
            }
            (Tell::Sent, Step::Offer) => {
                m.refused = false;
                self.ask_entries(m);
            }
            (Tell::Entries { all, more }, Step::Entries) => {
                (m.heard, m.tried) = (now, 0);
                if m.back > 0 {
                    let from = self.book.count().saturating_sub(m.back) as usize;
                    self.find_common(m, from, &all)?;
                    self.ask_entries(m);
                    return Ok(false);
                }
                if let Some(e) = all.first() {
                    let before = m.held.last().map_or(self.book.head(), Entry::hash);
                    if e.before != before {
                        if m.held.is_empty() {
                            m.back = 1;
                            self.ask_entries(m);
                            return Ok(false);
                        }
                        return Err("ERROR the main directory's book doesn't hang together".into());
                    }
                }
                m.ready &= all.is_empty();
                let end = !more || all.is_empty();
                m.held.extend(all);
                if end {
                    self.ask_changed(m);
                } else {
                    self.ask_entries(m);
                }
            }
            // (Later: he is just handing the book on, say.)
            (Tell::No(_), Step::Again) => p.step = Step::Rest(now + NEWS),
            (t @ (Tell::Done(_) | Tell::Never(_)), Step::Again) => {
                if let Some((s, b)) = self.keep.orphans.pop_front() {
                    if let Tell::Never(why) = t {
                        self.lose(&s, &b, &why);
                    }
                }
                self.save_orphans()?;
                m.ready = false;
                self.ask_next(m);
            }
            // (It isn't the main one any more: who is?)
            (Tell::No(_), Step::Changed) => {
                m.tried += 1;
                return Err(String::new());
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
                (m.run, m.told, m.more, m.zones) = (run, since, more, zones);
                if !names.is_empty() {
                    m.ready = false;
                    m.names = names.into_iter().filter(|n| is_file(n)).collect();
                    self.ask_file(m, now)?;
                    return Ok(false);
                }
                m.have = since;
                self.put_held(m, now)?;
                if m.accepted || !m.refused {
                    self.keep.said = None;
                }
                if m.accepted && !self.keep.orphans.is_empty() {
                    self.ask_next(m);
                    return Ok(false);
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
            (Tell::File { data, last, full }, Step::File(name, got)) => {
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
                    let at = self.dir.join(&*name);
                    // (Once accepted, we have more than everybody gets now. Our
                    // book doesn't know it yet: its entries come after this.)
                    let ours = veil::read(&at, Lock::default()).ok().filter(|_| !full);
                    let both = ours.and_then(|o| over_ours(name, got, &o));
                    veil::write(&at, Lock::default(), both.as_ref().unwrap_or(got))?;
                }
                self.private.clear();
                self.ask_file(m, now)?;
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
