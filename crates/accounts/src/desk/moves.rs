//! Several databases of one book: copying, taking over, giving way.
use super::*;
use crate::board::zone_line;
use crate::pilot::{enter, make, unix, Account, Found, Talk, Wanted, LATER};
use net::cert::Identity;
use net::memory::Net;
use std::sync::{Arc, Mutex};

const PASSWORD: &str = "seven red tigers";

struct Place {
    net: Net,
    desk: Option<(Desk, Box<dyn net::link::Acceptor>)>,
    new: Vec<Box<dyn Link>>,
    runs: bool,
    /// The other databases can't get there, though it runs.
    cut: bool,
}

/// Between two databases.
struct Wire(
    Box<dyn Link>,
    std::sync::Weak<Mutex<Vec<Place>>>,
    [usize; 2],
);

impl Wire {
    fn is_cut(&self) -> bool {
        let all = self.1.upgrade();
        all.is_none_or(|a| {
            let a = a.lock().unwrap();
            self.2.iter().any(|i| a[*i].cut || !a[*i].runs)
        })
    }
}

impl Link for Wire {
    fn send(&mut self, reliable: bool, data: Vec<u8>) {
        self.0.send(reliable, data);
    }
    fn poll(&mut self) -> Option<LinkEvent> {
        if self.is_cut() {
            return Some(LinkEvent::Closed(String::new()));
        }
        self.0.poll()
    }
    fn close(&mut self, why: &str) {
        self.0.close(why);
    }
    fn connection(&self) -> Option<[u8; 32]> {
        self.0.connection()
    }
}

type Places = Arc<Mutex<Vec<Place>>>;

