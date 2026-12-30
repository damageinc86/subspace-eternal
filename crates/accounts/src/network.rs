//! One network of directories (owner, 2026-12-28; design:
//! `docs/superpowers/specs/2026-12-28-directory-cluster-design.md`). It is known by
//! the key of the directory that began it. All that belong to it stand in a line, in
//! the order they came. The first one leads: it gives out new names and writes the
//! line. When it is gone, the next one that is there stands in for it and gives out
//! names; it keeps its place. Only after a week that one writes that it leads now, and
//! those before it go to the end. Each entry names the one before and is signed, so
//! nobody can put himself further ahead unseen.

use crate::book::Hash;
use net::cert::sha256;
use net::directory::{plain, MAX_NAME};
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, Proof};

/// Directories in one network at most; entries of its line; and those only for who
/// leads.
pub const MOST: usize = 50;
const ENTRIES: usize = 300;
const FOR_LEADING: usize = 100;
/// Bytes of all of it.
pub const LONGEST: usize = 60_000;
/// So long (seconds) nobody hears of the leader, then the next one stands in for it. In
/// a test network its owners may shorten that, and [`STAY`].
pub const WAIT: u32 = 900;
pub const SHORTEST: u32 = 60;
/// So long it keeps its place: a power cut or a holiday takes nothing away from anybody
/// (owner, 2026-12-29).
pub const STAY: u32 = 7 * 24 * 3600;
pub const SHORTEST_STAY: u32 = 120;

/// Who began it, and whether it is for trying things out: such a one can be thrown
/// away, and no game takes it for the real one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Founding {
    id: Id,
    test: bool,
    at: u64,
    sig: Proof,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// It came, or is called something else.
    Named(Id, String),
    /// It leads now. `true`: because an owner said so, in a test network.
    Leads(Id, bool),
    /// It was away for so long that it doesn't count any more.
    Gone(Id),
    /// [`WAIT`], in a test network.
    Wait(u32),
    /// [`STAY`], in a test network.
    Stay(u32),
    /// This pilot doesn't keep others from his name any more, in a test network.
    Release(Id),
}

impl What {
    fn write(&self, w: W) -> W {
        match self {
            What::Named(k, n) => w.u8(1).raw(k).text(n),
            What::Leads(k, will) => w.u8(2).raw(k).u8(u8::from(*will)),
            What::Gone(k) => w.u8(3).raw(k),
            What::Wait(s) => w.u8(4).u32(*s),
            What::Stay(s) => w.u8(5).u32(*s),
            What::Release(k) => w.u8(6).raw(k),
        }
    }

    fn read(r: &mut R) -> Option<What> {
        Some(match r.u8()? {
            1 => What::Named(r.take()?, r.text(MAX_NAME)?),
            2 => What::Leads(r.take()?, r.flag()?),
            3 => What::Gone(r.take()?),
            4 => What::Wait(r.u32()?),
            5 => What::Stay(r.u32()?),
            6 => What::Release(r.take()?),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    what: What,
    at: u64,
    /// Of who leads (of one that says it leads now: its own).
    sig: Proof,
}

/// One of the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: Id,
    pub name: String,
    /// Since when, by the clock of who wrote it.
    pub since: u64,
}

/// How it is after some of the entries.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Now {
    line: Vec<Member>,
    wait: u32,
    stay: u32,
    released: Vec<Id>,
}

impl Now {
    fn place(&self, key: &Id) -> Option<usize> {
        self.line.iter().position(|m| m.key == *key)
    }

    /// Whose hand must be under this one. `None`: it can't come here.
    fn signer(&self, founding: &Founding, what: &What) -> Option<Id> {
        let first = self.line.first().map_or(founding.id, |m| m.key);
        match what {
            What::Named(k, n) => {
                let new = self.place(k).is_none();
                let fits = plain(n, MAX_NAME) == *n && !(new && self.line.len() >= MOST);
                let begins = !self.line.is_empty() || *k == founding.id;
                (fits && begins).then_some(first)
            }
            What::Leads(k, will) => {
                let next = self.place(k).is_some_and(|i| i > 0);
                (next && (founding.test || !will)).then_some(*k)
            }
            What::Gone(k) => self.place(k).filter(|i| *i > 0).map(|_| first),
            What::Wait(s) => (founding.test && (SHORTEST..=WAIT).contains(s)).then_some(first),
            What::Stay(s) => (founding.test && (SHORTEST_STAY..=STAY).contains(s)).then_some(first),
            What::Release(_) => founding.test.then_some(first),
        }
    }

