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

/// A new password by email: `db` says that the code was right.
fn reset(s: &Story, db: &Key, (pc, new): (&Key, &Key), keep: Vec<Id>) -> Step {
    let deed = Deed::Reset {
        master: new.id(),
        device: pc.id(),
        keep,
    };
    let mut r = did(s, deed, &[pc, new], None);
    let p = r.vouch(&MARK, db);
    r.signed.sigs.push(p);
    r
}

/// With an address linked at `db`.
fn linked(me: &Me, s: &Story, db: &Key) -> Story {
    let v = Deed::Vouch(vec![db.id()]);
    more(s, &did(s, v, &[&me.master], Some(&me.pc)), T)
}

fn more(s: &Story, step: &Step, now: u64) -> Story {
    let mut s = s.clone();
    s.add(step, now).unwrap();
    s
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

/// A code from his email: a new password at once, whoever had the old one.
#[test]
fn a_code_by_email_counts_at_once() {
    let (me, s) = Me::new();
    let (db, pc, new) = (key(), key(), key());
    let r = reset(&s, &db, (&pc, &new), vec![]);
    assert!(s.clone().add(&r, T).is_err(), "no address is linked");
    let s = linked(&me, &s, &db);
    let r = reset(&s, &db, (&pc, &new), vec![]);
    let out = more(&s, &r, T + 1);
    assert_eq!(out.face().master, new.id());
    assert_eq!(out.face().devices, [pc.id()], "the others are off");
    assert_eq!(s.reset(), None);
    assert_eq!(out.reset(), Some((r.link(), pc.id(), T + 1)));
    let both = more(&s, &reset(&s, &db, (&pc, &new), vec![me.pc.id()]), T);
    assert_eq!(both.face().devices, [me.pc.id(), pc.id()]);
    // On a computer of his: it stays where it is in the list.
    let here = more(&s, &reset(&s, &db, (&me.pc, &new), vec![]), T);
    assert_eq!(here.face().devices, [me.pc.id()]);
    // Without the database's word, or with somebody else's, it is nothing.
    let mut bad = r.clone();
    bad.signed.sigs.pop();
    assert!(s.clone().add(&bad, T).is_err());
    let bad = reset(&s, &key(), (&pc, &new), vec![]);
    assert!(s.clone().add(&bad, T).is_err());
    // Nobody is put on the list beside him.
    let bad = reset(&s, &db, (&pc, &new), vec![key().id()]);
    assert!(s.clone().add(&bad, T).is_err());
}

/// Somebody learned the password, and has one computer on the list.
#[test]
fn who_knows_the_password_cant_shut_him_out() {
    let (me, s) = Me::new();
    let (db, thief, new) = (key(), key(), key());
    let add = |s: &Story| {
        let d = Deed::Device(thief.id());
        more(s, &did(s, d, &[&me.master, &thief], None), T)
    };
    let only = |s: &Story, hand: Option<&Key>| {
        let deed = Deed::Renew {
            master: new.id(),
            keep: vec![thief.id()],
        };
        did(s, deed, &[&me.master, &new], hand)
    };
    let l = add(&linked(&me, &s, &db));
    for hand in [Some(&thief), None] {
        let r = only(&l, hand);
        assert_eq!(l.clone().add(&r, T), Err(NEEDS_CODE.into()));
        let mut r = r;
        let p = r.vouch(&MARK, &db);
        r.signed.sigs.push(p);
        l.clone().add(&r, T).unwrap();
    }
    // The address he can't unlink, or name another database for.
    for to in [vec![], vec![key().id()]] {
        let v = did(&l, Deed::Vouch(to), &[&me.master], Some(&thief));
        assert!(l.clone().add(&v, T).is_err());
    }
    // The other way round no code is needed.
    let r = did(
        &l,
        Deed::Renew {
            master: new.id(),
            keep: vec![me.pc.id()],
        },
        &[&me.master, &new],
        Some(&me.pc),
    );
    l.clone().add(&r, T).unwrap();
    // No address: then nobody could send him one.
    let without = add(&s);
    without
        .clone()
        .add(&only(&without, Some(&thief)), T)
        .unwrap();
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
    let new = key();
    let s = more(&s, &renew(&s, &me.master, &new, Some(&me.pc)), T + 5);
    let db = key();
    let v = did(&s, Deed::Vouch(vec![db.id()]), &[&new], Some(&me.pc));
    let s = more(&s, &v, T + 9);
    let s = more(
        &s,
        &reset(&s, &db, (&key(), &key()), vec![me.pc.id()]),
        T + 9,
    );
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
        let db = key();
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
            let step = match d.to(5) {
                0 | 1 => renew(&s, m, &new, h),
                2 => did(&s, Deed::Device(new.id()), &[m, &new], h),
                3 if f.vouch.is_empty() => did(&s, Deed::Vouch(vec![db.id()]), &[m], h),
                3 => {
                    let pc = key();
                    let r = reset(&s, &db, (&pc, &new), vec![hand]);
                    keys.insert(pc.id(), pc);
                    r
                }
                _ if f.vouch.is_empty() => did(&s, Deed::Vouch(vec![]), &[m], h),
                _ => continue,
            };
            let ok = at[i].add(&step, now).is_ok();
            assert!(ok || f.devices.len() >= MOST_DEVICES);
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
