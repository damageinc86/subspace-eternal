use super::*;
use crate::book::{Deed, Signed};
use crate::say::prove_computer;
use crate::talk::{seal, Copy, Letter};
use net::cert::Identity;
use net::player::{random, Key};
use std::time::Instant;
use x25519_dalek::StaticSecret;

#[test]
fn words_are_right() {
    assert_eq!(date(1_798_270_000), "2026-12-26");
    assert_eq!(date(951_782_400), "2000-02-29");
    assert_eq!(clock(3_661), "    1:01:01");
    assert_eq!(ago(30), "0 minutes ago");
    assert_eq!(ago(3_660), "1 hour, 1 minute ago");
    assert_eq!(ago(47 * 3600), "47 hours, 0 minutes ago");
    assert_eq!(ago(48 * 3600), "2 days ago");
}

#[test]
fn time_in_two_zones_at_once_counts_once() {
    let mut p = Person::default();
    for (a, b) in [(100, 200), (300, 400), (150, 350), (390, 500), (50, 60)] {
        p.played(a, b);
    }
    assert_eq!(p.spans, [(50, 60), (100, 500)]);
    assert_eq!(p.total(Some((450, 600))), 510);
    // Very many stays: the oldest are added up, and told again count for
    // nothing more.
    for i in 0..3000 {
        p.played(1000 + i * 10, 1005 + i * 10);
    }
    let all = p.total(None);
    assert_eq!(all, 410 + 3000 * 5);
    p.played(100, 500);
    p.played(1000, 1005);
    assert_eq!(p.total(None), all);
    let again = Person::read(&p.bytes()).unwrap();
    assert_eq!(again.total(None), all);
}

/// 1,000 pilots on the line (owner: zones of 500 to 1,000 were usual).
/// `cargo test --release -p accounts thousand -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn a_thousand_lines() {
    const N: usize = 1000;
    let dir = std::env::temp_dir().join(format!("sse-board-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Key::from_seed(&random().unwrap());
    let mut book = Book::new(db.id());
    let mut own: HashMap<Id, Vec<Entry>> = HashMap::new();
    let mut all = Vec::new();
    let now = 1_798_270_000;
    for i in 0..N {
        let pc = Key::from_seed(&random().unwrap());
        let master = Key::from_seed(&random().unwrap());
        let deed = Deed::Register {
            name: format!("Pilot {i}"),
            master: master.id(),
            recovery: false,
        };
        let s = Signed::new(&book.id, pc.id(), [0; 32], deed, &[&master, &pc]);
        let e = book.write(&db, s, now).unwrap();
        own.insert(pc.id(), vec![e]);
        all.push((pc, StaticSecret::from(random().unwrap())));
    }
    let find = |id: &Id| own.get(id).cloned().unwrap_or_default();
    let b = Books {
        id: db.id(),
        book: &book,
        own: &find,
    };
    let c = [5; 32];
    let mut board = Board::open(&dir);
    let took = |what: &str, t: Instant, out: Vec<(LineId, Down)>| {
        let bytes: usize = out.iter().map(|o| o.1.encode().len()).sum();
        println!(
            "{what}: {:?}, {} messages, {bytes} bytes",
            t.elapsed(),
            out.len()
        );
    };
    let mut keys = Vec::new();
    let t = Instant::now();
    for (i, (k, s)) in all.iter().enumerate() {
        let key = BoxKey::new(&b.id, &k.id(), k, s);
        keys.push(key.clone());
        let proof = prove_computer(k, &c);
        let been = vec![];
        let me = Up::Me { key, proof, been };
        board.hear(i as u64, me, &c, &b, now).unwrap();
    }
    took("1,000 come in", t, board.take());
    let id = Identity::make().unwrap();
    let hello = zone_line(&id, &c, "Zone").unwrap();
    board.hear(9999, hello, &c, &b, now).unwrap();
    let ids: Vec<Id> = all.iter().map(|k| k.0.id()).collect();
    let t = Instant::now();
    let here = ids.clone();
    let people = Up::People {
        all: true,
        here,
        gone: vec![],
    };
    board.hear(9999, people, &c, &b, now).unwrap();
    for i in 0..N {
        let l = i as u64;
        let z = Some(id.fingerprint());
        board.hear(l, Up::At(z), &c, &b, now).unwrap();
        let w = ids[..50].to_vec();
        board.hear(l, Up::Watch(w), &c, &b, now).unwrap();
        board
            .hear(l, Up::Channels(vec!["all".into()]), &c, &b, now)
            .unwrap();
    }
    board.tick(now);
    took(
        "all in one zone, one channel, each watching 50",
        t,
        board.take(),
    );
    let mut letters = Vec::new();
    for i in 0..N {
        let j = (i + 1) % N;
        let l = Letter {
            id: random().unwrap()[..16].try_into().unwrap(),
            from: ids[i],
            to: ids[j],
            time: now,
            text: "x".repeat(100),
        };
        let sealed = seal(&b.id, &l, &all[i].0, &keys[j]).unwrap();
        letters.push(Up::Letter {
            id: l.id,
            to: ids[j],
            copies: vec![Copy {
                pilot: ids[j],
                device: ids[j],
                sealed,
            }],
        });
    }
    let t = Instant::now();
    for (i, l) in letters.into_iter().enumerate() {
        board.hear(i as u64, l, &c, &b, now).unwrap();
    }
    let out = board.take();
    let n = |f: fn(&Down) -> bool| out.iter().filter(|o| f(&o.1)).count();
    assert_eq!(n(|d| matches!(d, Down::Letter { .. })), N);
    took("1,000 letters", t, out);
    let t = Instant::now();
    let channel = "all".to_owned();
    let text = "hello all".into();
    board
        .hear(0, Up::Speak { channel, text }, &c, &b, now)
        .unwrap();
    took("one line to 1,000", t, board.take());
    let t = Instant::now();
    for i in 0..N {
        board
            .hear(i as u64, Up::Find("ilot 77".into()), &c, &b, now)
            .unwrap();
    }
    took("1,000 times ?find", t, board.take());
    let t = Instant::now();
    board.tick(now + 60);
    took("everything saved", t, board.take());
    let _ = std::fs::remove_dir_all(&dir);
}
