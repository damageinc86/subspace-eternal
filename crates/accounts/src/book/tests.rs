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
        Ok(e.signed.link())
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
    /// A zone that starts again, with what it remembered beside the book.
    fn again(&self, memory: &[u8]) -> Copy {
        let mut all = self.all.clone();
        let (book, good) = Book::load(self.book.id, &mut all, None);
        assert_eq!(good, all.len());
        Copy::load(book, &all, memory, self.now).0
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
        from: None,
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
            assert!(!z.stop(&w.sign(d.id, Deed::Stop(ask), &[k]), w.now));
        }
        let mut stopped = w.book.clone();
        let stop = w.sign(d.id, Deed::Stop(ask), &[&d.master]);
        stopped.write(&w.db, stop.clone(), w.now).unwrap();
        assert!(z.clone().stop(&stop, w.now));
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
    assert!(warned.stop(&stop, w.now));
    // What the zone knows survives a restart.
    let back = w.again(&warned.memory());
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
    assert_eq!(z.clone().bring(&forged, &w.book.keepers, w.now), 0);
    assert_eq!(
        (
            z.bring(own, &w.book.keepers, w.now),
            z.bring(own, &w.book.keepers, w.now)
        ),
        (2, 0)
    );
    assert!(is(&z, &laptop, w.now));
    for e in own {
        z.add(e, w.now).unwrap();
    }
    assert_eq!((z.book.count(), z.brought.len(), z.fresh.len()), (3, 0, 0));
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

/// (Found by a reviewer: backdated, the request was through at once by the
/// database's clock, and nobody was warned.)
#[test]
fn a_backdated_request_is_warned_of_and_can_be_stopped() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let mut z = w.zone();
    let real = w.now + WAIT + DAY;
    let (evil, pc) = (key(), key());
    let ask = w.ask(d.id, By::Email, &pc, &evil).unwrap();
    z.add(w.all.last().unwrap(), real).unwrap();
    let open = z.open(&d.id, real);
    assert_eq!((open.len(), open[0].due), (1, real + WAIT));
    assert_eq!(z.signed_asks(&d.id, real), w.all[1..]);
    assert!(is(&z, &d.pc, real) && !is(&z, &pc, real));
    let from = Some(real + WAIT);
    let name = "Dave".to_owned();
    assert_eq!(z.who(&pc.id(), real), Who::Not { name, from });
    let stop = Signed::new(&w.book.id, d.id, [0; 32], Deed::Stop(ask), &[&d.master]);
    assert!(z.stop(&stop, real));
    assert!(z.open(&d.id, real).is_empty());
    assert!(is(&z, &d.pc, real + 99 * WAIT) && !is(&z, &pc, real + 99 * WAIT));
}

#[test]
fn a_zone_that_forgot_when_it_saw_a_request_counts_from_now() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let before = w.zone().memory();
    let (m, pc) = (key(), key());
    w.ask(d.id, By::Email, &pc, &m).unwrap();
    w.now += WAIT;
    for memory in [&before[..], b"", b"junk"] {
        let z = w.again(memory);
        assert!(is(&z, &d.pc, w.now) && !is(&z, &pc, w.now));
        assert!(is(&z, &pc, w.now + WAIT) && !is(&z, &d.pc, w.now + WAIT));
    }
}

#[test]
fn what_a_pilot_brings_cant_get_in_the_books_way() {
    let mut w = World::new();
    let d = w.dave("Mallory");
    let mut z = w.zone();
    let ask = w.ask(d.id, By::Device, &d.pc, &key()).unwrap();
    w.act(d.id, Deed::Recovery(false), &[&d.master]).unwrap();
    w.act(d.id, Deed::Stop(ask), &[&d.master]).unwrap();
    let o = w.dave("Other");
    z.bring(
        &[w.all[1].clone(), w.all[3].clone()],
        &w.book.keepers,
        w.now,
    );
    for e in &w.all[1..] {
        z.add(e, w.now).unwrap();
    }
    assert!(is(&z, &o.pc, w.now) && is(&z, &d.pc, w.now));
    // Junk is dropped at the first piece.
    let mut e = w.all[0].clone();
    e.signed.sigs.clear();
    let junk: Vec<Entry> = (10..400)
        .map(|n| Entry {
            number: n,
            ..e.clone()
        })
        .collect();
    assert_eq!(z.bring(&junk, &w.book.keepers, w.now), 0);
}

