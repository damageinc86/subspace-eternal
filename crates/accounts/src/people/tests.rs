use super::*;
use crate::book::{Deed, WAIT};
use crate::desk::effort_for;
use crate::lock::{new_seed, work};
use std::path::PathBuf;

pub(crate) const T: u64 = 1_800_000_000;
pub(crate) const MARK: Id = [7; 32];

fn key() -> Key {
    Key::from_seed(&new_seed().unwrap())
}

/// A pilot with his keys.
pub(crate) struct Me {
    pub pc: Key,
    pub master: Key,
    pub mark: Id,
    pub work: u64,
    pub start: Step,
}

impl Me {
    pub fn new(mark: Id, name: &str) -> Me {
        let (pc, master) = (key(), key());
        let deed = Deed::Register {
            name: name.into(),
            master: master.id(),
            recovery: false,
        };
        Me {
            start: Step::new(&mark, pc.id(), [0; 32], deed, &[&master, &pc], None),
            work: work(&effort_for(&mark, &pc.id(), name)),
            pc,
            master,
            mark,
        }
    }

    pub fn id(&self) -> Id {
        self.pc.id()
    }

    pub fn begin(&self, p: &mut People, now: u64) {
        p.add(self.mark, self.work, &self.start, now).unwrap();
    }

    pub fn does(&self, p: &People, deed: Deed, keys: &[&Key]) -> Step {
        let last = p.story(&self.id()).unwrap().face().last;
        Step::new(&self.mark, self.id(), last, deed, keys, Some(&self.pc))
    }

    /// Another password, at this directory.
    pub fn renew(&mut self, p: &mut People, now: u64) {
        let new = key();
        let deed = Deed::Renew {
            master: new.id(),
            keep: vec![self.id()],
        };
        let s = self.does(p, deed, &[&self.master, &new]);
        p.add(self.mark, 0, &s, now).unwrap();
        self.master = new;
    }

    pub fn rename(&self, p: &mut People, name: &str, now: u64) {
        let work = work(&effort_for(&self.mark, &self.id(), name));
        let name = name.into();
        let s = self.does(p, Deed::Rename { name, work }, &[&self.master]);
        p.add(self.mark, 0, &s, now).unwrap();
    }
}

fn secret(n: u8, coded: bool) -> Secret {
    Secret {
        upload: vec![n; 40],
        locked: vec![n; 60],
        coded,
    }
}

fn place(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sse-people-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d.join("pilots.bin")
}

fn give(from: &People, to: &mut People, id: &Id, now: u64) -> Change {
    let b = from.parcel(id).unwrap().write();
    to.take(&Parcel::read(&b).unwrap(), Word::None, now)
        .unwrap()
}

#[test]
fn whoever_was_known_first_keeps_the_name() {
    let (mut a, mut b) = (People::new(), People::new());
    let (x, y) = (Me::new(MARK, "Dave"), Me::new([8; 32], "dave"));
    x.begin(&mut a, T);
    y.begin(&mut b, T);
    // Two groups meet.
    give(&a, &mut b, &x.id(), T + 9);
    give(&b, &mut a, &y.id(), T + 9);
    assert_eq!(a.named("DAVE"), Some(x.id()));
    assert_eq!(b.named("Dave"), Some(y.id()));
    assert_eq!(a.shown(&y.id()).unwrap(), "dave~2");
    assert_eq!(b.shown(&x.id()).unwrap(), "Dave~2");
    assert_eq!(
        a.sums(true),
        b.sums(true),
        "they know the same all the same"
    );
    // One takes another name: then the other has his everywhere.
    y.rename(&mut b, "Rex", T + 20);
    give(&b, &mut a, &y.id(), T + 20);
    assert_eq!(a.shown(&y.id()).unwrap(), "Rex");
    assert_eq!(b.named("rex"), Some(y.id()));
    assert!(!a.clashes(&x.id()) && !b.clashes(&x.id()));
    assert_eq!(b.shown(&x.id()).unwrap(), "Dave");
    assert_eq!(b.named("dave"), Some(x.id()));
}

#[test]
fn nobody_takes_names_without_the_work() {
    let (mut a, mut b) = (People::new(), People::new());
    let mut me = Me::new(MARK, "Dave");
    let work = std::mem::take(&mut me.work);
    me.begin(&mut a, T);
    assert!(a.parcel(&me.id()).is_none() && a.sums(true) == b.sums(true));
    let mut p = Parcel::only(a.story(&me.id()).unwrap().told());
    assert!(b.take(&p, Word::None, T).is_err() && b.is_empty());
    p.told.work = work;
    assert!(b.take(&p, Word::None, T).unwrap().news);
    // At home it can be done later: nothing else changes.
    assert!(a.take(&p, Word::None, T).unwrap().news);
    assert_eq!(a.sums(true), b.sums(true));
}

