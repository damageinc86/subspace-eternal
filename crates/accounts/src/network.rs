//! One network of directories (owner, 2026-12-28; design:
//! `docs/superpowers/specs/2026-12-28-directory-cluster-design.md`). It is known by
//! the key of the directory that began it. All that belong to it stand in a line, in
//! the order they came; each place names the one before and is signed, so nobody can
//! put himself further ahead.

use crate::book::Hash;
use net::cert::sha256;
use net::directory::{plain, MAX_NAME};
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, Proof};

/// Directories in one network at most; and entries of its line (another name is
/// one, too).
pub const MOST: usize = 50;
const ENTRIES: usize = 250;
/// Bytes of all of it.
pub const LONGEST: usize = 60_000;

/// Who began it, and whether it is for trying things out: such a one can be thrown
/// away, and no game takes it for the real one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Founding {
    id: Id,
    test: bool,
    at: u64,
    sig: Proof,
}

/// A directory came, or is called something else.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    key: Id,
    name: String,
    at: u64,
    sig: Proof,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    founding: Founding,
    line: Vec<Entry>,
}

/// One of the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: Id,
    pub name: String,
    /// Since when, by the clock of who wrote it.
    pub since: u64,
}

fn founding_words(id: &Id, test: bool, at: u64) -> Vec<u8> {
    let w = W(b"subspace-eternal: I begin a network of directories\0".to_vec());
    w.raw(id).u8(u8::from(test)).u64(at).0
}

