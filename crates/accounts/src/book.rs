//! The book of pilots: a list that only grows. Every entry says what a
//! pilot did, signed by him and by the database, and holds the fingerprint
//! of the one before. Whoever has the book can check all of it.
//!
//! With the password (the master key) everything counts at once. Without it
//! a request waits [`WAIT`], and the password stops it. Twelve words, if the
//! pilot has them, stand above the password.

use net::cert::sha256;
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, Proof};
use std::collections::HashMap;

pub type Hash = [u8; 32];
/// A request made without the password counts after this many seconds.
pub const WAIT: u64 = 7 * 24 * 3600;
/// Computers of one pilot.
pub const MOST_DEVICES: usize = 16;
/// Open requests by email for one pilot.
pub const MOST_MAILS: usize = 4;
/// Continuum's longest.
pub const LONGEST_NAME: usize = 23;
/// Longest entry, in bytes.
pub const MAX_ENTRY: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// One of the pilot's computers.
    Device,
    /// The database, after a code sent by email.
    Email,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// A new pilot. His id is the key of the computer he was made on.
    Register {
        name: String,
        master: Id,
        /// The database may ask for a new password by email.
        recovery: bool,
    },
    /// One more computer.
    Device(Id),
    /// A new password, or computers removed: another master key. `keep`:
    /// the computers that stay.
    Renew {
        master: Id,
        keep: Vec<Id>,
    },
    Recovery(bool),
    /// Without the password: a new one. `device`: the computer it is asked
    /// from, the only one that stays.
    Ask {
        by: By,
        master: Id,
        device: Id,
    },
    /// Twelve words from now on, or others than before.
    Words(Id),
    /// That request isn't his.
    Stop(Hash),
    /// A new password with the words.
    ByWords {
        master: Id,
        device: Id,
    },
    /// By who keeps the book: where he is, and who goes on without him.
    Keep {
        address: String,
        spares: Vec<Spare>,
    },
    /// Another keeper from here on. (`pilot`: his key. He signs it.)
    Take {
        address: String,
        /// He was no spare: everybody was gone.
        revived: bool,
    },
    // From here on only in a pilot's story ([`crate::story`]).
    /// This request of his has waited long enough, and counts.
    Count(Hash),
    /// Another name: somebody else had his where groups of directories
    /// joined. `work`: as for a new pilot.
    Rename {
        name: String,
        work: u64,
    },
    /// These directories may say that he asked by email. None: nobody may.
    Vouch(Vec<Id>),
    /// Two ends of his story, made where directories couldn't reach each
    /// other: this one counts, not the one that ended so.
    Unite(Hash),
}

/// Somebody who goes on with the book if its keeper is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spare {
    pub key: Id,
    pub address: String,
}

/// Spares of one book.
pub const MOST_SPARES: usize = 8;
pub const LONGEST_ADDRESS: usize = 120;

/// What a pilot did, in his own hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    pub pilot: Id,
    /// His entry before this one, so that nothing counts twice. (Of `Stop`
    /// the request itself says that.)
    pub after: Hash,
    pub deed: Deed,
    pub sigs: Vec<Proof>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub number: u32,
    pub before: Hash,
    /// Seconds since 1970, by the database's clock.
    pub time: u64,
    pub signed: Signed,
    pub sig: Proof,
}

impl Deed {
    fn write(&self, w: W) -> W {
        match self {
            Deed::Register {
                name,
                master,
                recovery,
            } => w.u8(1).text(name).raw(master).u8(u8::from(*recovery)),
            Deed::Device(d) => w.u8(2).raw(d),
            Deed::Renew { master, keep } => w.u8(3).raw(master).list(keep, |w, k| w.raw(k)),
            Deed::Recovery(on) => w.u8(4).u8(u8::from(*on)),
            Deed::Ask { by, master, device } => w
                .u8(5)
                .u8(u8::from(*by == By::Email))
                .raw(master)
                .raw(device),
            Deed::Words(k) => w.u8(6).raw(k),
            Deed::Stop(h) => w.u8(7).raw(h),
            Deed::ByWords { master, device } => w.u8(8).raw(master).raw(device),
            Deed::Keep { address, spares } => {
                (w.u8(9).text(address)).list(spares, |w, s| w.raw(&s.key).text(&s.address))
            }
            Deed::Take { address, revived } => w.u8(10).text(address).u8(u8::from(*revived)),
            Deed::Count(h) => w.u8(11).raw(h),
            Deed::Rename { name, work } => w.u8(12).text(name).u64(*work),
            Deed::Vouch(all) => w.u8(13).list(all, |w, k| w.raw(k)),
            Deed::Unite(h) => w.u8(14).raw(h),
        }
    }

    fn read(r: &mut R) -> Option<Deed> {
        Some(match r.u8()? {
            1 => Deed::Register {
                name: r.text(LONGEST_NAME)?,
                master: r.take()?,
                recovery: r.flag()?,
            },
            2 => Deed::Device(r.take()?),
            3 => Deed::Renew {
                master: r.take()?,
                keep: (r.list(|r| r.take())).filter(|k| k.len() <= MOST_DEVICES)?,
            },
            4 => Deed::Recovery(r.flag()?),
            5 => Deed::Ask {
                by: if r.flag()? { By::Email } else { By::Device },
                master: r.take()?,
                device: r.take()?,
            },
            6 => Deed::Words(r.take()?),
            7 => Deed::Stop(r.take()?),
            8 => Deed::ByWords {
                master: r.take()?,
                device: r.take()?,
            },
            9 => Deed::Keep {
                address: address(r)?,
                spares: (r.list(|r| {
                    Some(Spare {
                        key: r.take()?,
                        address: address(r)?,
                    })
                }))
                .filter(|s| s.len() <= MOST_SPARES)?,
            },
            10 => Deed::Take {
                address: address(r)?,
                revived: r.flag()?,
            },
            11 => Deed::Count(r.take()?),
            12 => Deed::Rename {
                name: r.text(LONGEST_NAME)?,
                work: r.u64()?,
            },
            13 => Deed::Vouch((r.list(|r| r.take())).filter(|k| k.len() <= 2)?),
            14 => Deed::Unite(r.take()?),
            _ => return None,
        })
    }
}

