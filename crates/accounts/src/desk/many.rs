//! Several directories: each with a clock and folder of its own, and lines
//! between them that can be cut.
use super::links::Ways;
use super::tests::until;
use super::*;
use crate::board::zone_line;
use crate::far::Far;
use crate::line::{Event, Line};
use crate::people::Played;
use crate::pilot::{self, make, recover, unix, Account, Found, Talk, LATER};
use crate::say::Card;
use crate::talk::{Down, Fate, Letter, Session};
use net::cert::Identity;
use net::memory::Net;
use std::sync::{Arc, Mutex, Weak};

const PASSWORD: &str = "seven red tigers";
const CODE: &str = "test-code";

struct Place {
    net: Net,
    desk: Option<Desk>,
    door: Option<Box<dyn net::link::Acceptor>>,
    new: Vec<Box<dyn Link>>,
    runs: bool,
    /// The other directories can't get there, though it runs.
    cut: bool,
}

type Places = Arc<Mutex<Vec<Place>>>;

/// Between two directories.
struct Wire(Box<dyn Link>, Weak<Mutex<Vec<Place>>>, [usize; 2]);

impl Link for Wire {
    fn send(&mut self, reliable: bool, data: Vec<u8>) {
        self.0.send(reliable, data);
    }
    fn poll(&mut self) -> Option<LinkEvent> {
        let all = self.1.upgrade()?;
        let all = all.lock().unwrap();
        if self.2.iter().any(|i| all[*i].cut || !all[*i].runs) {
            return Some(LinkEvent::Closed(String::new()));
        }
        drop(all);
        self.0.poll()
    }
    fn close(&mut self, why: &str) {
        self.0.close(why);
    }
    fn connection(&self) -> Option<[u8; 32]> {
        self.0.connection()
    }
}

