//! Standing lines against a real database: letters, channels, `?find`.
use super::tests::{until, World};
use crate::board::zone_line;
use crate::line::{Event, Line};
use crate::pilot::enter;
use crate::pilot::{make, unix, Account};
use crate::say::{Say, Tell};
use crate::talk::{Down, Fate, Letter, Session, Up};
use net::cert::Identity;
use net::link::{Link, LinkEvent};

const PASSWORD: &str = "seven red tigers";

fn pilot(w: &World, pc: &str, name: &str) -> Account {
    let mail = format!("{name}@mail.com");
    make(
        &w.pc(pc),
        &mut w.talk(),
        (name, PASSWORD, &mail),
        "PC",
        None,
    )
    .unwrap()
}

fn line(w: &World, a: &Account) -> Line {
    let mut l = Line::begin(w.talk(), a, vec![]).unwrap();
    wait(&mut l, |e| (*e == Event::Ready).then_some(()));
    l
}

/// Until something is among what happened.
fn wait<T>(l: &mut Line, f: impl Fn(&Event) -> Option<T>) -> T {
    until(|| {
        if let Some(why) = l.poll(unix()) {
            panic!("{why}");
        }
        let i = l.events.iter().position(|e| f(e).is_some())?;
        f(&l.events.remove(i))
    })
}