/// (It is shown to people.)
fn address(r: &mut R) -> Option<String> {
    let t = r.text(LONGEST_ADDRESS)?;
    t.bytes().all(|b| (b'!'..=b'~').contains(&b)).then_some(t)
}

impl Deed {
    /// It is about who keeps the book, not about a pilot.
    pub fn is_of_keepers(&self) -> bool {
        matches!(self, Deed::Keep { .. } | Deed::Take { .. })
    }
}

impl Signed {
    /// Something of the keeper's: signed as the entry it is in.
    fn of_keeper(key: Id, deed: Deed) -> Signed {
        Signed {
            pilot: key,
            after: [0; 32],
            deed,
            sigs: Vec::new(),
        }
    }

    /// What is signed: for this book, pilot and moment only.
    pub(crate) fn words(book: &Id, pilot: &Id, after: &Hash, deed: &Deed) -> Vec<u8> {
        let head = b"subspace-eternal: my pilot in the book\0";
        let w = W(head.to_vec()).raw(book).raw(pilot).raw(after);
        deed.write(w).0
    }

    pub fn new(book: &Id, pilot: Id, after: Hash, deed: Deed, keys: &[&Key]) -> Signed {
        let words = Signed::words(book, &pilot, &after, &deed);
        Signed {
            pilot,
            after,
            sigs: keys.iter().map(|k| k.sign_words(&words)).collect(),
            deed,
        }
    }

    /// What the next thing he signs follows on, and what a [`Deed::Stop`]
    /// names. (Not the entry's hash: put into the book again in another
    /// place, it must still fit.)
    pub fn link(&self) -> Hash {
        sha256(&self.write(W(Vec::new())).0)
    }

    fn by(&self, book: &Id, keys: &[Id]) -> bool {
        let words = Signed::words(book, &self.pilot, &self.after, &self.deed);
        let good = |(k, s): (&Id, &Proof)| signed_words(k, &words, s);
        self.sigs.len() == keys.len() && keys.iter().zip(&self.sigs).all(good)
    }

    pub fn write(&self, w: W) -> W {
        let w = self.deed.write(w.raw(&self.pilot).raw(&self.after));
        w.list(&self.sigs, |w, s| w.raw(s))
    }

    pub fn read(r: &mut R) -> Option<Signed> {
        Some(Signed {
            pilot: r.take()?,
            after: r.take()?,
            deed: Deed::read(r)?,
            sigs: (r.list(|r| r.take())).filter(|s| s.len() <= 3)?,
        })
    }
}

impl Entry {
    fn body(&self) -> Vec<u8> {
        let head = b"subspace-eternal: entry in the book\0";
        let w = W(head.to_vec()).u32(self.number).raw(&self.before);
        self.signed.write(w.u64(self.time)).0
    }

    /// Its fingerprint.
    pub fn hash(&self) -> Hash {
        sha256(&self.body())
    }

    pub fn write(&self, w: W) -> W {
        let w = w.u32(self.number).raw(&self.before).u64(self.time);
        self.signed.write(w).raw(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<Entry> {
        Some(Entry {
            number: r.u32()?,
            before: r.take()?,
            time: r.u64()?,
            signed: Signed::read(r)?,
            sig: r.take()?,
        })
    }

    /// The keeper with this key signed it.
    pub fn is_by(&self, keeper: &Id) -> bool {
        signed_words(keeper, &self.body(), &self.sig)
    }
}

/// Who keeps the book, and who kept it before: told by its entries of that
/// kind alone, which anybody can check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keepers {
    /// The book: the first keeper's key.
    pub book: Id,
    entries: Vec<Entry>,
    /// From which entry on, and who.
    since: Vec<(u32, Id)>,
    pub address: String,
    pub spares: Vec<Spare>,
}

/// What another's [`Keepers`] is to ours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Against {
    Same,
    /// It knows less than we do.
    Older,
    /// It goes on from ours. What we have from this entry on isn't in it, if
    /// we have that many.
    Newer(u32),
    /// Everybody was gone, and somebody carries on: only if we heard nothing
    /// for long.
    Revived(u32),
    /// It contradicts ours.
    No,
}

impl Keepers {
    pub fn new(book: Id) -> Keepers {
        Keepers {
            book,
            entries: Vec::new(),
            since: vec![(0, book)],
            address: String::new(),
            spares: Vec::new(),
        }
    }

    pub fn keeper(&self) -> Id {
        self.since.last().expect("there is always one").1
    }