    fn go_on(&mut self, e: &Entry) {
        match &e.what {
            What::Named(k, n) => match self.place(k) {
                Some(i) => self.line[i].name.clone_from(n),
                None => self.line.push(Member {
                    key: *k,
                    name: n.clone(),
                    since: e.at,
                }),
            },
            What::Leads(k, _) => {
                let i = self.place(k).unwrap_or(0);
                self.line.rotate_left(i);
            }
            What::Gone(k) => self.line.retain(|m| m.key != *k),
            What::Wait(s) => self.wait = *s,
            What::Stay(s) => self.stay = *s,
            What::Release(k) if !self.released.contains(k) => self.released.push(*k),
            What::Release(_) => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    founding: Founding,
    entries: Vec<Entry>,
    now: Now,
}

/// Two lines of one network that went on in their own ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parted {
    /// Who leads in the one and in the other.
    pub ours: Id,
    pub theirs: Id,
    /// Theirs stood before ours where they parted.
    pub theirs_is_older: bool,
    /// When they parted, by entries.
    pub at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beside {
    /// Nothing new there.
    Old,
    /// It just goes on.
    New,
    Parted(Parted),
}

fn founding_words(id: &Id, test: bool, at: u64) -> Vec<u8> {
    let w = W(b"subspace-eternal: I begin a network of directories\0".to_vec());
    w.raw(id).u8(u8::from(test)).u64(at).0
}

fn entry_words(before: &Hash, what: &What, at: u64) -> Vec<u8> {
    let w = W(b"subspace-eternal: next in the line of directories\0".to_vec());
    what.write(w.raw(before)).u64(at).0
}

impl Network {
    pub fn begin(key: &Key, test: bool, name: &str, now: u64) -> Network {
        let id = key.id();
        let mut n = Network {
            founding: Founding {
                id,
                test,
                at: now,
                sig: key.sign_words(&founding_words(&id, test, now)),
            },
            entries: Vec::new(),
            now: Now {
                line: Vec::new(),
                wait: WAIT,
                stay: STAY,
                released: Vec::new(),
            },
        };
        n.write_down(key, What::Named(id, plain(name, MAX_NAME)), now);
        n
    }

    pub fn id(&self) -> Id {
        self.founding.id
    }

    pub fn is_test(&self) -> bool {
        self.founding.test
    }

    /// The older one of two is the smaller.
    pub fn age(&self) -> (u64, Id) {
        (self.founding.at, self.founding.id)
    }

    /// Of its last entry: two with the same are the same.
    pub fn head(&self) -> Hash {
        self.head_at(self.entries.len())
    }

    fn head_at(&self, n: usize) -> Hash {
        match n.checked_sub(1) {
            Some(i) => sha256(&self.entries[i].sig),
            None => sha256(&self.founding.sig),
        }
    }

    pub fn leader(&self) -> Id {
        self.now.line.first().map_or(self.founding.id, |m| m.key)
    }

    /// So nobody mixes up two of them: "3FA9-12C4".
    pub fn short(&self) -> String {
        short(&self.founding.id)
    }

    /// The line, the one that leads first.
    pub fn members(&self) -> &[Member] {
        &self.now.line
    }

    /// Until the next one stands in for who leads, in seconds.
    pub fn wait(&self) -> u32 {
        self.now.wait
    }

    /// Until it leads for good.
    pub fn stay(&self) -> u32 {
        self.now.stay
    }

    /// Pilots who keep nobody from their name (test networks).
    pub fn released(&self) -> &[Id] {
        &self.now.released
    }

    /// Since when who leads does.
    pub fn led_since(&self) -> u64 {
        let mut all = self.entries.iter().rev();
        let last = all.find(|e| matches!(e.what, What::Leads(..)));
        last.map_or(self.founding.at, |e| e.at)
    }

    /// Counted from 1.
    #[cfg(test)]
    pub fn place(&self, key: &Id) -> Option<usize> {
        self.now.place(key).map(|i| i + 1)
    }

    pub fn is_called(&self, key: &Id) -> Option<&str> {
        self.now.place(key).map(|i| &self.now.line[i].name[..])
    }

    /// `false`: that can't be, or there is no more room.
    pub fn write_down(&mut self, by: &Key, what: What, now: u64) -> bool {
        let room = match what {
            What::Leads(..) => ENTRIES,
            _ => ENTRIES - FOR_LEADING,
        };
        if self.now.signer(&self.founding, &what) != Some(by.id()) || self.entries.len() >= room {
            return false;
        }
        let sig = by.sign_words(&entry_words(&self.head(), &what, now));
        let e = Entry { what, at: now, sig };
        self.now.go_on(&e);
        self.entries.push(e);
        true
    }

    /// Somebody else's line of the same network, compared with ours.
    pub fn beside(&self, other: &Network) -> Beside {
        let both = self.entries.iter().zip(&other.entries);
        let n = both.take_while(|(a, b)| a == b).count();
        if n == other.entries.len() {
            // (Ours goes on. Did somebody else lead since? Then they are parted, too:
            // the old leader may still be there.)
            if n == self.entries.len() || self.leader() == other.leader() {
                return Beside::Old;
            }
        }
        if self.leader() == other.leader() {
            // (One and the same wrote both: a folder that was put back.)
            let longer = (other.entries.len(), other.head()) > (self.entries.len(), self.head());
            return if longer { Beside::New } else { Beside::Old };
        }
        let then = self.at(n);
        let place = |k: &Id| (then.place(k).unwrap_or(usize::MAX), *k);
        let (ours, theirs) = (self.leader(), other.leader());
        let theirs_is_older = place(&theirs) < place(&ours);
        Beside::Parted(Parted {
            ours,
            theirs,
            theirs_is_older,
            at: n,
        })
    }

    /// Who led and was held for gone, when, and how long one had to be gone then, after so
    /// many entries.
    pub fn taken_from(&self, n: usize) -> Vec<(Id, u64, u32)> {
        let mut now = self.at(n);
        let mut all = Vec::new();
        for e in &self.entries[n..] {
            if let (What::Leads(_, false), Some(first)) = (&e.what, now.line.first()) {
                all.push((first.key, e.at, now.stay));
            }
            now.go_on(e);
        }
        all
    }

    /// When an owner said last who is to lead (test networks).
    pub fn willed(&self) -> u64 {
        let all = self.entries.iter().rev();
        let mut all = all.filter(|e| matches!(e.what, What::Leads(_, true)));
        all.next().map_or(0, |e| e.at)
    }

    fn at(&self, n: usize) -> Now {
        let mut now = Now {
            line: Vec::new(),
            wait: WAIT,
            stay: STAY,
            released: Vec::new(),
        };
        self.entries[..n].iter().for_each(|e| now.go_on(e));
        now
    }

    pub fn write(&self) -> Vec<u8> {
        let f = &self.founding;
        let w = W(vec![2]).raw(&f.id).u8(u8::from(f.test));
        w.u64(f.at)
            .raw(&f.sig)
            .list(&self.entries, |w, e| e.what.write(w).u64(e.at).raw(&e.sig))
            .0
    }

    /// Of the first build with networks: nobody has one that counts.
    pub fn is_old(b: &[u8]) -> bool {
        b.first() == Some(&1)
    }

    /// Only one in which every hand is real.
    pub fn read(b: &[u8]) -> Option<Network> {
        let mut r = R(b);
        r.u8().filter(|v| *v == 2)?;
        let founding = Founding {
            id: r.take()?,
            test: r.flag()?,
            at: r.u64()?,
            sig: r.take()?,
        };
        let entries = r.list(|r| {
            Some(Entry {
                what: What::read(r)?,
                at: r.u64()?,
                sig: r.take()?,
            })
        })?;
        let f = &founding;
        let began = signed_words(&f.id, &founding_words(&f.id, f.test, f.at), &f.sig);
        if !r.0.is_empty() || !began || entries.is_empty() || entries.len() > ENTRIES {
            return None;
        }
        let mut n = Network {
            founding,
            entries: Vec::new(),
            now: Now {
                line: Vec::new(),
                wait: WAIT,
                stay: STAY,
                released: Vec::new(),
            },
        };
        for e in entries {
            let by = n.now.signer(&n.founding, &e.what)?;
            if !signed_words(&by, &entry_words(&n.head(), &e.what, e.at), &e.sig) {
                return None;
            }
            n.now.go_on(&e);
            n.entries.push(e);
        }
        Some(n)
    }
}

/// Of a network, or a directory.
pub fn short(id: &Id) -> String {
    let h: String = id[..4].iter().map(|b| format!("{b:02X}")).collect();
    format!("{}-{}", &h[..4], &h[4..])
}

/// "I belong to this network": on its way to the leader, from one to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wish {
    pub network: Id,
    pub key: Id,
    pub name: String,
    pub at: u64,
    sig: Proof,
}

impl Wish {
    fn words(&self) -> Vec<u8> {
        let w = W(b"subspace-eternal: I want to stand in this line\0".to_vec());
        w.raw(&self.network)
            .raw(&self.key)
            .text(&self.name)
            .u64(self.at)
            .0
    }