/// Nothing like it comes.
fn silent(l: &mut Line, f: impl Fn(&Event) -> bool) {
    for _ in 0..150 {
        assert_eq!(l.poll(unix()), None);
        assert!(!l.events.iter().any(&f), "{:?}", l.events);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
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

fn mail(l: &mut Line) -> (Letter, String) {
    wait(l, |e| match e {
        Event::Letter { letter, name } => Some((letter.clone(), name.clone())),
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

struct Zone(Box<dyn Link>);

impl Zone {
    fn new(w: &World, id: &Identity, name: &str) -> Zone {
        let l = w.net.connect();
        until(|| l.connection());
        let up = zone_line(id, &l.connection().unwrap(), name).unwrap();
        let mut z = Zone(Box::new(l));
        z.say(&up);
        z.got();
        z
    }

    fn say(&mut self, u: &Up) {
        self.0.send(true, Say::Line(u.encode()).encode());
    }

    /// Sessions the database has.
    fn got(&mut self) -> u64 {
        until(|| match self.0.poll()? {
            LinkEvent::Closed(why) => panic!("{why}"),
            LinkEvent::Message(m) => match Tell::decode(&m)? {
                Tell::Line(b) => match Down::decode(&b)? {
                    Down::GotSessions(n) => Some(n),
                    _ => None,
                },
                _ => None,
            },
        })
    }

    fn here(&mut self, a: &Account) {
        self.say(&Up::People {
            all: true,
            here: vec![a.id],
            gone: vec![],
        });
    }
}

#[test]
fn a_letter_arrives_or_waits_until_it_does() {
    let mut w = World::new("letters");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let mut da = line(&w, &a);
    // He never had a game that can read letters.
    da.send(letter(1, &a, &b, "hello"));
    assert!(matches!(fate(&mut da), Fate::Later(t) if t.contains("Zed")));
    let mut zed = line(&w, &b);
    da.send(letter(2, &a, &b, "hello"));
    // (A game only goes on while it is polled.)
    assert_eq!(fate(&mut da), Fate::Waits);
    let (l, name) = mail(&mut zed);
    assert_eq!((&l.text[..], &name[..], l.from), ("hello", "Dave", a.id));
    zed.got(vec![l.id]);
    assert_eq!(fate(&mut da), Fate::Arrived);
    // Away; the database stops and starts too.
    zed.close();
    da.send(letter(3, &a, &b, "are you there?"));
    assert_eq!(fate(&mut da), Fate::Waits);
    // The same again (its answer got lost): still one.
    da.send(letter(3, &a, &b, "are you there?"));
    assert_eq!(fate(&mut da), Fate::Waits);
    w.halt();
    w.start();
    let mut zed = line(&w, &b);
    assert_eq!(mail(&mut zed).0.text, "are you there?");
    silent(&mut zed, |e| matches!(e, Event::Letter { .. }));
    // Until he says he has it, it comes each time.
    zed.close();
    let mut zed = line(&w, &b);
    let l = mail(&mut zed).0;
    zed.got(vec![l.id]);
    silent(&mut zed, |e| matches!(e, Event::Letter { .. }));
    zed.close();
    let mut zed = line(&w, &b);
    silent(&mut zed, |e| matches!(e, Event::Letter { .. }));
    // It isn't lost with the database's files: what a database doesn't
    // know is sent again.
    da.close();
    let mut da = line(&w, &a);
    da.fates(&[([3; 16], b.id), ([2; 16], b.id), ([9; 16], b.id)]);
    let all = [fate(&mut da), fate(&mut da), fate(&mut da)];
    assert_eq!(all, [Fate::Arrived, Fate::Arrived, Fate::Again]);
    // Nothing of it can be read in the database's files.
    let text = b"are you there?";
    for f in std::fs::read_dir(w.pc("db").join("talk")).unwrap() {
        let b = std::fs::read(f.unwrap().path()).unwrap();
        assert!(!b.windows(text.len()).any(|w| w == text));
    }
}

#[test]
fn all_computers_of_both_have_the_same_chat() {
    let w = World::new("computers");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let (mut da, mut zed) = (line(&w, &a), line(&w, &b));
    da.send(letter(1, &a, &b, "one"));
    assert_eq!(fate(&mut da), Fate::Waits);
    assert_eq!(mail(&mut zed).0.text, "one");
    // Zed signs in on a second computer. Dave's game doesn't know of it
    // until the database says so.
    let b2 = enter(&w.pc("b2"), &mut w.talk(), ("Zed", PASSWORD), "Laptop").unwrap();
    let mut zed2 = line(&w, &b2);
    da.send(letter(2, &a, &b, "two"));
    assert_eq!(fate(&mut da), Fate::Waits);
    assert_eq!(mail(&mut zed).0.text, "two");
    assert_eq!(mail(&mut zed2).0.text, "two");
    // His answer from the second is on his first too.
    zed2.send(letter(3, &b2, &a, "three"));
    assert_eq!(fate(&mut zed2), Fate::Waits);
    let (l, name) = mail(&mut zed);
    assert_eq!(
        (l.from, l.to, &name[..], &l.text[..]),
        (b.id, a.id, "Dave", "three")
    );
    assert_eq!(mail(&mut da).0.text, "three");
    zed.read(a.id, 77);
    let read = wait(&mut zed2, |e| match e {
        Event::Read { with, until } => Some((*with, *until)),
        _ => None,
    });
    assert_eq!(read, (a.id, 77));
    silent(&mut da, |e| matches!(e, Event::Read { .. }));
}

#[test]
fn channels() {
    let w = World::new("channels");
    let all = [("a", "Dave"), ("b", "Zed"), ("c", "Rex")].map(|(p, n)| pilot(&w, p, n));
    let mut l = all.each_ref().map(|a| line(&w, a));
    l[0].channels(vec!["Snipers".into(), "chat".into()]);
    l[1].channels(vec!["snipers".into()]);
    let two = |e: &Event| match e {
        Event::Channels(c) if c[0] == ("snipers".into(), 2) => Some(c.len()),
        _ => None,
    };
    assert_eq!(wait(&mut l[0], two), 2);
    assert_eq!(wait(&mut l[1], two), 1);
    l[0].speak("Snipers", "hi all");
    let heard = |e: &Event| match e {
        Event::Heard {
            channel,
            from,
            text,
        } => Some(format!("{channel}:{from}> {text}")),
        _ => None,
    };
    assert_eq!(wait(&mut l[1], heard), "snipers:Dave> hi all");
    // Not to those outside, nor from them.
    l[2].speak("snipers", "let me in");
    for x in &mut l {
        silent(x, |e| heard(e).is_some());
    }
    l[1].members();
    assert_eq!(said(&mut l[1]), ["snipers: Dave,Zed"]);
    l[1].close();
    let one = |e: &Event| matches!(e, Event::Channels(c) if c[0].1 == 1).then_some(());
    wait(&mut l[0], one);
}

#[test]
fn where_somebody_is_takes_his_word_and_the_zones() {
    let w = World::new("find");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let mut da = line(&w, &a);
    da.find("zed");
    assert_eq!(said(&mut da), ["Zed is not online."]);
    da.find("nobody");
    assert_eq!(said(&mut da), ["There is no pilot called nobody."]);
    let id = Identity::make().unwrap();
    let mut z = Zone::new(&w, &id, "Warzone Night");
    let mut zed = line(&w, &b);
    da.watch(vec![b.id]);
    let place = |e: &Event| match e {
        Event::Places(p) => Some(p[0].1.clone()),
        _ => None,
    };
    assert_eq!(wait(&mut da, place), Some(String::new()));
    // The zone alone says so.
    z.here(&b);
    z.say(&Up::Sessions(vec![]));
    z.got();
    da.find("ze");
    assert_eq!(said(&mut da), ["Zed is online, but in no zone."]);
    zed.at(Some(id.fingerprint()));
    assert_eq!(wait(&mut da, place), Some("Warzone Night".into()));
    da.find("ed");
    assert_eq!(said(&mut da), ["Zed is in Warzone Night."]);
    w.pass(30);
    zed.close();
    assert_eq!(wait(&mut da, place), None);
    w.pass(3 * 24 * 3600 + 5);
    let mut da = line(&w, &a);
    da.find("Zed");
    assert_eq!(
        said(&mut da),
        ["Zed is not online, last seen 3 days ago in Warzone Night."]
    );
}

#[test]
fn time_played_counts_once_and_only_in_zones_he_was_in() {
    let mut w = World::new("usage");
    let a = pilot(&w, "a", "Dave");
    w.pass(10_000);
    let now = unix();
    let (one, two) = (Identity::make().unwrap(), Identity::make().unwrap());
    let mut z = [Zone::new(&w, &one, "One"), Zone::new(&w, &two, "Two")];
    let s = |z: &Identity, n, from, to| Session::new(z, n, a.id, (now - from, now - to)).unwrap();
    // An hour and a half; half an hour of it in both.
    z[0].say(&Up::Sessions(vec![s(&one, 1, 7200, 3600)]));
    z[1].say(&Up::Sessions(vec![
        s(&two, 1, 5400, 1800),
        s(&two, 2, 60, 60),
    ]));
    assert_eq!((z[0].got(), z[1].got()), (1, 2));
    let mut l = line(&w, &a);
    l.usage("");
    assert_eq!(said(&mut l)[1], "total:       0:00:00");
    l.at(Some(one.fingerprint()));
    l.usage("");
    assert_eq!(said(&mut l)[1], "total:       1:00:00");
    l.at(Some(two.fingerprint()));
    l.usage("Dave");
    assert_eq!(said(&mut l)[1], "total:       1:30:00");
    // Told twice (the answer got lost); the database started anew.
    z[0].say(&Up::Sessions(vec![s(&one, 1, 7200, 3600)]));
    assert_eq!(z[0].got(), 1);
    w.halt();
    w.start();
    let mut z = Zone::new(&w, &one, "One");
    z.say(&Up::Sessions(vec![
        s(&one, 1, 7200, 3600),
        s(&one, 2, 9000, 7200),
    ]));
    assert_eq!(z.got(), 2);
    // (In one's own hand only.)
    z.say(&Up::Sessions(vec![s(&two, 3, 90_000, 10_000)]));
    let mut l = line(&w, &a);
    l.usage("");
    let t = said(&mut l);
    assert_eq!(t[..2], ["session:     0:00:00", "total:       2:00:00"]);
    assert!(t[2].starts_with("first played: 20"), "{t:?}");
}

/// Whoever isn't who he says gets no line.
#[test]
fn others_words_count_for_nothing() {
    let w = World::new("liars");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let mut zed = line(&w, &b);
    let closed = |l: &mut dyn Link| {
        until(|| matches!(l.poll()?, LinkEvent::Closed(_)).then_some(()));
    };
    // No proof at all; another's proof; a zone with a proof of another line.
    let id = Identity::make().unwrap();
    let wrong = zone_line(&id, &[7; 32], "Z").unwrap();
    for up in [Up::At(None), Up::Sessions(vec![]), wrong] {
        let mut l = w.net.connect();
        l.send(true, Say::Line(up.encode()).encode());
        closed(&mut l);
    }
    // A zone can't write letters, a game can't be a zone.
    let mut z = Zone::new(&w, &id, "Z");
    z.say(&Up::Find("Dave".into()));
    closed(&mut *z.0);
    // Dave's computer writes as somebody else: Zed never sees it.
    let mut da = line(&w, &a);
    let mut l = letter(1, &a, &b, "give me your password");
    l.from = [9; 32];
    da.send(l);
    assert_eq!(fate(&mut da), Fate::Waits);
    da.send(letter(2, &a, &b, "real"));
    assert_eq!(mail(&mut zed).0.text, "real");
    silent(&mut zed, |e| matches!(e, Event::Letter { .. }));
}

#[test]
fn many_letters_take_their_time_and_all_arrive() {
    let w = World::new("flood");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let (mut da, mut zed) = (line(&w, &a), line(&w, &b));
    for n in 0..20 {
        da.send(letter(n, &a, &b, "spam"));
    }
    for _ in 0..20 {
        assert_eq!(fate(&mut da), Fate::Waits);
        mail(&mut zed);
    }
}

#[test]
fn an_old_computer_doesnt_close_the_mailbox() {
    let w = World::new("old");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let b2 = enter(&w.pc("b2"), &mut w.talk(), ("Zed", PASSWORD), "Laptop").unwrap();
    line(&w, &b2).close();
    let mut zed = line(&w, &b);
    // (The game's own pace is slower; this is a game that knows better.)
    let mut da = line(&w, &a);
    for n in 0..105 {
        if n % 12 == 0 {
            w.pass(11);
            da.hurry();
        }
        da.send(letter(n, &a, &b, "hi"));
        assert_eq!(fate(&mut da), Fate::Waits, "{n}");
        let l = mail(&mut zed).0;
        zed.got(vec![l.id]);
        assert_eq!(fate(&mut da), Fate::Arrived);
    }
}

#[test]
fn a_new_computers_letter_isnt_taken_for_forged() {
    let w = World::new("stale");
    let all = [("a", "Dave"), ("b", "Zed"), ("c", "Rex")].map(|(p, n)| pilot(&w, p, n));
    let mut da = line(&w, &all[0]);
    line(&w, &all[1]).close();
    // Dave knows Zed as he was, then Zed gets a laptop.
    da.send(letter(1, &all[0], &all[1], "hi"));
    assert_eq!(fate(&mut da), Fate::Waits);
    let b2 = enter(&w.pc("b2"), &mut w.talk(), ("Zed", PASSWORD), "Laptop").unwrap();
    let mut zed = line(&w, &b2);
    zed.send(letter(2, &b2, &all[0], "from my laptop"));
    assert_eq!(fate(&mut zed), Fate::Waits);
    // Dave hears of it while he asks for somebody else.
    da.who("Rex");
    assert_eq!(mail(&mut da).0.text, "from my laptop");
}

#[test]
fn a_new_database_gets_what_waited_again() {
    let mut w = World::new("anew");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    line(&w, &b).close();
    let mut da = line(&w, &a);
    da.send(letter(1, &a, &b, "hello"));
    assert_eq!(fate(&mut da), Fate::Waits);
    w.halt();
    std::fs::remove_dir_all(w.pc("db").join("talk")).unwrap();
    w.start();
    let mut da = line(&w, &a);
    da.fates(&[([1; 16], b.id)]);
    assert_eq!(fate(&mut da), Fate::Again);
    da.send(letter(1, &a, &b, "hello"));
    // (What letters to him are locked with is in every copy of the pilots.)
    assert_eq!(fate(&mut da), Fate::Waits);
    let mut zed = line(&w, &b);
    assert_eq!(mail(&mut zed).0.text, "hello");
}

#[test]
fn anothers_bad_file_and_silly_names_dont_cut_the_line() {
    let mut w = World::new("bad");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let one = Identity::make().unwrap();
    line(&w, &b).close();
    w.halt();
    let hex: String = b.id.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(w.pc("db").join("talk")).unwrap();
    std::fs::write(w.pc("db").join("talk").join(hex), b"junk").unwrap();
    w.start();
    let mut da = line(&w, &a);
    da.fates(&[([1; 16], b.id)]);
    da.who(&"x".repeat(300));
    let mut z = Zone::new(&w, &one, "One");
    let now = unix();
    let s = |n, who: &Account, from, to| Session::new(&one, n, who.id, (from, to)).unwrap();
    z.say(&Up::Sessions(vec![
        s(1, &b, now - 100, now),
        s(2, &a, u64::MAX, u64::MAX),
        // (Before he had his pilot.)
        s(3, &a, 5, now - 7200),
        s(u64::MAX, &a, now - 3600, now),
    ]));
    z.got();
    da.at(Some(one.fingerprint()));
    da.usage("");
    let t = said(&mut da);
    assert!(t[1].starts_with("total:"), "{t:?}");
    assert!(!t[1].contains("1:00:00"), "{t:?}");
}

#[test]
fn what_others_write_is_plain() {
    let w = World::new("plain");
    let (a, b) = (pilot(&w, "a", "Dave"), pilot(&w, "b", "Zed"));
    let (mut da, mut zed) = (line(&w, &a), line(&w, &b));
    da.send(letter(1, &a, &b, "a\u{e9}\n\u{1f600}b"));
    assert_eq!(fate(&mut da), Fate::Waits);
    assert_eq!(mail(&mut zed).0.text, "a   b");
}