    /// How often another took over.
    pub fn takes(&self) -> usize {
        self.since.len() - 1
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Who signed the entry of this number.
    pub fn at(&self, number: u32) -> Id {
        let mut all = self.since.iter().rev();
        all.find(|k| k.0 <= number).map_or(self.book, |k| k.1)
    }

    pub fn is_spare(&self, key: &Id) -> bool {
        self.spares.iter().any(|s| s.key == *key)
    }

    /// Where the book may be found, the keeper first.
    pub fn addresses(&self) -> Vec<String> {
        let all = std::iter::once(&self.address).chain(self.spares.iter().map(|s| &s.address));
        all.filter(|a| !a.is_empty()).cloned().collect()
    }

    /// The next entry about keepers. `sure`: its signature was checked.
    fn add(&mut self, e: &Entry, sure: bool) -> Result<(), String> {
        let no = || REFUSED.to_owned();
        if self.entries.last().is_some_and(|l| e.number <= l.number) {
            return Err(no());
        }
        let by = e.signed.pilot;
        if !sure && !e.is_by(&by) {
            return Err(no());
        }
        match &e.signed.deed {
            Deed::Keep { address, spares } => {
                if by != self.keeper() || spares.iter().any(|s| s.key == by) {
                    return Err(no());
                }
                self.address.clone_from(address);
                self.spares.clone_from(spares);
            }
            Deed::Take { address, revived } => {
                if by == self.keeper() || *revived == self.is_spare(&by) {
                    return Err(no());
                }
                let old = Spare {
                    key: self.keeper(),
                    address: std::mem::replace(&mut self.address, address.clone()),
                };
                self.spares.retain(|s| s.key != by);
                if *revived {
                    // (They are all gone.)
                    self.spares.clear();
                } else {
                    self.spares.insert(0, old);
                    self.spares.truncate(MOST_SPARES);
                }
                self.since.push((e.number, by));
            }
            _ => return Err(no()),
        }
        // (Only the last word before another took over proves anything: a home
        // whose address changes every day must not make this long.)
        let keep = |e: &Entry| matches!(e.signed.deed, Deed::Keep { .. });
        if keep(e) && self.entries.last().is_some_and(keep) {
            self.entries.pop();
        }
        self.entries.push(e.clone());
        Ok(())
    }

    /// What these entries tell. `None`: they aren't that book's.
    pub fn read(book: &Id, all: &[Entry]) -> Option<Keepers> {
        let mut l = Keepers::new(*book);
        for e in all {
            l.add(e, false).ok()?;
        }
        Some(l)
    }

    /// Each time another took over: what was said of the spares before, and
    /// his entry; then what is said now.
    fn parts(&self) -> (Vec<(Option<&Entry>, &Entry)>, Option<&Entry>) {
        let (mut takes, mut keep) = (Vec::new(), None);
        for e in &self.entries {
            match e.signed.deed {
                Deed::Take { .. } => takes.push((keep.take(), e)),
                _ => keep = Some(e),
            }
        }
        (takes, keep)
    }

    /// `other` beside ours. Whoever asks this comes to the same end, so all
    /// follow the same one:
    /// - who took over goes before the one before him;
    /// - unless that one had taken him off the list (perhaps he didn't know);
    /// - of two that took over at once, the first in the list.
    pub fn against(&self, other: &Keepers) -> Against {
        if self.book != other.book {
            return Against::No;
        }
        let ((a, a_now), (b, b_now)) = (self.parts(), other.parts());
        let same = (a.iter().zip(&b)).take_while(|(x, y)| x.1 == y.1).count();
        let revived = |all: &[(Option<&Entry>, &Entry)]| {
            let r = |e: &Entry| matches!(e.signed.deed, Deed::Take { revived: true, .. });
            all.iter().any(|t| r(t.1))
        };
        // Was he who made `t` taken off the list, by `now`?
        let off = |t: &(Option<&Entry>, &Entry), now: Option<&Entry>, line: &Keepers| {
            let Some(now) = now else { return false };
            let Deed::Keep { spares, .. } = &now.signed.deed else {
                return false;
            };
            let by = t.1.signed.pilot;
            // (Whoever keeps the book after him can end that right.)
            now.number > t.0.map_or(0, |k| k.number)
                && !spares.iter().any(|s| s.key == by)
                && line.is_spare(&now.signed.pilot)
        };
        match (a.get(same), b.get(same)) {
            (None, None) => match (a_now, b_now) {
                (x, y) if x == y => Against::Same,
                (Some(_), None) => Against::Older,
                (Some(x), Some(y)) if x.number > y.number => Against::Older,
                (Some(x), Some(y)) if x.number == y.number => Against::No,
                _ => Against::Newer(u32::MAX),
            },
            (None, Some(t)) if revived(&b[same..]) => Against::Revived(t.1.number),
            (None, Some(t)) if off(t, a_now, other) => Against::Older,
            (None, Some(t)) => Against::Newer(t.1.number),
            (Some(t), None) if revived(&a[same..]) || !off(t, b_now, self) => Against::Older,
            (Some(t), None) => Against::Newer(t.1.number),
            (Some(x), Some(y)) => {
                let from = x.1.number.min(y.1.number);
                match (revived(&a[same..]), revived(&b[same..])) {
                    (true, true) => return Against::No,
                    (true, false) => return Against::Newer(from),
                    (false, true) => return Against::Older,
                    _ => {}
                }
                let list = [x.0, y.0].into_iter().flatten().max_by_key(|k| k.number);
                let place = |by: &Id| {
                    let i = list.and_then(|k| match &k.signed.deed {
                        Deed::Keep { spares, .. } => spares.iter().position(|s| s.key == *by),
                        _ => None,
                    });
                    (i.unwrap_or(usize::MAX), *by)
                };
                if place(&x.1.signed.pilot) <= place(&y.1.signed.pilot) {
                    Against::Older
                } else {
                    Against::Newer(from)
                }
            }
        }
    }

    /// Where these entries end to be the same as in a book of `self`, if it
    /// goes on from `cut`: there, or (they are others before that) nowhere.
    pub fn cut_of(&self, all: &[Entry], cut: u32) -> usize {
        let take = self.entries.iter().find(|e| e.number == cut);
        let cut = cut as usize;
        let last = cut.checked_sub(1).and_then(|i| all.get(i));
        match (take, last) {
            (Some(t), Some(l)) if l.hash() != t.before => 0,
            _ => cut.min(all.len()),
        }
    }
}

/// A request that waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    /// [`Signed::link`] of it.
    pub ask: Hash,
    /// The entry's hash: older games named that.
    pub entry: Hash,
    /// It counts from then on.
    pub due: u64,
    pub deed: Deed,
}

