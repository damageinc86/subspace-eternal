use super::*;
use crate::lock::{new_seed, work};
use std::collections::HashMap;

const DAY: u64 = 24 * 3600;
const T: u64 = 1_800_000_000;
const MARK: Id = [7; 32];

fn key() -> Key {
    Key::from_seed(&new_seed().unwrap())
}

/// A pilot who can do things in any story of his.
struct Me {
    pc: Key,
    master: Key,
}

impl Me {
    fn new() -> (Me, Story) {
        let me = Me {
            pc: key(),
            master: key(),
        };
        let deed = Deed::Register {
            name: "Dave".into(),
            master: me.master.id(),
            recovery: false,
        };
        let s = Step::new(
            &MARK,
            me.pc.id(),
            [0; 32],
            deed,
            &[&me.master, &me.pc],
            None,
        );
        let (s, t) = Story::new(MARK, 0, &[s], None, T).unwrap();
        assert_eq!(t.news, 1);
        (me, s)
    }
}

fn did(s: &Story, deed: Deed, keys: &[&Key], hand: Option<&Key>) -> Step {
    Step::new(&MARK, s.id(), s.face().last, deed, keys, hand)
}

fn renew(s: &Story, old: &Key, new: &Key, hand: Option<&Key>) -> Step {
    let deed = Deed::Renew {
        master: new.id(),
        keep: s.face().devices.clone(),
    };
    did(s, deed, &[old, new], hand)
}

fn ask(s: &Story, device: &Key, master: &Key) -> Step {
    let deed = Deed::Ask {
        by: By::Device,
        master: master.id(),
        device: device.id(),
    };
    did(s, deed, &[device, master], None)
}

fn more(s: &Story, step: &Step, now: u64) -> Story {
    let mut s = s.clone();
    s.add(step, now).unwrap();
    s
}

#[test]
fn a_request_counts_after_seven_days_by_the_own_clock() {
    let (me, s) = Me::new();
    let (new, old) = (key(), s.clone());
    let mut s = more(&s, &ask(&s, &me.pc, &new), T);
    let o = s.face().open[0].clone();
    let count = did(&s, Deed::Count(o.ask), &[&me.pc], None);
    assert_eq!(s.add(&count, T + 7 * DAY - 1), Err(TOO_EARLY.into()));
    assert_eq!(s.face().master, me.master.id());
    s.add(&count, T + 7 * DAY).unwrap();
    assert_eq!(s.face().master, new.id());
    // Who hears of it all at once later waits himself.
    let mut late = old;
    let t = late.take(s.steps(), None, T + 8 * DAY);
    assert_eq!((t.news, t.waits), (1, Some(T + 15 * DAY)));
    let t = late.take(s.steps(), None, T + 15 * DAY);
    assert_eq!((t.news, t.waits), (1, None));
    assert_eq!(late.steps(), s.steps());
}

#[test]
fn a_change_with_the_new_password_makes_the_request_count() {
    let (me, s) = Me::new();
    let (new, newer) = (key(), key());
    let mut s = more(&s, &ask(&s, &me.pc, &new), T);
    let r = renew(&s, &new, &newer, Some(&me.pc));
    assert_eq!(s.add(&r, T + DAY), Err(TOO_EARLY.into()));
    s.add(&r, T + 7 * DAY).unwrap();
    assert_eq!(s.face().master, newer.id());
}

/// The database of one counted it, that of the other heard the "no" in time.
/// What is right doesn't depend on when who heard it.
#[test]
fn a_no_that_came_late_somewhere_still_counts() {
    let (me, s) = Me::new();
    let asked = more(&s, &ask(&s, &me.pc, &key()), T);
    let o = asked.face().open[0].ask;
    let stop = did(&asked, Deed::Stop(o), &[&me.master], None);
    let a = more(&asked, &stop, T + 6 * DAY);
    let count = did(&asked, Deed::Count(o), &[&me.pc], None);
    let mut b = more(&asked, &count, T + 7 * DAY);
    let t = b.take(a.steps(), None, T + 8 * DAY);
    assert_eq!((t.news, t.lost.len()), (1, 1));
    assert_eq!(b.steps(), a.steps());
    let mut a = a;
    let c = more(&asked, &count, T + 7 * DAY);
    let t = a.take(c.steps(), None, T + 8 * DAY);
    assert!(t.news == 0 && t.waits.is_none(), "{t:?}");
}