    pub fn new(key: &Key, network: Id, name: &str, now: u64) -> Wish {
        let mut w = Wish {
            network,
            key: key.id(),
            name: plain(name, MAX_NAME),
            at: now,
            sig: [0; 64],
        };
        w.sig = key.sign_words(&w.words());
        w
    }

    pub fn write(&self) -> Vec<u8> {
        let w = W(Vec::new()).raw(&self.network).raw(&self.key);
        w.text(&self.name).u64(self.at).raw(&self.sig).0
    }

    pub fn read(b: &[u8]) -> Option<Wish> {
        let mut r = R(b);
        let w = Wish {
            network: r.take()?,
            key: r.take()?,
            name: r.text(MAX_NAME)?,
            at: r.u64()?,
            sig: r.take()?,
        };
        (r.0.is_empty() && signed_words(&w.key, &w.words(), &w.sig)).then_some(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> Key {
        Key::from_seed(&[n; 32])
    }

    fn named(k: &Key, n: &str) -> What {
        What::Named(k.id(), n.into())
    }

    /// Of three, in this order.
    fn three() -> (Key, Key, Key, Network) {
        let (a, b, c) = (key(1), key(2), key(3));
        let mut n = Network::begin(&a, true, "First", 10);
        assert!(n.write_down(&a, named(&b, "Second"), 20));
        assert!(n.write_down(&a, named(&c, "Third"), 30));
        (a, b, c, n)
    }

    fn names(n: &Network) -> Vec<&str> {
        n.members().iter().map(|m| &m.name[..]).collect()
    }

    #[test]
    fn the_line_is_in_the_order_they_came() {
        let (a, b, _, mut n) = three();
        assert!(n.write_down(&a, named(&b, "Other"), 50));
        assert_eq!(names(&n), ["First", "Other", "Third"]);
        assert_eq!(n.members()[1].since, 20);
        assert_eq!((n.place(&b.id()), n.place(&key(9).id())), (Some(2), None));
        assert_eq!(Network::read(&n.write()), Some(n));
    }

    #[test]
    fn who_was_gone_goes_to_the_end() {
        let (a, b, c, mut n) = three();
        assert!(n.write_down(&b, What::Leads(b.id(), false), 90));
        assert_eq!(names(&n), ["Second", "Third", "First"]);
        // Both before the third are gone.
        assert!(n.write_down(&a, What::Leads(a.id(), false), 95));
        assert_eq!(names(&n), ["First", "Second", "Third"]);
        assert!(n.write_down(&c, What::Leads(c.id(), false), 99));
        assert_eq!(names(&n), ["Third", "First", "Second"]);
        assert!(
            !n.write_down(&a, named(&key(4), "Fourth"), 99),
            "it leads no more"
        );
        assert!(n.write_down(&c, What::Gone(a.id()), 99));
        assert_eq!(names(&n), ["Third", "Second"]);
        assert_eq!(Network::read(&n.write()), Some(n));
    }

    #[test]
    fn nobody_else_writes_in_it() {
        let (a, b, c, n) = three();
        let mut x = n.clone();
        assert!(!x.write_down(&b, named(&b, "Me"), 20));
        assert!(
            !x.write_down(&b, What::Leads(c.id(), false), 20),
            "for another"
        );
        assert!(!x.write_down(&key(8), What::Leads(key(8).id(), false), 20));
        assert!(!x.write_down(&a, What::Gone(a.id()), 20));
        let good = n.write();
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 1;
            assert_eq!(Network::read(&bad), None, "byte {i}");
        }
        // What only a test network may.
        let mut real = Network::begin(&a, false, "First", 1);
        assert!(real.write_down(&a, named(&b, "Second"), 2));
        assert!(!real.write_down(&b, What::Leads(b.id(), true), 3));
        assert!(!real.write_down(&a, What::Wait(60), 3) && real.wait() == WAIT);
        assert!(x.write_down(&b, What::Leads(b.id(), true), 3) && x.willed() == 3);
        assert!(x.write_down(&b, What::Wait(60), 3) && x.wait() == 60);
        assert!(!x.write_down(&b, What::Wait(5), 3));
        assert!(!real.write_down(&a, What::Stay(120), 3) && real.stay() == STAY);
        assert!(x.write_down(&b, What::Stay(120), 3) && x.stay() == 120);
        assert_eq!(Network::read(&x.write()), Some(x.clone()));
    }

    #[test]
    fn two_lines_are_compared() {
        let (a, b, c, n) = three();
        let mut on = n.clone();
        on.write_down(&a, named(&c, "New"), 40);
        assert_eq!(
            (n.beside(&on), on.beside(&n), n.beside(&n)),
            (Beside::New, Beside::Old, Beside::Old)
        );
        let mut second = n.clone();
        second.write_down(&b, What::Leads(b.id(), false), 90);
        let mut third = n.clone();
        third.write_down(&c, What::Leads(c.id(), false), 91);
        let p = |x: &Network, y: &Network| match x.beside(y) {
            Beside::Parted(p) => (p.ours, p.theirs, p.theirs_is_older, x.taken_from(p.at)),
            o => panic!("{o:?}"),
        };
        assert_eq!(p(&on, &second), (a.id(), b.id(), false, vec![]));
        assert_eq!(
            p(&second, &on),
            (b.id(), a.id(), true, vec![(a.id(), 90, STAY)])
        );
        assert_eq!(
            p(&second, &n),
            (b.id(), a.id(), true, vec![(a.id(), 90, STAY)]),
            "its leader may be there still"
        );
        assert_eq!(p(&n, &second), (a.id(), b.id(), false, vec![]));
        let both = (b.id(), c.id(), false, vec![(a.id(), 90, STAY)]);
        assert_eq!(p(&second, &third), both);
    }

    #[test]
    fn it_has_an_end_but_not_for_leading() {
        let (a, b, _, mut n) = three();
        for i in 0..1000u64 {
            n.write_down(&a, named(&a, &format!("{i:032}")), 1);
        }
        for i in 0..255 {
            n.write_down(&a, What::Named([i; 32], "n".repeat(32)), 1);
        }
        assert!(n.members().len() <= MOST);
        assert!(n.write_down(&b, What::Leads(b.id(), false), 1));
        for _ in 0..100 {
            n.write_down(&a, What::Leads(a.id(), false), 1);
            n.write_down(&b, What::Leads(b.id(), false), 1);
        }
        assert!(n.write().len() <= LONGEST);
        assert!(Network::read(&n.write()).is_some());
    }

    #[test]
    fn a_wish_is_signed() {
        let w = Wish::new(&key(2), key(1).id(), "Second", 5);
        let good = w.write();
        assert_eq!(Wish::read(&good), Some(w));
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 1;
            assert_eq!(Wish::read(&bad), None, "byte {i}");
        }
    }
}