/// What a pilot may do things with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub master: Id,
    pub devices: Vec<Id>,
    pub recovery: bool,
    pub words: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pilot {
    pub id: Id,
    pub name: String,
    pub state: State,
    pub open: Vec<Open>,
    /// His newest entry: [`Signed::link`], and the entry's hash.
    pub last: Hash,
    pub last_entry: Hash,
    /// Requests that went through.
    pub turns: Vec<Turn>,
}

/// A request that went through by the database's clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub was: Open,
    /// How it was before.
    pub before: State,
}

impl Pilot {
    /// What is due by `now` counts.
    fn settle(&mut self, now: u64) {
        while let Some(i) = (0..self.open.len())
            .filter(|i| self.open[*i].due <= now)
            .min_by_key(|i| self.open[*i].due)
        {
            let o = self.open.remove(i);
            match o.deed {
                Deed::Ask { master, device, .. } => {
                    let before = self.state.clone();
                    self.turns.push(Turn { was: o, before });
                    self.state.master = master;
                    self.state.devices = vec![device];
                    self.open.clear();
                }
                Deed::Words(k) => self.state.words = Some(k),
                _ => {}
            }
        }
    }
}

/// A name as it may be registered.
pub fn good_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("A pilot needs a name.");
    }
    if name.len() > LONGEST_NAME {
        return Err("That name is too long.");
    }
    if !name.bytes().all(|b| (b' '..=b'~').contains(&b)) {
        return Err("A name has only letters, digits and signs of an English keyboard.");
    }
    if name.contains(':') || name.starts_with('^') {
        return Err("A name can't have a colon in it, or ^ in front.");
    }
    if name.trim() != name || name.contains("  ") {
        return Err("A name can't have spaces around it, or two in a row.");
    }
    Ok(())
}

const REFUSED: &str = "The signatures of that entry aren't right.";
pub const NAME_TAKEN: &str = "Somebody else has that name already.";

#[derive(Clone, Debug)]
pub struct Book {
    /// The first keeper's key: which book this is.
    pub id: Id,
    pub keepers: Keepers,
    head: Hash,
    count: u32,
    time: u64,
    pilots: HashMap<Id, Pilot>,
    names: HashMap<String, Id>,
    /// Every computer there ever was, and whose.
    devices: HashMap<Id, Id>,
    /// It comes from our own file, which was checked before.
    trusting: bool,
}

impl Book {
    pub fn new(id: Id) -> Book {
        Book {
            id,
            keepers: Keepers::new(id),
            head: sha256(&id),
            count: 0,
            time: 0,
            pilots: HashMap::new(),
            names: HashMap::new(),
            devices: HashMap::new(),
            trusting: false,
        }
    }

    /// The book from our own file: the entries' fingerprints hang together,
    /// so the signature of the last one stands for all before it. How many
    /// are good. The database itself (`key`) signs anew what got damaged.
    pub fn load(id: Id, all: &mut [Entry], key: Option<&Key>) -> (Book, usize) {
        let mut n = all.len();
        if let Some(k) = key {
            // (Only what the entry after it confirms.)
            let mut keepers = Keepers::new(id);
            for i in 1..all.len() {
                let e = &all[i - 1];
                if e.signed.deed.is_of_keepers() {
                    let _ = keepers.add(e, true);
                }
                let own = keepers.keeper() == k.id();
                if own && !all[i - 1].is_by(&k.id()) && all[i].before == all[i - 1].hash() {
                    all[i - 1].sig = k.sign_words(&all[i - 1].body());
                }
            }
        }
        loop {
            let mut b = Book::new(id);
            b.trusting = true;
            let mut good = 0;
            for e in &all[..n] {
                // (Of the last one nothing after it tells whether it is
                // whole.)
                b.trusting = good + 1 < n;
                if b.add(e).is_err() {
                    break;
                }
                good += 1;
            }
            b.trusting = false;
            if good == n {
                return (b, good);
            }
            n = good.min(n - 1);
        }
    }

    /// The entries of one pilot after each other, without the others'. How
    /// many are good.
    pub fn chain(&mut self, own: &[Entry]) -> usize {
        let mut good = 0;
        for e in own {
            if !e.is_by(&self.keepers.at(e.number)) || e.signed.deed.is_of_keepers() {
                break;
            }
            let known = self.pilots.get(&e.signed.pilot);
            // (Even a stop follows on what was before, as the database has it
            // at that moment; a gap would show in the next entry.)
            let Ok(p) = self.judge(known, &e.signed, e.time, e.hash()) else {
                break;
            };
            self.put(p);
            good += 1;
        }
        good
    }

