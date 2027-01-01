//! A pilot database as a program of its own: no zones, and tickets.

use accounts::pilot::{make, Found, Talk};
use directory::{start, Pilots, Running, Settings, DATABASE_PORT, NO_ZONES};
use net::directory::{Ask, Card, PORT};
use net::link::{Link, LinkEvent};
use net::quic::{connect_to, Reach, Target};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PASSWORD: &str = "seven red tigers";

fn base(name: &str) -> PathBuf {
    accounts::lock::light_work();
    let d = std::env::temp_dir().join(format!("sse-database-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn at(r: &Running) -> String {
    format!("127.0.0.1:{}", r.port())
}

fn connect(address: &str) -> Box<dyn Link> {
    let to = Target::read(address, PORT).unwrap();
    Box::new(connect_to(to, None, Reach::Anywhere).unwrap())
}

fn talk(address: &str) -> Talk {
    match Talk::begin(connect(address)).unwrap() {
        Found::Here(t) => t,
        Found::Elsewhere(a) => talk(&a),
    }
}

fn why_closed(mut l: Box<dyn Link>) -> String {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(10) {
        match l.poll() {
            Some(LinkEvent::Closed(why)) => return why,
            Some(LinkEvent::Message(_)) => panic!("it answered"),
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("nothing came");
}

fn database(port: u16) -> Settings {
    Settings {
        port,
        ..Settings::database()
    }
}

#[test]
fn settings_of_a_database_are_kept() {
    let s = Settings::database();
    assert_eq!((s.port, s.zones), (DATABASE_PORT, false));
    assert!(s.pilots.is_here());
    assert_eq!(Settings::parse(&s.text()), s);
    // Files of before have no such line.
    let old = "name = Old\nport = 7700\npilots = here\n";
    assert!(Settings::parse(old).zones);
    // A database's own port is meant, if none is typed.
    let s = Settings::parse("pilots = 203.0.113.5\n");
    assert_eq!(s.pilots, Pilots::At("203.0.113.5:7701".into()));
    // It has no others to keep up with.
    let s = Settings::parse("zones = no\npilots = here\nlink = 203.0.113.5\n");
    assert!(s.links.is_empty());
}

#[test]
fn a_database_lists_no_zones() {
    let dir = base("zones");
    let d = start(&dir, &database(29381)).unwrap();
    let ask = |a: Ask| {
        let mut l = connect(&at(&d));
        l.send(true, a.encode());
        why_closed(l)
    };
    assert_eq!(ask(Ask::List), NO_ZONES);
    let zone = Ask::Announce {
        port: 7650,
        fingerprint: [1; 32],
        address: String::new(),
        card: Card::default(),
    };
    assert_eq!(ask(zone), NO_ZONES);
    assert!(talk(&at(&d)).tickets.is_some());
}

#[test]
fn a_directory_with_pilots_of_its_own_gives_no_tickets() {
    let dir = base("old");
    let s = Settings {
        port: 29382,
        pilots: Pilots::Here,
        begin: true,
        ..Settings::default()
    };
    let d = start(&dir, &s).unwrap();
    assert!(talk(&at(&d)).tickets.is_none());
}

#[test]
fn a_directory_sends_pilots_there() {
    let dir = base("sends");
    let db = start(&dir.join("db"), &database(29383)).unwrap();
    let s = Settings {
        port: 29384,
        pilots: Pilots::At(at(&db)),
        ..Settings::default()
    };
    let d = start(&dir.join("dir"), &s).unwrap();
    match Talk::begin(connect(&at(&d))).unwrap() {
        Found::Elsewhere(a) => assert_eq!(a, at(&db)),
        Found::Here(_) => panic!("it has pilots itself"),
    }
    let who = ("Dave", PASSWORD, "");
    let mut dave = make(&dir.join("pc"), &mut talk(&at(&d)), who, "", None).unwrap();
    assert!(dave.ticket(&mut talk(&at(&d)), &[3; 32]).is_ok());
}

/// Nobody else is there who could have given out names meanwhile.
#[test]
fn a_database_alone_gives_names_after_a_restart() {
    let dir = base("again");
    let db = dir.join("db");
    let d = start(&db, &database(29385)).unwrap();
    let who = ("Dave", PASSWORD, "");
    make(&dir.join("a"), &mut talk(&at(&d)), who, "", None).unwrap();
    drop(d);
    let d = start(&db, &Settings::open(&db)).unwrap();
    let who = ("Ann", PASSWORD, "");
    make(&dir.join("b"), &mut talk(&at(&d)), who, "", None).unwrap();
    let began = Instant::now();
    while d.shown().pilots.map(|p| p.pilots) != Some(2) {
        assert!(began.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whoever links to it would get a copy of all pilots, and a say in names.
#[test]
fn no_directory_can_link_to_it() {
    let dir = base("link");
    let db = start(&dir.join("db"), &database(29386)).unwrap();
    let s = Settings {
        port: 29387,
        pilots: Pilots::Here,
        links: vec![at(&db)],
        ..Settings::default()
    };
    let d = start(&dir.join("dir"), &s).unwrap();
    let who = ("Dave", PASSWORD, "");
    make(&dir.join("pc"), &mut talk(&at(&db)), who, "", None).unwrap();
    let began = Instant::now();
    let mut said = String::new();
    while began.elapsed() < Duration::from_secs(8) {
        let p = d.shown().pilots;
        assert_eq!(p.as_ref().map_or(0, |p| p.pilots), 0, "it got a copy");
        if let Some(l) = p.and_then(|p| p.links.into_iter().next()) {
            said = format!("{l:?}");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(said.contains("can't be linked"), "{said}");
}