struct World {
    all: Places,
    clock: Arc<Mutex<(u64, bool)>>,
    dir: PathBuf,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    for _ in 0..10_000 {
        if let Some(t) = f() {
            return t;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("never: {what}");
}

impl World {
    fn new(name: &str, n: usize) -> World {
        let dir = std::env::temp_dir().join(format!("sse-moves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        LATER.with(|l| l.set(0));
        let place = |_| Place {
            net: Net::new(1, 0, 0, 0),
            desk: None,
            new: vec![],
            runs: false,
            cut: false,
        };
        let all: Places = Arc::new(Mutex::new((0..n).map(place).collect()));
        let clock = Arc::new(Mutex::new((0, false)));
        let (a, c) = (all.clone(), clock.clone());
        let thread = std::thread::spawn(move || loop {
            let (later, stop) = *c.lock().unwrap();
            if stop {
                return;
            }
            let now = unix() + later;
            // (One at a time: they connect to each other.)
            for i in 0..n {
                let taken = {
                    let mut all = a.lock().unwrap();
                    let p = &mut all[i];
                    p.net.advance();
                    p.desk
                        .take()
                        .map(|d| (d, std::mem::take(&mut p.new), p.net.clone()))
                };
                let Some(((mut d, mut door), mut new, net)) = taken else {
                    continue;
                };
                new.extend(std::iter::from_fn(|| door.accept()));
                new.retain_mut(|l| match l.poll() {
                    Some(LinkEvent::Message(m)) => {
                        let link = std::mem::replace(l, Box::new(net.pair().0));
                        d.meet(link, ([9, 9, 9, (unix() % 250) as u8], 1).into(), &m, now);
                        false
                    }
                    e => e.is_none(),
                });
                d.tick(now);
                let mut all = a.lock().unwrap();
                (all[i].desk, all[i].new) = (Some((d, door)), new);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        });
        World {
            all,
            clock,
            dir,
            thread: Some(thread),
        }
    }

    fn at(&self, i: usize) -> PathBuf {
        self.dir.join(format!("db{i}"))
    }

    fn start(&self, i: usize) {
        let mut d = Desk::open(&self.at(i), Box::new(|_, _, _| Ok(()))).unwrap();
        d.mails = true;
        d.is_at(&format!("place{i}.org:7400"), 7400, "D");
        d.look_at("place0.org:7400");
        let all = Arc::downgrade(&self.all);
        d.connect_by(Box::new(move |a| {
            let n: usize = a[5..6].parse().unwrap();
            let all = all.upgrade().ok_or("over")?;
            let weak = Arc::downgrade(&all);
            let all = all.lock().unwrap();
            if n >= all.len() || all[i].cut || all[n].cut || !all[n].runs {
                return Err("nobody there".into());
            }
            Ok(Box::new(Wire(Box::new(all[n].net.connect()), weak, [i, n])) as Box<dyn Link>)
        }));
        let mut all = self.all.lock().unwrap();
        all[i].net = Net::new(1, 0, 0, 0);
        let door: Box<dyn net::link::Acceptor> = Box::new(all[i].net.acceptor());
        (all[i].desk, all[i].new) = (Some((d, door)), vec![]);
        all[i].runs = true;
    }

    /// With the database, while it stands still.
    fn with<T>(&self, i: usize, mut f: impl FnMut(&mut Desk) -> T) -> T {
        until("the database", || {
            let mut all = self.all.lock().unwrap();
            all[i].desk.as_mut().map(|d| f(&mut d.0))
        })
    }

    fn stop(&self, i: usize) {
        until("the database", || {
            let mut all = self.all.lock().unwrap();
            let (mut d, _) = all[i].desk.take()?;
            d.shut_down("bye");
            all[i].runs = false;
            Some(())
        });
    }

    fn pass(&self, t: u64) {
        self.clock.lock().unwrap().0 += t;
        LATER.with(|l| l.set(l.get() + t));
    }

    fn now(&self) -> u64 {
        unix()
    }

    /// Backup `i` of place 0, accepted, with everything.
    fn backup(&self, i: usize) {
        let book = self.with(0, |d| d.book.id);
        prepare_spare(&self.at(i), &book).unwrap();
        self.start(i);
        let o = until("an offer", || self.with(0, |d| d.shown().offers.pop()));
        assert_eq!(o.code, self.with(i, |d| d.shown().code));
        let now = self.now();
        self.with(0, |d| d.accept(&o.key, now)).unwrap();
        self.settled(i);
    }

    /// It has all the main one has.
    fn settled(&self, i: usize) {
        let mut n = 0;
        until("a whole copy", || {
            n += 1;
            if n % 20 == 0 {
                self.pass(6);
            }
            self.with(i, |d| match d.state() {
                State::Spare {
                    accepted, whole, ..
                } => (accepted && whole).then_some(()),
                _ => None,
            })?;
            let k = self.with(i, |d| d.book.keepers.keeper());
            let all = self.count();
            let main = (0..all).find(|j| self.runs(*j) && self.with(*j, |d| d.key.id() == k))?;
            let (a, b) = (
                self.with(main, |d| d.book.count()),
                self.with(i, |d| d.book.count()),
            );
            let last = self.with(main, |d| d.keep.changes.last);
            let have = self.with(i, |d| match &d.keep.role {
                keep::Role::Spare(m) => m.have,
                _ => 0,
            });
            (a == b && last == have).then_some(())
        });
    }

    fn count(&self) -> usize {
        self.all.lock().unwrap().len()
    }

    fn runs(&self, i: usize) -> bool {
        self.all.lock().unwrap()[i].runs
    }

    fn state(&self, i: usize) -> State {
        self.with(i, |d| d.state())
    }

    fn connect(&self, i: usize) -> Box<dyn Link> {
        Box::new(self.all.lock().unwrap()[i].net.connect())
    }

    fn talk(&self, i: usize, wanted: Option<&Wanted>) -> Result<Talk, String> {
        match Talk::begin(self.connect(i), wanted)? {
            Found::Here(t) => Ok(t),
            Found::Elsewhere(_) => panic!(),
        }
    }

    fn pilot(&self, i: usize, name: &str) -> Account {
        let mail = format!("{name}@mail.com");
        let who = (name, PASSWORD, &mail[..]);
        let dir = self.dir.join(name);
        make(&dir, &mut self.talk(i, None).unwrap(), who, "PC", None).unwrap()
    }

    fn zone(&self, i: usize, id: &Identity) -> Box<dyn Link> {
        let mut l = self.connect(i);
        let c = until("a connection", || l.connection());
        let up = zone_line(id, &c, "Z").unwrap();
        l.send(true, Say::Line(up.encode()).encode());
        l
    }

    fn becomes(&self, i: usize, what: State) {
        let mut n = 0;
        until(&format!("{what:?}"), || {
            n += 1;
            if n % 20 == 0 {
                self.pass(1);
            }
            (self.state(i) == what).then_some(())
        });
    }

    fn is_spare(&self, i: usize) {
        let mut n = 0;
        until("a backup", || {
            n += 1;
            if n % 20 == 0 {
                self.pass(5);
            }
            matches!(self.state(i), State::Spare { .. }).then_some(())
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

#[test]
fn the_backup_goes_on_and_the_old_one_comes_back_as_its_backup() {
    let w = World::new("over", 2);
    w.start(0);
    let dave = w.pilot(0, "Dave");
    let mut line = crate::line::Line::begin(w.talk(0, None).unwrap(), &dave, vec![]).unwrap();
    until("ready", || {
        assert_eq!(line.poll(unix()), None);
        line.events.pop()
    });
    w.backup(1);
    // His game hears of it at once.
    until("news", || {
        assert_eq!(line.poll(unix()), None);
        line.events
            .contains(&crate::line::Event::Keepers)
            .then_some(())
    });
    line.close();
    // While it waits it says so, and takes nothing.
    let e = w.talk(1, None).err().unwrap();
    assert!(e.contains("backup"), "{e}");
    let zed = w.pilot(0, "Zed");
    w.pass(6);
    w.settled(1);
    // The main one is cut off: it still runs, and somebody reaches it.
    w.all.lock().unwrap()[0].cut = true;
    let rex = w.pilot(0, "Rex");
    let dup = w.pilot(0, "Twin");
    w.pass(700);
    let _ = w.talk(1, None);
    w.becomes(1, State::Keeper);
    // Everything works there, also with the password.
    let mut t = w.talk(1, Some(&dave.wanted())).unwrap();
    let d2 = enter(&w.dir.join("d2"), &mut t, ("Dave", PASSWORD), "Laptop").unwrap();
    assert_eq!(d2.id, dave.id);
    enter(&w.dir.join("z2"), &mut t, ("Zed", PASSWORD), "Laptop").unwrap();
    let other = {
        let who = ("Twin", PASSWORD, "x@mail.com");
        make(&w.dir.join("other"), &mut t, who, "PC", None).unwrap()
    };
    // It comes back, and finds the other in its place.
    w.all.lock().unwrap()[0].cut = false;
    w.is_spare(0);
    w.settled(0);
    // Rex, made meanwhile, isn't lost; of two of one name one stays.
    until("Rex", || w.with(1, |d| d.book.named("Rex")));
    assert_eq!(w.with(1, |d| d.book.named("Rex")), Some(rex.id));
    assert_eq!(w.with(1, |d| d.book.named("Twin")), Some(other.id));
    assert_ne!(dup.id, other.id);
    let mut t = w.talk(1, None).unwrap();
    enter(&w.dir.join("r2"), &mut t, ("Rex", PASSWORD), "Laptop").unwrap();
    // A game that knew the old one follows.
    let mut zed = zed;
    zed.refresh(&mut t).unwrap();
    assert_eq!(zed.wanted().keepers.keeper(), w.with(1, |d| d.key.id()));
    // And back again by hand, with everything.
    w.pass(6);
    w.settled(0);
    let (k, now) = (w.with(0, |d| d.key.id()), w.now());
    w.with(1, |d| d.hand_over(&k, now)).unwrap();
    w.becomes(0, State::Keeper);
    w.is_spare(1);
    w.settled(1);
    assert!(w.with(0, |d| d.book.named("Rex")).is_some());
    let mut t = w.talk(0, Some(&zed.wanted())).unwrap();
    enter(&w.dir.join("r3"), &mut t, ("Rex", PASSWORD), "Third").unwrap();
}

#[test]
fn a_backup_doesnt_go_on_too_early() {
    let w = World::new("early", 2);
    w.start(0);
    w.pilot(0, "Dave");
    let ids: Vec<Identity> = (0..3).map(|_| Identity::make().unwrap()).collect();
    let _here: Vec<_> = ids.iter().map(|id| w.zone(0, id)).collect();
    w.backup(1);
    until("three zones", || {
        w.pass(1);
        (w.with(0, |d| d.board.zones().len()) == 3).then_some(())
    });
    w.pass(6);
    std::thread::sleep(std::time::Duration::from_millis(200));
    w.stop(0);
    // One of three, and strangers.
    let _one = w.zone(1, &ids[0]);
    let _x = w.zone(1, &Identity::make().unwrap());
    let _y = w.zone(1, &Identity::make().unwrap());
    for _ in 0..40 {
        w.pass(6);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let spare = |s| matches!(s, State::Spare { .. });
    assert!(spare(w.state(1)));
    let _again = [w.zone(1, &ids[0]), w.zone(1, &ids[1])];
    w.becomes(1, State::Keeper);
    // The old one starts, and answers nobody before it knows.
    w.start(0);
    let e = w.talk(0, None).err().unwrap();
    assert!(e.contains("backup"), "{e}");
    w.is_spare(0);
}

#[test]
fn nobody_there_nobody_goes_on() {
    let w = World::new("nobody", 2);
    w.start(0);
    w.backup(1);
    w.stop(0);
    for _ in 0..50 {
        w.pass(60);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(matches!(w.state(1), State::Spare { .. }));
}

#[test]
fn whoever_isnt_accepted_gets_nothing_and_whoever_is_removed_no_more() {
    let w = World::new("strangers", 2);
    w.start(0);
    w.pilot(0, "Dave");
    let book = w.with(0, |d| d.book.id);
    prepare_spare(&w.at(1), &book).unwrap();
    w.start(1);
    let o = until("an offer", || w.with(0, |d| d.shown().offers.pop()));
    w.pass(20);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!w.at(1).join("passwords.key").exists());
    assert!(!w.at(1).join("pilots").exists());
    let now = w.now();
    w.with(0, |d| d.accept(&o.key, now)).unwrap();
    w.settled(1);
    assert!(w.at(1).join("passwords.key").exists());
    w.with(0, |d| d.remove(&o.key, now)).unwrap();
    w.pass(6);
    std::thread::sleep(std::time::Duration::from_millis(100));
    w.stop(0);
    for _ in 0..40 {
        w.pass(60);
        let _ = w.talk(1, None);
    }
    assert!(matches!(w.state(1), State::Spare { .. }));
}

/// All are gone: a copy, as every game and zone has one, is enough.
#[test]
fn anybody_carries_on_after_thirty_days() {
    let w = World::new("revive", 2);
    w.start(0);
    let mut dave = w.pilot(0, "Dave");
    dave.refresh(&mut w.talk(0, None).unwrap()).unwrap();
    let copy = w.talk(0, None).unwrap().book(0).unwrap();
    let book = w.with(0, |d| d.book.id);
    w.stop(0);
    revive(&w.at(1), &book, &copy, "place1.org:7400", w.now()).unwrap();
    w.start(1);
    w.becomes(1, State::Keeper);
    let e = w.talk(1, Some(&dave.wanted())).err().unwrap();
    assert!(e.contains("30 days"), "{e}");
    w.pass(31 * 24 * 3600);
    let mut t = w.talk(1, Some(&dave.wanted())).unwrap();
    dave.refresh(&mut t).unwrap();
    // His password works again once it was set here.
    let two = ("Dave", PASSWORD);
    let e = enter(&w.dir.join("x"), &mut t, two, "Laptop")
        .err()
        .unwrap();
    assert!(e.contains("fit"), "{e}");
    dave.change(&mut t, PASSWORD, "eight blue tigers").unwrap();
    enter(&w.dir.join("x"), &mut t, ("Dave", "eight blue tigers"), "L").unwrap();
}
