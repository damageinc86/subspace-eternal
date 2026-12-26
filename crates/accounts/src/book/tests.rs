use super::*;
use net::player::{random, Key};

const DAY: u64 = 24 * 3600;

fn key() -> Key {
    Key::from_seed(&random().unwrap())
}

struct World {
    db: Key,
    book: Book,
    now: u64,
    all: Vec<Entry>,
}

/// A pilot with his master key and computer.
struct Dave {
    id: Id,
    master: Key,
    pc: Key,
}

impl World {
    fn new() -> World {
        let db = key();
        World {
            book: Book::new(db.id()),
            db,
            now: 1_000_000,
            all: Vec::new(),
        }
    }
    fn last(&self, p: &Id) -> Hash {
        self.book.pilots.get(p).map_or([0; 32], |p| p.last)
    }
    fn sign(&self, p: Id, deed: Deed, keys: &[&Key]) -> Signed {
        Signed::new(&self.book.id, p, self.last(&p), deed, keys)
    }
    fn put(&mut self, s: Signed) -> Result<Hash, String> {
        let e = self.book.write(&self.db, s, self.now)?;
        self.all.push(e.clone());
        Ok(e.hash())
    }
    fn act(&mut self, p: Id, deed: Deed, keys: &[&Key]) -> Result<Hash, String> {
        self.put(self.sign(p, deed, keys))
    }
    fn dave(&mut self, name: &str) -> Dave {
        let (master, pc) = (key(), key());
        let deed = Deed::Register {
            name: name.into(),
            master: master.id(),
            recovery: true,
        };
        self.act(pc.id(), deed, &[&master, &pc]).unwrap();
        Dave {
            id: pc.id(),
            master,
            pc,
        }
    }
    fn ask(&mut self, p: Id, by: By, device: &Key, master: &Key) -> Result<Hash, String> {
        let deed = Deed::Ask {
            by,
            master: master.id(),
            device: device.id(),
        };
        self.act(p, deed, &[device, master])
    }
    fn state(&self, p: &Id) -> State {
        self.book.pilot(p, self.now).unwrap().state
    }
    /// A zone that has all of it so far.
    fn zone(&self) -> Copy {
        let mut c = Copy::new(self.book.id);
        for e in &self.all {
            c.add(e, self.now).unwrap();
        }
        c.caught_up = true;
        c
    }
}

fn is(c: &Copy, k: &Key, now: u64) -> bool {
    matches!(c.who(&k.id(), now), Who::Pilot { .. })
}

#[test]
fn a_name_belongs_to_the_first() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let (m, pc) = (key(), key());
    let mut again = |name: &str, m: &Key, pc: &Key| {
        let deed = Deed::Register {
            name: name.into(),
            master: m.id(),
            recovery: false,
        };
        w.act(pc.id(), deed, &[m, pc])
    };
    assert_eq!(again("DAVE", &m, &pc), Err(NAME_TAKEN.into()));
    for bad in [
        "",
        " Dave",
        "a  b",
        "^Ace",
        "a:b",
        "Dav\u{e9}",
        &"x".repeat(24),
    ] {
        assert!(again(bad, &m, &pc).is_err(), "{bad}");
    }
    assert!(
        again("Other", &m, &d.pc).is_err(),
        "one computer, one pilot"
    );
    assert!(again("Ace", &m, &pc).is_ok());
    assert_eq!(w.book.named("dave"), Some(d.id));
    assert_eq!(w.book.names_like("a", 9), [pc.id()]);
}

#[test]
fn only_the_password_adds_a_computer() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let (thief, new) = (key(), key());
    let deed = Deed::Device(new.id());
    assert!(w.act(d.id, deed.clone(), &[&d.pc, &new]).is_err());
    assert!(w.act(d.id, deed.clone(), &[&thief, &new]).is_err());
    let signed = w.sign(d.id, deed, &[&d.master, &new]);
    assert!(w.put(signed.clone()).is_ok());
    assert!(w.put(signed).is_err(), "the same again");
    assert!(is(&w.zone(), &new, w.now));
}

