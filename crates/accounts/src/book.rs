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
}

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
            _ => return None,
        })
    }
}

impl Signed {
    /// What is signed: for this book, pilot and moment only.
    fn words(book: &Id, pilot: &Id, after: &Hash, deed: &Deed) -> Vec<u8> {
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

    fn is_real(&self, book: &Id) -> bool {
        signed_words(book, &self.body(), &self.sig)
    }
}

/// A request that waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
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
    pub recovery: bool,
    pub words: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pilot {
    pub id: Id,
    pub name: String,
    pub state: State,
    pub open: Vec<Open>,
    /// His newest entry.
    pub last: Hash,
    /// Requests that went through, and how it was before each.
    turns: Vec<(Hash, State)>,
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
                    self.turns.push((o.ask, self.state.clone()));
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
    /// The database's own key: which book this is.
    pub id: Id,
    head: Hash,
    count: u32,
    time: u64,
    pilots: HashMap<Id, Pilot>,
    names: HashMap<String, Id>,
    /// Every computer there ever was, and whose.
    devices: HashMap<Id, Id>,
    /// It comes from our own file, which was checked before.
    trusting: bool,
    /// Entries a pilot brought along before the database told of them.
    early: HashMap<u32, Hash>,
}

impl Book {
    pub fn new(id: Id) -> Book {
        Book {
            id,
            head: sha256(&id),
            count: 0,
            time: 0,
            pilots: HashMap::new(),
            names: HashMap::new(),
            devices: HashMap::new(),
            trusting: false,
            early: HashMap::new(),
        }
    }

    /// The book from our own file: the entries' fingerprints hang together,
    /// so the signature of the last one stands for all. How many are good.
    pub fn load(id: Id, all: &[Entry]) -> (Book, usize) {
        let mut b = Book::new(id);
        b.trusting = true;
        let good = all.iter().take_while(|e| b.add(e).is_ok()).count();
        b.trusting = false;
        match all[..good].last() {
            Some(e) if !e.is_real(&id) => (Book::new(id), 0),
            _ => (b, good),
        }
    }

    /// Entries in it.
    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn pilots(&self) -> usize {
        self.pilots.len()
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
    /// is then.
    fn judge(&self, s: &Signed, time: u64, hash: Hash) -> Result<Pilot, String> {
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
                last: hash,
                turns: Vec::new(),
            });
        }
        let known = self.pilots.get(&s.pilot);
        let mut p = known.ok_or("There is no such pilot.")?.clone();
        p.settle(time);
        if s.after != p.last && !matches!(s.deed, Deed::Stop(_)) {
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
            ask: hash,
            due: time.saturating_add(WAIT),
            deed: s.deed.clone(),
        };
        match &s.deed {
            Deed::Register { .. } => unreachable!("seen above"),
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
                let i = p.open.iter().position(|o| o.ask == *ask);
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
            }
        }
        p.last = hash;
        Ok(p)
    }

    /// Whether this may be written now.
    pub fn check(&self, s: &Signed, now: u64) -> Result<(), String> {
        self.judge(s, now.max(self.time), [0; 32]).map(|_| ())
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
        self.add(&e)?;
        Ok(e)
    }

    /// The next entry, from the database or a file.
    pub fn add(&mut self, e: &Entry) -> Result<(), String> {
        if e.number != self.count || e.before != self.head || e.time < self.time {
            return Err("That entry doesn't follow on the book.".into());
        }
        let hash = e.hash();
        match self.early.get(&e.number) {
            Some(h) if *h == hash => {
                self.early.remove(&e.number);
            }
            Some(_) => return Err("The database told two stories about one pilot.".into()),
            None => {
                if !self.trusting && !e.is_real(&self.id) {
                    return Err("That entry isn't signed by the database.".into());
                }
                let p = self.judge(&e.signed, e.time, hash)?;
                self.put(p);
            }
        }
        (self.head, self.count, self.time) = (hash, self.count + 1, e.time);
        Ok(())
    }

    /// Entries a pilot brings along: those of his own the book may lack yet.
    /// How many were news.
    pub fn bring(&mut self, own: &[Entry]) -> usize {
        let mut news = 0;
        for e in own {
            let known = e.number < self.count || self.early.contains_key(&e.number);
            if known || self.early.len() >= 100_000 || !e.is_real(&self.id) {
                continue;
            }
            let hash = e.hash();
            let Ok(p) = self.judge(&e.signed, e.time, hash) else {
                break;
            };
            self.put(p);
            self.early.insert(e.number, hash);
            news += 1;
        }
        news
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
    /// A computer that isn't this pilot's (any more, or yet).
    Not {
        name: String,
    },
}

