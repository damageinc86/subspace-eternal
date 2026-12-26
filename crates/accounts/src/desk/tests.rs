use super::*;
use crate::book::{Copy, Who, WAIT};
use crate::lock::make_words;
use crate::pilot::{
    self, enter, make, recover, recover_by_words, unix, Account, Found, Talk, LATER,
};
use net::memory::Net;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

type Letters = Arc<Mutex<Vec<(String, String)>>>;

/// A database on a thread of its own, and folders of some computers.
struct World {
    net: Net,
    clock: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Desk>>,
    dir: PathBuf,
    letters: Letters,
}

const PASSWORD: &str = "seven red tigers";

impl World {
    fn new(name: &str) -> World {
        let dir = std::env::temp_dir().join(format!("sse-desk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        LATER.with(|l| l.set(0));
        let mut w = World {
            net: Net::new(1, 0, 0, 0),
            clock: Arc::default(),
            stop: Arc::default(),
            thread: None,
            dir,
            letters: Letters::default(),
        };
        w.start();
        w
    }

    fn start(&mut self) {
        let (net, clock, stop) = (self.net.clone(), self.clock.clone(), self.stop.clone());
        let (dir, letters) = (self.dir.join("db"), self.letters.clone());
        self.stop.store(false, Relaxed);
        self.thread = Some(std::thread::spawn(move || {
            let post = move |to: &str, _: &str, text: &str| {
                letters.lock().unwrap().push((to.into(), text.into()));
                Ok(())
            };
            let mut d = Desk::open(&dir, Box::new(post)).unwrap();
            d.mails = true;
            use net::link::Acceptor;
            let mut a = net.acceptor();
            let mut new: Vec<Box<dyn Link>> = Vec::new();
            while !stop.load(Relaxed) {
                net.advance();
                new.extend(std::iter::from_fn(|| a.accept()));
                let now = unix() + clock.load(Relaxed);
                new.retain_mut(|l| match l.poll() {
                    Some(LinkEvent::Message(m)) => {
                        let link = std::mem::replace(l, Box::new(net.pair().0));
                        d.meet(link, "9.9.9.9:1".parse().unwrap(), &m, now);
                        false
                    }
                    e => e.is_none(),
                });
                d.tick(now);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            d
        }));
    }

    fn halt(&mut self) -> Desk {
        self.stop.store(true, Relaxed);
        self.thread.take().unwrap().join().unwrap()
    }

    fn pass(&self, t: u64) {
        self.clock.fetch_add(t, Relaxed);
        LATER.with(|l| l.set(l.get() + t));
    }

    fn talk(&self) -> Talk {
        match Talk::begin(Box::new(self.net.connect()), None).unwrap() {
            Found::Here(t) => t,
            Found::Elsewhere(_) => panic!(),
        }
    }

    fn pc(&self, n: &str) -> PathBuf {
        self.dir.join(n)
    }

    fn dave(&self) -> Account {
        let who = ("Dave", PASSWORD, "Dave@mail.com");
        make(&self.pc("home"), &mut self.talk(), who, "Living room", None).unwrap()
    }

    /// The code in the newest letter.
    fn code(&self, letters: usize) -> String {
        for _ in 0..5000 {
            let l = self.letters.lock().unwrap();
            if l.len() >= letters {
                let t = &l.last().unwrap().1;
                let at = t.find("code is: ").unwrap() + 9;
                return t[at..at + 9].into();
            }
            drop(l);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("no letter came");
    }

    /// A zone that has all of the book.
    fn zone(&self) -> Copy {
        let mut t = self.net.connect();
        t.send(true, Say::Entries(0).encode());
        loop {
            if let Some(LinkEvent::Message(m)) = t.poll() {
                let Some(Tell::Entries { all, more: false }) = Tell::decode(&m) else {
                    panic!()
                };
                let mut c = Copy::new(self.talk().book);
                for e in all {
                    c.add(&e, unix()).unwrap();
                }
                c.caught_up = true;
                return c;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if self.thread.is_some() && !std::thread::panicking() {
            self.halt();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn is(c: &Copy, a: &Account) -> bool {
    c.who(&a.key.id(), unix())
        == Who::Pilot {
            id: a.id,
            name: a.name.clone(),
        }
}

#[test]
fn a_pilot_is_made_and_enters_from_another_computer() {
    let mut w = World::new("made");
    let old = Key::at(&w.pc("home").join("player.key")).unwrap().id();
    let first = w.pc("home").join("player.key");
    let who = ("Dave", PASSWORD, "");
    let home = w.pc("home");
    let mut d = make(&home, &mut w.talk(), who, "Living room", Some(&first)).unwrap();
    assert_eq!(d.id, old, "what was recorded so far is his");
    let e = make(&w.pc("x"), &mut w.talk(), ("dave", PASSWORD, ""), "", None);
    assert_eq!(e.err().unwrap(), NAME_TAKEN);
    let e = make(&w.pc("x"), &mut w.talk(), ("Eve", "eve", ""), "", None);
    assert!(e.err().unwrap().contains("10 letters"));
    let e = enter(&w.pc("x"), &mut w.talk(), ("Dave", "seven red tigerz"), "");
    assert_eq!(e.err().unwrap(), "Name and password don't fit.");
    let e = enter(&w.pc("x"), &mut w.talk(), ("Nobody", PASSWORD), "");
    assert_eq!(e.err().unwrap(), "Name and password don't fit.");
    assert!(
        Account::all(&w.pc("x")).is_empty(),
        "nothing is left behind"
    );
    let e = enter(&home, &mut w.talk(), ("Dave", PASSWORD), "");
    assert_eq!(e.err().unwrap(), pilot_here());
    let l = enter(&w.pc("laptop"), &mut w.talk(), ("DAVE", PASSWORD), "Laptop").unwrap();
    assert_eq!((l.id, &l.name[..]), (d.id, "Dave"));
    assert_ne!(l.key.id(), d.key.id());
    let z = w.zone();
    assert!(is(&z, &d) && is(&z, &l));
    // The database forgets nothing when it starts anew.
    w.halt();
    w.start();
    let all = d.computers(&mut w.talk()).unwrap();
    let labels: Vec<_> = all.iter().map(|c| &c.label[..]).collect();
    assert_eq!(labels, ["Living room", "Laptop"]);
    assert!(l.computers(&mut w.talk()).is_ok());
    // Off the list; the password is still the same.
    let gone = l.key.id();
    d.remove(&mut w.talk(), PASSWORD, &gone).unwrap();
    assert!(l.computers(&mut w.talk()).is_err());
    let z = w.zone();
    assert!(is(&z, &d) && matches!(z.who(&gone, unix()), Who::Not { .. }));
    let mut l = Account::all(&w.pc("laptop")).pop().unwrap();
    assert!(l.is_in(unix()), "it hasn't heard yet");
    assert!(l.refresh(&mut w.talk()).unwrap() && !l.is_in(unix()));
    assert!(enter(&w.pc("laptop"), &mut w.talk(), ("Dave", PASSWORD), "").is_ok());
    // Another password: the old one is over.
    d.change(&mut w.talk(), PASSWORD, "eight blue whales")
        .unwrap();
    let e = enter(&w.pc("pc3"), &mut w.talk(), ("Dave", PASSWORD), "");
    assert_eq!(e.err().unwrap(), "Name and password don't fit.");
    assert!(enter(
        &w.pc("pc3"),
        &mut w.talk(),
        ("Dave", "eight blue whales"),
        ""
    )
    .is_ok());
    // What lies on the disks opens nothing by itself.
    let desk = w.halt();
    let mut all: Vec<u8> = Vec::new();
    for f in walk(&w.dir) {
        all.extend(std::fs::read(f).unwrap());
    }
    for secret in [PASSWORD, "eight blue whales"] {
        assert!(!all.windows(secret.len()).any(|x| x == secret.as_bytes()));
    }
    assert!(!desk.log.concat().contains("mail.com"));
}

fn pilot_here() -> &'static str {
    "This pilot is on this computer already."
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(d).unwrap().flatten().map(|e| e.path());
    all.flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] })
        .collect()
}

#[test]
fn a_code_by_email_gives_the_pilot_back_in_a_week() {
    let w = World::new("mail");
    let mut d = w.dave();
    // (The mark is made on another thread.)
    while std::fs::read(w.dir.join("db/pilots").join(hex(&d.id))).unwrap()[1] == 0 {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    pilot::mail(&mut w.talk(), "Dave", "other@mail.com").unwrap();
    pilot::mail(&mut w.talk(), "Nobody", "dave@mail.com").unwrap();
    pilot::mail(&mut w.talk(), "dave", " DAVE@mail.com").unwrap();
    let code = w.code(1);
    assert_eq!(w.letters.lock().unwrap().len(), 1, "only to his address");
    assert_eq!(w.letters.lock().unwrap()[0].0, "dave@mail.com");
    let new = "nine green parrots";
    let e = recover(&w.pc("new"), &mut w.talk(), ("Dave", "0000 0000", new), "");
    assert!(e.err().unwrap().contains("isn't right"));
    let r = recover(&w.pc("new"), &mut w.talk(), ("Dave", &code, new), "New PC").unwrap();
    let e = recover(&w.pc("new2"), &mut w.talk(), ("Dave", &code, new), "");
    assert!(e.is_err(), "a code is good once");
    assert!(!r.is_in(unix()) && d.is_in(unix()));
    // His own computer warns him.
    assert!(d.refresh(&mut w.talk()).unwrap());
    assert_eq!(d.open_requests(unix()).len(), 1);
    // The old password still works meanwhile, the new one doesn't yet.
    assert!(enter(&w.pc("a"), &mut w.talk(), ("Dave", new), "").is_err());
    w.pass(WAIT);
    assert!(r.is_in(unix()));
    assert!(is(&w.zone(), &r) && !is(&w.zone(), &d));
    assert!(enter(&w.pc("a"), &mut w.talk(), ("Dave", new), "").is_ok());
    assert!(enter(&w.pc("b"), &mut w.talk(), ("Dave", PASSWORD), "").is_err());
}

#[test]
fn his_password_stops_a_thief_even_without_the_database() {
    let mut w = World::new("stop");
    let mut d = w.dave();
    let mut thief = Account::all(&w.pc("home")).pop().unwrap();
    thief.ask_here(&mut w.talk(), "all mine now haha").unwrap();
    d.refresh(&mut w.talk()).unwrap();
    let ask = d.open_requests(unix())[0].ask;
    let mut z = w.zone();
    w.halt();
    assert!(d.stop(None, "all mine now haha", ask).is_err());
    assert_eq!(d.stop(None, PASSWORD, ask), Ok(false));
    assert!(d.open_requests(unix()).is_empty());
    let p = pilot::Pass::decode(&d.pass().encode()).unwrap();
    assert_eq!(p, d.pass());
    assert!(p.stops.iter().all(|s| z.stop(s)) && p.stops.len() == 1);
    // And with it: gone for good.
    w.start();
    assert_eq!(d.stop(Some(&mut w.talk()), PASSWORD, ask), Ok(true));
    w.pass(2 * WAIT);
    assert!(enter(&w.pc("a"), &mut w.talk(), ("Dave", PASSWORD), "").is_ok());
    let e = enter(&w.pc("b"), &mut w.talk(), ("Dave", "all mine now haha"), "");
    assert!(e.is_err());
}

#[test]
fn words_bring_it_back_from_who_knows_the_password() {
    let w = World::new("words");
    let mut d = w.dave();
    let words = make_words().unwrap();
    d.words(&mut w.talk(), PASSWORD, &words).unwrap();
    let get = |w: &World, words: &str| {
        let who = ("Dave", words, "nine green parrots");
        recover_by_words(&w.pc("new"), &mut w.talk(), who, "")
    };
    assert!(get(&w, &words).is_err(), "not before a week is over");
    w.pass(WAIT);
    let mut thief = enter(&w.pc("evil"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    thief
        .change(&mut w.talk(), PASSWORD, "all mine now haha")
        .unwrap();
    thief
        .remove(&mut w.talk(), "all mine now haha", &d.key.id())
        .unwrap();
    assert!(get(&w, &make_words().unwrap()).is_err());
    let back = get(&w, &words).unwrap();
    assert!(is(&w.zone(), &back) && !is(&w.zone(), &thief));
}

#[test]
fn guessing_is_slow_and_the_own_computers_dont_mind() {
    let w = World::new("guess");
    let d = w.dave();
    let mut t = w.talk();
    let mut tries = 0;
    loop {
        let e = enter(&w.pc("x"), &mut t, ("Dave", "guess number one"), "");
        tries += 1;
        if e.err().unwrap() == SLOWLY {
            break;
        }
        assert!(tries < 10);
    }
    assert_eq!(tries, TRIES + 1);
    assert!(enter(&w.pc("x"), &mut t, ("Dave", PASSWORD), "").is_err());
    assert!(d.computers(&mut t).is_ok());
    w.pass(15 * MINUTE);
    let mut t = w.talk();
    assert!(enter(&w.pc("x"), &mut t, ("Dave", PASSWORD), "").is_ok());
    // New pilots: so many a day from one home.
    for n in ["A1", "A2"] {
        make(&w.pc(n), &mut t, (n, PASSWORD, ""), "", None).unwrap();
    }
    let e = make(&w.pc("A3"), &mut t, ("A3", PASSWORD, ""), "", None);
    assert!(e.err().unwrap().contains("Too many"));
}

#[test]
fn junk_and_strangers_get_nothing() {
    let w = World::new("junk");
    let d = w.dave();
    let mut rng = net::memory::Rng(9);
    for _ in 0..300 {
        let mut l = w.net.connect();
        let mut b = match rng.below(4) {
            0 => Say::LoginEnd(vec![1; 64]).encode(),
            1 => Say::Set {
                name: "Dave".into(),
                request: vec![2; 32],
            }
            .encode(),
            2 => Say::Computers {
                device: d.key.id(),
                proof: [0; 64],
            }
            .encode(),
            _ => Say::Own(d.id).encode(),
        };
        let i = rng.below(b.len() as u32) as usize;
        b[i] = rng.below(256) as u8;
        l.send(true, b);
    }
    let mut t = w.talk();
    assert!(d.computers(&mut t).is_ok());
    // Somebody else's proof, for another connection.
    let s = Say::Computers {
        device: d.key.id(),
        proof: crate::say::prove_computer(&d.key, &[1; 32]),
    };
    let mut l = w.net.connect();
    l.send(true, s.encode());
    let m = loop {
        if let Some(LinkEvent::Message(m)) = l.poll() {
            break m;
        }
    };
    assert!(matches!(Tell::decode(&m), Some(Tell::No(_))));
}

#[test]
fn a_damaged_book_keeps_what_is_good() {
    let mut w = World::new("damaged");
    w.dave();
    make(&w.pc("b"), &mut w.talk(), ("Ace", PASSWORD, ""), "", None).unwrap();
    w.halt();
    let f = w.dir.join("db/book.bin");
    let b = std::fs::read(&f).unwrap();
    std::fs::write(&f, &b[..b.len() - 5]).unwrap();
    w.start();
    let d = w.halt();
    assert_eq!(d.book.pilots(), 1);
    assert!(d.log[0].contains("damaged") && w.dir.join("db/book.damaged").is_file());
}