/// Somebody has a password from before, and it is no use to him.
/// Else a directory that lies about times could make his game forget his no.
#[test]
fn his_game_gives_up_its_end_only_for_as_much() {
    let (me, s) = Me::new();
    let (new, thief) = (key(), key());
    let mine = more(&s, &renew(&s, &me.master, &new, None), T + 1);
    let theirs = more(&s, &ask(&s, &me.pc, &thief), T);
    let mut told = theirs.told();
    let mut a = mine.clone();
    assert!(!a.follow(&told, T + 8 * DAY - 1) && a == mine);
    told.seen = Some(vec![T, T - 30 * DAY]);
    assert!(
        !a.follow(&told, T + 2) && a == mine,
        "the password goes before"
    );
    // The other way round it may, once it is old there.
    let mut b = theirs.clone();
    assert!(!b.follow(&mine.told(), T + 2));
    let mut told = mine.told();
    told.seen = Some(vec![T - 30 * DAY; 2]);
    assert!(b.follow(&told, T + 2));
}

#[test]
fn no_name_looks_like_the_second_of_two() {
    for (n, good) in [
        ("Dave~2", false),
        ("a~12", false),
        ("Dave~", true),
        ("~x2", true),
    ] {
        assert_eq!(not_numbered(n).is_ok(), good, "{n}");
    }
}

#[test]
fn an_old_password_undoes_nothing() {
    let (me, s) = Me::new();
    let (new, thief) = (key(), key());
    let mine = more(&s, &renew(&s, &me.master, &new, Some(&me.pc)), T);
    // At once: without one of the pilot's computers he stands behind.
    let theirs = more(&s, &renew(&s, &me.master, &thief, None), T);
    let mut a = mine.clone();
    assert_eq!(a.take(theirs.steps(), None, T + 60).news, 0);
    let mut b = theirs;
    assert_eq!(b.take(mine.steps(), None, T + 60).news, 1);
    assert_eq!(a, mine);
    assert_eq!(b.face().master, new.id());
    // Later nothing does it any more, not even a computer of his that was
    // stolen and is longer on the list.
    let laptop = key();
    let add = did(
        &s,
        Deed::Device(laptop.id()),
        &[&me.master, &laptop],
        Some(&me.pc),
    );
    let two = more(&s, &add, T);
    let out = Deed::Renew {
        master: new.id(),
        keep: vec![laptop.id()],
    };
    let out = did(&two, out, &[&me.master, &new], Some(&laptop));
    let mut mine = more(&two, &out, T);
    let theirs = more(&two, &renew(&two, &me.master, &thief, Some(&me.pc)), T);
    let t = mine.take(theirs.steps(), None, T + 7 * DAY);
    assert!(t.news == 0 && t.why.is_some());
    assert_eq!(mine.face().master, new.id());
}

#[test]
fn whoever_knows_more_isnt_sold_less() {
    let (me, s) = Me::new();
    let mut long = more(&s, &renew(&s, &me.master, &key(), Some(&me.pc)), T);
    let was = long.clone();
    assert_eq!(long.take(s.steps(), None, T + 30 * DAY), Took::default());
    assert_eq!(long, was);
}

#[test]
fn he_can_settle_two_ends_himself() {
    let (me, s) = Me::new();
    let (x, y) = (key(), key());
    let a = more(&s, &renew(&s, &me.master, &x, Some(&me.pc)), T);
    let mut b = more(&s, &renew(&s, &me.master, &y, None), T);
    let late = T + 20 * DAY;
    assert_eq!(b.take(a.steps(), None, late).news, 0, "too long ago");
    // Not without the other's password.
    let end = Deed::Unite(b.face().last);
    let bad = more(&a, &did(&a, end.clone(), &[&x, &key()], None), late);
    assert_eq!(b.take(bad.steps(), None, late).news, 0);
    let good = more(&a, &did(&a, end, &[&x, &y], None), late);
    let end_of_b = b.clone();
    assert_eq!(b.take(good.steps(), None, late).news, 2);
    assert_eq!(b.steps(), good.steps());
    assert_eq!(b.take(end_of_b.steps(), None, late).news, 0, "for good");
}

