use super::*;
use crate::pilot::{self, enter, make, recover, unix, Account, Found, Talk, LATER, NEEDS_CODE};
use net::memory::Net;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

mod login;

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
        let who = ("Dave", PASSWORD, "");
        make(&self.pc("home"), &mut self.talk(), who, "Living room", None).unwrap()
    }

    /// With his address linked.
    fn dave_with_mail(&self) -> Account {
        let who = ("Dave", PASSWORD, "Dave@mail.com");
        let mut d = make(&self.pc("home"), &mut self.talk(), who, "Home", None).unwrap();
        assert_eq!(d.unsent, None);
        d.linked(&mut self.talk(), (&self.code(1), "")).unwrap();
        d
    }

    /// The code in the newest letter.
    fn code(&self, letters: usize) -> String {
        for _ in 0..5000 {
            let l = self.letters.lock().unwrap();
            if let Some(t) = l.get(letters - 1).map(|l| &l.1) {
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
        pilot::mail(&mut self.talk(), name, to).unwrap();
    }

    fn recover(&self, pc: &str, who: (&str, &str, &str), label: &str) -> Result<Account, String> {
        recover(&self.pc(pc), &mut self.talk(), who, false, label)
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
    c.whose(&a.key.id()) == Some((a.id, true))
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
    assert_eq!(e.err().unwrap(), "Name and password don't fit.");
    let e = enter(&w.pc("x"), &mut w.talk(), ("Nobody", PASSWORD), "");
    assert_eq!(e.err().unwrap(), "Name and password don't fit.");
    assert!(
        Account::all(&w.pc("x")).is_empty(),
        "nothing is left behind"
    );
    let e = enter(&home, &mut w.talk(), ("Dave", PASSWORD), "");
    assert_eq!(e.err().unwrap(), pilot_here());
    let mut l = enter(&w.pc("laptop"), &mut w.talk(), ("DAVE", PASSWORD), "Laptop").unwrap();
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
    d.remove(&mut w.talk(), PASSWORD, &gone, "").unwrap();
    assert!(l.computers(&mut w.talk()).is_err());
    let z = w.zone();
    assert!(is(&z, &d) && z.whose(&gone) == Some((d.id, false)));
    let mut l = Account::all(&w.pc("laptop")).pop().unwrap();
    assert!(l.is_in(), "it hasn't heard yet");
    assert!(l.refresh(&mut w.talk()).unwrap() && !l.is_in());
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

/// A whole folder.
pub(super) fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let to = to.join(e.file_name());
        if e.path().is_dir() {
            copy_all(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(d).unwrap().flatten().map(|e| e.path());
    all.flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] })
        .collect()
}

#[test]
fn a_code_by_email_gives_the_pilot_back_at_once() {
    let w = World::new("mail");
    let mut d = w.dave_with_mail();
    w.mail("Dave", "other@mail.com");
    w.mail("Nobody", "dave@mail.com");
    w.mail("dave", " DAVE@mail.com");
    let code = w.code(2);
    assert_eq!(w.letters.lock().unwrap().len(), 2, "only to his address");
    assert_eq!(w.letters.lock().unwrap()[1].0, "dave@mail.com");
    let new = "nine green parrots";
    let e = w.recover("new", ("Dave", "0000 0000", new), "");
    assert!(e.err().unwrap().contains("isn't right"));
    assert!(Account::all(&w.pc("new")).is_empty());
    let r = w.recover("new", ("Dave", &code, new), "New PC").unwrap();
    assert!(r.is_in());
    let e = w.recover("new2", ("Dave", &code, new), "");
    assert!(e.is_err(), "a code is good once");
    // The old computer is off the list, and hears why.
    assert!(d.refresh(&mut w.talk()).unwrap() && !d.is_in());
    assert!(d.pilot().unwrap().state.reset.is_some());
    assert!(is(&w.zone(), &r) && !is(&w.zone(), &d));
    assert!(enter(&w.pc("a"), &mut w.talk(), ("Dave", new), "").is_ok());
    assert!(enter(&w.pc("b"), &mut w.talk(), ("Dave", PASSWORD), "").is_err());
}

/// Forgotten, but the computer is still his: it stays, and so may the others.
#[test]
fn a_forgotten_password_on_his_own_computer() {
    let w = World::new("own");
    let mut d = w.dave_with_mail();
    let mut lap = enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    w.mail("Dave", "dave@mail.com");
    let (code, new) = (w.code(2), "nine green parrots");
    let who = ("Dave", &code[..], new);
    let r = recover(&w.pc("home"), &mut w.talk(), who, true, "").unwrap();
    assert_eq!(r.key.id(), d.key.id());
    assert_eq!(Account::all(&w.pc("home")).len(), 1);
    lap.refresh(&mut w.talk()).unwrap();
    assert!(lap.is_in());
    d.refresh(&mut w.talk()).unwrap();
    d.change(&mut w.talk(), new, PASSWORD).unwrap();
}

/// An address counts once its code came back.
#[test]
fn a_slip_in_the_address_shows() {
    let w = World::new("slip");
    let who = ("Dave", PASSWORD, "dvae@mail.com");
    let mut d = make(&w.pc("home"), &mut w.talk(), who, "", None).unwrap();
    w.code(1);
    assert!(!d.pilot().unwrap().state.recovery, "not yet");
    let e = d.linked(&mut w.talk(), ("1234 5678", ""));
    assert!(e.unwrap_err().contains("isn't right"));
    let mut t = w.talk();
    d.link(&mut t, PASSWORD, ("dave@mail.com", "")).unwrap();
    d.linked(&mut t, (&w.code(2), "")).unwrap();
    assert!(d.pilot().unwrap().state.recovery);
    w.mail("Dave", "dave@mail.com");
    w.code(3);
}

/// Somebody learned the password: he gets in, but his codes stay with the owner, who
/// throws him out.
#[test]
fn the_password_alone_takes_nobodys_pilot() {
    let w = World::new("thief");
    let d = w.dave_with_mail();
    let mut thief = enter(&w.pc("evil"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    let mut t = w.talk();
    let e = thief.link(&mut t, PASSWORD, ("evil@mail.com", ""));
    assert!(e.unwrap_err().contains("address you had before"));
    // (He doesn't know it; and if he did, the code isn't his.)
    let to = ("evil@mail.com", "dave@mail.com");
    thief.link(&mut t, PASSWORD, to).unwrap();
    let new = w.code(2);
    w.code(3);
    assert!(thief.linked(&mut t, (&new, "0000 0000")).is_err());
    let out = thief.remove(&mut t, PASSWORD, &d.key.id(), "");
    assert_eq!(out, Err(NEEDS_CODE.into()));
    // A stolen computer alone can't change the address either.
    let e = thief.link(&mut t, "some other words", to);
    assert_eq!(e.unwrap_err(), "That password isn't right.");
    thief.change(&mut t, PASSWORD, "all mine now haha").unwrap();
    w.mail("Dave", "dave@mail.com");
    let who = ("Dave", &w.code(4)[..], "nine green parrots");
    let back = recover(&w.pc("home"), &mut w.talk(), who, false, "").unwrap();
    assert!(is(&w.zone(), &back) && !is(&w.zone(), &thief));
}

/// The thief goes back to before the code, signs another end with the old password, and
/// hands that to the database as a game hands over stories.
#[test]
fn an_old_password_undoes_no_recovery() {
    let w = World::database("fork");
    let mut d = w.dave_with_mail();
    let old = d.story().clone();
    let (master, hand) = (open_master(&w, &mut d), d.key.again());
    w.mail("Dave", "dave@mail.com");
    let who = ("Dave", &w.code(2)[..], "nine green parrots");
    let back = recover(&w.pc("new"), &mut w.talk(), who, false, "").unwrap();
    // (As often as it takes: of two ends one goes before.)
    for i in 0..12u8 {
        let new = Key::from_seed(&[i + 1; 32]);
        let deed = Deed::Renew {
            master: new.id(),
            keep: old.face().devices.clone(),
        };
        let keys = [&master, &new];
        let s = Step::new(&d.book, d.id, old.face().last, deed, &keys, Some(&hand));
        let mut theirs = old.clone();
        theirs.add(&s, unix()).unwrap();
        let mut t = w.talk();
        t.give(d.id, &Parcel::only(theirs.told()));
        t.ask(&Say::Which).unwrap();
        // Nor by linked directories, of which each takes the other's end.
        let mut there = back.story().clone();
        assert_eq!(there.take(theirs.steps(), None, unix()).news, 0);
        // His own game isn't talked out of it either.
        let mut his = back.story().clone();
        assert_eq!(his.extend(theirs.steps(), unix()).news, 0);
    }
    assert!(is(&w.zone(), &back) && !is(&w.zone(), &d));
    enter(
        &w.pc("x"),
        &mut w.talk(),
        ("Dave", "nine green parrots"),
        "",
    )
    .unwrap();
    // A zone that was given such an end takes the database's again.
    let mut z = People::new();
    let mut theirs = old.clone();
    let deed = Deed::Renew {
        master: master.id(),
        keep: old.face().devices.clone(),
    };
    let s = Step::new(
        &d.book,
        d.id,
        old.face().last,
        deed,
        &[&master, &master],
        Some(&hand),
    );
    theirs.add(&s, unix()).unwrap();
    z.take(&Parcel::only(theirs.told()), Word::None, unix())
        .unwrap();
    let real = Parcel::only(back.story().told());
    let c = z.take(&real, Word::Sure, unix()).unwrap();
    assert!(c.news && !c.took.lost.is_empty() && is(&z, &back) && !is(&z, &d));
}

/// An address is linked with a code, and only so.
#[test]
fn nobody_links_an_address_without_its_code() {
    let w = World::database("vouch");
    let mut d = w.dave();
    let master = open_master(&w, &mut d);
    let mut t = w.talk();
    d.computers(&mut t).unwrap();
    for to in [t.key, [9; 32]] {
        let deed = Deed::Vouch(vec![to]);
        let last = d.story().face().last;
        let s = Step::new(&d.book, d.id, last, deed, &[&master], Some(&d.key));
        let say = Say::Do {
            id: d.id,
            steps: vec![s.clone()],
            sealed: None,
            work: 0,
            label: String::new(),
        };
        assert_eq!(t.ask(&say).err(), Some(NEEDS_CODE.into()));
        let mut theirs = d.story().clone();
        theirs.add(&s, unix()).unwrap();
        t.give(d.id, &Parcel::only(theirs.told()));
    }
    let there = t.story(&d.id).unwrap().unwrap();
    assert_eq!(there.told.steps.len(), 1);
}

/// While the owner types his two codes, a thief asks for his own address under
/// another's name: the codes are for one address.
#[test]
fn codes_are_for_one_address() {
    let w = World::database("swap-link");
    let _d = w.dave_with_mail();
    let mut lap = enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    let mut thief = enter(&w.pc("evil"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    lap.link(&mut w.talk(), PASSWORD, ("new@mail.com", "dave@mail.com"))
        .unwrap();
    let (new, old) = (w.code(2), w.code(3));
    let mut t = w.talk();
    thief.computers(&mut t).unwrap();
    let c = t.connection().unwrap();
    let mark = crate::lock::mark(&thief.id, "evil@mail.com").unwrap();
    let master = open_master(&w, &mut thief);
    let s = Say::Email {
        device: thief.key.id(),
        proof: crate::say::prove_computer(&thief.key, &c),
        sig: master.sign_words(&email_words(&c, &thief.id, &mark)),
        mark,
        email: "someone@mail.com".into(),
        old: "dave@mail.com".into(),
        step: None,
    };
    t.ask(&s).unwrap();
    // (Until it was looked at.)
    std::thread::sleep(std::time::Duration::from_secs(3));
    lap.linked(&mut w.talk(), (&new, &old)).unwrap();
    let n = w.letters.lock().unwrap().len();
    w.mail("Dave", "evil@mail.com");
    w.mail("Dave", "new@mail.com");
    w.code(n + 1);
    assert_eq!(w.letters.lock().unwrap()[n].0, "new@mail.com");
}

/// Somebody who knows the address asks again and again.
#[test]
fn a_stranger_spoils_no_code() {
    let w = World::database("spoil");
    w.dave_with_mail();
    w.mail("Dave", "dave@mail.com");
    let code = w.code(2);
    for n in 3..8 {
        w.mail("Dave", "dave@mail.com");
        assert_eq!(w.code(n), code);
    }
    let mut all = 6;
    let why = loop {
        match pilot::mail(&mut w.talk(), "Dave", "dave@mail.com") {
            Ok(()) => all += 1,
            Err(e) => break e,
        }
    };
    assert!(
        why.contains("Try again tomorrow") && all == MAILS_HE_ASKED,
        "{all} {why}"
    );
    let who = ("Dave", &code[..], "nine green parrots");
    w.recover("new", who, "").unwrap();
    assert!(w.recover("new2", who, "").is_err(), "a code is good once");
}

/// The owner himself: with both codes, or on the computer he has longest.
#[test]
fn another_address() {
    let w = World::new("address");
    let mut d = w.dave_with_mail();
    let mut lap = enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    let mut t = w.talk();
    let to = ("new@mail.com", "dave@mail.com");
    lap.link(&mut t, PASSWORD, to).unwrap();
    until(|| (w.letters.lock().unwrap().len() == 3).then_some(()));
    let all = w.letters.lock().unwrap().clone();
    assert_eq!(
        (&all[1].0[..], &all[2].0[..]),
        ("new@mail.com", "dave@mail.com")
    );
    lap.linked(&mut t, (&w.code(2), &w.code(3))).unwrap();
    w.mail("Dave", "dave@mail.com");
    w.mail("Dave", "new@mail.com");
    w.code(4);
    assert_eq!(w.letters.lock().unwrap()[3].0, "new@mail.com");
    d.link(&mut w.talk(), PASSWORD, ("third@mail.com", ""))
        .unwrap();
    d.linked(&mut w.talk(), (&w.code(5), "")).unwrap();
    // With a code an older computer goes, too.
    w.mail("Dave", "third@mail.com");
    let code = w.code(6);
    lap.refresh(&mut w.talk()).unwrap();
    assert!(lap.needs_code(&d.key.id()) && !d.needs_code(&lap.key.id()));
    let mut t = w.talk();
    lap.remove(&mut t, PASSWORD, &d.key.id(), &code).unwrap();
    assert!(is(&w.zone(), &lap) && !is(&w.zone(), &d));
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
    let mut d = w.dave();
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
    let mut d = w.dave();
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
    let d = w.dave_with_mail();
    w.mail("Dave", "dave@mail.com");
    let code = w.code(2);
    let k = Key::from_seed(&random().unwrap());
    let mut l = w.net.connect();
    for _ in 0..20 {
        let deed = Deed::Reset {
            master: k.id(),
            device: k.id(),
            keep: vec![],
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
    let m = open_master(&w, &mut d);
    let mut l = w.net.connect();
    for _ in 0..150 {
        let last = d.face().unwrap().last;
        let step = Step::new(&d.book, d.id, last, Deed::Vouch(vec![]), &[&m], None);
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

/// The master key, as who knows the password gets it.
fn open_master(w: &World, a: &mut Account) -> Key {
    a.test_master(&mut w.talk(), PASSWORD)
}

/// The answer got lost on the way: trying again finds him.
#[test]
fn making_a_pilot_twice_is_once() {
    let w = World::new("twice");
    w.dave();
    let who = ("Dave", PASSWORD, "");
    let again = make(&w.pc("home2"), &mut w.talk(), who, "", None).unwrap();
    assert!(again.is_in());
    let e = make(
        &w.pc("x"),
        &mut w.talk(),
        ("Dave", "eight blue whales", ""),
        "",
        None,
    );
    assert_eq!(e.err().unwrap(), NAME_TAKEN);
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
    let zoe = make(&old.pc("zoe"), &mut old.talk(), who, "", None).unwrap();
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
    assert!(d.is_in() && d.name == "Dave" && d.id == dave.id);
    // Of Zoe a zone tells: her password can't be proven here.
    pilot::keep_copy(&copy, &mut new.talk()).unwrap();
    let e = enter(&new.pc("z"), &mut new.talk(), ("Zoe", PASSWORD), "");
    assert!(e.err().unwrap().contains("knows this pilot only"));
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
        let mut dave = w.dave();
        let mut t = w.talk();
        dave.computers(&mut t).unwrap();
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
        let mut dave = w.dave();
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