struct World {
    all: Places,
    /// Later by so much; and stop.
    clock: Arc<Mutex<(u64, bool)>>,
    /// How often all of them had their turn.
    rounds: Arc<std::sync::atomic::AtomicU64>,
    letters: Arc<Mutex<Vec<(usize, String)>>>,
    dir: PathBuf,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn address(i: usize) -> String {
    format!("place{i}.org:7400")
}

impl World {
    fn new(name: &str, n: usize) -> World {
        let dir = std::env::temp_dir().join(format!("sse-many-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        LATER.with(|l| l.set(0));
        let place = |_| Place {
            net: Net::new(1, 0, 0, 0),
            desk: None,
            door: None,
            new: vec![],
            runs: false,
            cut: false,
        };
        let all: Places = Arc::new(Mutex::new((0..n).map(place).collect()));
        let clock = Arc::new(Mutex::new((0, false)));
        let rounds: Arc<std::sync::atomic::AtomicU64> = Arc::default();
        let (a, c, r) = (all.clone(), clock.clone(), rounds.clone());
        let thread = std::thread::spawn(move || loop {
            let (later, stop) = *c.lock().unwrap();
            if stop {
                return;
            }
            let now = unix() + later;
            // (One at a time: they connect to each other.)
            for i in 0..n {
                let (mut d, mut door, mut new, net) = {
                    let mut all = a.lock().unwrap();
                    let p = &mut all[i];
                    p.net.advance();
                    let (Some(d), Some(door)) = (p.desk.take(), p.door.take()) else {
                        continue;
                    };
                    (d, door, std::mem::take(&mut p.new), p.net.clone())
                };
                new.extend(std::iter::from_fn(|| door.accept()));
                new.retain_mut(|l| match l.poll() {
                    Some(LinkEvent::Message(m)) => {
                        let link = std::mem::replace(l, Box::new(net.pair().0));
                        d.meet(link, ([9, 9, 9, 9], 1).into(), &m, now);
                        false
                    }
                    e => e.is_none(),
                });
                d.tick(now);
                let mut all = a.lock().unwrap();
                (all[i].desk, all[i].door, all[i].new) = (Some(d), Some(door), new);
            }
            r.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(1));
        });
        World {
            all,
            clock,
            rounds,
            letters: Arc::default(),
            dir,
            thread: Some(thread),
        }
    }

    fn at(&self, i: usize) -> PathBuf {
        self.dir.join(format!("db{i}"))
    }

    fn pc(&self, n: &str) -> PathBuf {
        self.dir.join(n)
    }

    fn now(&self) -> u64 {
        unix()
    }

    /// `to`: the addresses its owner typed.
    fn start(&self, i: usize, to: &[usize]) {
        let letters = self.letters.clone();
        let post = move |_: &str, _: &str, text: &str| {
            let at = text.find("code is: ").unwrap() + 9;
            letters.lock().unwrap().push((i, text[at..at + 9].into()));
            Ok(())
        };
        let mut d = Desk::open(&self.at(i), Box::new(post), self.now()).unwrap();
        d.mails = true;
        d.is_at(&address(i), 7400, &format!("D{i}"));
        let all = Arc::downgrade(&self.all);
        d.connect_by(Box::new(move |a, _| {
            let there = all.upgrade().ok_or("gone")?;
            let there = there.lock().unwrap();
            let j = (0..there.len())
                .find(|j| address(*j) == a)
                .ok_or("no such place")?;
            if !there[j].runs || there[j].cut || there[i].cut {
                return Err("No answer.".into());
            }
            let l = there[j].net.connect();
            Ok(Box::new(Wire(Box::new(l), all.clone(), [i, j])))
        }));
        let to: Vec<String> = to.iter().map(|i| address(*i)).collect();
        d.link_to(&to);
        let mut all = self.all.lock().unwrap();
        let p = &mut all[i];
        p.net = Net::new(1, 0, 0, 0);
        p.door = Some(Box::new(p.net.acceptor()));
        (p.desk, p.runs) = (Some(d), true);
    }

    fn stop(&self, i: usize) {
        until(|| {
            let mut all = self.all.lock().unwrap();
            let p = &mut all[i];
            p.runs = false;
            p.new.clear();
            p.door = None;
            p.desk.take().map(|mut d| d.shut_down(""))
        });
    }

    fn cut(&self, i: usize, cut: bool) {
        self.all.lock().unwrap()[i].cut = cut;
    }

    fn with<T>(&self, i: usize, f: impl Fn(&mut Desk) -> T) -> T {
        until(|| self.all.lock().unwrap()[i].desk.as_mut().map(&f))
    }

    fn pass(&self, t: u64) {
        self.clock.lock().unwrap().0 += t;
        LATER.with(|l| l.set(l.get() + t));
    }

    /// A second in which all of them could do something, however busy this computer is.
    fn second(&self) {
        let rounds = || self.rounds.load(std::sync::atomic::Ordering::SeqCst);
        self.pass(1);
        let then = rounds() + 3;
        until(|| (rounds() >= then).then_some(()));
    }

    fn talk(&self, i: usize) -> Talk {
        let l = self.all.lock().unwrap()[i].net.connect();
        match Talk::begin(Box::new(l)).unwrap() {
            Found::Here(t) => t,
            Found::Elsewhere(_) => panic!(),
        }
    }

    fn pilot(&self, i: usize, pc: &str, name: &str) -> Account {
        make(
            &self.pc(pc),
            &mut self.talk(i),
            (name, PASSWORD, ""),
            "PC",
            None,
        )
        .unwrap()
    }

    /// Those that run know the same.
    fn even(&self, which: &[usize]) {
        until(|| {
            // (Whoever waits to call again does so now.)
            self.second();
            let all: Vec<_> = which
                .iter()
                .map(|i| self.with(*i, |d| (d.people.sums(true).clone(), d.people.len())))
                .collect();
            all.iter().all(|s| *s == all[0]).then_some(())
        });
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Ok(mut c) = self.clock.lock() {
            c.1 = true;
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The owner's wish: whoever starts a second one and types the address of the
/// first has all pilots, both ways, and nobody clicks anything. Also if it was
/// there only once.
#[test]
fn a_second_directory_needs_only_the_address() {
    let w = World::new("second", 3);
    w.start(0, &[]);
    let mut dave = w.pilot(0, "a", "Dave");
    w.start(1, &[0]);
    w.even(&[0, 1]);
    assert_eq!(w.with(1, |d| d.people.len()), 1);
    // Both ways: made there, he is here.
    let zed = w.pilot(1, "b", "Zed");
    assert_eq!(zed.book, dave.book, "they are one group");
    w.even(&[0, 1]);
    // Any of them takes him, with his password; and changes it.
    pilot::enter(&w.pc("a2"), &mut w.talk(1), ("Dave", PASSWORD, CODE), "").unwrap();
    let new = "eight blue whales";
    dave.change(&mut w.talk(1), PASSWORD, new).unwrap();
    w.even(&[0, 1]);
    // The first is gone for ever; a third one only knows the second.
    w.stop(0);
    std::fs::remove_dir_all(w.at(0)).unwrap();
    w.start(2, &[1]);
    w.even(&[1, 2]);
    let who = ("Dave", new, CODE);
    pilot::enter(&w.pc("a3"), &mut w.talk(2), who, "").unwrap();
    assert!(
        dave.refresh(&mut w.talk(2)).unwrap(),
        "he has a computer more"
    );
    let e = pilot::enter(&w.pc("x"), &mut w.talk(2), ("Dave", PASSWORD, CODE), "");
    assert!(e.is_err(), "the old password is over there too");
    // An empty one at the old address with a folder of its own is filled too.
    w.start(0, &[]);
    w.even(&[0, 1, 2]);
    assert_eq!(w.with(0, |d| d.people.len()), 2);
}

/// Two have one name, and nobody has the first one any more: he gives it up, for the other
/// one or for somebody new. Everywhere, and after a restart too.
#[test]
fn a_name_is_given_up_in_a_test() {
    let w = World::new("release", 3);
    w.start(2, &[]);
    let old = w.pilot(2, "x", "Altec");
    w.start(0, &[]);
    w.with(0, |d| d.begin_test());
    w.start(1, &[0]);
    let new = w.pilot(0, "a", "Altec");
    w.even(&[0, 1]);
    // (It has the old one, and is their first.)
    w.stop(2);
    let p = People::open(&w.at(2).join("people.bin")).unwrap().0;
    let p = p.whole(&old.id).unwrap();
    w.with(0, |d| d.people.bring(&p, Word::None, unix()).unwrap());
    w.with(0, |d| d.people.prefer("Altec", &old.id));
    w.with(0, |d| d.news.push((old.id, 0)));
    w.even(&[0, 1]);
    let called = |i: usize, a: &Account| w.with(i, |d| d.people.shown(&a.id)).unwrap();
    assert_eq!(called(0, &new), "Altec~2");
    w.with(0, |d| d.release("altec"));
    until(|| {
        w.second();
        let all = (0..2).all(|i| called(i, &new) == "Altec" && called(i, &old) == "Altec~2");
        all.then_some(())
    });
    w.stop(1);
    w.start(1, &[]);
    until(|| {
        w.second();
        (called(1, &new) == "Altec").then_some(())
    });
    let now = w.now();
    let shown = w.with(1, |d| d.network(now).unwrap().released);
    assert_eq!(shown, ["Altec"]);
    // He plays on. When the other one gives it up too, somebody new may have it.
    assert_eq!(
        make(
            &w.pc("b"),
            &mut w.talk(0),
            ("Altec", PASSWORD, ""),
            "",
            None
        )
        .err(),
        Some(NAME_TAKEN.into())
    );
    w.with(0, |d| d.release("Altec"));
    until(|| {
        w.second();
        let all = (0..2).all(|i| w.with(i, |d| d.people.released.len()) == 2);
        all.then_some(())
    });
    let b = w.pilot(0, "b", "Altec");
    assert_eq!(called(0, &b), "Altec");
}

/// The first pilot of a computer has the number it had before. The next one, made at
/// another directory while the first one is gone, needs one of its own.
#[test]
fn a_second_pilot_is_made_at_the_second_directory() {
    let w = World::new("numbers", 2);
    w.start(0, &[]);
    w.start(1, &[0]);
    let first = w.pc("a").join("player.key");
    std::fs::create_dir_all(w.pc("a")).unwrap();
    let id = Key::at(&first).unwrap().id();
    let new = |i: usize, name| {
        let who = (name, PASSWORD, "");
        make(&w.pc("a"), &mut w.talk(i), who, "PC", Some(&first)).unwrap()
    };
    assert_eq!(new(0, "Dave").id, id);
    w.even(&[0, 1]);
    w.stop(0);
    let two = new(1, "Puppets");
    assert_ne!(two.id, id);
    assert_eq!(w.with(1, |d| d.people.len()), 2);
    w.start(0, &[]);
    w.even(&[0, 1]);
    assert_eq!(w.with(0, |d| d.people.len()), 2);
}

/// Pilots of older builds come without the work, and their owner may never
/// play again: their directory does it for them.
#[test]
fn pilots_from_before_reach_the_others_without_their_owners() {
    let w = World::new("nowork", 2);
    w.start(0, &[]);
    let dave = w.pilot(0, "a", "Dave");
    w.stop(0);
    let at = w.at(0).join("people.bin");
    let mut p = People::open(&at).unwrap().0.whole(&dave.id).unwrap();
    std::fs::remove_file(&at).unwrap();
    p.told.work = (0..)
        .find(|n| !worked(&effort_for(&dave.book, &dave.id, "Dave"), *n))
        .unwrap();
    let mut without = People::open(&at).unwrap().0;
    without.bring(&p, Word::None, unix()).unwrap();
    assert!(without.parcel(&dave.id).is_none());
    drop(without);
    w.start(1, &[]);
    w.start(0, &[1]);
    until(|| {
        w.second();
        (w.with(1, |d| d.people.len()) == 1).then_some(())
    });
}

#[test]
fn a_name_is_given_once() {
    let w = World::new("names", 2);
    w.start(0, &[]);
    w.start(1, &[0]);
    w.pilot(0, "a", "Dave");
    w.even(&[0, 1]);
    let try_it = |i, pc: &str, n| make(&w.pc(pc), &mut w.talk(i), (n, PASSWORD, ""), "", None);
    assert_eq!(try_it(1, "b", "DAVE").err().unwrap(), NAME_TAKEN);
    // At the same moment at both.
    let one = |i: usize| {
        let (t, at) = (w.talk(i), w.pc(&format!("same{i}")));
        std::thread::spawn(move || {
            let mut t = t;
            make(&at, &mut t, ("Rex", PASSWORD, ""), "", None).map(|a| a.id)
        })
    };
    let all = [one(0), one(1)].map(|t| t.join().unwrap());
    assert!(all.iter().filter(|r| r.is_ok()).count() <= 1, "{all:?}");
    w.even(&[0, 1]);
}

/// Two groups with a Dave each meet. Nobody loses anything, and one of them
/// takes another name.
#[test]
fn two_groups_meet() {
    let w = World::new("groups", 3);
    w.start(0, &[]);
    w.start(1, &[]);
    let a = w.pilot(0, "a", "Dave");
    let mut b = w.pilot(1, "b", "Dave");
    let c = w.pilot(1, "c", "Zed");
    assert_ne!(a.book, b.book);
    w.start(2, &[0, 1]);
    w.even(&[0, 1, 2]);
    assert_eq!(w.with(0, |d| d.people.named("Dave")), Some(a.id));
    assert_eq!(w.with(1, |d| d.people.named("Dave")), Some(b.id));
    assert_eq!(w.with(0, |d| d.people.shown(&b.id)).unwrap(), "Dave~2");
    // Each still gets in everywhere, under the name both have.
    for (i, id) in [(0, b.id), (1, a.id)] {
        // (The same password: the first of the two is taken. So by number.)
        let who = ("Dave~2", PASSWORD, CODE);
        let l = pilot::enter(&w.pc(&format!("l{i}")), &mut w.talk(i), who, "").unwrap();
        assert_eq!(l.id, id);
    }
    let _ = c;
    b.refresh(&mut w.talk(1)).unwrap();
    assert!(!b.clash);
    b.refresh(&mut w.talk(0)).unwrap();
    assert!(b.clash, "his game can tell him");
    assert!(b.rename(&mut w.talk(0), PASSWORD, "Zed").is_err());
    b.rename(&mut w.talk(0), PASSWORD, "Max").unwrap();
    w.even(&[0, 1, 2]);
    for i in 0..3 {
        assert_eq!(w.with(i, |d| d.people.shown(&a.id)).unwrap(), "Dave");
        assert_eq!(w.with(i, |d| d.people.named("max")), Some(b.id));
    }
    // The password is as it was.
    let who = ("Max", PASSWORD, CODE);
    pilot::enter(&w.pc("m"), &mut w.talk(1), who, "").unwrap();
}

/// Both go on while they can't reach each other; then all is put together.
#[test]
fn cut_and_joined() {
    let w = World::new("cut", 2);
    w.start(0, &[1]);
    w.start(1, &[0]);
    let mut dave = w.pilot(0, "a", "Dave");
    w.even(&[0, 1]);
    w.cut(1, true);
    w.pilot(0, "b", "Bob");
    w.pilot(1, "c", "Cat");
    dave.change(&mut w.talk(1), PASSWORD, "eight blue whales")
        .unwrap();
    assert_eq!(w.with(0, |d| d.people.len()), 2);
    // His own game carries it over, too.
    dave.refresh(&mut w.talk(0)).unwrap();
    let who = ("Dave", "eight blue whales", CODE);
    until(|| pilot::enter(&w.pc("d"), &mut w.talk(0), who, "").ok());
    w.cut(1, false);
    w.even(&[0, 1]);
    assert_eq!(w.with(1, |d| d.people.len()), 3);
    // Only one line stands between them, whoever called.
    until(|| {
        let n = |i| {
            w.with(i, |d| {
                d.visitors.iter().filter(|v| v.mate.is_some()).count()
            })
        };
        (n(0) == 1 && n(1) == 1).then_some(())
    });
}

/// Neither of two can say alone that somebody asked by email.
#[test]
fn email_needs_two() {
    let w = World::new("email", 2);
    w.start(0, &[]);
    w.start(1, &[0]);
    let mut dave = w.pilot(0, "a", "Dave");
    w.even(&[0, 1]);
    let to = Some("dave@mail.com");
    dave.email(&mut w.talk(0), Some(&mut w.talk(1)), PASSWORD, to)
        .unwrap();
    w.even(&[0, 1]);
    let both = || [w.talk(1), w.talk(0)];
    let new = "nine green parrots";
    assert!(pilot::mail(&mut [w.talk(0)], "Dave", "dave@mail.com").is_err());
    assert_eq!(pilot::mail(&mut both(), "Dave", "dave@mail.com"), Ok(2));
    let codes = until(|| {
        let l = w.letters.lock().unwrap();
        (l.len() == 2).then(|| l.clone())
    });
    until(|| {
        let got = |i| w.with(i, |d| d.codes.len() == 1);
        (got(0) && got(1)).then_some(())
    });
    let one = |i: usize| codes.iter().find(|c| c.0 == i).unwrap().1.clone();
    let e = recover(&w.pc("n"), &mut both(), ("Dave", &one(0), new), "");
    assert!(e.err().unwrap().contains("type both"));
    let text = format!("{} {}", one(1), one(0));
    let r = recover(&w.pc("n"), &mut both(), ("Dave", &text, new), "").unwrap();
    assert!(!r.is_in(unix()));
    w.pass(crate::book::WAIT + 1);
    assert!(r.is_in(unix()));
    // The address is only where he told it.
    let all = |i: usize| w.with(i, |d| d.private(&dave.id).unwrap().mark.is_some());
    assert!(all(0) && all(1));
}

/// Somebody copied the whole folder to a second computer.
#[test]
fn a_copied_folder_becomes_another_directory() {
    let w = World::new("copied", 2);
    w.start(0, &[]);
    w.pilot(0, "a", "Dave");
    w.stop(0);
    super::copy_all(&w.at(0), &w.at(1)).unwrap();
    w.start(0, &[]);
    w.start(1, &[0]);
    // Which one is the copy only their owner knows.
    until(|| {
        w.second();
        let now = w.now();
        w.with(1, |d| d.shown(now).copied).then_some(())
    });
    assert_eq!(w.with(0, |d| d.key()), w.with(1, |d| d.key()));
    let first = w.with(0, |d| d.key());
    w.with(1, |d| d.is_the_copy().unwrap());
    assert_eq!(w.with(0, |d| d.key()), first);
    w.in_line(&[0, 1], 2);
    w.even(&[0, 1]);
    w.pilot(1, "b", "Zed");
    w.even(&[0, 1]);
    assert_eq!(w.with(0, |d| d.people.len()), 2);
}

#[test]
fn an_address_that_leads_to_itself() {
    let w = World::new("self", 1);
    w.start(0, &[0]);
    until(|| {
        let now = w.now();
        let l = w.with(0, |d| d.shown(now).links);
        l[0].why.contains("itself").then_some(())
    });
    w.pilot(0, "a", "Dave");
}

/// (Else requests of thieves would count at once.)
#[test]
fn a_clock_years_ahead_lets_nothing_through() {
    let w = World::new("clock", 2);
    w.start(0, &[]);
    let mut dave = w.pilot(0, "a", "Dave");
    w.start(1, &[0]);
    w.even(&[0, 1]);
    let ahead = 3 * crate::book::WAIT;
    // (As if its own clock were wrong: the other tells another time.)
    w.with(1, |d| d.links_test_ahead(ahead as i64));
    dave.ask_here(&mut w.talk(1), "eight blue whales").unwrap();
    let now = w.now();
    let t = w.with(1, |d| d.shown(now).trouble);
    assert!(t.unwrap().contains("clock"));
    // Not even after a week, as long as the two don't agree.
    let week = crate::book::WAIT + 1;
    w.with(1, |d| {
        let open = |d: &Desk| d.people.view(&dave.id, unix() + week).unwrap().open.len();
        assert_eq!(open(d), 1);
        d.people.doubt = false;
        assert_eq!(open(d), 0);
    });
}

/// Somebody who runs a changed directory: it joins as any other.
struct Fake {
    link: Box<dyn Link>,
    key: Key,
    number: u64,
}

impl Fake {
    fn new(w: &World, i: usize) -> Fake {
        let mut f = Fake {
            link: Box::new(w.all.lock().unwrap()[i].net.connect()),
            key: Key::from_seed(&random().unwrap()),
            number: 1,
        };
        let c = until(|| f.link.connection());
        let card = Card {
            key: f.key.id(),
            proof: prove_directory(&f.key, &c),
            run: 1,
            address: String::new(),
            port: 0,
            name: "Fake".into(),
            time: unix(),
            mark: f.key.id(),
            lodges: vec![],
            known: vec![],
            chosen: false,
            network: None,
        };
        f.link.send(true, Say::Join(Box::new(card)).encode());
        until(|| match f.link.poll()? {
            LinkEvent::Message(m) => {
                matches!(Tell::decode(&m), Some(Tell::Joined(_))).then_some(())
            }
            LinkEvent::Closed(why) => panic!("{why}"),
        });
        f
    }

    fn say(&mut self, s: &crate::swap::Say) {
        self.link.send(true, Say::Swap(s.encode()).encode());
    }

    fn far(&mut self, b: &crate::far::Body) {
        self.number += 1;
        let f = Far::new(&self.key, None, self.number, b);
        self.say(&crate::swap::Say::Far(f.encode()));
    }

    /// What came since.
    fn heard(&mut self) -> Vec<crate::swap::Say> {
        let mut all = Vec::new();
        while let Some(e) = self.link.poll() {
            match e {
                LinkEvent::Message(m) => {
                    if let Some(Tell::Swap(b)) = Tell::decode(&m) {
                        all.extend(crate::swap::Say::decode(&b));
                    }
                }
                LinkEvent::Closed(why) => panic!("{why}"),
            }
        }
        all
    }
}

/// Its "taken" is worth nothing without the pilot who has the name.
#[test]
fn nobody_keeps_new_pilots_out_by_a_word() {
    use crate::swap::Say as S;
    let w = World::new("taken", 1);
    w.start(0, &[]);
    let dave = w.pilot(0, "a", "Dave");
    let mut f = Fake::new(&w, 0);
    let (t, at) = (w.talk(0), w.pc("b"));
    let new = std::thread::spawn(move || {
        let mut t = t;
        make(&at, &mut t, ("Newbie", PASSWORD, ""), "", None).map(|a| a.id)
    });
    let number = until(|| {
        f.heard().into_iter().find_map(|s| match s {
            S::Name { number, .. } => Some(number),
            _ => None,
        })
    });
    // Another's name proves nothing either.
    let proof = w.with(0, |d| d.people.proof_of_name(&dave.id, "Dave"));
    assert!(crate::people::has_name(&proof, "dave", unix()));
    f.say(&S::Named { number, proof });
    new.join().unwrap().unwrap();
    assert_eq!(w.with(0, |d| d.people.len()), 2);
}

/// It says somebody is there, and that he has his letters.
#[test]
fn nobody_takes_letters_by_a_word() {
    use crate::far::Body;
    let w = World::new("letters", 1);
    w.start(0, &[]);
    let (dave, zed) = (w.pilot(0, "a", "Dave"), w.pilot(0, "b", "Zed"));
    line(&w, 0, &zed).close();
    let mut d = line(&w, 0, &dave);
    d.send(letter(1, &dave, &zed, "hello"));
    assert_eq!(fate(&mut d), Fate::Waits);
    let mut f = Fake::new(&w, 0);
    // (A real one of his, but for another directory; and one of another's.)
    let place = w.with(0, |d| d.key());
    for there in [
        crate::talk::There::new(&place, &zed.id, &zed.key, unix()),
        crate::talk::There::new(&f.key.id(), &zed.id, &dave.key, unix()),
    ] {
        f.far(&Body::On {
            pilot: zed.id,
            there,
            at: None,
            tags: vec![],
        });
    }
    let all = vec![[1; 16]];
    let sig = f.key.sign_words(&crate::talk::got_words(&zed.id, &all));
    f.far(&Body::Got {
        pilot: zed.id,
        device: zed.id,
        all,
        sig,
    });
    d.find("Zed");
    assert!(said(&mut d)[0].contains("not online"));
    let mut z = line(&w, 0, &zed);
    assert_eq!(heard(&mut z), "hello");
}

/// Invented directories fill nothing up for the real ones.
#[test]
fn invented_directories_keep_no_room() {
    let mut w = Ways::new(1);
    let far = |i: u32| {
        let mut seed = [0; 32];
        seed[..4].copy_from_slice(&i.to_le_bytes());
        let b = crate::far::Body::Speak {
            tag: [0; 8],
            by: [0; 32],
            sealed: vec![],
        };
        Far::new(&Key::from_seed(&seed), None, 5, &b)
    };
    let friend = far(9999);
    assert!(w.is_new(&friend, 1, 10));
    for i in 0..1500 {
        assert!(w.is_new(&far(i), 2, 11));
    }
    assert!(!w.is_new(&friend, 2, 12), "still known");
    assert!(w.is_new(&far(8888), 3, 12));
}

/// Of time played, and of what passwords are proven with.
#[test]
fn a_strangers_word_gives_way() {
    let w = World::new("strangers", 2);
    w.start(0, &[]);
    let dave = w.pilot(0, "a", "Dave");
    let now = unix();
    let play = |k: &Key| (dave.id, Played::new(k, &dave.id, 3600, now, now));
    let friend = Key::from_seed(&[9; 32]);
    let (all, one) = w.with(0, |d| {
        let any: Vec<_> = (0..50)
            .map(|i| play(&Key::from_seed(&[i + 100; 32])))
            .collect();
        d.people.take_played(any, now).unwrap();
        d.people.near.insert(friend.id(), 2);
        d.people.take_played(vec![play(&friend)], now).unwrap();
        let p = d.people.played(&dave.id);
        (p.len(), p.iter().any(|p| p.by == friend.id()))
    });
    assert_eq!((all, one), (32, true));
    let mark = [77; 32];
    let of = |d: &Desk| d.lodges.get(&mark).map(|l| l.bytes.clone());
    let (bad, good, other) = [0; 3].map(|_| Lodge::default().bytes()).into();
    w.with(0, |d| {
        d.learn_lodge((mark, bad.clone(), [0; 64]), false);
        assert_eq!(of(d), Some(bad.clone()));
        d.learn_lodge((mark, good.clone(), [0; 64]), true);
        d.learn_lodge((mark, other.clone(), [0; 64]), false);
        assert_eq!(of(d), Some(good.clone()));
    });
}

/// Games and zones hear of the second one from the first, though only the
/// second was told an address: so they have somewhere to go.
#[test]
fn the_first_tells_of_the_second() {
    let w = World::new("tells", 2);
    w.start(0, &[]);
    // A zone that is there already, and stays.
    let mut zone = w.all.lock().unwrap()[0].net.connect();
    until(|| zone.connection());
    let sums = crate::swap::Say::Sums(vec![[0; 16]; 256]);
    zone.send(true, Say::Swap(sums.encode()).encode());
    w.start(1, &[0]);
    until(|| {
        w.second();
        (w.talk(0).known == [address(1)]).then_some(())
    });
    until(|| match zone.poll()? {
        LinkEvent::Message(m) => match Tell::decode(&m)? {
            Tell::Swap(b) => match crate::swap::Say::decode(&b)? {
                crate::swap::Say::Places(all) => (all == [address(1)]).then_some(()),
                _ => None,
            },
            _ => None,
        },
        LinkEvent::Closed(why) => panic!("{why}"),
    });
}

/// Addresses in our own home are only for those who are in it.
#[test]
fn home_addresses_stay_at_home() {
    let w = World::new("home", 1);
    w.start(0, &[]);
    w.with(0, |d| {
        for a in ["192.168.0.7:7700", "8.8.8.8:7700"] {
            d.links.reached_test(a);
        }
        assert_eq!(d.links.known(false), ["8.8.8.8:7700"]);
        assert_eq!(d.links.known(true).len(), 2);
        let at = |a: &str| a.parse().unwrap();
        assert!(d.is_home(at("192.168.0.9:5")) && !d.is_home(at("9.9.9.9:5")));
        d.relay = true;
        assert!(!d.is_home(at("127.0.0.1:5")));
    });
}

/// A folder without the note when it was on last.
#[test]
fn without_a_note_nobodys_times_count() {
    let dir = std::env::temp_dir().join(format!("sse-note-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(links::Links::open(&dir, 500).unwrap().off, (500, 500));
    let _ = std::fs::remove_dir_all(&dir);
}

fn line(w: &World, i: usize, a: &Account) -> Line {
    let mut l = Line::begin(w.talk(i), a, vec![]).unwrap();
    wait(&mut l, |e| (*e == Event::Ready).then_some(()));
    l
}

fn wait<T>(l: &mut Line, f: impl Fn(&Event) -> Option<T>) -> T {
    until(|| {
        if let Some(why) = l.poll(unix()) {
            panic!("{why}");
        }
        let i = l.events.iter().position(|e| f(e).is_some())?;
        f(&l.events.remove(i))
    })
}

fn letter(n: u8, a: &Account, to: &Account, text: &str) -> Letter {
    Letter {
        id: [n; 16],
        from: a.id,
        to: to.id,
        time: unix(),
        text: text.into(),
    }
}

/// (The one who speaks has to ask who hears it.)
fn heard_by(from: &mut Line, l: &mut Line) -> String {
    until(|| {
        from.poll(unix());
        l.poll(unix());
        let has = |e: &Event| matches!(e, Event::Squad { .. } | Event::Heard { .. });
        l.events.iter().any(has).then_some(())
    });
    heard(l)
}

fn heard(l: &mut Line) -> String {
    wait(l, |e| match e {
        Event::Letter { letter, .. } => Some(letter.text.clone()),
        Event::Heard { text, from, .. } => Some(format!("{from}: {text}")),
        Event::Squad { name, from, text } => Some(format!("(#{name}){from}: {text}")),
        _ => None,
    })
}

fn fate(l: &mut Line) -> Fate {
    wait(l, |e| match e {
        Event::Fate { fate, .. } => Some(fate.clone()),
        _ => None,
    })
}

fn said(l: &mut Line) -> Vec<String> {
    wait(l, |e| match e {
        Event::Say(t) => Some(t.clone()),
        _ => None,
    })
}

/// Three in a row: the ends only know the one in the middle.
fn row(name: &str) -> (World, Account, Account) {
    let w = World::new(name, 3);
    w.start(1, &[]);
    w.start(0, &[1]);
    w.start(2, &[1]);
    let dave = w.pilot(0, "a", "Dave");
    w.even(&[0, 1, 2]);
    let zed = w.pilot(2, "b", "Zed");
    w.even(&[0, 1, 2]);
    (w, dave, zed)
}

#[test]
fn chats_reach_whoever_is_at_another_directory() {
    let (w, dave, zed) = row("chats");
    let (mut d, mut z) = (line(&w, 0, &dave), line(&w, 2, &zed));
    w.even(&[0, 1, 2]);
    d.send(letter(1, &dave, &zed, "hello"));
    assert_eq!(fate(&mut d), Fate::Waits);
    assert_eq!(heard(&mut z), "hello");
    z.got(vec![[1; 16]]);
    until(|| {
        z.poll(unix());
        (fate(&mut d) == Fate::Arrived).then_some(())
    });
    // A channel: under a mark in between, open only at its ends.
    z.channels(vec!["mates".into()]);
    d.channels(vec!["mates".into()]);
    until(|| {
        z.poll(unix());
        let two = |e: &Event| matches!(e, Event::Channels(c) if c[0].1 == 2);
        d.poll(unix());
        d.events.iter().any(two).then_some(())
    });
    d.speak("mates", "hi all");
    assert_eq!(heard(&mut z), "Dave: hi all");
    z.members();
    assert_eq!(said(&mut z), ["mates: Dave,Zed"]);
    // Zed goes: letters wait, and find him wherever he turns up.
    z.close();
    until(|| {
        d.find("Zed");
        said(&mut d)[0].contains("not online").then_some(())
    });
    d.send(letter(2, &dave, &zed, "are you there"));
    until(|| (fate(&mut d) == Fate::Waits).then_some(()));
    let mut z = line(&w, 1, &zed);
    assert_eq!(heard(&mut z), "are you there");
}

#[test]
fn whereabouts_and_time_played_are_known_everywhere() {
    let (w, dave, zed) = row("where");
    // A zone that reports to one, a pilot in it whose game is at another.
    let id = Identity::make().unwrap();
    let mut zone = w.all.lock().unwrap()[1].net.connect();
    until(|| zone.connection());
    let hello = zone_line(&id, &zone.connection().unwrap(), "Night").unwrap();
    let say = |z: &mut dyn Link, u: &Up| z.send(true, Say::Line(u.encode()).encode());
    say(&mut zone, &hello);
    say(
        &mut zone,
        &Up::People {
            all: true,
            here: vec![dave.id],
            gone: vec![],
        },
    );
    let mut d = line(&w, 0, &dave);
    d.at(Some(id.fingerprint()));
    let mut z = line(&w, 2, &zed);
    until(|| {
        d.poll(unix());
        z.find("dave");
        (said(&mut z)[0] == "Dave is in Night.").then_some(())
    });
    let now = unix();
    let s = Session::new(&id, 1, dave.id, (now, now + 3600)).unwrap();
    w.pass(3700);
    // (Everything is said again in time.)
    let mut d = line(&w, 0, &dave);
    d.at(Some(id.fingerprint()));
    say(&mut zone, &Up::Alive);
    let mut zone = w.all.lock().unwrap()[1].net.connect();
    until(|| zone.connection());
    let hello = zone_line(&id, &zone.connection().unwrap(), "Night").unwrap();
    say(&mut zone, &hello);
    say(&mut zone, &Up::Sessions(vec![s]));
    until(|| match zone.poll()? {
        LinkEvent::Message(m) => match Tell::decode(&m)? {
            Tell::Line(b) => (Down::decode(&b)? == Down::GotSessions(1)).then_some(()),
            _ => None,
        },
        LinkEvent::Closed(why) => panic!("{why}"),
    });
    w.pass(TELL + 1);
    // The one that counted it is gone for ever; the time isn't.
    w.even(&[0, 1, 2]);
    until(|| {
        w.second();
        let there = |i| w.with(i, |d| d.people.played(&dave.id).len());
        (there(0) == 1 && there(2) == 1).then_some(())
    });
    w.stop(1);
    let mut z = line(&w, 2, &zed);
    z.usage("Dave");
    let t = said(&mut z);
    assert!(t[2].contains("1:00:00"), "{t:?}");
}

fn squad(w: &World, i: usize, a: &mut Account, line: &str) -> String {
    match crate::squads::command(a, &mut w.talk(i), line) {
        Ok(t) => t,
        Err(e) => format!("ERR {e}"),
    }
}

/// All commands, at two directories; and everybody knows the same.
#[test]
fn squads_are_the_same_everywhere() {
    let w = World::new("squads", 2);
    w.start(0, &[]);
    w.start(1, &[0]);
    let mut dave = w.pilot(0, "a", "Dave");
    let mut ann = w.pilot(0, "b", "Ann");
    let mut bob = w.pilot(1, "c", "Bob");
    w.even(&[0, 1]);
    let no = "You are not currently on any squad.";
    assert_eq!(squad(&w, 0, &mut dave, "?squad"), no);
    let t = squad(&w, 0, &mut dave, "?squadcreate=The Aces:tiger");
    assert_eq!(t, "Squad successfully created.");
    w.even(&[0, 1]);
    assert_eq!(squad(&w, 0, &mut dave, "?squad"), "Squad: The Aces");
    let t = squad(&w, 1, &mut bob, "?squadcreate=the aces:x");
    assert_eq!(t, "ERR Sorry, this squad already exists.");
    let t = squad(&w, 1, &mut bob, "?squadjoin=The Aces:lion");
    assert_eq!(t, "ERR Invalid password for the specified squad.");
    let t = squad(&w, 1, &mut bob, "?squadjoin=the aces:tiger");
    assert_eq!(t, "Your squad has been successfully changed.");
    squad(&w, 0, &mut ann, "?squadjoin The Aces:tiger");
    w.even(&[0, 1]);
    for i in 0..2 {
        let t = squad(&w, i, &mut dave, "?squadlist");
        assert_eq!(t, "Members: Dave, Ann, Bob");
        assert_eq!(
            w.with(i, |d| d.people.squad_name(&bob.id)).unwrap(),
            "The Aces"
        );
    }
    assert_eq!(squad(&w, 0, &mut ann, "?squad bob"), "Squad: The Aces");
    assert_eq!(
        squad(&w, 0, &mut ann, "?squadowner the aces"),
        "Owner is Dave"
    );
    // Only its owner changes it.
    for c in [
        "?squadkick=Dave",
        "?squadpassword=x",
        "?squadgrant=Ann",
        "?squaddissolve",
    ] {
        assert_eq!(squad(&w, 0, &mut ann, c), "ERR You do not own this squad.");
    }
    // Kicked: back only with the password that counts then.
    squad(&w, 0, &mut dave, "?squadkick=bob");
    w.even(&[0, 1]);
    assert_eq!(squad(&w, 1, &mut bob, "?squad"), no);
    squad(&w, 1, &mut bob, "?squadjoin=The Aces:tiger");
    w.even(&[0, 1]);
    squad(&w, 0, &mut dave, "?squadkick=bob");
    squad(&w, 0, &mut dave, "?squadpassword=zebra");
    w.even(&[0, 1]);
    let t = squad(&w, 1, &mut bob, "?squadjoin=The Aces:tiger");
    assert!(t.contains("Invalid password"), "{t}");
    // (The others needn't join again.)
    assert_eq!(squad(&w, 1, &mut ann, "?squad"), "Squad: The Aces");
    // Its owner can't just go; he gives it away, and is only a member.
    let t = squad(&w, 0, &mut dave, "?squadleave");
    assert!(t.contains("?squadgrant"), "{t}");
    let t = squad(&w, 0, &mut dave, "?squadgrant=bob");
    assert_eq!(t, "ERR This player is not on your squad.");
    squad(&w, 0, &mut dave, "?squadgrant=ann");
    w.even(&[0, 1]);
    assert_eq!(
        squad(&w, 1, &mut bob, "?squadowner The Aces"),
        "Owner is Ann"
    );
    let t = squad(&w, 0, &mut dave, "?squadkick=ann");
    assert_eq!(t, "ERR You do not own this squad.");
    squad(&w, 1, &mut ann, "?squadpassword=lamp");
    w.even(&[0, 1]);
    squad(&w, 0, &mut bob, "?squadjoin=The Aces:lamp");
    assert_eq!(squad(&w, 0, &mut dave, "?squadleave"), "Left squad.");
    w.even(&[0, 1]);
    assert_eq!(squad(&w, 1, &mut ann, "?squadlist"), "Members: Ann, Bob");
    // All that is still so after a new start.
    w.stop(1);
    w.start(1, &[0]);
    assert_eq!(squad(&w, 1, &mut ann, "?squadlist"), "Members: Ann, Bob");
    // Dissolved: nobody is in it, and its name is free.
    assert_eq!(squad(&w, 1, &mut ann, "?squaddissolve"), "Squad dissolved.");
    w.even(&[0, 1]);
    assert_eq!(squad(&w, 0, &mut bob, "?squad"), no);
    let t = squad(&w, 0, &mut bob, "?squadcreate=THE ACES:none");
    assert_eq!(t, "Squad successfully created.");
    let t = squad(&w, 0, &mut dave, "?squadjoin=the aces:");
    assert_eq!(t, "Your squad has been successfully changed.");
}

/// Wherever its people are; and whoever is kicked hears no more.
#[test]
fn a_squad_talks_across_directories() {
    let w = World::new("squad-talk", 2);
    w.start(0, &[]);
    w.start(1, &[0]);
    let mut dave = w.pilot(0, "a", "Dave");
    let mut zed = w.pilot(1, "b", "Zed");
    let ann = w.pilot(1, "c", "Ann");
    w.even(&[0, 1]);
    squad(&w, 0, &mut dave, "?squadcreate=The Aces:tiger");
    let mut d = line(&w, 0, &dave);
    let mut z = line(&w, 1, &zed);
    let mut a = line(&w, 1, &ann);
    w.even(&[0, 1]);
    squad(&w, 1, &mut zed, "?squadjoin=the aces:tiger");
    let is = |l: &mut Line, n: Option<u16>| {
        until(|| {
            l.poll(unix());
            let my = |e: &Event| matches!(e, Event::MySquad(s) if s.as_ref().map(|s| s.1) == n);
            let last = l.events.iter().rfind(|e| matches!(e, Event::MySquad(_)));
            last.is_some_and(my).then_some(())
        });
    };
    is(&mut d, Some(2));
    is(&mut z, Some(2));
    d.speak_to_squad("", "hi all");
    assert_eq!(heard_by(&mut d, &mut z), "(#The Aces)Dave: hi all");
    // Somebody who isn't in it: he may speak to it, but hears nothing.
    a.speak_to_squad("the aces", "any room?");
    assert_eq!(heard_by(&mut a, &mut d), "(#The Aces)Ann: any room?");
    assert_eq!(heard(&mut z), "(#The Aces)Ann: any room?");
    a.speak_to_squad("", "x");
    assert_eq!(said(&mut a), ["You are not on a squad."]);
    squad(&w, 0, &mut dave, "?squadkick=zed");
    is(&mut z, None);
    is(&mut d, Some(1));
    // A directory that says somebody else were in it, or that it were another squad:
    // the game sees in the stories that it isn't so.
    a.who("Dave");
    until(|| {
        a.poll(unix());
        let is = |e: &Event| matches!(e, Event::Is { id, .. } if *id == dave.id);
        a.events.iter().any(is).then_some(())
    });
    let squad_id = w.with(0, |d| d.people.squad_of(&dave.id).unwrap().id);
    let all = [(dave.id, [0; 8]), (zed.id, [0; 8]), (ann.id, [0; 8])];
    let owners = &all[..1];
    let n = |name: &str, q: &[u8; 32]| Some(a.who_reads(name, q, owners, &all)?.len());
    assert_eq!(
        n("The Aces", &squad_id),
        Some(1),
        "Dave's, and nobody else's"
    );
    assert_eq!(n("Others", &squad_id), None);
    assert_eq!(n("", &squad_id), None, "she isn't in it");
    assert_eq!(n("The Aces", &[1; 32]), None);
    // One more of his computers, and somebody new: both read what comes now.
    let lap = pilot::enter(&w.pc("a2"), &mut w.talk(1), ("Dave", PASSWORD, CODE), "").unwrap();
    let mut d2 = line(&w, 1, &lap);
    let mut bob = w.pilot(0, "e", "Bob");
    w.even(&[0, 1]);
    let mut b = line(&w, 0, &bob);
    squad(&w, 0, &mut bob, "?squadjoin=the aces:tiger");
    is(&mut b, Some(2));
    until(|| {
        // (Until his directory knows of both.)
        d.speak_to_squad("", "he is gone");
        for _ in 0..200 {
            d.poll(unix());
            b.poll(unix());
            d2.poll(unix());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let has = |l: &Line| l.events.iter().any(|e| matches!(e, Event::Squad { .. }));
        (has(&b) && has(&d2)).then_some(())
    });
    d.speak_to_squad("nobodies", "x");
    assert_eq!(said(&mut d), ["This squad does not exist."]);
    a.poll(unix());
    z.poll(unix());
    let none = |l: &Line| !l.events.iter().any(|e| matches!(e, Event::Squad { .. }));
    assert!(none(&a) && none(&z));
}

/// A zone at one directory, a pilot at the other: both know what he did.
#[test]
fn results_are_known_everywhere() {
    use crate::results::tests::{game, sheet};
    use crate::results::{Played, Vote};
    let w = World::new("results", 2);
    w.start(0, &[]);
    w.start(1, &[0]);
    let dave = w.pilot(1, "a", "Dave");
    w.even(&[0, 1]);
    let id = Identity::make().unwrap();
    let mut zone = w.all.lock().unwrap()[0].net.connect();
    until(|| zone.connection());
    let hello = zone_line(&id, &zone.connection().unwrap(), "Night").unwrap();
    let say = |z: &mut dyn Link, u: &Up| z.send(true, Say::Line(u.encode()).encode());
    say(&mut zone, &hello);
    let mut d = line(&w, 1, &dave);
    d.been(id.fingerprint());
    // What it has is taken once he said that he was there.
    let now = unix();
    let s = sheet(&id, dave.id, now, "kills=7");
    let mut n = 0;
    until(|| {
        if n % 50 == 0 {
            say(&mut zone, &Up::Offer(vec![(dave.id, s.it.arena, now)]));
        }
        n += 1;
        w.second();
        match zone.poll()? {
            LinkEvent::Message(m) => match Tell::decode(&m)? {
                Tell::Line(b) => match Down::decode(&b)? {
                    Down::Wants(all) => (all == [(dave.id, s.it.arena)]).then_some(()),
                    _ => None,
                },
                _ => None,
            },
            LinkEvent::Closed(why) => panic!("{why}"),
        }
    });
    say(&mut zone, &Up::Sheet(Box::new(s)));
    let g = game(&id, 1, now, &[dave.id]);
    let mut d = line(&w, 1, &dave);
    d.have(&[g.key()]);
    wait(&mut d, |e| match e {
        Event::Lacks(all) => (*all == [g.key()]).then_some(()),
        _ => None,
    });
    let votes = vec![Vote::new(&g, dave.id, true, &dave.key)];
    d.game(Played {
        game: g.clone(),
        votes,
    });
    for i in 0..2 {
        until(|| {
            w.second();
            let t = w.talk(i).records(&dave.id).unwrap();
            (t.sheets.len() == 1 && t.games.len() == 1).then_some(())
        });
        let t = w.talk(i).records(&dave.id).unwrap();
        assert_eq!((&t.name[..], t.games[0].sure), ("Dave", (1, 0, 1)));
        assert_eq!(w.talk(i).game(&g.key()).unwrap().unwrap().game, g);
    }
    assert_eq!(w.talk(0).game(&[1; 32]).unwrap(), None);
    // Kept over a new start.
    w.stop(1);
    w.start(1, &[0]);
    assert_eq!(w.talk(1).records(&dave.id).unwrap().games.len(), 1);
}

impl World {
    /// The line as directory `i` has it, and what everybody sees of it.
    fn line(&self, i: usize) -> Option<(String, Vec<String>, String)> {
        let now = self.now();
        self.with(i, |d| {
            let n = d.network(now)?;
            let line = n.line.iter().map(|m| m.name.clone()).collect();
            Some((n.short, line, n.health.text()))
        })
    }

    /// Until these have the same line, so long.
    fn in_line(&self, all: &[usize], n: usize) -> (String, Vec<String>, String) {
        until(|| {
            self.second();
            let first = self.line(all[0]).filter(|l| l.1.len() == n)?;
            let same = |i: &usize| {
                self.line(*i)
                    .is_some_and(|l| (&l.0, &l.1) == (&first.0, &first.1))
            };
            all.iter().all(same).then_some(first)
        })
    }
}

/// Whoever points to any one of a network is in it, at the end of the line, also if
/// it doesn't know the one who writes it.
#[test]
fn directories_stand_in_one_line() {
    let w = World::new("line", 4);
    w.start(0, &[]);
    w.with(0, |d| d.begin_test());
    let alone = w.in_line(&[0], 1);
    assert_eq!(alone.2, "only 1 directory!");
    w.start(1, &[0]);
    w.in_line(&[0, 1], 2);
    // The third only knows the second.
    w.start(2, &[1]);
    let l = w.in_line(&[0, 1, 2], 3);
    assert_eq!(
        (&l.0, &l.1[..]),
        (&alone.0, &["D0", "D1", "D2"].map(String::from)[..])
    );
    w.pilot(2, "a", "Dave");
    w.even(&[0, 1, 2]);
    until(|| {
        w.second();
        (w.line(1)?.2 == "3 directories, all the same").then_some(())
    });
    // One is gone: the others say so; it comes back to its place.
    w.stop(1);
    until(|| {
        w.pass(20);
        (w.line(0)?.2 == "2 of 3 directories are there").then_some(())
    });
    w.start(1, &[0]);
    assert_eq!(w.in_line(&[0, 1, 2], 3).1, l.1);
}

/// Two networks don't get mixed up. One alone in its own may be pointed to another,
/// whichever of the two its owner points.
#[test]
fn networks_stay_apart_unless_one_is_alone() {
    let w = World::new("apart", 4);
    for i in [0, 2] {
        w.start(i, &[]);
        w.with(i, |d| d.begin_test());
    }
    w.pilot(0, "a", "Dave");
    w.pilot(2, "b", "Zoe");
    w.start(1, &[0]);
    let first = w.in_line(&[0, 1], 2);
    w.start(3, &[2]);
    let other = w.in_line(&[2, 3], 2);
    assert_ne!(first.0, other.0);
    // A stranger points his to ours: no.
    w.with(2, |d| d.link_to(&[address(0)]));
    let why = until(|| {
        w.second();
        let l = w.with(2, |d| d.links_shown(unix()));
        l.into_iter().find(|l| l.why.contains("another network"))
    });
    assert_eq!(why.linked, Linked::No);
    assert_eq!(
        (w.line(0).unwrap().1.len(), w.with(0, |d| d.people.len())),
        (2, 1)
    );
    // One that is alone gives its own up, and brings its pilots.
    w.stop(2);
    w.stop(3);
    std::fs::remove_file(w.at(3).join("network.bin")).unwrap();
    w.start(3, &[]);
    w.with(3, |d| d.begin_test());
    w.in_line(&[3], 1);
    w.with(3, |d| d.link_to(&[address(1)]));
    assert_eq!(w.in_line(&[0, 1, 3], 3).0, first.0);
    w.even(&[0, 1, 3]);
    assert_eq!(w.with(0, |d| d.people.len()), 2);
}

/// Both owners type the other's address: one network comes of it, not two that change
/// places for ever.
#[test]
fn two_that_point_to_each_other_agree() {
    let w = World::new("both", 2);
    for i in 0..2 {
        w.start(i, &[1 - i]);
        w.with(i, |d| d.begin_test());
    }
    let l = w.in_line(&[0, 1], 2);
    for _ in 0..50 {
        w.pass(5);
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    assert_eq!(w.line(0).unwrap().0, l.0);
}

/// A directory from before there were networks begins one itself, and the one that
/// points to it follows.
#[test]
fn directories_from_before_find_together() {
    let w = World::new("before", 2);
    w.start(0, &[]);
    w.start(1, &[0]);
    w.pilot(0, "a", "Dave");
    w.even(&[0, 1]);
    assert!(w.line(0).is_none() && w.line(1).is_none());
    w.stop(0);
    w.stop(1);
    w.start(1, &[0]);
    w.start(0, &[]);
    assert_eq!(w.in_line(&[0, 1], 2).1, ["D0", "D1"].map(String::from));
}

impl World {
    /// A test network of `n`, of which each points to the first, and in which the next
    /// one stands in after a minute, and leads after two more.
    fn network(&self, n: usize) {
        self.start(0, &[]);
        self.with(0, |d| {
            d.begin_test();
            d.order(cluster::Order::Wait(60));
            d.order(cluster::Order::Stay(120));
        });
        self.in_line(&[0], 1);
        for i in 1..n {
            self.start(i, &[0]);
            let all: Vec<usize> = (0..=i).collect();
            self.in_line(&all, i + 1);
        }
    }

    /// Until all of these have this line.
    fn until_line(&self, all: &[usize], line: &[&str]) {
        let mut last = Vec::new();
        for _ in 0..4000 {
            self.second();
            last = all.iter().map(|i| self.line(*i).map(|l| l.1)).collect();
            if last.iter().all(|l| l.as_ref().is_some_and(|l| l == line)) {
                return;
            }
        }
        let logs = all.iter().map(|i| self.with(*i, |d| d.log.join("\n")));
        let logs: Vec<_> = logs.collect();
        panic!("{last:?}, not {line:?}\n{}", logs.join("\n\n"));
    }

    fn stays(&self, all: &[usize], line: &[&str], seconds: u64) {
        for _ in 0..seconds {
            self.second();
        }
        for i in all {
            let is = self.line(*i).unwrap().1;
            let logs = || self.with(*i, |d| d.log.join("\n"));
            assert_eq!(is, line, "at {i}:\n{}", logs());
        }
    }
}

/// The first one is gone: the next leads, new pilots can be made again, and when it is
/// back it stands at the end, whatever happened meanwhile.
#[test]
fn the_next_in_line_takes_over() {
    let w = World::new("next", 3);
    w.network(3);
    w.pilot(1, "a", "Dave");
    w.even(&[0, 1, 2]);
    w.stop(0);
    // Not at once.
    w.stays(&[1, 2], &["D0", "D1", "D2"], 30);
    let e = make(&w.pc("b"), &mut w.talk(2), ("Zoe", PASSWORD, ""), "", None);
    assert_eq!(e.err().unwrap(), cluster::NOBODY_LEADS);
    // Whoever has a pilot doesn't notice.
    pilot::enter(&w.pc("c"), &mut w.talk(2), ("Dave", PASSWORD, CODE), "").unwrap();
    w.until_line(&[1, 2], &["D1", "D2", "D0"]);
    w.pilot(2, "b", "Zoe");
    // Until it met them it gives out no names: they have somebody else for that.
    w.cut(0, true);
    w.start(0, &[]);
    let e = make(&w.pc("d"), &mut w.talk(0), ("Zoe", PASSWORD, ""), "", None);
    assert_eq!(e.err().unwrap(), cluster::LOOKS_AROUND);
    w.cut(0, false);
    w.until_line(&[0, 1, 2], &["D1", "D2", "D0"]);
    w.even(&[0, 1, 2]);
    w.stays(&[0, 1, 2], &["D1", "D2", "D0"], 200);
    // The next one, and the one after it, at the same time.
    w.stop(1);
    w.stop(2);
    w.until_line(&[0], &["D0", "D1", "D2"]);
    w.start(2, &[0]);
    w.start(1, &[0]);
    w.until_line(&[0, 1, 2], &["D0", "D1", "D2"]);
}

/// Two are enough for it.
#[test]
fn of_two_the_other_one_leads() {
    let w = World::new("two", 2);
    w.network(2);
    w.stop(0);
    w.until_line(&[1], &["D1", "D0"]);
    w.start(0, &[]);
    w.until_line(&[0, 1], &["D1", "D0"]);
    w.stays(&[0, 1], &["D1", "D0"], 200);
}

/// One that is cut off thinks that the others are gone, and leads alone. Nobody
/// follows it, and it comes back into the line.
#[test]
fn who_is_cut_off_changes_nothing() {
    let w = World::new("cut", 3);
    w.network(3);
    w.cut(2, true);
    w.until_line(&[2], &["D2", "D0", "D1"]);
    w.stays(&[0, 1], &["D0", "D1", "D2"], 60);
    w.cut(2, false);
    w.until_line(&[0, 1, 2], &["D0", "D1", "D2"]);
    // The same with the first one: it was alone, the others weren't.
    w.cut(0, true);
    w.until_line(&[1, 2], &["D1", "D2", "D0"]);
    w.cut(0, false);
    w.until_line(&[0, 1, 2], &["D1", "D2", "D0"]);
}

/// Only who leads gives out names, also for those who ask elsewhere, and at the same
/// moment.
#[test]
fn names_come_from_who_leads() {
    let w = World::new("give", 3);
    w.network(3);
    let mut all = Vec::new();
    for i in 0..3 {
        let (at, mut t) = (w.pc(&format!("n{i}")), w.talk(i));
        let later = LATER.with(|l| l.get());
        all.push(std::thread::spawn(move || {
            LATER.with(|l| l.set(later));
            make(&at, &mut t, ("Dave", PASSWORD, ""), "", None).is_ok()
        }));
    }
    let won: Vec<bool> = all.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(won.iter().filter(|w| **w).count(), 1, "{won:?}");
    w.even(&[0, 1, 2]);
    assert_eq!(w.with(1, |d| d.people.all_named("Dave").len()), 1);
}

/// In a test network an owner says who leads, and it stays so.
#[test]
fn an_owner_may_say_who_leads_a_test() {
    let w = World::new("will", 3);
    w.network(3);
    w.with(2, |d| d.order(cluster::Order::Lead));
    w.until_line(&[0, 1, 2], &["D2", "D0", "D1"]);
    w.stays(&[0, 1, 2], &["D2", "D0", "D1"], 100);
    w.with(0, |d| d.order(cluster::Order::Lead));
    w.until_line(&[0, 1, 2], &["D0", "D1", "D2"]);
}

impl World {
    /// Until all of these take this one for who gives out names.
    fn until_acts(&self, all: &[usize], who: usize) {
        let key = self.with(who, |d| d.key.id());
        let mut last = Vec::new();
        for _ in 0..2000 {
            self.second();
            let now = self.now();
            let acts = |i: &usize| {
                self.with(*i, |d| {
                    let o = d.names_come_from(now);
                    o.map(|o| o.unwrap_or(d.key.id()))
                })
            };
            last = all.iter().map(acts).collect();
            if last.iter().all(|l| *l == Ok(key)) {
                return;
            }
        }
        let logs = self.with(all[0], |d| d.log.join("\n"));
        panic!("{last:?}, not {key:?}\n{logs}");
    }

    fn bad(&self, i: usize) -> Vec<(String, cluster::Bad)> {
        let now = self.now();
        let n = self.with(i, |d| d.network(now)).unwrap();
        let bad = n.line.into_iter().filter_map(|m| Some((m.name, m.bad?)));
        bad.collect()
    }
}

/// Who leads tells one this and another that: both papers together prove it, and all
/// drop it. With a new key it may come again, at the end.
#[test]
fn two_faces_are_dropped() {
    let w = World::new("faces", 3);
    w.network(3);
    w.pilot(1, "a", "Dave");
    w.even(&[0, 1, 2]);
    w.with(0, |d| {
        let network = d.cluster.now.as_ref().unwrap().id();
        let key = &d.key;
        let paper = |heap: u8| {
            let sum = watch::Sum {
                network,
                minute: 5,
                before: (0, [0; 32]),
                heaps: vec![[heap; 8]; 256],
            };
            Far::new(key, None, 1, &crate::far::Body::Sum(Box::new(sum))).encode()
        };
        for (i, v) in d
            .visitors
            .iter_mut()
            .filter(|v| v.peer.is_some())
            .enumerate()
        {
            v.mate.as_mut().unwrap().far(paper(i as u8));
        }
    });
    w.until_line(&[1, 2], &["D1", "D2"]);
    assert_eq!(w.bad(0), [("D0".into(), cluster::Bad::TwoFaced)]);
    // Also after a restart.
    w.stop(1);
    w.start(1, &[0]);
    w.stays(&[1, 2], &["D1", "D2"], 100);
    w.with(0, |d| d.is_the_copy().unwrap());
    w.until_line(&[0, 1, 2], &["D1", "D2", "D0"]);
    w.pilot(0, "b", "Zoe");
    w.even(&[0, 1, 2]);
    assert!((0..3).all(|i| w.bad(i).is_empty()));
}

/// Who leads is there and takes nothing in: after a while the next one leads.
#[test]
fn who_ignores_the_others_doesnt_lead() {
    let w = World::new("deaf", 3);
    w.network(3);
    w.pilot(0, "a", "Dave");
    w.even(&[0, 1, 2]);
    w.stays(&[0, 1, 2], &["D0", "D1", "D2"], 130);
    w.with(0, |d| d.watch.deaf = true);
    w.pilot(2, "b", "Zoe");
    w.even(&[1, 2]);
    w.stays(&[0, 1, 2], &["D0", "D1", "D2"], 60);
    // It isn't asked any more, and asks itself; but its place it keeps.
    w.until_acts(&[0, 1, 2], 1);
    assert_eq!(w.bad(1), [("D0".into(), cluster::Bad::Ignores)]);
    w.stays(&[0, 1, 2], &["D0", "D1", "D2"], 300);
    w.pilot(2, "c", "Ann");
}

/// A restart, a folder put back from last week, a busy evening: nobody is blamed.
#[test]
fn accidents_convict_nobody() {
    let w = World::new("oops", 2);
    w.network(2);
    w.pilot(0, "a", "Dave");
    w.stays(&[0, 1], &["D0", "D1"], 130);
    w.stop(0);
    super::copy_all(&w.at(0), &w.pc("kept")).unwrap();
    w.start(0, &[]);
    w.stays(&[0, 1], &["D0", "D1"], 100);
    w.even(&[0, 1]);
    for i in 0..4 {
        w.pilot(i % 2, &format!("p{i}"), &format!("Pilot{i}"));
        w.stays(&[0, 1], &["D0", "D1"], 100);
    }
    w.stop(0);
    std::fs::remove_dir_all(w.at(0)).unwrap();
    super::copy_all(&w.pc("kept"), &w.at(0)).unwrap();
    w.start(0, &[]);
    w.stays(&[0, 1], &["D0", "D1"], 100);
    w.even(&[0, 1]);
    w.stays(&[0, 1], &["D0", "D1"], 300);
    assert_eq!(w.with(0, |d| d.people.len()), 5);
    assert!((0..2).all(|i| w.bad(i).is_empty()));
}

/// A change only counts at one of two directories, for a week or for good: both have
/// all pilots, say so, and don't look busy.
fn differs(name: &str, late: bool) {
    let w = World::new(name, 2);
    w.start(1, &[]);
    let mut dave = w.pilot(1, "a", "Dave");
    if late {
        // 12 words count after 7 days. The new directory can't know that they passed.
        let words = crate::lock::make_words().unwrap();
        dave.words(&mut w.talk(1), PASSWORD, &words).unwrap();
        w.pass(8 * 24 * 3600);
        dave.refresh(&mut w.talk(1)).unwrap();
    } else {
        // Two changes long ago, at directories that didn't know of each other.
        w.start(0, &[]);
        for i in [1, 0] {
            pilot::bring(&w.pc("a"), &mut dave, &mut w.talk(i)).unwrap();
        }
        let who = ("Dave", PASSWORD, CODE);
        let mut lap = pilot::enter(&w.pc("b"), &mut w.talk(1), who, "").unwrap();
        dave.change(&mut w.talk(0), PASSWORD, "eight blue whales")
            .unwrap();
        squad(&w, 1, &mut lap, "?squadcreate=Lions:tiger");
        w.pass(8 * 24 * 3600);
        w.stop(0);
    }
    w.stop(1);
    w.start(0, &[]);
    w.with(0, |d| d.begin_test());
    w.start(1, &[0]);
    w.in_line(&[0, 1], 2);
    for _ in 0..30 {
        w.second();
    }
    let mut busy = 0;
    for _ in 0..400 {
        w.second();
        let now = w.now();
        for i in 0..2 {
            let l = w.with(i, |d| d.links_shown(now)[0].linked);
            busy += usize::from(l != links::Linked::But(1));
            assert!(w.with(i, |d| d.network(now)).unwrap().health.same, "at {i}");
        }
    }
    assert!(busy < 40, "{busy}");
    let said = |i| {
        w.with(i, |d| {
            let all = d
                .log
                .iter()
                .filter(|l| l.contains("pilot \"Dave\": a change of his"));
            all.count()
        })
    };
    assert!(said(0) + said(1) > 0);
    assert!(w.bad(0).is_empty() && w.bad(1).is_empty());
}

#[test]
fn a_change_that_waits_is_no_trouble() {
    differs("waits", true);
}

#[test]
fn a_change_in_two_places_is_no_trouble() {
    differs("fork", false);
}

/// A computer slept, or its clock was put right: that nothing was heard for hours says
/// nothing about the others.
#[test]
fn who_wakes_up_takes_nothing_over() {
    let w = World::new("sleep", 2);
    w.network(2);
    for _ in 0..5 {
        w.stays(&[0, 1], &["D0", "D1"], 40);
        w.pass(3 * 3600);
        w.stays(&[0, 1], &["D0", "D1"], 40);
    }
    // But if the first one is really gone, it does. (And for so long: it is off the line.)
    w.stop(0);
    w.pass(3 * 3600);
    w.stays(&[1], &["D0", "D1"], 30);
    w.until_line(&[1], &["D1"]);
}

/// The power is out for a while: somebody else gives out names, and then all is as it
/// was before.
#[test]
fn a_power_cut_takes_nothing_away() {
    let w = World::new("power", 3);
    w.network(3);
    // (As it is in a real one.)
    w.with(0, |d| d.order(cluster::Order::Stay(crate::network::STAY)));
    w.pilot(1, "a", "Dave");
    w.even(&[0, 1, 2]);
    let line = ["D0", "D1", "D2"];
    for (i, hours) in [1, 5, 70, 150].into_iter().enumerate() {
        w.stop(0);
        w.until_acts(&[1, 2], 1);
        w.pass(hours * 3600);
        w.stays(&[1, 2], &line, 100);
        w.pilot(2, &format!("b{i}"), &format!("Zoe{i}"));
        w.start(0, &[]);
        w.until_acts(&[0, 1, 2], 0);
        w.stays(&[0, 1, 2], &line, 100);
        // Whoever is new meanwhile is known there.
        let who = (&format!("Zoe{i}")[..], PASSWORD, CODE);
        pilot::enter(&w.pc(&format!("c{i}")), &mut w.talk(0), who, "").unwrap();
        w.pilot(1, &format!("d{i}"), &format!("Ann{i}"));
        w.even(&[0, 1, 2]);
    }
    // Two of them are out, and the third one was off itself for longer than a week.
    w.stop(2);
    w.pass(9 * 24 * 3600);
    w.stays(&[0, 1], &line, 100);
    w.cut(2, true);
    w.start(2, &[0]);
    w.until_acts(&[2], 2);
    w.stays(&[2], &line, 200);
    w.cut(2, false);
    w.until_acts(&[0, 1, 2], 0);
    // Gone for more than a week: then it has lost its place.
    w.stop(0);
    w.until_acts(&[1, 2], 1);
    w.pass(7 * 24 * 3600 - 1000);
    w.stays(&[1, 2], &line, 100);
    // (Six hours of it somebody has to have looked.)
    w.with(1, |d| d.cluster.listened = 6 * 3600);
    w.pass(1000);
    w.until_line(&[1, 2], &["D1", "D2", "D0"]);
    w.start(0, &[]);
    w.until_line(&[0, 1, 2], &["D1", "D2", "D0"]);
    w.stays(&[0, 1, 2], &["D1", "D2", "D0"], 200);
}

/// What an owner can try out in a test network, from any directory.
#[test]
fn an_owner_plays_catastrophe() {
    use cluster::Order;
    let w = World::new("play", 3);
    w.network(3);
    w.pilot(0, "a", "Dave");
    w.even(&[0, 1, 2]);
    // A short power cut.
    w.stays(&[0, 1, 2], &["D0", "D1", "D2"], 70);
    w.with(2, |d| d.order(Order::Dead(120)));
    w.until_acts(&[1, 2], 1);
    w.pilot(2, "b", "Zoe");
    w.until_acts(&[0, 1, 2], 0);
    w.stays(&[0, 1, 2], &["D0", "D1", "D2"], 100);
    // A long one.
    w.with(1, |d| d.order(Order::Dead(360)));
    w.until_line(&[1, 2], &["D1", "D2", "D0"]);
    w.until_line(&[0, 1, 2], &["D1", "D2", "D0"]);
    w.even(&[0, 1, 2]);
    // Times are changed from anywhere, too.
    w.with(0, |d| d.order(Order::Stay(86_400)));
    let stay = |i| {
        let now = w.now();
        w.with(i, |d| d.network(now).unwrap().stay)
    };
    until(|| {
        w.second();
        (0..3).all(|i| stay(i) == 86_400).then_some(())
    });
    // Who leads lets the next one do it.
    w.with(1, |d| d.order(Order::Next));
    w.until_line(&[0, 1, 2], &["D2", "D0", "D1"]);
    w.with(1, |d| d.order(Order::Next));
    w.until_line(&[0, 1, 2], &["D0", "D1", "D2"]);
    w.with(0, |d| d.order(Order::Next));
    w.until_line(&[0, 1, 2], &["D1", "D2", "D0"]);
    // Who is gone for long leaves the line; sooner where the other times are short.
    w.with(1, |d| d.order(Order::Stay(120)));
    w.stop(2);
    w.stays(&[0, 1], &["D1", "D2", "D0"], 100);
    w.with(1, |d| d.order(Order::Next));
    w.until_line(&[0, 1], &["D0", "D1", "D2"]);
    w.until_line(&[0, 1], &["D0", "D1"]);
    w.with(1, |d| d.order(Order::Next));
    w.until_line(&[0, 1], &["D1", "D0"]);
    w.with(0, |d| d.order(Order::Lose));
    until(|| {
        w.second();
        w.with(1, |d| d.is_to_lose_all()).then_some(())
    });
    assert!(!w.with(1, |d| d.is_to_lose_all()));
}