#[test]
fn a_stolen_computer_is_removed_at_once() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let laptop = key();
    let deed = Deed::Device(laptop.id());
    w.act(d.id, deed, &[&d.master, &laptop]).unwrap();
    // Before that, the thief asked for a new password.
    let evil = key();
    w.ask(d.id, By::Device, &d.pc, &evil).unwrap();
    let m2 = key();
    let deed = Deed::Renew {
        master: m2.id(),
        keep: vec![laptop.id()],
    };
    w.act(d.id, deed, &[&d.master, &m2]).unwrap();
    let z = w.zone();
    // (It is even the computer his id comes from.)
    let not = Who::Not {
        name: "Dave".into(),
    };
    assert_eq!(z.who(&d.pc.id(), w.now), not);
    assert!(is(&z, &laptop, w.now));
    w.now += 30 * DAY;
    assert_eq!(w.state(&d.id).master, m2.id(), "his request is gone too");
    assert!(w.ask(d.id, By::Device, &d.pc, &evil).is_err());
    let deed = Deed::Device(key().id());
    assert!(
        w.act(d.id, deed, &[&d.master, &evil]).is_err(),
        "old password"
    );
}

#[test]
fn without_the_password_it_takes_a_week_and_can_be_stopped() {
    for by in [By::Device, By::Email] {
        let mut w = World::new();
        let d = w.dave("Dave");
        let new = key();
        let pc = if by == By::Device { &d.pc } else { &key() };
        let ask = w.ask(d.id, by, pc, &new).unwrap();
        let mut z = w.zone();
        assert_eq!(z.open(&d.id, w.now).len(), 1, "he is warned");
        w.now += WAIT - 1;
        assert_eq!(w.state(&d.id).master, d.master.id());
        assert!(is(&z, &d.pc, w.now));
        // The new key stops nothing, nor does the computer.
        for k in [&new, &d.pc] {
            assert!(w.act(d.id, Deed::Stop(ask), &[k]).is_err());
            assert!(!z.stop(&w.sign(d.id, Deed::Stop(ask), &[k])));
        }
        let mut stopped = w.book.clone();
        let stop = w.sign(d.id, Deed::Stop(ask), &[&d.master]);
        stopped.write(&w.db, stop.clone(), w.now).unwrap();
        assert!(z.clone().stop(&stop));
        w.now += 1;
        let p = stopped.pilot(&d.id, w.now).unwrap();
        assert_eq!((p.state.master, p.open.len()), (d.master.id(), 0));
        assert_eq!(w.state(&d.id).master, new.id());
        assert!(is(&z, pc, w.now));
        assert_eq!(is(&z, &d.pc, w.now), by == By::Device);
        assert!(w.act(d.id, Deed::Stop(ask), &[&d.master]).is_err(), "late");
    }
}

#[test]
fn who_never_allowed_email_isnt_recovered() {
    let mut w = World::new();
    let d = w.dave("Dave");
    w.act(d.id, Deed::Recovery(false), &[&d.master]).unwrap();
    assert!(w.ask(d.id, By::Email, &key(), &key()).is_err());
    assert!(w.act(d.id, Deed::Recovery(true), &[&d.pc]).is_err());
}