#[test]
fn an_old_password_undoes_nothing_that_counts() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let mut z = w.zone();
    let (m, pc) = (key(), key());
    let ask = w.ask(d.id, By::Email, &pc, &m).unwrap();
    z.add(w.all.last().unwrap(), w.now).unwrap();
    let later = w.now + 50 * WAIT;
    let s = Signed::new(&w.book.id, d.id, [0; 32], Deed::Stop(ask), &[&d.master]);
    assert!(!z.stop(&s, later));
    assert!(is(&z, &pc, later) && !is(&z, &d.pc, later));
}

#[test]
fn words_count_in_a_zone_that_stopped_a_request() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let words = key();
    let deed = Deed::Words(words.id());
    w.act(d.id, deed, &[&d.master, &words]).unwrap();
    w.now += WAIT;
    let mut z = w.zone();
    let ask = w.ask(d.id, By::Email, &key(), &key()).unwrap();
    z.add(w.all.last().unwrap(), w.now).unwrap();
    let s = Signed::new(&w.book.id, d.id, [0; 32], Deed::Stop(ask), &[&d.master]);
    assert!(z.stop(&s, w.now));
    w.now += WAIT + DAY;
    let (m, pc) = (key(), key());
    let deed = Deed::ByWords {
        master: m.id(),
        device: pc.id(),
    };
    w.act(d.id, deed, &[&words, &m, &pc]).unwrap();
    z.add(w.all.last().unwrap(), w.now).unwrap();
    assert!(is(&z, &pc, w.now) && !is(&z, &d.pc, w.now));
}

#[test]
fn a_damaged_signature_costs_no_more_than_its_entry() {
    let mut w = World::new();
    for i in 0..5 {
        w.dave(&format!("P{i}"));
    }
    let mut all = w.all.clone();
    all[4].sig = [0; 64];
    let (b, n) = Book::load(w.book.id, &mut all.clone(), None);
    assert_eq!((b.pilots(), n), (4, 4));
    // The database signs again what the next one confirms; the last may
    // never have been written whole.
    all[1].sig = [0; 64];
    let (b, n) = Book::load(w.book.id, &mut all, Some(&w.db));
    assert_eq!((b.pilots(), n), (4, 4));
    assert_eq!(all[..4], w.all[..4]);
}

/// He stopped it here, but it went through at the database: by email he
/// gets his pilot back also here; somebody else is warned of and stopped.
#[test]
fn after_a_late_stop_email_still_helps() {
    let mut w = World::new();
    let d = w.dave("Dave");
    let mut z = w.zone();
    let book = w.book.id;
    let stop = |ask| Signed::new(&book, d.id, [0; 32], Deed::Stop(ask), &[&d.master]);
    let ask = w.ask(d.id, By::Device, &d.pc, &key()).unwrap();
    z.add(w.all.last().unwrap(), w.now).unwrap();
    assert!(z.stop(&stop(ask), w.now));
    w.now += WAIT;
    let (m, pc) = (key(), key());
    let again = w.ask(d.id, By::Email, &pc, &m).unwrap();
    z.add(w.all.last().unwrap(), w.now).unwrap();
    assert_eq!(z.open(&d.id, w.now).len(), 1, "he is warned");
    assert!(is(&z, &d.pc, w.now + WAIT - 1));
    let mut y = z.clone();
    assert!(y.stop(&stop(again), w.now + WAIT - 1));
    w.now += WAIT;
    assert!(is(&z, &pc, w.now) && !is(&z, &d.pc, w.now));
    assert!(is(&y, &d.pc, w.now) && !is(&y, &pc, w.now));
}

fn nth(n: u8) -> Key {
    Key::from_seed(&[n; 32])
}

/// A book by its first keeper, and what is written about keepers in it.
struct Line(Book, Vec<Entry>, u64);

impl Line {
    fn new() -> Line {
        Line(Book::new(nth(1).id()), vec![], 1000)
    }

    fn keep(&mut self, by: u8, spares: &[u8]) -> Result<(), String> {
        let spares = spares.iter().map(|n| Spare {
            key: nth(*n).id(),
            address: format!("at{n}:7400"),
        });
        let address = format!("at{by}:7400");
        let spares = spares.collect();
        self.write(by, Deed::Keep { address, spares })
    }

    fn take(&mut self, by: u8, revived: bool) -> Result<(), String> {
        let address = format!("at{by}:7400");
        self.write(by, Deed::Take { address, revived })
    }

    fn write(&mut self, by: u8, d: Deed) -> Result<(), String> {
        self.2 += 1;
        let e = self.0.write_keepers(&nth(by), d, self.2)?;
        self.1.push(e);
        Ok(())
    }

