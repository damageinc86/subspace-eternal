use super::*;
use crate::book::WAIT;
use crate::lock::make_words;
use crate::pilot::Stopped;
use crate::pilot::{self, make, recover, recover_by_words, unix, Account, Found, Talk, LATER};
use net::memory::Net;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

type Letters = Arc<Mutex<Vec<(String, String)>>>;

/// A database on a thread of its own, and folders of some computers.
pub struct World {
    pub net: Net,
    clock: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Desk>>,
    dir: PathBuf,
    letters: Letters,
    /// It is a pilot database, which gives tickets.
    tickets: bool,
}

const PASSWORD: &str = "seven red tigers";

/// Wait for it, up to a while.
pub fn until<T>(mut f: impl FnMut() -> Option<T>) -> T {
    for _ in 0..20_000 {
        if let Some(t) = f() {
            return t;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("that never came");
}

impl World {
    pub fn new(name: &str) -> World {
        World::with(name, false)
    }

    /// With tickets.
    pub fn database(name: &str) -> World {
        World::with(name, true)
    }

    fn with(name: &str, tickets: bool) -> World {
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
            tickets,
        };
        w.start();
        w
    }

    pub fn start(&mut self) {
        let (net, clock, stop) = (self.net.clone(), self.clock.clone(), self.stop.clone());
        let (dir, letters) = (self.dir.join("db"), self.letters.clone());
        self.stop.store(false, Relaxed);
        let tickets = self.tickets;
        self.thread = Some(std::thread::spawn(move || {
            let post = move |to: &str, _: &str, text: &str| {
                letters.lock().unwrap().push((to.into(), text.into()));
                Ok(())
            };
            let mut d = Desk::open(&dir, Box::new(post), unix()).unwrap();
            d.mails = true;
            if tickets {
                d.give_tickets().unwrap();
            }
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

    pub fn halt(&mut self) -> Desk {
        self.stop.store(true, Relaxed);
        self.thread.take().unwrap().join().unwrap()
    }

    pub fn pass(&self, t: u64) {
        self.clock.fetch_add(t, Relaxed);
        LATER.with(|l| l.set(l.get() + t));
    }

    pub fn talk(&self) -> Talk {
        match Talk::begin(Box::new(self.net.connect())).unwrap() {
            Found::Here(t) => t,
            Found::Elsewhere(_) => panic!(),
        }
    }

    pub fn pc(&self, n: &str) -> PathBuf {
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

    /// A zone that has all pilots.
    fn zone(&self) -> People {
        let at = self.dir.join("zone.bin");
        let _ = std::fs::remove_file(&at);
        pilot::keep_copy(&at, &mut self.talk()).unwrap();
        People::open(&at).unwrap().0
    }

    fn mail(&self, name: &str, to: &str) {
        assert_eq!(pilot::mail(&mut [self.talk()], name, to), Ok(1));
    }

    fn recover(&self, pc: &str, who: (&str, &str, &str), label: &str) -> Result<Account, String> {
        recover(&self.pc(pc), &mut [self.talk()], who, label)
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

fn is(c: &People, a: &Account) -> bool {
    c.whose(&a.key.id(), unix()) == Some((a.id, true))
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
    let e = make(
        &w.pc("x"),
        &mut w.talk(),
        ("dave", "eight blue whales", ""),
        "",
        None,
    );
    assert_eq!(e.err().unwrap(), NAME_TAKEN);
    let e = make(&w.pc("x"), &mut w.talk(), ("Eve", "eve", ""), "", None);
    assert!(e.err().unwrap().contains("10 letters"));
    let e = enter(&w.pc("x"), &mut w.talk(), ("Dave", "seven red tigerz"), "");
    assert_eq!(e.err().unwrap(), "Name, password and pilot code don't fit.");
    let e = enter(&w.pc("x"), &mut w.talk(), ("Nobody", PASSWORD), "");
    assert_eq!(e.err().unwrap(), "Name, password and pilot code don't fit.");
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
    assert!(is(&z, &d) && z.whose(&gone, unix()) == Some((d.id, false)));
    let mut l = Account::all(&w.pc("laptop")).pop().unwrap();
    assert!(l.is_in(unix()), "it hasn't heard yet");
    assert!(l.refresh(&mut w.talk()).unwrap() && !l.is_in(unix()));
    assert!(enter(&w.pc("laptop"), &mut w.talk(), ("Dave", PASSWORD), "").is_ok());
    // Another password: the old one is over.
    d.change(&mut w.talk(), PASSWORD, "eight blue whales")
        .unwrap();
    let e = enter(&w.pc("pc3"), &mut w.talk(), ("Dave", PASSWORD), "");
    assert_eq!(e.err().unwrap(), "Name, password and pilot code don't fit.");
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
    w.mail("Dave", "other@mail.com");
    w.mail("Nobody", "dave@mail.com");
    w.mail("dave", " DAVE@mail.com");
    let code = w.code(1);
    assert_eq!(w.letters.lock().unwrap().len(), 1, "only to his address");
    assert_eq!(w.letters.lock().unwrap()[0].0, "dave@mail.com");
    let new = "nine green parrots";
    let e = w.recover("new", ("Dave", "0000 0000", new), "");
    assert!(e.err().unwrap().contains("isn't right"));
    let r = w.recover("new", ("Dave", &code, new), "New PC").unwrap();
    let e = w.recover("new2", ("Dave", &code, new), "");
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
    assert!(d
        .stop(Err("away".into()), "all mine now haha", ask)
        .is_err());
    let away = || Err("away".to_owned());
    assert_eq!(d.stop(away(), PASSWORD, ask), Ok(Stopped::NotThereYet));
    assert!(d.must_tell());
    assert!(d.open_requests(unix()).is_empty());
    let p = pilot::Pass::decode(&d.pass().encode()).unwrap();
    assert_eq!(p, d.pass());
    assert_eq!(z.view(&d.id, unix()).unwrap().open.len(), 1);
    let p = Parcel::only(p.told.unwrap());
    assert!(z.take(&p, Word::None, unix()).unwrap().news);
    assert!(z.view(&d.id, unix()).unwrap().open.is_empty());
    // The database hears of it as soon as it is back: gone for good.
    w.start();
    assert!(d.refresh(&mut w.talk()).unwrap() && !d.must_tell());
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
    let mut d = d;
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
    // He can still remove a computer, or change the password.
    let to = "eight blue whales";
    d.change(&mut t, PASSWORD, to).unwrap();
    d.change(&mut t, to, PASSWORD).unwrap();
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
                mark: d.book,
                name: "Dave".into(),
                request: vec![2; 32],
            }
            .encode(),
            2 => Say::Computers {
                device: d.key.id(),
                proof: [0; 64],
            }
            .encode(),
            _ => Say::Story(d.id, 0).encode(),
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
fn a_damaged_file_keeps_what_is_good() {
    let mut w = World::new("damaged");
    let d = w.dave();
    make(&w.pc("b"), &mut w.talk(), ("Ace", PASSWORD, ""), "", None).unwrap();
    w.halt();
    let f = w.dir.join("db/people.bin");
    let b = std::fs::read(&f).unwrap();
    let mut bad = b.clone();
    let n = b.len();
    bad[n - 200..n - 100].fill(0);
    std::fs::write(&f, &bad).unwrap();
    w.start();
    let x = w.halt();
    assert_eq!(x.people.len(), 1);
    assert!(w.dir.join("db/people.damaged").is_file());
    drop(x);
    std::fs::write(&f, &b).unwrap();
    // What passwords are proven with is gone: it doesn't start, and says why.
    let k = w.dir.join("db/lodges.bin");
    let was = std::fs::read(&k).unwrap();
    std::fs::remove_file(&k).unwrap();
    let e = Desk::open(&w.dir.join("db"), Box::new(|_, _, _| Ok(())), unix());
    assert!(e.err().unwrap().contains("Put back your last copy") && !k.exists());
    std::fs::write(&k, was).unwrap();
    // A pilot's file that can't be read isn't an empty one.
    let p = w.dir.join("db/pilots").join(hex(&d.id));
    std::fs::rename(&p, p.with_extension("x")).unwrap();
    std::fs::create_dir(&p).unwrap();
    w.start();
    let e = d.computers(&mut w.talk());
    assert!(e.err().unwrap().contains("can't read"));
}

/// (Anybody could type five wrong codes for him.)
#[test]
fn strangers_dont_use_up_a_code() {
    let w = World::new("burn");
    let d = w.dave();
    w.mail("Dave", "dave@mail.com");
    let code = w.code(1);
    let k = Key::from_seed(&random().unwrap());
    let mut l = w.net.connect();
    for _ in 0..20 {
        let deed = Deed::Ask {
            by: By::Email,
            master: k.id(),
            device: k.id(),
        };
        let say = Say::Code {
            code: "0".into(),
            step: Step::new(&d.book, d.id, [0; 32], deed, &[], None),
        };
        l.send(true, say.encode());
    }
    let who = ("Dave", &code[..], "eight blue whales");
    assert!(w.recover("new", who, "").is_ok());
}

#[test]
fn a_long_history_is_no_trouble() {
    let w = World::new("many");
    let mut d = w.dave();
    let mut old = Account::all(&w.pc("home")).pop().unwrap();
    // (His word alone; no new password each time, or it would take minutes.)
    let m = Key::from_seed(&open_master(&d));
    let mut l = w.net.connect();
    for i in 0..150u8 {
        let to = if i % 2 == 0 { vec![[i; 32]] } else { vec![] };
        let last = d.face(unix()).unwrap().last;
        let step = Step::new(&d.book, d.id, last, Deed::Vouch(to), &[&m], None);
        let say = Say::Do {
            id: d.id,
            steps: vec![step],
            sealed: None,
            work: 0,
            label: String::new(),
        };
        l.send(true, say.encode());
        let m = until(|| match l.poll()? {
            LinkEvent::Message(m) => Tell::decode(&m),
            _ => panic!(),
        });
        assert!(m == Tell::Done, "{m:?}");
        d.refresh(&mut w.talk()).unwrap();
    }
    assert!(d.pass().encode().len() < 16_000);
    enter(&w.pc("x"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    let new = "eight blue whales";
    old.change(&mut w.talk(), PASSWORD, new).unwrap();
}

fn open_master(a: &Account) -> [u8; 32] {
    let s = crate::lock::stretch_with(&a.book, &a.name, PASSWORD, a.code()).unwrap();
    *a.open_with(&s).unwrap()
}

/// The answer got lost on the way: trying again finds him.
#[test]
fn making_a_pilot_twice_is_once() {
    let w = World::new("twice");
    w.dave();
    let who = ("Dave", PASSWORD, "");
    let home2 = w.pc("home2").join("pilots");
    std::fs::create_dir_all(&home2).unwrap();
    // (As it was when the answer got lost: only his code is on the disk.)
    let at = home2.join(format!("{}.code", hex(&net::cert::sha256(b"dave")[..8])));
    veil::write(&at, Lock::default(), b"TEST-C0DE").unwrap();
    let again = make(&w.pc("home2"), &mut w.talk(), who, "", None).unwrap();
    assert!(again.is_in(unix()) && again.code() == "TEST-C0DE" && !at.exists());
    let e = make(
        &w.pc("x"),
        &mut w.talk(),
        ("Dave", "eight blue whales", ""),
        "",
        None,
    );
    assert_eq!(e.err().unwrap(), NAME_TAKEN);
}

/// The database hides a request from him; a zone tells.
#[test]
fn a_zone_tells_what_the_database_hides() {
    let w = World::new("hides");
    let mut d = w.dave();
    let mut thief = Account::all(&w.pc("home")).pop().unwrap();
    thief.ask_here(&mut w.talk(), "all mine now haha").unwrap();
    let mut z = w.zone();
    assert!(d.open_requests(unix()).is_empty(), "nobody told him");
    let asks = z.story(&d.id).unwrap().told().write(W(vec![])).0;
    assert!(d.hear(&asks).unwrap() && !d.hear(&asks).unwrap());
    let ask = d.open_requests(unix())[0].ask;
    d.stop(Err("away".into()), PASSWORD, ask).unwrap();
    assert!(d.open_requests(unix()).is_empty());
    let p = Parcel::only(d.pass().told.unwrap());
    assert!(z.take(&p, Word::None, unix()).unwrap().news);
    // Kept, also by another part of the game with an older copy.
    thief.save().unwrap();
    let a = Account::all(&w.pc("home")).pop().unwrap();
    assert!(a.open_requests(unix()).is_empty());
}

/// His own new password reached the laptop late: there he enters again at
/// once. And a stop that comes too late says so.
#[test]
fn a_computer_that_was_away_isnt_stuck() {
    let w = World::new("late");
    let mut d = w.dave();
    let mut l = enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    let new = "eight blue whales";
    d.ask_here(&mut w.talk(), new).unwrap();
    w.pass(WAIT);
    l.refresh(&mut w.talk()).unwrap();
    assert!(!l.is_listed(unix()));
    copy_all(&w.pc("lap"), &w.pc("lap2")).unwrap();
    let l = enter(&w.pc("lap"), &mut w.talk(), ("Dave", new), "").unwrap();
    assert!(l.is_in(unix()) && is(&w.zone(), &l));
    assert_eq!(Account::all(&w.pc("lap")).len(), 1);
    // Whoever asked says that it counts; a week later nothing stops it.
    let mut old = Account::all(&w.pc("lap2")).pop().unwrap();
    let ask = old.story().face().open[0].ask;
    d.refresh(&mut w.talk()).unwrap();
    w.pass(WAIT + 5);
    let r = old.stop(Ok(w.talk()), PASSWORD, ask);
    assert_eq!(r, Ok(Stopped::TooLate));
}

/// Without the code the password is worth nothing, also with all the
/// database's files. A new password keeps the code.
#[test]
fn the_pilot_code_is_needed_on_a_new_computer() {
    let w = World::new("code");
    let mut d = w.dave();
    assert_eq!(d.code(), "TEST-C0DE");
    for code in ["", "K7QF-29XM", "junk"] {
        let who = ("Dave", PASSWORD, code);
        let e = crate::pilot::enter(&w.pc("x"), &mut w.talk(), who, "");
        let e = e.err().unwrap();
        assert!(e.contains("code"), "{e}");
    }
    let new = "eight blue tigers";
    d.change(&mut w.talk(), PASSWORD, new).unwrap();
    assert_eq!(d.code(), "TEST-C0DE");
    let l = enter(&w.pc("l"), &mut w.talk(), ("Dave", new), "").unwrap();
    assert_eq!(l.code(), "TEST-C0DE");
}

/// A copy of an older build has everybody's: they go, once, and all else stays.
#[test]
fn an_old_copy_loses_what_passwords_are_proven_with() {
    let mut w = World::new("strip");
    let dave = w.dave();
    let zoe = make(&w.pc("z"), &mut w.talk(), ("Zoe", PASSWORD, ""), "", None).unwrap();
    drop(w.halt());
    // (The directory's own file: as a copy was.)
    let at = w.pc("old/people.bin");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::copy(w.dir.join("db/people.bin"), &at).unwrap();
    let was = People::open(&at).unwrap().0;
    assert!(!was.sealed(&zoe.id).is_empty());
    let sums = was.sums(false).clone();
    drop(was);
    for _ in 0..2 {
        let (p, wrong) = People::open_copy(&at).unwrap();
        assert!(wrong.is_none() && p.sums(false) == &sums && p.len() == 2);
        assert!(p.sealed(&zoe.id).is_empty() && p.sealed(&dave.id).is_empty());
    }
}

/// A directory is gone, and a new one is there that never heard of it. A game
/// brings its own pilot: he is himself again, by name and password also on another
/// computer. Whoever starts anew instead gets the name as well.
#[test]
fn a_directory_that_was_replaced_has_no_say() {
    let old = World::new("replaced");
    let mut dave = old.dave();
    pilot::bring(&old.pc("home"), &mut dave, &mut old.talk()).unwrap();
    let who = ("Zoe", PASSWORD, "");
    let mut zoe = make(&old.pc("zoe"), &mut old.talk(), who, "", None).unwrap();
    let words = crate::lock::make_words().unwrap();
    zoe.words(&mut old.talk(), PASSWORD, &words).unwrap();
    // (They count after a week.)
    old.pass(WAIT + 5);
    zoe.refresh(&mut old.talk()).unwrap();
    // A zone's copy has no more than who they are; nor does anybody get more
    // who asks the directory.
    let copy = old.pc("zone/people.bin");
    pilot::keep_copy(&copy, &mut old.talk()).unwrap();
    let c = People::open(&copy).unwrap().0;
    assert!(c.len() == 2 && c.sealed(&zoe.id).is_empty() && c.sealed(&dave.id).is_empty());
    let told = old.talk().story(&zoe.id).unwrap().unwrap();
    assert!(told.sealed.len() == 1 && told.sealed[0].secret.upload.is_empty());
    drop(c);
    let new = World::new("instead");
    assert!(enter(&new.pc("l"), &mut new.talk(), ("Dave", PASSWORD), "").is_err());
    pilot::bring(&old.pc("home"), &mut dave, &mut new.talk()).unwrap();
    let d = enter(&new.pc("l"), &mut new.talk(), ("Dave", PASSWORD), "").unwrap();
    assert!(d.is_in(unix()) && d.name == "Dave" && d.id == dave.id);
    // Of Zoe a zone tells. Her words are enough (after a week, as anywhere they
    // are new), her password isn't.
    pilot::keep_copy(&copy, &mut new.talk()).unwrap();
    new.pass(WAIT + 5);
    pilot::keep_copy(&copy, &mut new.talk()).unwrap();
    let e = enter(&new.pc("z"), &mut new.talk(), ("Zoe", PASSWORD), "");
    assert!(e.err().unwrap().contains("12 words"));
    let who = ("Zoe", &words[..], "eight blue whales");
    let z = recover_by_words(&new.pc("z"), &mut new.talk(), who, "").unwrap();
    assert!(z.is_in(unix()) && z.id == zoe.id);
    // Another new one, where she begins anew instead.
    let new = World::new("anew");
    pilot::keep_copy(&copy, &mut new.talk()).unwrap();
    // Zoe doesn't know her password any more.
    let mut e = make(
        &new.pc("e"),
        &mut new.talk(),
        ("Zoe", "nine pink tigers", ""),
        "",
        None,
    )
    .unwrap();
    e.refresh(&mut new.talk()).unwrap();
    let all = new.talk().who("Zoe").unwrap();
    let names: Vec<_> = all.iter().map(|n| (n.id == e.id, &n.name[..])).collect();
    assert_eq!(names, [(true, "Zoe"), (false, "Zoe~2")]);
    // A name somebody has at the new one itself stays his.
    let r = make(
        &new.pc("x"),
        &mut new.talk(),
        ("Zoe", "other words here", ""),
        "",
        None,
    );
    assert!(r.is_err());
    // A zone that knew the old ones first, and now asks the new directory.
    let mut z = old.zone();
    z.home = Some(new.talk().mark);
    z.take(&new.zone().parcel(&e.id).unwrap(), Word::None, unix())
        .unwrap();
    assert_eq!(z.shown(&e.id).as_deref(), Some("Zoe"));
    z.home = Some(old.talk().mark);
    assert_eq!(z.shown(&e.id).as_deref(), Some("Zoe~2"));
}

/// A pilot from before there were codes gets one with his next password, and
/// his other computer can say so.
#[test]
fn an_old_pilot_gets_his_code_on_one_of_two_computers() {
    let mut w = World::new("nocode");
    let mut pc = w.dave();
    let secret = pc.drop_code(&mut w.talk(), PASSWORD);
    // (As the build before left it.)
    let mut d = w.halt();
    d.private(&pc.id).unwrap().secrets.push(secret);
    d.save(&pc.id).unwrap();
    drop(d);
    w.start();
    let who = ("Dave", PASSWORD, "");
    // On this one something went wrong before: a code nobody has is left.
    let there = w.pc("lap").join("pilots");
    std::fs::create_dir_all(&there).unwrap();
    let left = there.join(format!("{}.code", hex(&net::cert::sha256(b"dave")[..8])));
    veil::write(&left, Lock::default(), b"K7QF-29XM").unwrap();
    let mut lap = crate::pilot::enter(&w.pc("lap"), &mut w.talk(), who, "").unwrap();
    assert!(lap.code().is_empty() && !lap.code_is_unknown());
    // The same password, but nobody opens his lock with that alone any more.
    pc.get_code(&mut w.talk(), PASSWORD).unwrap();
    assert_eq!(pc.code(), "TEST-C0DE");
    let e = crate::pilot::enter(&w.pc("thief"), &mut w.talk(), who, "").err();
    assert!(e.unwrap().contains("pilot code"));
    pc.get_code(&mut w.talk(), PASSWORD).unwrap();
    let (b, c) = ("eight blue tigers", "nine pink tigers");
    pc.change(&mut w.talk(), PASSWORD, b).unwrap();
    assert_eq!(pc.code(), "TEST-C0DE");
    let e = lap.change(&mut w.talk(), b, c).unwrap_err();
    assert!(e.contains("pilot code"), "{e}");
    assert!(lap.code_is_unknown());
    lap.type_code("test c0de").unwrap();
    lap.change(&mut w.talk(), b, c).unwrap();
    assert_eq!(lap.code(), "TEST-C0DE");
}

/// With the code every pilot has in these tests.
pub(super) fn enter(
    dir: &Path,
    t: &mut Talk,
    (name, password): (&str, &str),
    label: &str,
) -> Result<Account, String> {
    crate::pilot::enter(dir, t, (name, password, "test-code"), label)
}

/// Folders the build before made: `SSE_OLD` (a directory's `pilots`) and
/// `SSE_GAME` (a game's folder of online play).
#[test]
#[ignore = "needs such folders"]
fn folders_from_before() {
    let w = std::env::temp_dir().join(format!("sse-before-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&w);
    copy_all(
        Path::new(&std::env::var("SSE_OLD").unwrap()),
        &w.join("pilots"),
    )
    .unwrap();
    let d = Desk::open(&w.join("pilots"), Box::new(|_, _, _| Ok(())), unix()).unwrap();
    println!("{:?}", d.log);
    for id in d.people.ids() {
        let s = d.people.story(id).unwrap();
        println!(
            "{:?} {} steps, {:?}",
            d.people.shown(id),
            s.steps().len(),
            s.face().open
        );
    }
    assert!(!d.people.is_empty() && w.join("pilots-before/book.bin").is_file());
    let n = d.people.len();
    drop(d);
    let d = Desk::open(&w.join("pilots"), Box::new(|_, _, _| Ok(())), unix()).unwrap();
    assert_eq!((d.people.len(), d.lodges.len()), (n, 1));
    for a in Account::all(Path::new(&std::env::var("SSE_GAME").unwrap())) {
        let his = d.people.story(&a.id).map(|s| s.face().last);
        println!(
            "{} code {}, there {}",
            a.name,
            !a.code().is_empty(),
            his.is_some()
        );
        assert!(a.is_in(unix()));
        assert!(his.is_none_or(|l| l == a.story().face().last));
    }
    let _ = std::fs::remove_dir_all(&w);
}

mod tickets {
    use super::*;
    use crate::ticket::{Bad, Ticket, LASTS};

    const ZONE: [u8; 32] = [3; 32];

    #[test]
    fn a_pilot_gets_a_ticket_for_one_zone() {
        let w = World::database("ticket");
        let mut dave = w.dave();
        let mut t = w.talk();
        let key = t.tickets.expect("it gives tickets");
        let b = dave.ticket(&mut t, &ZONE).unwrap();
        let me = dave.key.id();
        let got = Ticket::check(&b, &key, &ZONE, &me, t.now).unwrap();
        assert_eq!((got.database, got.pilot), (t.key, dave.id));
        assert_eq!((&got.name[..], &got.squad[..]), ("Dave", ""));
        assert_eq!(
            got.last,
            dave.pass()
                .told
                .unwrap()
                .story(t.now)
                .unwrap()
                .0
                .face()
                .last
        );
        assert_eq!(got.until - got.from, LASTS);
        let other = Ticket::check(&b, &key, &[4; 32], &me, t.now);
        assert_eq!(other, Err(Bad::OtherZone));
        // Each is another one.
        let again = dave.ticket(&mut t, &ZONE).unwrap();
        let again = Ticket::check(&again, &key, &ZONE, &me, t.now).unwrap();
        assert_ne!(again.number, got.number);
    }

    #[test]
    fn a_ticket_says_the_squad() {
        let w = World::database("ticket-squad");
        let mut dave = w.dave();
        let mut t = w.talk();
        let s = dave.ticket(&mut t, &ZONE);
        assert!(s.is_ok());
        let key = t.tickets.unwrap();
        drop(t);
        let to = crate::squads::command(&mut dave, &mut w.talk(), "?squadcreate=The Aces:tiger");
        to.unwrap();
        let mut t = w.talk();
        let b = dave.ticket(&mut t, &ZONE).unwrap();
        let got = Ticket::check(&b, &key, &ZONE, &dave.key.id(), t.now).unwrap();
        assert_eq!(got.squad, "The Aces");
    }

    #[test]
    fn no_ticket_for_another_computer() {
        let w = World::database("ticket-other");
        let dave = w.dave();
        let mut t = w.talk();
        let c = t.connection().unwrap();
        let stranger = Key::from_seed(&[9; 32]);
        let ask = |device: &Id, proof| Say::Ticket {
            device: *device,
            proof,
            zone: ZONE,
        };
        let no = "This computer isn't on that pilot's list.";
        // Somebody's own key, which no pilot has.
        let s = ask(&stranger.id(), crate::say::prove_computer(&stranger, &c));
        assert_eq!(t.ask(&s).map(|_| ()), Err(no.to_owned()));
        // Dave's, in a stranger's hand; and Dave's, from another connection.
        let s = ask(&dave.key.id(), crate::say::prove_computer(&stranger, &c));
        assert_eq!(t.ask(&s).map(|_| ()), Err(no.to_owned()));
        let s = ask(
            &dave.key.id(),
            crate::say::prove_computer(&dave.key, &[1; 32]),
        );
        assert_eq!(t.ask(&s).map(|_| ()), Err(no.to_owned()));
        let s = ask(&dave.key.id(), crate::say::prove_computer(&dave.key, &c));
        assert!(t.ask(&s).is_ok());
    }

    #[test]
    fn tickets_outlive_a_restart() {
        let mut w = World::database("ticket-restart");
        let key = w.talk().tickets;
        assert!(key.is_some());
        w.halt();
        w.start();
        assert_eq!(w.talk().tickets, key);
    }

    #[test]
    fn not_too_many() {
        let w = World::database("ticket-many");
        let dave = w.dave();
        let mut t = w.talk();
        for _ in 0..30 {
            dave.ask_ticket(&mut t, &ZONE).unwrap();
        }
        let no = "Too many tries. Wait a while and try again.";
        assert_eq!(dave.ask_ticket(&mut t, &ZONE), Err(no.to_owned()));
        w.pass(60);
        assert!(dave.ask_ticket(&mut w.talk(), &ZONE).is_ok());
    }

    #[test]
    fn a_directory_gives_none() {
        let w = World::new("ticket-none");
        let mut dave = w.dave();
        let mut t = w.talk();
        assert_eq!(t.tickets, None);
        let no = "This directory gives no tickets.";
        assert_eq!(dave.ticket(&mut t, &ZONE), Err(no.to_owned()));
    }
}