#[test]
fn the_database_cant_hurry_or_hide() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let mut z = w.zone();
    // The owner of the database takes the pilot, and says it was long ago.
    let (evil, pc) = (key(), key());
    let began = w.now;
    let ask = w.ask(d.id, By::Email, &pc, &evil).unwrap();
    w.now += WAIT;
    let laptop = key();
    let deed = Deed::Device(laptop.id());
    w.act(d.id, deed, &[&evil, &laptop]).unwrap();
    for e in &w.all[1..] {
        z.add(e, w.now).unwrap();
    }
    assert!(is(&z, &d.pc, w.now), "the zone has only just heard of it");
    assert!(!is(&z, &pc, w.now) && !is(&z, &laptop, w.now));
    // A warned pilot tells the zone, whatever the database says.
    let last = z.book.pilots[&d.id].last;
    let stop = Signed::new(&w.book.id, d.id, last, Deed::Stop(ask), &[&d.master]);
    let mut warned = z.clone();
    assert!(warned.stop(&stop));
    // What the zone knows survives a restart.
    let mut back = Copy::new(w.book.id);
    for e in &w.all {
        back.book.add(e).unwrap();
    }
    back.remember(&warned.memory()).unwrap();
    for t in [w.now, w.now + WAIT, w.now + 100 * WAIT] {
        assert!(is(&back, &d.pc, t) && !is(&back, &pc, t) && !is(&back, &laptop, t));
    }
    // Nobody spoke up: after a week it is so.
    assert!(is(&z, &laptop, w.now + WAIT) && !is(&z, &d.pc, w.now + WAIT));
    // A zone that opened today has only the database's word.
    let fresh = w.zone();
    assert!(is(&fresh, &laptop, w.now) && began < w.now);
}

#[test]
fn words_stand_above_the_password() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let words = key();
    // Set with the password, after a week.
    let deed = Deed::Words(words.id());
    w.act(d.id, deed, &[&d.master, &words]).unwrap();
    let new = key();
    let by = |w: &mut World, m: &Key, pc: &Key| {
        let deed = Deed::ByWords {
            master: m.id(),
            device: pc.id(),
        };
        w.act(d.id, deed, &[&words, m, pc])
    };
    assert!(by(&mut w, &new, &d.pc).is_err(), "too early");
    w.now += WAIT;
    // A thief who knows the password locks him out...
    let thief = key();
    let deed = Deed::Renew {
        master: thief.id(),
        keep: vec![],
    };
    w.act(d.id, deed, &[&d.master, &thief]).unwrap();
    // ...can't change the words...
    let his = key();
    let deed = Deed::Words(his.id());
    assert!(w.act(d.id, deed, &[&thief, &his]).is_err());
    // ...and loses the pilot again.
    let pc = key();
    by(&mut w, &new, &pc).unwrap();
    assert_eq!(w.state(&d.id).master, new.id());
    assert_eq!(w.state(&d.id).devices, [pc.id()]);
    // They stop requests too.
    let ask = w.ask(d.id, By::Email, &key(), &key()).unwrap();
    w.act(d.id, Deed::Stop(ask), &[&words]).unwrap();
}

#[test]
fn the_first_of_two_requests_ends_the_other() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let (a, b) = (key(), key());
    w.ask(d.id, By::Email, &key(), &a).unwrap();
    w.now += DAY;
    w.ask(d.id, By::Device, &d.pc, &b).unwrap();
    w.now += 20 * DAY;
    assert_eq!(w.state(&d.id).master, a.id());
    assert!(w.book.pilot(&d.id, w.now).unwrap().open.is_empty());
    // One mailbox can't pile them up.
    for _ in 0..MOST_MAILS {
        w.ask(d.id, By::Email, &key(), &key()).unwrap();
    }
    assert!(w.ask(d.id, By::Email, &key(), &key()).is_err());
}