    /// The hash of the last entry.
    pub fn head(&self) -> Hash {
        self.head
    }

    /// Entries in it.
    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn pilots(&self) -> usize {
        self.pilots.len()
    }

    pub fn has(&self, id: &Id) -> bool {
        self.pilots.contains_key(id)
    }

    /// The pilot as he is at that time.
    pub fn pilot(&self, id: &Id, now: u64) -> Option<Pilot> {
        let mut p = self.pilots.get(id)?.clone();
        p.settle(now);
        Some(p)
    }

    pub fn named(&self, name: &str) -> Option<Id> {
        self.names.get(&name.to_ascii_lowercase()).copied()
    }

    /// Whose computer this is, or was.
    pub fn owner_of(&self, device: &Id) -> Option<Id> {
        self.devices.get(device).copied()
    }

    /// Names that begin so, in their order, `most` at most.
    pub fn names_like(&self, start: &str, most: usize) -> Vec<Id> {
        let start = start.to_ascii_lowercase();
        let mut all: Vec<_> = (self.names.iter())
            .filter(|n| n.0.starts_with(&start))
            .collect();
        all.sort();
        all.into_iter().take(most).map(|n| *n.1).collect()
    }

    /// `s` as an entry of time `time` with fingerprint `hash`: how its pilot
    /// (`known`: as he is so far) is then.
    fn judge(
        &self,
        known: Option<&Pilot>,
        s: &Signed,
        time: u64,
        hash: Hash,
    ) -> Result<Pilot, String> {
        let by = |keys: &[Id]| {
            if self.trusting || s.by(&self.id, keys) {
                Ok(())
            } else {
                Err(REFUSED.to_owned())
            }
        };
        let new = |d: &Id| match self.devices.get(d) {
            None => Ok(()),
            Some(_) => Err("That computer belongs to a pilot already.".to_owned()),
        };
        if let Deed::Register {
            name,
            master,
            recovery,
        } = &s.deed
        {
            good_name(name)?;
            if self.named(name).is_some() {
                return Err(NAME_TAKEN.into());
            }
            new(&s.pilot)?;
            if s.after != [0; 32] {
                return Err(REFUSED.into());
            }
            by(&[*master, s.pilot])?;
            return Ok(Pilot {
                id: s.pilot,
                name: name.clone(),
                state: State {
                    master: *master,
                    devices: vec![s.pilot],
                    recovery: *recovery,
                    words: None,
                },
                open: Vec::new(),
                last: s.link(),
                last_entry: hash,
                turns: Vec::new(),
            });
        }
        let mut p = known.ok_or("There is no such pilot.")?.clone();
        p.settle(time);
        if s.after != p.last && s.after != p.last_entry && !matches!(s.deed, Deed::Stop(_)) {
            return Err("Something changed meanwhile. Try again.".into());
        }
        // One of his own again, or one never seen.
        let own_or_new = |d: &Id| {
            if p.state.devices.contains(d) {
                Ok(())
            } else {
                new(d)
            }
        };
        let open = Open {
            ask: s.link(),
            entry: hash,
            due: time.saturating_add(WAIT),
            deed: s.deed.clone(),
        };
        match &s.deed {
            Deed::Register { .. } => unreachable!("seen above"),
            // (Not a pilot's, or not for a book.)
            Deed::Keep { .. }
            | Deed::Take { .. }
            | Deed::Count(_)
            | Deed::Rename { .. }
            | Deed::Vouch(_)
            | Deed::Unite(_) => return Err(REFUSED.into()),
            Deed::Device(d) => {
                new(d)?;
                by(&[p.state.master, *d])?;
                if p.state.devices.len() >= MOST_DEVICES {
                    return Err(format!(
                        "A pilot has {MOST_DEVICES} computers at most. Remove one first."
                    ));
                }
                p.state.devices.push(*d);
            }
            Deed::Renew { master, keep } => {
                by(&[p.state.master, *master])?;
                if keep.iter().any(|d| !p.state.devices.contains(d)) {
                    return Err(REFUSED.into());
                }
                p.state.master = *master;
                p.state.devices.retain(|d| keep.contains(d));
                p.open.clear();
            }
            Deed::Recovery(on) => {
                by(&[p.state.master])?;
                p.state.recovery = *on;
            }
            Deed::Ask {
                by: how,
                master,
                device,
            } => {
                own_or_new(device)?;
                match how {
                    By::Device if !p.state.devices.contains(device) => {
                        return Err(REFUSED.into());
                    }
                    By::Email if !p.state.recovery => {
                        return Err("This pilot didn't allow recovery by email.".into());
                    }
                    _ => {}
                }
                by(&[*device, *master])?;
                // A newer one from the same place takes the older one's.
                p.open.retain(
                    |o| !matches!(&o.deed, Deed::Ask { by, device: d, .. } if by == how && d == device),
                );
                let mail = |o: &&Open| matches!(o.deed, Deed::Ask { by: By::Email, .. });
                if *how == By::Email && p.open.iter().filter(mail).count() >= MOST_MAILS {
                    return Err("Too many requests are open for this pilot.".into());
                }
                p.open.push(open);
            }
            Deed::Words(k) => match p.state.words {
                Some(old) => {
                    by(&[old, *k])?;
                    p.state.words = Some(*k);
                }
                None => {
                    by(&[p.state.master, *k])?;
                    p.open.retain(|o| !matches!(o.deed, Deed::Words(_)));
                    p.open.push(open);
                }
            },
            Deed::Stop(ask) => {
                let i = p.open.iter().position(|o| o.ask == *ask || o.entry == *ask);
                let i = i.ok_or("There is no such request any more.")?;
                if !self.trusting && !may_stop(&self.id, s, &p.state) {
                    return Err(REFUSED.into());
                }
                p.open.remove(i);
            }
            Deed::ByWords { master, device } => {
                own_or_new(device)?;
                let words = p.state.words.ok_or("This pilot has no recovery words.")?;
                by(&[words, *master, *device])?;
                p.state.master = *master;
                p.state.devices = vec![*device];
                p.open.clear();
                // Words he had before a request that nobody may believe yet
                // stand above it.
                p.turns.retain(|t| t.before.words != Some(words));
            }
        }
        (p.last, p.last_entry) = (s.link(), hash);
        Ok(p)
    }