#[test]
fn a_stolen_computer_cant_fill_the_story() {
    let (me, s) = Me::new();
    let mut s = s;
    for _ in 0..MOST_WEAK {
        s = more(&s, &ask(&s, &me.pc, &key()), T);
    }
    let one = ask(&s, &me.pc, &key());
    assert!(s.add(&one, T).is_err());
    s.add(&renew(&s, &me.master, &key(), Some(&me.pc)), T)
        .unwrap();
}

#[test]
fn signatures_cant_be_taken_away_or_used_twice() {
    let (me, s) = Me::new();
    let mut r = renew(&s, &me.master, &key(), Some(&me.pc));
    let good = r.clone();
    r.hand = None;
    assert!(s.clone().add(&r, T).is_err());
    let s = more(&s, &good, T);
    assert!(s.clone().add(&good, T).is_err());
    // In another group of directories it means nothing.
    let told = Story::new([8; 32], 0, s.steps(), None, T);
    assert!(told.is_err());
}

#[test]
fn email_needs_everybody_he_named() {
    let (me, s) = Me::new();
    let (d1, d2, new, pc) = (key(), key(), key(), key());
    let v = Deed::Vouch(vec![d1.id(), d2.id()]);
    let s = more(&s, &did(&s, v, &[&me.master], Some(&me.pc)), T);
    let deed = Deed::Ask {
        by: By::Email,
        master: new.id(),
        device: pc.id(),
    };
    let mut a = did(&s, deed, &[&pc, &new], None);
    assert!(s.clone().add(&a, T).is_err());
    let p = a.vouch(&MARK, &d1);
    a.signed.sigs.push(p);
    assert!(s.clone().add(&a, T).is_err());
    let mut twice = a.clone();
    let p = twice.vouch(&MARK, &d1);
    twice.signed.sigs.push(p);
    assert!(s.clone().add(&twice, T).is_err());
    let p = a.vouch(&MARK, &d2);
    a.signed.sigs.push(p);
    s.clone().add(&a, T).unwrap();
    let same = Deed::Vouch(vec![d1.id(), d1.id()]);
    assert!(s
        .clone()
        .add(&did(&s, same, &[&me.master], None), T)
        .is_err());
}

#[test]
fn another_name_costs_work() {
    let (me, s) = Me::new();
    let deed = |work| Deed::Rename {
        name: "Rex".into(),
        work,
    };
    let n = work(&effort_for(&MARK, &s.id(), "Rex"));
    let bad = did(&s, deed(n + 1), &[&me.master], Some(&me.pc));
    assert!(s.clone().add(&bad, T).is_err());
    let s = more(&s, &did(&s, deed(n), &[&me.master], Some(&me.pc)), T);
    assert_eq!(s.face().name, "Rex");
    assert_eq!(s.face().before, ["Dave"]);
    // The work for the first name is still that for the first.
    let mut s = s;
    assert!(!s.has_work() && !s.show_work(n));
    assert!(s.show_work(work(&effort_for(&MARK, &s.id(), "Dave"))));
}

#[test]
fn written_and_read() {
    let (me, s) = Me::new();
    let s = more(&s, &renew(&s, &me.master, &key(), Some(&me.pc)), T + 5);
    let s = more(&s, &ask(&s, &me.pc, &key()), T + 9);
    for times in [true, false] {
        let mut b = s.told();
        if !times {
            b.seen = None;
        }
        let b = b.write(W(Vec::new())).0;
        let mut r = R(&b);
        let t = Told::read(&mut r).unwrap();
        assert!(r.0.is_empty());
        let (again, _) = t.story(T + 9).unwrap();
        assert_eq!(again.steps(), s.steps());
        assert_eq!(again == s, times);
        for n in 0..b.len() {
            assert!(Told::read(&mut R(&b[..n])).is_none());
        }
    }
}