    fn copy(&self) -> Line {
        Line(self.0.clone(), self.1.clone(), self.2 + 100)
    }

    fn sees(&self, o: &Line) -> Against {
        self.0.keepers.against(&o.0.keepers)
    }
}

#[test]
fn only_a_named_spare_goes_on_and_only_from_what_is_known() {
    let mut a = Line::new();
    assert!(a.take(2, false).is_err());
    a.keep(1, &[2, 3]).unwrap();
    // Neither a stranger, nor a spare as if it were none, nor the wrong hand.
    assert!(a.take(4, false).is_err());
    assert!(a.take(2, true).is_err());
    assert!(a.keep(2, &[4]).is_err());
    let old = a.copy();
    a.take(2, false).unwrap();
    assert_eq!(a.0.keepers.keeper(), nth(2).id());
    let left: Vec<Id> = a.0.keepers.spares.iter().map(|s| s.key).collect();
    assert_eq!(left, [nth(1).id(), nth(3).id()]);
    assert!(a.keep(1, &[]).is_err());
    assert_eq!(old.sees(&a), Against::Newer(1));
    assert_eq!(a.sees(&old), Against::Older);
    assert_eq!(a.sees(&a.copy()), Against::Same);
    // The old one went on writing: what it wrote is over.
    let mut on = old.copy();
    on.keep(1, &[2, 3, 5]).unwrap();
    assert_eq!(on.sees(&a), Against::Newer(1));
    // It had taken the spare off the list before.
    let mut off = old.copy();
    off.keep(1, &[3]).unwrap();
    assert_eq!(
        (off.sees(&a), a.sees(&off)),
        (Against::Older, Against::Newer(1))
    );
    // Two went on at once: the first in the list counts, for everybody.
    let mut b = old.copy();
    b.take(3, false).unwrap();
    assert_eq!(
        (a.sees(&b), b.sees(&a)),
        (Against::Older, Against::Newer(1))
    );
    // One who was taken off the list doesn't win by an old one.
    let mut c = old.copy();
    c.keep(1, &[3]).unwrap();
    c.take(3, false).unwrap();
    assert_eq!(
        (a.sees(&c), c.sees(&a)),
        (Against::Newer(1), Against::Older)
    );
    // What a game reads is the same; a changed one is nothing.
    let read = |l: &Line| Keepers::read(&nth(1).id(), &l.1);
    assert_eq!(read(&a).as_ref(), Some(&a.0.keepers));
    let mut bad = a.copy();
    bad.1[0].time += 1;
    assert_eq!(read(&bad), None);
    assert_eq!(Keepers::read(&nth(2).id(), &a.1), None);
}

#[test]
fn a_book_carried_on_by_a_stranger_says_so() {
    let mut a = Line::new();
    a.keep(1, &[2]).unwrap();
    let mut b = a.copy();
    b.take(9, true).unwrap();
    assert_eq!(a.sees(&b), Against::Revived(1));
    assert!(b.0.keepers.spares.is_empty());
    // Hidden behind an honest looking one it still shows.
    b.keep(9, &[8]).unwrap();
    b.take(8, false).unwrap();
    assert_eq!(a.sees(&b), Against::Revived(1));
}

#[test]
fn an_address_that_changes_every_day_doesnt_make_it_long() {
    let mut a = Line::new();
    a.keep(1, &[2, 3]).unwrap();
    let old = a.copy();
    for _ in 0..1000 {
        a.keep(1, &[2, 3]).unwrap();
    }
    assert_eq!(a.0.keepers.entries().len(), 1);
    assert_eq!(
        (old.sees(&a), a.sees(&old)),
        (Against::Newer(u32::MAX), Against::Older)
    );
    a.take(2, false).unwrap();
    let k = Keepers::read(&nth(1).id(), a.0.keepers.entries()).unwrap();
    assert_eq!((k.clone(), k.keeper()), (a.0.keepers.clone(), nth(2).id()));
    assert_eq!(old.sees(&a), Against::Newer(1001));
}

#[test]
fn what_cant_be_read_again_isnt_written() {
    let mut a = Line::new();
    let deed = |address: String| Deed::Keep {
        address,
        spares: vec![],
    };
    assert!(a.write(1, deed("x".repeat(121))).is_err());
    assert!(a.write(1, deed("a b".into())).is_err());
    assert_eq!(a.0.count(), 0);
    a.write(1, deed("x".repeat(120))).unwrap();
}