/// A zone's copy of the book. It doesn't take the database's word for how
/// long a request has been open: 7 days begin when the zone sees it.
#[derive(Clone, Debug)]
pub struct Copy {
    pub book: Book,
    /// Requests, and since when we know of them.
    seen: HashMap<Hash, u64>,
    /// What pilots told us themselves isn't theirs.
    stops: HashMap<Hash, Signed>,
    /// We have had all of the book once. What came before that we can't
    /// judge, and take as it is.
    pub caught_up: bool,
}

impl Copy {
    pub fn new(id: Id) -> Copy {
        Copy {
            book: Book::new(id),
            seen: HashMap::new(),
            stops: HashMap::new(),
            caught_up: false,
        }
    }

    fn see(&mut self, e: &Entry, now: u64) {
        if let Deed::Ask { .. } = e.signed.deed {
            let since = if self.caught_up { now } else { e.time };
            self.seen.entry(e.hash()).or_insert(since);
        }
    }

    pub fn add(&mut self, e: &Entry, now: u64) -> Result<(), String> {
        self.book.add(e)?;
        self.see(e, now);
        Ok(())
    }

    pub fn bring(&mut self, own: &[Entry], now: u64) -> usize {
        let before: Vec<u32> = self.book.early.keys().copied().collect();
        let news = self.book.bring(own);
        for e in own {
            if self.book.early.contains_key(&e.number) && !before.contains(&e.number) {
                self.see(e, now);
            }
        }
        news
    }

    /// The pilot, and what he may do things with as far as we believe it.
    fn view(&self, id: &Id, now: u64) -> Option<(Pilot, State)> {
        let p = self.book.pilot(id, now)?;
        let doubtful = |ask: &Hash| {
            let since = self.seen.get(ask).copied().unwrap_or(now);
            self.stops.contains_key(ask) || now < since.saturating_add(WAIT)
        };
        let before = p.turns.iter().find(|t| doubtful(&t.0));
        let state = before.map_or(&p.state, |t| &t.1).clone();
        Some((p, state))
    }

    /// Who has this computer's key.
    pub fn who(&self, key: &Id, now: u64) -> Who {
        let Some(id) = self.book.owner_of(key) else {
            return Who::Guest;
        };
        let Some((p, state)) = self.view(&id, now) else {
            return Who::Guest;
        };
        if state.devices.contains(key) {
            Who::Pilot { id, name: p.name }
        } else {
            Who::Not { name: p.name }
        }
    }

    /// Requests about this pilot that aren't through here yet.
    pub fn open(&self, id: &Id, now: u64) -> Vec<Open> {
        let Some((p, _)) = self.view(id, now) else {
            return Vec::new();
        };
        let mut open = p.open;
        open.retain(|o| !self.stops.contains_key(&o.ask));
        open
    }

    /// The pilot says himself that a request isn't his. No database needed.
    pub fn stop(&mut self, s: &Signed) -> bool {
        let Deed::Stop(ask) = s.deed else {
            return false;
        };
        let Some(p) = self.book.pilots.get(&s.pilot) else {
            return false;
        };
        // As it was when the request came: it may have gone through since.
        let open = p.open.iter().any(|o| o.ask == ask);
        let turn = p.turns.iter().find(|t| t.0 == ask);
        let state = match turn {
            Some(t) => &t.1,
            None if open => &p.state,
            None => return false,
        };
        let good = may_stop(&self.book.id, s, state);
        if good {
            self.stops.insert(ask, s.clone());
        }
        good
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

    /// (With the book already in.)
    pub fn remember(&mut self, data: &[u8]) -> Option<()> {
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
            self.stop(&s);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