#[test]
fn nobody_swaps_a_password() {
    let (mut a, mut b) = (People::new(), People::new());
    let mut me = Me::new(MARK, "Dave");
    let id = me.id();
    me.begin(&mut a, T);
    give(&a, &mut b, &id, T);
    let s = Sealed::new(&id, &me.master, secret(1, true));
    assert!(a.seal(&id, s.clone(), T).unwrap());
    // Without a pilot code in it it isn't for others.
    let bare = Sealed::new(&id, &me.master, secret(2, false));
    assert!(!a.seal(&id, bare, T).unwrap());
    let mut bad = s.clone();
    bad.secret.locked[3] ^= 1;
    assert!(!b.seal(&id, bad, T).unwrap());
    let other = Sealed::new(&id, &key(), secret(3, true));
    assert!(!b.seal(&id, other, T).unwrap());
    // Two in his own hand: the same one everywhere.
    assert!(b
        .seal(&id, Sealed::new(&id, &me.master, secret(4, true)), T)
        .unwrap());
    give(&a, &mut b, &id, T);
    give(&b, &mut a, &id, T);
    assert_eq!(a.sealed(&id), b.sealed(&id));
    assert_eq!(a.sealed(&id).len(), 1);
    // A new password: the old one's goes.
    me.renew(&mut a, T + 5);
    assert!(a.sealed(&id).is_empty());
    give(&a, &mut b, &id, T + 5);
    assert_eq!(a.sums(true), b.sums(true));
}

#[test]
fn all_is_there_after_a_new_start() {
    let at = place("again");
    let mut others = People::new();
    let (mut x, y) = (Me::new(MARK, "Dave"), Me::new(MARK, "Ann"));
    x.begin(&mut others, T);
    let (mut p, wrong) = People::open(&at).unwrap();
    assert!(wrong.is_none());
    y.begin(&mut p, T);
    y.rename(&mut p, "Eve", T + 1);
    give(&others, &mut p, &x.id(), T + 2);
    x.renew(&mut others, T + 3);
    p.seal(&y.id(), Sealed::new(&y.id(), &y.master, secret(1, true)), T)
        .unwrap();
    let c = give(&others, &mut p, &x.id(), T + 4);
    assert!(c.news);
    let seen = |p: &People| {
        let mut all: Vec<_> = (p.ids())
            .map(|id| (p.shown(id), p.story(id).cloned(), p.sealed(id).to_vec()))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        format!("{all:?}")
    };
    let (was, sums) = (seen(&p), p.sums(true).clone());
    drop(p);
    let (p, wrong) = People::open(&at).unwrap();
    assert!(wrong.is_none(), "{wrong:?}");
    assert_eq!(seen(&p), was);
    assert_eq!(p.sums(true), &sums);
    assert_eq!(p.named("ann"), Some(y.id()));
    drop(p);
    // The power went while something was written.
    let b = std::fs::read(&at).unwrap();
    std::fs::write(&at, &b[..b.len() - 7]).unwrap();
    let (p, _) = People::open(&at).unwrap();
    assert_eq!(p.len(), 2);
    let _ = std::fs::remove_dir_all(at.parent().unwrap());
}

/// Who gives way, on the disk too.
#[test]
fn the_end_that_gave_way_is_gone_from_the_file() {
    let at = place("way");
    let x = Me::new(MARK, "Dave");
    let (mut p, _) = People::open(&at).unwrap();
    let mut q = People::new();
    x.begin(&mut p, T);
    x.begin(&mut q, T);
    // Here without naming the computer, there with it, and another name.
    let n = work(&effort_for(&MARK, &x.id(), "Rex"));
    let deed = Deed::Rename {
        name: "Rex".into(),
        work: n,
    };
    let last = p.story(&x.id()).unwrap().face().last;
    let s = Step::new(&MARK, x.id(), last, deed, &[&x.master], None);
    p.add(MARK, 0, &s, T + 1).unwrap();
    assert_eq!(p.named("rex"), Some(x.id()));
    x.rename(&mut q, "Max", T + 1);
    let c = give(&q, &mut p, &x.id(), T + 2);
    assert_eq!(c.took.lost.len(), 1);
    assert_eq!((p.named("rex"), p.named("max")), (None, Some(x.id())));
    drop(p);
    let (p, wrong) = People::open(&at).unwrap();
    assert!(wrong.is_none());
    assert_eq!((p.named("rex"), p.named("max")), (None, Some(x.id())));
    assert_eq!(p.sums(true), q.sums(true));
    let _ = std::fs::remove_dir_all(at.parent().unwrap());
}

/// A directory that was switched off hears of a request that has counted
/// long since.
#[test]
fn whoever_was_off_needs_not_wait_again() {
    let (mut a, mut b, mut c) = (People::new(), People::new(), People::new());
    let me = Me::new(MARK, "Dave");
    let id = me.id();
    for p in [&mut a, &mut b, &mut c] {
        me.begin(p, T);
    }
    let new = key();
    let deed = Deed::Ask {
        by: crate::book::By::Device,
        master: new.id(),
        device: id,
    };
    let last = a.story(&id).unwrap().face().last;
    let ask = Step::new(&MARK, id, last, deed, &[&me.pc, &new], None);
    a.add(MARK, 0, &ask, T + 100).unwrap();
    let last = a.story(&id).unwrap().face().last;
    let count = Step::new(&MARK, id, last, Deed::Count(ask.link()), &[&me.pc], None);
    a.add(MARK, 0, &count, T + 100 + WAIT).unwrap();
    let p = a.parcel(&id).unwrap();
    let now = T + 200 + WAIT;
    // (`b` was off, `c` wasn't: somebody makes that up.)
    let off = Word::Good {
        from: T + 50,
        to: now,
    };
    assert_eq!(b.take(&p, off, now).unwrap().took.news, 2);
    let on = Word::Good {
        from: now - 5,
        to: now,
    };
    let t = c.take(&p, on, now).unwrap().took;
    assert_eq!((t.news, t.waits), (1, Some(now + WAIT)));
}
