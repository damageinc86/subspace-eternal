//! Logged in with the password, and nothing on a computer that could be copied.

use super::*;
use crate::pilot::{COPIED, LOGGED_OUT};
use crate::ticket::Ticket;

const ZONE: [u8; 32] = [3; 32];
const OTHER: &str = "eight blue whales";

/// The game on this computer was closed: what was in memory is gone.
fn close_game(a: &Account) {
    a.test_close();
}

fn on(w: &World, pc: &str) -> Account {
    Account::all(&w.pc(pc)).pop().unwrap()
}

fn gets_in(w: &World, a: &mut Account) -> Result<(), String> {
    let mut t = w.talk();
    let b = a.ticket(&mut t, &ZONE)?;
    let key = t.tickets.unwrap();
    Ticket::check(&b, &key, &ZONE, &a.key.id(), t.now).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[test]
fn nothing_on_the_computer_is_the_pilot() {
    let mut w = World::database("login-none");
    let mut d = w.dave();
    gets_in(&w, &mut d).unwrap();
    let hand = d.key.id();
    for f in walk(&w.pc("home")) {
        let e = f.extension().unwrap_or_default().to_owned();
        assert!(e != "key" && e != "login", "{f:?}");
    }
    // The whole folder, in somebody else's hands.
    copy_all(&w.pc("home"), &w.pc("thief")).unwrap();
    let mut thief = on(&w, "thief");
    assert!(!thief.is_in() && !thief.is_logged_in() && thief.key.id() != hand);
    assert_eq!(gets_in(&w, &mut thief), Err(LOGGED_OUT.into()));
    // The game starts anew: he types his password, and is the same as before.
    close_game(&d);
    let mut d = on(&w, "home");
    assert!(!d.is_in() && d.is_by_password());
    assert!(!d.resume(&mut w.talk()).unwrap());
    assert!(enter(&w.pc("home"), &mut w.talk(), ("Dave", OTHER), "").is_err());
    let mut d2 = enter(&w.pc("home"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    assert_eq!((d2.key.id(), d2.id), (hand, d.id));
    gets_in(&w, &mut d2).unwrap();
    gets_in(&w, &mut d).unwrap();
    // The database starts anew: nobody notices.
    w.halt();
    w.start();
    gets_in(&w, &mut d2).unwrap();
}

/// Somebody got hold of what signs for him, but he isn't logged in.
#[test]
fn a_hand_alone_gets_nothing() {
    let w = World::database("login-hand");
    let mut d = w.dave();
    let hand = d.key.again();
    let mut t = w.talk();
    let c = t.connection().unwrap();
    let s = Say::Ticket {
        device: hand.id(),
        proof: crate::say::prove_computer(&hand, &c),
        zone: ZONE,
    };
    assert_eq!(t.ask(&s).err(), Some(LOGGED_OUT.into()));
    // Nor a token alone, of another pilot.
    let who = ("Ace", OTHER, "");
    make(&w.pc("ace"), &mut w.talk(), who, "", None).unwrap();
    let mut t = w.talk();
    on(&w, "ace").ticket(&mut t, &ZONE).unwrap();
    let c = t.connection().unwrap();
    let s = Say::Ticket {
        device: hand.id(),
        proof: crate::say::prove_computer(&hand, &c),
        zone: ZONE,
    };
    assert!(t.ask(&s).is_err());
    // Nor does it change anything about him.
    let deed = Deed::Squad(crate::squads::SquadDeed::Leave);
    let last = d.story().face().last;
    let s = Say::Do {
        id: d.id,
        steps: vec![Step::new(&d.book, d.id, last, deed, &[], Some(&hand))],
        sealed: None,
        work: 0,
        label: String::new(),
    };
    assert_eq!(w.talk().ask(&s).err(), Some(LOGGED_OUT.into()));
    d.log_out(&mut w.talk(), false).unwrap();
    assert_eq!(gets_in(&w, &mut d), Err(LOGGED_OUT.into()));
}

#[test]
fn he_stays_logged_in_if_he_wants() {
    let mut w = World::database("login-stay");
    let mut d = w.dave();
    d.stay(&mut w.talk(), true).unwrap();
    let hand = d.key.id();
    for _ in 0..3 {
        close_game(&d);
        d = on(&w, "home");
        assert!(d.stays() && !d.is_in());
        assert!(d.resume(&mut w.talk()).unwrap());
        assert_eq!(d.key.id(), hand);
        gets_in(&w, &mut d).unwrap();
        assert!(on(&w, "home").is_in(), "every part of the game sees it");
    }
    // Long away, and the database starts anew.
    w.halt();
    w.start();
    close_game(&d);
    w.pass(80 * DAY);
    let mut d = on(&w, "home");
    assert!(d.resume(&mut w.talk()).unwrap());
    // Not any more: the next start asks.
    d.stay(&mut w.talk(), false).unwrap();
    gets_in(&w, &mut d).unwrap();
    close_game(&d);
    let mut d = on(&w, "home");
    assert!(!d.stays() && !d.resume(&mut w.talk()).unwrap());
}

/// Somebody copied the folder with a saved login in it.
#[test]
fn a_copied_login_gives_itself_away() {
    let w = World::database("login-copy");
    let mut d = w.dave();
    d.stay(&mut w.talk(), true).unwrap();
    copy_all(&w.pc("home"), &w.pc("thief")).unwrap();
    // The owner first: the copy is worth nothing.
    close_game(&d);
    let mut d = on(&w, "home");
    d.resume(&mut w.talk()).unwrap();
    let mut thief = on(&w, "thief");
    assert_eq!(thief.resume(&mut w.talk()), Err(COPIED.into()));
    assert_eq!(gets_in(&w, &mut thief), Err(LOGGED_OUT.into()));
    // (And everybody of that login types the password again.)
    assert_eq!(gets_in(&w, &mut d), Err(LOGGED_OUT.into()));
    assert!(!on(&w, "home").is_in());
    let mut d = enter(&w.pc("home"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    d.stay(&mut w.talk(), true).unwrap();
    // The thief first: he is in until the owner comes.
    let _ = std::fs::remove_dir_all(w.pc("thief"));
    copy_all(&w.pc("home"), &w.pc("thief")).unwrap();
    let mut thief = on(&w, "thief");
    assert!(thief.resume(&mut w.talk()).unwrap());
    gets_in(&w, &mut thief).unwrap();
    close_game(&d);
    let mut d = on(&w, "home");
    assert_eq!(d.resume(&mut w.talk()), Err(COPIED.into()));
    assert_eq!(gets_in(&w, &mut thief), Err(LOGGED_OUT.into()));
}

/// The answer never came back, or the question never got there.
#[test]
fn a_lost_answer_is_no_copy() {
    let w = World::database("login-lost");
    let mut d = w.dave();
    d.stay(&mut w.talk(), true).unwrap();
    let file = |n: &str| {
        let all = walk(&w.pc(n));
        all.into_iter()
            .find(|f| f.extension().is_some_and(|e| e == "login"))
            .unwrap()
    };
    // (Asked as the game does, and cut off before the answer.)
    close_game(&d);
    let mut d = on(&w, "home");
    d.test_resume_without_answer(&mut w.talk());
    d.test_resume_without_question();
    assert!(d.resume(&mut w.talk()).unwrap());
    gets_in(&w, &mut d).unwrap();
    assert!(file("home").is_file());
}

#[test]
fn another_password_logs_everybody_else_out() {
    let w = World::database("login-change");
    let mut d = w.dave();
    let mut lap = enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    lap.stay(&mut w.talk(), true).unwrap();
    d.stay(&mut w.talk(), true).unwrap();
    let old = d.key.id();
    assert!(d
        .change(&mut w.talk(), OTHER, "nine green parrots")
        .is_err());
    d.change(&mut w.talk(), PASSWORD, OTHER).unwrap();
    assert_ne!(d.key.id(), old);
    gets_in(&w, &mut d).unwrap();
    gets_in(&w, &mut on(&w, "home")).unwrap();
    assert!(!is(&w.zone(), &lap) && is(&w.zone(), &d));
    assert_eq!(gets_in(&w, &mut lap), Err(LOGGED_OUT.into()));
    assert!(lap.resume(&mut w.talk()).is_err());
    assert!(enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").is_err());
    // His own saved login goes on, with the new hand.
    close_game(&d);
    let mut d = on(&w, "home");
    assert!(d.resume(&mut w.talk()).unwrap());
    gets_in(&w, &mut d).unwrap();
}

#[test]
fn out_everywhere() {
    let w = World::database("login-out");
    let mut d = w.dave();
    let mut lap = enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    lap.stay(&mut w.talk(), true).unwrap();
    // Here only.
    d.log_out(&mut w.talk(), false).unwrap();
    assert!(!on(&w, "home").is_in());
    gets_in(&w, &mut lap).unwrap();
    let mut d = enter(&w.pc("home"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    d.log_out(&mut w.talk(), true).unwrap();
    assert!(gets_in(&w, &mut d).is_err() && gets_in(&w, &mut lap).is_err());
    close_game(&lap);
    assert!(on(&w, "lap").resume(&mut w.talk()).is_err());
    enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
}

/// Not seen for a week: over. Who plays on stays.
#[test]
fn a_login_nobody_uses_ends() {
    let w = World::database("login-week");
    let mut d = w.dave();
    let mut lap = enter(&w.pc("lap"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    for _ in 0..9 {
        w.pass(DAY);
        gets_in(&w, &mut d).unwrap();
    }
    assert_eq!(gets_in(&w, &mut lap), Err(LOGGED_OUT.into()));
}

#[test]
fn a_code_by_email_logs_him_in() {
    let w = World::database("login-code");
    let mut d = w.dave_with_mail();
    w.mail("Dave", "dave@mail.com");
    let who = ("Dave", &w.code(2)[..], OTHER);
    let mut back = w.recover("new", who, "").unwrap();
    gets_in(&w, &mut back).unwrap();
    assert_eq!(gets_in(&w, &mut d), Err(LOGGED_OUT.into()));
    d.refresh(&mut w.talk()).unwrap();
    assert!(d.pilot().unwrap().state.reset.is_some(), "he hears why");
}

/// What he did before he had a pilot is his, and the file that said so is gone.
#[test]
fn what_he_played_before_is_his() {
    let w = World::database("login-before");
    let first = w.pc("home").join("player.key");
    let id = Key::at(&first).unwrap().id();
    let who = ("Dave", PASSWORD, "");
    let home = w.pc("home");
    let mut d = make(&home, &mut w.talk(), who, "", Some(&first)).unwrap();
    assert_eq!(d.id, id);
    assert!(!first.exists() && d.key.id() != id);
    gets_in(&w, &mut d).unwrap();
    d.change(&mut w.talk(), PASSWORD, OTHER).unwrap();
    gets_in(&w, &mut d).unwrap();
}

/// A pilot of the build before this one: his computer had a key.
#[test]
fn a_pilot_of_an_earlier_build() {
    let mut w = World::new("login-earlier");
    let old = w.dave_with_mail();
    w.halt();
    w.tickets = true;
    w.start();
    let mut d = on(&w, "home");
    assert_eq!(gets_in(&w, &mut d), Err(LOGGED_OUT.into()));
    let mut d = enter(&w.pc("home"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    assert_eq!(d.id, old.id);
    gets_in(&w, &mut d).unwrap();
    let keys = walk(&w.pc("home")).into_iter();
    assert!(!keys
        .into_iter()
        .any(|f| f.extension().is_some_and(|e| e == "key")));
    d.change(&mut w.talk(), PASSWORD, OTHER).unwrap();
    gets_in(&w, &mut d).unwrap();
    // His codes still come.
    w.mail("Dave", "dave@mail.com");
    w.code(2);
}

/// Both addresses, always: no computer is known better than another.
#[test]
fn another_address_needs_both_codes() {
    let w = World::database("login-address");
    let mut d = w.dave_with_mail();
    let mut t = w.talk();
    let e = d.link(&mut t, PASSWORD, ("new@mail.com", ""));
    assert!(e.unwrap_err().contains("address you had before"));
    d.link(&mut t, PASSWORD, ("new@mail.com", "dave@mail.com"))
        .unwrap();
    d.linked(&mut t, (&w.code(2), &w.code(3))).unwrap();
}

/// Hands the database his story with one step more, in this hand, as a game or a zone
/// hands over stories. How many steps it has then.
fn slip_in(w: &World, d: &Account, hand: &Key) -> (usize, usize) {
    let told = w.talk().story(&d.id).unwrap().unwrap().told;
    let n = told.steps.len();
    let mut s = told.story(unix()).unwrap().0;
    let deed = Deed::Squad(crate::squads::SquadDeed::Leave);
    let x = Step::new(&d.book, d.id, s.face().last, deed, &[], Some(hand));
    // (Or it isn't even one of his.)
    let _ = s.add(&x, unix());
    let mut t = w.talk();
    t.give(d.id, &Parcel::only(s.told()));
    t.ask(&Say::Which).unwrap();
    (n, w.talk().story(&d.id).unwrap().unwrap().told.steps.len())
}

/// Somebody has what signed for him once: after he logged out, and the key file of an
/// earlier build.
#[test]
fn an_old_hand_slips_nothing_in() {
    let mut w = World::new("login-slip");
    let old = w.dave_with_mail();
    let file = old.key.again();
    w.halt();
    w.tickets = true;
    w.start();
    let (a, b) = slip_in(&w, &old, &file);
    assert_eq!(a, b);
    let mut d = enter(&w.pc("home"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    assert_eq!(
        d.face().unwrap().devices,
        [d.key.id()],
        "no computer any more"
    );
    let hand = d.key.again();
    d.log_out(&mut w.talk(), true).unwrap();
    for k in [&file, &hand] {
        let (a, b) = slip_in(&w, &d, k);
        assert_eq!(a, b);
    }
}

/// He proved the password, and waits until it is another one.
#[test]
fn what_was_proved_before_is_over() {
    let w = World::database("login-proved");
    let mut d = w.dave();
    let mut thief = enter(&w.pc("thief"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    let mut t = w.talk();
    thief.test_master(&mut t, PASSWORD);
    d.change(&mut w.talk(), PASSWORD, OTHER).unwrap();
    assert!(t.ask(&Say::Open).is_err());
    gets_in(&w, &mut d).unwrap();
}

/// The new password is set, but the answer got lost.
#[test]
fn a_password_changed_behind_his_back() {
    let w = World::database("login-behind");
    let mut d = w.dave();
    let before = d.test_seat();
    d.change(&mut w.talk(), PASSWORD, OTHER).unwrap();
    d.test_seat_back(before);
    let mut d = on(&w, "home");
    assert!(d.is_logged_in(), "so he thinks");
    assert_eq!(gets_in(&w, &mut d), Err(LOGGED_OUT.into()));
    assert!(!on(&w, "home").is_logged_in(), "the game asks for it");
    let mut d = enter(&w.pc("home"), &mut w.talk(), ("Dave", OTHER), "").unwrap();
    gets_in(&w, &mut d).unwrap();
}

/// The database can't write for a while, and games ask again and again.
#[test]
fn trouble_at_the_database_ends_no_login() {
    let w = World::database("login-trouble");
    let mut d = w.dave();
    d.stay(&mut w.talk(), true).unwrap();
    close_game(&d);
    let mut d = on(&w, "home");
    for _ in 0..12 {
        d.test_resume_without_question();
    }
    assert!(d.resume(&mut w.talk()).unwrap());
    close_game(&d);
    let mut d = on(&w, "home");
    let f = w.pc("db").join("pilots").join(hex(&d.id));
    let was = std::fs::read(&f).unwrap();
    std::fs::remove_file(&f).unwrap();
    std::fs::create_dir(&f).unwrap();
    for _ in 0..12 {
        assert!(d.resume(&mut w.talk()).is_err());
    }
    std::fs::remove_dir(&f).unwrap();
    std::fs::write(&f, was).unwrap();
    assert!(d.stays() && d.resume(&mut w.talk()).unwrap());
}

/// As many computers as a pilot could have, in the build before.
#[test]
fn sixteen_computers_are_no_trouble() {
    let mut w = World::new("login-sixteen");
    w.dave_with_mail();
    for i in 1..16 {
        let pc = w.pc(&format!("pc{i}"));
        enter(&pc, &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
        w.pass(3600);
    }
    w.halt();
    w.tickets = true;
    w.start();
    let mut d = enter(&w.pc("home"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    gets_in(&w, &mut d).unwrap();
}

fn line(w: &World, d: &mut Account) -> Talk {
    use crate::talk::{BoxKey, There};
    let mut t = w.talk();
    d.check(&mut t).unwrap();
    let c = t.connection().unwrap();
    let (secret, made) = d.letter_box().unwrap();
    let me = Up::Me {
        key: BoxKey::new(&d.book, &d.id, &d.key, (&secret, made)),
        proof: crate::say::prove_computer(&d.key, &c),
        there: There::new(&t.key, &d.id, &d.key, unix()).into(),
        been: Vec::new(),
    };
    t.ask(&Say::Line(me.encode())).unwrap();
    t
}

fn answers(t: &mut Talk) -> bool {
    let look = Up::Look {
        name: "Dave".into(),
        id: [0; 32],
    };
    let look = Say::Line(look.encode());
    (0..3).all(|_| t.ask(&look).is_ok())
}

/// His games on two computers have the same hand: neither takes the other's line.
#[test]
fn two_games_of_one_pilot() {
    let w = World::database("login-two");
    let mut a = w.dave();
    let mut b = enter(&w.pc("other"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
    let (mut ta, mut tb) = (line(&w, &mut a), line(&w, &mut b));
    assert!(answers(&mut ta) && answers(&mut tb) && answers(&mut ta));
}

/// Out everywhere, lines too; also one whose login was let go of on it.
#[test]
fn no_line_outlives_its_login() {
    for trick in [false, true] {
        let w = World::database(if trick { "login-line1" } else { "login-line0" });
        let mut thief = w.dave();
        let mut t = line(&w, &mut thief);
        if trick {
            t.ask(&Say::LogOut { everywhere: false }).unwrap();
        }
        let mut d = enter(&w.pc("own"), &mut w.talk(), ("Dave", PASSWORD), "").unwrap();
        d.log_out(&mut w.talk(), true).unwrap();
        w.pass(5);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!answers(&mut t));
    }
}

/// Every one of these is written to the disk of the database.
#[test]
fn nobody_keeps_the_disk_busy() {
    let w = World::database("login-disk");
    let mut d = w.dave();
    let mut t = w.talk();
    d.check(&mut t).unwrap();
    let ok = (0..200).filter(|i| t.ask(&Say::Keep([*i; 32])).is_ok());
    assert!(ok.count() <= 60);
}

/// The PFRS can't be reached: he is logged out here all the same.
#[test]
fn logged_out_without_the_database() {
    let w = World::database("login-alone");
    let mut d = w.dave();
    d.stay(&mut w.talk(), true).unwrap();
    d.log_out_here();
    assert!(!d.stays() && !on(&w, "home").is_in());
}