#[test]
fn a_book_cant_be_changed_or_cut() {
    let mut w = World::new();
    let d = w.dave("Dave");
    w.dave("Ace");
    let deed = Deed::Recovery(false);
    w.act(d.id, deed, &[&d.master]).unwrap();
    let z = w.zone();
    assert_eq!((z.book.count(), z.book.pilots()), (3, 2));
    // Another beginning, a gap, a changed entry, a stranger's signature.
    let mut other = World::new();
    other.dave("Dave");
    let mut c = Copy::new(w.book.id);
    assert!(c.add(&other.all[0], w.now).is_err());
    assert!(c.add(&w.all[1], w.now).is_err());
    let mut e = w.all[0].clone();
    e.time += 1;
    assert!(c.add(&e, w.now).is_err());
    c.add(&w.all[0], w.now).unwrap();
    assert!(c.add(&w.all[0], w.now).is_err(), "twice");
    // The database gives his name away: only in a book of another history.
    let mut fork = World::new();
    fork.db = Key::from_seed(&[1; 32]);
    fork.book = Book::new(fork.db.id());
    let a = fork.dave("Dave");
    let mut z = fork.zone();
    let (mut lie, mut all) = (Book::new(fork.db.id()), Vec::new());
    for _ in 0..2 {
        let (m, pc) = (key(), key());
        let deed = Deed::Register {
            name: if all.is_empty() { "Dave" } else { "Eve" }.into(),
            master: m.id(),
            recovery: true,
        };
        let s = Signed::new(&lie.id, pc.id(), [0; 32], deed, &[&m, &pc]);
        all.push(lie.write(&fork.db, s, fork.now).unwrap());
    }
    assert!(z.add(&all[1], fork.now).is_err());
    assert!(is(&z, &a.pc, fork.now));
}

#[test]
fn a_pilot_brings_what_the_zone_lacks() {
    let mut w = World::new();
    w.dave("Ace");
    let mut z = w.zone();
    let d = w.dave("Dave");
    let laptop = key();
    let deed = Deed::Device(laptop.id());
    w.act(d.id, deed, &[&d.master, &laptop]).unwrap();
    assert_eq!(z.who(&laptop.id(), w.now), Who::Guest);
    let own = &w.all[1..];
    let mut forged = own.to_vec();
    forged[0].time += 5;
    assert_eq!(z.clone().bring(&forged, w.now), 0);
    assert_eq!((z.bring(own, w.now), z.bring(own, w.now)), (2, 0));
    assert!(is(&z, &laptop, w.now));
    for e in own {
        z.add(e, w.now).unwrap();
    }
    assert_eq!((z.book.count(), z.book.early.len()), (3, 0));
    // Two stories about the same number are noticed.
    let mut z = w.zone();
    let next = w.sign(d.id, Deed::Recovery(false), &[&d.master]);
    let e = w.book.clone().write(&w.db, next, w.now).unwrap();
    z.bring(&[e], w.now);
    w.act(d.id, Deed::Recovery(true), &[&d.master]).unwrap();
    assert!(z.add(w.all.last().unwrap(), w.now).is_err());
}

#[test]
fn entries_survive_and_junk_doesnt() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let (m, k) = (key(), key());
    let deeds = [
        Deed::Device(k.id()),
        Deed::Renew {
            master: m.id(),
            keep: vec![d.id, k.id()],
        },
        Deed::Recovery(true),
        Deed::Ask {
            by: By::Email,
            master: m.id(),
            device: k.id(),
        },
        Deed::Words(k.id()),
        Deed::Stop([4; 32]),
        Deed::ByWords {
            master: m.id(),
            device: k.id(),
        },
    ];
    let mut all = w.all.clone();
    for deed in deeds {
        let mut e = w.all[0].clone();
        e.signed = w.sign(d.id, deed, &[&m, &k, &d.pc]);
        all.push(e);
    }
    let mut rng = net::memory::Rng(5);
    for e in all {
        let b = e.write(W(Vec::new())).0;
        assert!(b.len() < MAX_ENTRY);
        let mut r = R(&b);
        assert_eq!(Entry::read(&mut r), Some(e));
        assert!(r.0.is_empty());
        for n in 0..b.len() {
            assert_eq!(Entry::read(&mut R(&b[..n])), None);
        }
        for _ in 0..500 {
            let mut b = b.clone();
            let i = rng.below(b.len() as u32) as usize;
            b[i] = rng.below(256) as u8;
            let _ = Entry::read(&mut R(&b));
        }
    }
}