    /// Whether this may be written now.
    pub fn check(&self, s: &Signed, now: u64) -> Result<(), String> {
        let known = self.pilots.get(&s.pilot);
        self.judge(known, s, now.max(self.time), [0; 32])
            .map(|_| ())
    }

    fn put(&mut self, p: Pilot) {
        self.names.insert(p.name.to_ascii_lowercase(), p.id);
        // (Also those that only ask for now: they are spoken for.)
        let asks = p.open.iter().filter_map(|o| match o.deed {
            Deed::Ask { device, .. } => Some(device),
            _ => None,
        });
        for d in p.state.devices.iter().copied().chain(asks) {
            self.devices.insert(d, p.id);
        }
        self.pilots.insert(p.id, p);
    }

    /// The database itself writes: the entry, if it is right.
    pub fn write(&mut self, key: &Key, s: Signed, now: u64) -> Result<Entry, String> {
        let mut e = Entry {
            number: self.count,
            before: self.head,
            time: now.max(self.time),
            signed: s,
            sig: [0; 64],
        };
        e.sig = key.sign_words(&e.body());
        // (What can't be read again would damage the file.)
        let b = e.write(W(Vec::new())).0;
        if b.len() > MAX_ENTRY || Entry::read(&mut R(&b)).as_ref() != Some(&e) {
            return Err("That can't be written into the book.".into());
        }
        self.add(&e)?;
        Ok(e)
    }

    /// Who keeps it, and its spares; or somebody goes on with it.
    pub fn write_keepers(&mut self, key: &Key, deed: Deed, now: u64) -> Result<Entry, String> {
        self.write(key, Signed::of_keeper(key.id(), deed), now)
    }

    /// The next entry, from the database or a file.
    pub fn add(&mut self, e: &Entry) -> Result<(), String> {
        if e.number != self.count || e.before != self.head || e.time < self.time {
            return Err("That entry doesn't follow on the book.".into());
        }
        let hash = e.hash();
        if e.signed.deed.is_of_keepers() {
            self.keepers.add(e, self.trusting)?;
            (self.head, self.count, self.time) = (hash, self.count + 1, e.time);
            return Ok(());
        }
        if !self.trusting && !e.is_by(&self.keepers.keeper()) {
            return Err("That entry isn't signed by the database.".into());
        }
        let known = self.pilots.get(&e.signed.pilot);
        let p = self.judge(known, &e.signed, e.time, hash)?;
        self.put(p);
        (self.head, self.count, self.time) = (hash, self.count + 1, e.time);
        Ok(())
    }
}

/// Whether this `Stop` is in the hand of one who may.
fn may_stop(book: &Id, s: &Signed, state: &State) -> bool {
    s.by(book, &[state.master]) || state.words.is_some_and(|w| s.by(book, &[w]))
}

/// Somebody at a zone's door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    /// No computer of any pilot.
    Guest,
    Pilot {
        id: Id,
        name: String,
    },
    /// A computer that isn't this pilot's (any more). `from`: it is, by the
    /// database, but we count his request only from then on.
    Not {
        name: String,
        from: Option<u64>,
    },
}

/// Entries one pilot may bring along that the book lacks.
pub const MOST_BROUGHT: usize = 64;

/// What a pilot brought along before the database told of it. Kept apart
/// from the book: nothing in it can get in the book's way.
#[derive(Clone, Debug)]
struct Brought {
    pilot: Pilot,
    /// The number of the last entry.
    last: u32,
}

/// Somebody's copy of the book: a zone's, or of one pilot his own. It
/// doesn't take the database's word for how long a request has been open: 7
/// days begin when it is seen here.
#[derive(Clone, Debug)]
pub struct Copy {
    pub book: Book,
    brought: HashMap<Id, Brought>,
    /// Computers that are only in there, and whose.
    fresh: HashMap<Id, Id>,
    /// Requests, and since when we know of them.
    seen: HashMap<Hash, u64>,
    /// What pilots told us themselves isn't theirs.
    stops: HashMap<Hash, Signed>,
    /// Requests that may still matter, as the database signed them.
    asks: HashMap<Hash, Entry>,
    /// We have had all of the book once. What came before that we can't
    /// judge, and take as it is.
    pub caught_up: bool,
}

impl Copy {
    pub fn new(id: Id) -> Copy {
        Copy {
            book: Book::new(id),
            brought: HashMap::new(),
            fresh: HashMap::new(),
            seen: HashMap::new(),
            stops: HashMap::new(),
            asks: HashMap::new(),
            caught_up: false,
        }
    }