/// What a book from before holds is a story, with the same signatures.
#[test]
fn an_old_books_entries_are_a_story() {
    let (mark, me) = (key().id(), Me::new().0);
    let new = key();
    let (id, by) = (me.pc.id(), By::Device);
    let begin = Deed::Register {
        name: "Dave".into(),
        master: me.master.id(),
        recovery: true,
    };
    let ask = Deed::Ask {
        by,
        master: new.id(),
        device: id,
    };
    // (In the book the request went through by the clock.)
    let deeds: [(Deed, Vec<&Key>); 3] = [
        (begin, vec![&me.master, &me.pc]),
        (ask, vec![&me.pc, &new]),
        (Deed::Recovery(false), vec![&new]),
    ];
    let (mut steps, mut last) = (Vec::new(), [0; 32]);
    for (deed, keys) in deeds {
        let s = Signed::new(&mark, id, last, deed, &keys);
        last = s.link();
        steps.push(Step::old(s));
    }
    let told = [T, T + 8 * DAY, T + 16 * DAY];
    let (s, t) = Story::new(mark, 0, &steps, Some(&told), T + 20 * DAY).unwrap();
    assert_eq!((t.news, t.why, t.waits), (3, None, None));
    assert_eq!(s.face().master, new.id());
    assert_eq!(s.face().last, last);
}

struct Dice(u64);
impl Dice {
    fn to(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Directories that are cut off from each other, a pilot (and a thief with a
/// password from before) who does things at all of them, and stories that
/// arrive in any order, twice or in pieces: all end up with the same.
#[test]
fn everybody_comes_to_the_same_end() {
    let mut parted = 0;
    for round in 0..150u64 {
        let mut d = Dice(0x9e37_79b9_7f4a_7c15 ^ (round + 1).wrapping_mul(0x5851_f42d));
        let (me, s) = Me::new();
        let mut keys: HashMap<Id, Key> = HashMap::new();
        let (first, pc) = (me.master.id(), me.pc.id());
        keys.insert(first, me.master);
        keys.insert(pc, me.pc);
        let mut at = vec![s; 4];
        let mut now = T;
        for _ in 0..30 {
            now += d.to(3000) as u64;
            let i = d.to(4);
            if d.to(3) == 0 {
                // One hears from another, sometimes only the beginning.
                let mut theirs = at[d.to(4)].steps().to_vec();
                theirs.truncate(1 + d.to(theirs.len() + 2));
                at[i].take(&theirs, None, now);
                continue;
            }
            let s = at[i].clone();
            let f = s.face().clone();
            let hand = f.devices[d.to(f.devices.len())];
            let (m, h) = (&keys[&f.master], &keys[&hand]);
            let h = (d.to(4) > 0).then_some(h);
            let new = key();
            let step = match d.to(6) {
                0 | 1 => renew(&s, m, &new, h),
                2 => did(&s, Deed::Device(new.id()), &[m, &new], h),
                3 => ask(&s, &keys[&hand], &new),
                4 if f.words.is_none() => did(&s, Deed::Words(new.id()), &[m, &new], h),
                4 => continue,
                _ => match f.open.first() {
                    Some(o) => did(&s, Deed::Stop(o.ask), &[m], h),
                    None => did(&s, Deed::Recovery(d.to(2) == 0), &[m], h),
                },
            };
            let ok = at[i].add(&step, now).is_ok();
            assert!(ok || at[i].face().weak >= MOST_WEAK || f.devices.len() >= MOST_DEVICES);
            keys.insert(new.id(), new);
        }
        parted += usize::from(at.iter().any(|a| a.steps() != at[0].steps()));
        // The lines are back: any order, until nothing is new.
        for _ in 0..40 {
            let (i, j) = (d.to(4), d.to(4));
            let theirs = at[j].steps().to_vec();
            at[i].take(&theirs, None, now + 10);
        }
        for i in [1, 2, 3, 0, 1, 2, 3] {
            let theirs = at[(i + 3) % 4].steps().to_vec();
            at[i].take(&theirs, None, now + 10);
        }
        for a in &at {
            assert_eq!(a.steps(), at[0].steps(), "round {round}");
            assert_eq!(a.at(a.steps().len()).as_ref(), Some(a.face()));
        }
    }
    assert!(parted > 100, "they never parted: {parted}");
}