fn entry_words(before: &Hash, key: &Id, name: &str, at: u64) -> Vec<u8> {
    let w = W(b"subspace-eternal: next in the line of directories\0".to_vec());
    w.raw(before).raw(key).text(name).u64(at).0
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
            line: Vec::new(),
        };
        n.add(key, &id, name, now);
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

    /// Entries of its line: it only grows.
    pub fn length(&self) -> usize {
        self.line.len()
    }

    /// Who writes the line.
    pub fn leader(&self) -> Id {
        self.founding.id
    }

    /// So nobody mixes up two of them: "3FA9-12C4".
    pub fn short(&self) -> String {
        short(&self.founding.id)
    }

    fn head(&self) -> Hash {
        self.head_at(self.line.len())
    }

    fn head_at(&self, n: usize) -> Hash {
        match n.checked_sub(1) {
            Some(i) => sha256(&self.line[i].sig),
            None => sha256(&self.founding.sig),
        }
    }

    /// The line, the first one first.
    pub fn members(&self) -> Vec<Member> {
        let mut out: Vec<Member> = Vec::new();
        for e in &self.line {
            match out.iter_mut().find(|m| m.key == e.key) {
                Some(m) => m.name.clone_from(&e.name),
                None => out.push(Member {
                    key: e.key,
                    name: e.name.clone(),
                    since: e.at,
                }),
            }
        }
        out
    }

    /// Counted from 1.
    pub fn place(&self, key: &Id) -> Option<usize> {
        let i = self.members().iter().position(|m| m.key == *key);
        i.map(|i| i + 1)
    }

    pub fn is_called(&self, key: &Id) -> Option<String> {
        let mut all = self.members().into_iter();
        all.find(|m| m.key == *key).map(|m| m.name)
    }

    /// By its leader: this one comes to the end of the line, or has another name
    /// now. `false`: there is no room, or nothing is new.
    pub fn add(&mut self, by: &Key, key: &Id, name: &str, now: u64) -> bool {
        let name = plain(name, MAX_NAME);
        let known = self.is_called(key);
        let full = known.is_none() && self.members().len() >= MOST;
        // (New names don't use up the room of new directories.)
        let last = if known.is_some() {
            ENTRIES - MOST
        } else {
            ENTRIES
        };
        if by.id() != self.leader()
            || known.as_ref() == Some(&name)
            || full
            || self.line.len() >= last
        {
            return false;
        }
        let sig = by.sign_words(&entry_words(&self.head(), key, &name, now));
        self.line.push(Entry {
            key: *key,
            name,
            at: now,
            sig,
        });
        true
    }

    /// The same network as somebody else has it. `Ok(true)`: it went on there.
    pub fn take(&mut self, other: Network) -> bool {
        let goes_on = other.founding == self.founding
            && other.line.len() > self.line.len()
            && other.line.starts_with(&self.line);
        if goes_on {
            *self = other;
        }
        goes_on
    }

    pub fn write(&self) -> Vec<u8> {
        let f = &self.founding;
        let w = W(vec![1])
            .raw(&f.id)
            .u8(u8::from(f.test))
            .u64(f.at)
            .raw(&f.sig);
        w.list(&self.line, |w, e| {
            w.raw(&e.key).text(&e.name).u64(e.at).raw(&e.sig)
        })
        .0
    }

    /// Only one in which every hand is real.
    pub fn read(b: &[u8]) -> Option<Network> {
        let mut r = R(b);
        r.u8().filter(|v| *v == 1)?;
        let founding = Founding {
            id: r.take()?,
            test: r.flag()?,
            at: r.u64()?,
            sig: r.take()?,
        };
        let line = r.list(|r| {
            Some(Entry {
                key: r.take()?,
                name: r.text(MAX_NAME)?,
                at: r.u64()?,
                sig: r.take()?,
            })
        })?;
        let n = Network { founding, line };
        (r.0.is_empty() && n.is_real()).then_some(n)
    }

    fn is_real(&self) -> bool {
        let f = &self.founding;
        let began = signed_words(&f.id, &founding_words(&f.id, f.test, f.at), &f.sig);
        let good = |(i, e): (usize, &Entry)| {
            let words = entry_words(&self.head_at(i), &e.key, &e.name, e.at);
            plain(&e.name, MAX_NAME) == e.name && signed_words(&f.id, &words, &e.sig)
        };
        began
            && self.line.len() <= ENTRIES
            && self.line.first().is_some_and(|e| e.key == f.id)
            && self.line.iter().enumerate().all(good)
            && self.members().len() <= MOST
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

    #[test]
    fn the_line_is_in_the_order_they_came() {
        let (a, b, c) = (key(1), key(2), key(3));
        let mut n = Network::begin(&a, true, "First", 10);
        assert!(n.add(&a, &b.id(), "Second", 20) && n.add(&a, &c.id(), "Third", 30));
        assert!(!n.add(&a, &b.id(), "Second", 40), "nothing new");
        assert!(n.add(&a, &b.id(), "Other", 50));
        let all: Vec<_> = n.members().into_iter().map(|m| (m.name, m.since)).collect();
        let want = [("First", 10), ("Other", 20), ("Third", 30)];
        assert_eq!(all, want.map(|(n, t)| (n.to_owned(), t)));
        assert_eq!((n.place(&b.id()), n.place(&key(9).id())), (Some(2), None));
        assert_eq!(Network::read(&n.write()), Some(n));
    }

    #[test]
    fn nobody_else_writes_in_it() {
        let (a, b) = (key(1), key(2));
        let mut n = Network::begin(&a, false, "First", 10);
        assert!(!n.add(&b, &b.id(), "Me", 20), "not its leader");
        let was = n.clone();
        n.add(&a, &b.id(), "Second", 20);
        let good = n.write();
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 1;
            assert_eq!(Network::read(&bad), None, "byte {i}");
        }
        // It only goes on; another one is another one.
        let mut x = was.clone();
        assert!(x.take(n.clone()) && x == n);
        assert!(!x.take(was) && x == n);
        assert!(!x.take(Network::begin(&b, false, "First", 10)));
        let mut fork = Network::begin(&a, false, "First", 10);
        fork.add(&a, &key(3).id(), "Third", 20);
        fork.add(&a, &b.id(), "Second", 20);
        assert!(!x.take(fork));
    }

    #[test]
    fn it_has_an_end() {
        let a = key(1);
        let mut n = Network::begin(&a, true, "A", 1);
        for i in 0..1000u64 {
            n.add(&a, &a.id(), &format!("{:032}", i), 1);
        }
        for i in 0..255 {
            n.add(&a, &[i; 32], &"n".repeat(32), 1);
        }
        assert_eq!(n.members().len(), MOST);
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