    /// The copy on our own disk: its book, all its entries, and what
    /// [`Copy::memory`] said. Whether that had to be mended.
    pub fn load(book: Book, all: &[Entry], memory: &[u8], now: u64) -> (Copy, bool) {
        let mut c = Copy {
            book,
            ..Copy::new([0; 32])
        };
        let mut mended = c.remember(memory).is_none();
        if mended {
            // (Better too careful.)
            c.caught_up |= !all.is_empty();
        }
        for e in all {
            if let Deed::Ask { .. } = e.signed.deed {
                let hash = e.signed.link();
                // It was lost when we stopped: 7 days begin now.
                mended |= !c.seen.contains_key(&hash);
                let first = if c.caught_up { now } else { e.time };
                let since = *c.seen.entry(hash).or_insert(first);
                if now < since.max(e.time).saturating_add(WAIT) {
                    c.asks.insert(hash, e.clone());
                }
            }
        }
        (c, mended)
    }

    /// What one pilot's own computer knows of him.
    pub fn of_one(
        book: Book,
        own: &[Entry],
        seen: &[(Hash, u64)],
        stops: &[Signed],
        now: u64,
    ) -> Copy {
        let mut c = Copy {
            book,
            caught_up: true,
            ..Copy::new([0; 32])
        };
        c.seen.extend(seen.iter().copied());
        for s in stops {
            if let Deed::Stop(ask) = s.deed {
                c.stops.insert(ask, s.clone());
            }
        }
        for e in own {
            c.see(e, now);
        }
        c
    }

    fn see(&mut self, e: &Entry, now: u64) {
        if let Deed::Ask { .. } = e.signed.deed {
            let since = if self.caught_up { now } else { e.time };
            let hash = e.signed.link();
            let since = *self.seen.entry(hash).or_insert(since);
            // (By our own clock: the database's may be anything.)
            let seen = &self.seen;
            self.asks.retain(|h, a| {
                let since = seen.get(h).copied().unwrap_or(now);
                now < since.max(a.time).saturating_add(WAIT)
            });
            if now < since.max(e.time).saturating_add(WAIT) {
                self.asks.insert(hash, e.clone());
            }
        }
    }

    pub fn add(&mut self, e: &Entry, now: u64) -> Result<(), String> {
        self.book.add(e)?;
        self.see(e, now);
        // What he brought along the book knows now.
        let old = |b: &Brought| b.last < self.book.count;
        if self.brought.get(&e.signed.pilot).is_some_and(old) {
            self.brought.remove(&e.signed.pilot);
            self.fresh.retain(|_, p| *p != e.signed.pilot);
        }
        Ok(())
    }

    /// Entries a pilot brings along: those of his own the book may lack yet.
    /// How many were news.
    /// `keepers`: who keeps the book, as far as he knows; ours, if that isn't
    /// newer.
    pub fn bring(&mut self, own: &[Entry], keepers: &Keepers, now: u64) -> usize {
        let keepers = match self.book.keepers.against(keepers) {
            Against::Newer(_) => keepers.clone(),
            _ => self.book.keepers.clone(),
        };
        let lacks = own.iter().filter(|e| e.number >= self.book.count);
        let lacks: Vec<&Entry> = lacks.take(MOST_BROUGHT).collect();
        let (Some(first), Some(last)) = (lacks.first(), lacks.last()) else {
            return 0;
        };
        let id = first.signed.pilot;
        let known = self.brought.get(&id).is_some_and(|b| b.last >= last.number);
        if known || self.brought.len() >= 10_000 {
            return 0;
        }
        let mut p = self.book.pilots.get(&id).cloned();
        let mut good = 0;
        for e in &lacks {
            let news = p.as_ref().is_none_or(|p| p.last_entry != e.hash());
            let fits = e.signed.pilot == id && e.is_by(&keepers.at(e.number));
            // (One that is not real, and nothing after it is looked at.)
            if !news || !fits {
                break;
            }
            match self.book.judge(p.as_ref(), &e.signed, e.time, e.hash()) {
                Ok(new) => p = Some(new),
                Err(_) => break,
            }
            good += 1;
        }
        let Some(pilot) = p.filter(|_| good > 0) else {
            return 0;
        };
        let taken =
            |b: &Brought| b.pilot.id != id && b.pilot.name.eq_ignore_ascii_case(&pilot.name);
        let other = |d: &Id| self.fresh.get(d).is_some_and(|p| *p != id);
        if self.brought.values().any(taken) || pilot.state.devices.iter().any(other) {
            return 0;
        }
        for e in &lacks[..good] {
            self.see(e, now);
        }
        for d in &pilot.state.devices {
            if self.book.owner_of(d).is_none() {
                self.fresh.insert(*d, id);
            }
        }
        let last = lacks[good - 1].number;
        self.brought.insert(id, Brought { pilot, last });
        good
    }

    /// Whose computer this is, or was.
    fn owner_of(&self, device: &Id) -> Option<Id> {
        let fresh = || self.fresh.get(device).copied();
        self.book.owner_of(device).or_else(fresh)
    }

    fn pilot(&self, id: &Id, now: u64) -> Option<Pilot> {
        let mut p = match self.brought.get(id) {
            Some(b) => b.pilot.clone(),
            None => return self.book.pilot(id, now),
        };
        p.settle(now);
        Some(p)
    }

    /// A request counts here from then on.
    fn due(&self, o: &Open, now: u64) -> u64 {
        let since = self.seen.get(&o.ask).copied().unwrap_or(now);
        o.due.max(since.saturating_add(WAIT))
    }

    /// Went through, but not for us: too early, or he says it isn't his.
    fn doubtful(&self, t: &Turn, now: u64) -> bool {
        self.stops.contains_key(&t.was.ask) || now < self.due(&t.was, now)
    }

    /// After a request that was stopped here and went through all the same,
    /// he can only get his pilot back by email, as before.
    fn again(&self, p: &Pilot, i: usize) -> impl Iterator<Item = usize> + use<> {
        let stopped = self.stops.contains_key(&p.turns[i].was.ask);
        let may = stopped && p.turns[i].before.recovery;
        let mail = |t: &Turn| matches!(t.was.deed, Deed::Ask { by: By::Email, .. });
        let later = (i + 1..p.turns.len()).filter(|j| may && mail(&p.turns[*j]));
        let ok = |j: &usize| !self.stops.contains_key(&p.turns[*j].was.ask);
        later.filter(ok).collect::<Vec<_>>().into_iter()
    }

    /// The pilot, and the first request that went through too early for us.
    fn view(&self, id: &Id, now: u64) -> Option<(Pilot, Option<usize>)> {
        let p = self.pilot(id, now)?;
        let mut from = 0;
        loop {
            let i = (from..p.turns.len()).find(|i| self.doubtful(&p.turns[*i], now));
            let Some(i) = i else {
                return Some((p, None));
            };
            match self
                .again(&p, i)
                .find(|j| !self.doubtful(&p.turns[*j], now))
            {
                Some(j) => from = j + 1,
                None => return Some((p, Some(i))),
            }
        }
    }

    /// What he may do things with, as far as we believe it.
    pub fn state(&self, id: &Id, now: u64) -> Option<State> {
        let (p, i) = self.view(id, now)?;
        Some(i.map_or(&p.state, |i| &p.turns[i].before).clone())
    }

    /// Who has this computer's key.
    pub fn who(&self, key: &Id, now: u64) -> Who {
        let Some(id) = self.owner_of(key) else {
            return Who::Guest;
        };
        let Some((p, i)) = self.view(&id, now) else {
            return Who::Guest;
        };
        let state = i.map_or(&p.state, |i| &p.turns[i].before);
        if state.devices.contains(key) {
            return Who::Pilot { id, name: p.name };
        }
        // Will he be in once we believe it?
        let waits = i.and_then(|i| {
            let stopped = self.stops.contains_key(&p.turns[i].was.ask);
            let next = if stopped {
                self.again(&p, i).next()
            } else {
                Some(i)
            };
            next.filter(|_| p.state.devices.contains(key))
        });
        Who::Not {
            from: waits.map(|i| self.due(&p.turns[i].was, now)),
            name: p.name,
        }
    }

    /// Requests about this pilot that aren't through here yet, and from when
    /// they count here.
    pub fn open(&self, id: &Id, now: u64) -> Vec<Open> {
        let Some((p, i)) = self.view(id, now) else {
            return Vec::new();
        };
        let early = i.map_or(Vec::new(), |i| {
            let all = std::iter::once(i).chain(self.again(&p, i));
            all.map(|i| p.turns[i].was.clone()).collect()
        });
        (early.into_iter().chain(p.open))
            .filter(|o| !self.stops.contains_key(&o.ask))
            .map(|o| Open {
                due: self.due(&o, now),
                ..o
            })
            .collect()
    }

    /// The same as the database signed them, for the pilot's own game: the
    /// database may not tell him.
    pub fn signed_asks(&self, id: &Id, now: u64) -> Vec<Entry> {
        let all = self.open(id, now).into_iter();
        all.filter_map(|o| self.asks.get(&o.ask).cloned()).collect()
    }

    /// The pilot says himself that a request isn't his. No database needed.
    /// But what counts here already nobody takes back: he may only know an
    /// old password.
    pub fn stop(&mut self, s: &Signed, now: u64) -> bool {
        let Deed::Stop(ask) = s.deed else {
            return false;
        };
        let Some((p, i)) = self.view(&s.pilot, now) else {
            return false;
        };
        if !self.open(&s.pilot, now).iter().any(|o| o.ask == ask) {
            return false;
        }
        let state = i.map_or(&p.state, |i| &p.turns[i].before);
        let good = may_stop(&self.book.id, s, state);
        if good {
            self.stops.insert(ask, s.clone());
        }
        good
    }

    pub fn is_stopped(&self, ask: &Hash) -> bool {
        self.stops.contains_key(ask)
    }

    /// What it knows beside the book itself, to be kept.
    pub fn memory(&self) -> Vec<u8> {
        let seen: Vec<_> = self.seen.iter().collect();
        let stops: Vec<_> = self.stops.values().collect();
        let w = W::new(1).u8(u8::from(self.caught_up));
        let mut w = w.u32(seen.len() as u32);
        for (h, t) in seen {
            w = w.raw(h).u64(*t);
        }
        w = w.u32(stops.len() as u32);
        for s in stops {
            w = s.write(w);
        }
        w.0
    }

    /// (From our own file: what is in it was checked when it came.)
    fn remember(&mut self, data: &[u8]) -> Option<()> {
        let mut r = R(data);
        if r.u8()? != 1 {
            return None;
        }
        self.caught_up = r.flag()?;
        for _ in 0..r.u32()? {
            self.seen.insert(r.take()?, r.u64()?);
        }
        for _ in 0..r.u32()? {
            let s = Signed::read(&mut r)?;
            if let Deed::Stop(ask) = s.deed {
                self.stops.insert(ask, s);
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
