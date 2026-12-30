use super::*;
use crate::people::tests::{Me, MARK, T};
use net::player::Key;

/// Directories, and the lines that stand between them.
struct World {
    all: Vec<People>,
    lines: Vec<(usize, usize, Mate, Mate)>,
    sent: usize,
}

impl World {
    fn new(n: usize) -> World {
        World {
            all: (0..n).map(|_| People::new()).collect(),
            lines: Vec::new(),
            sent: 0,
        }
    }

    fn join(&mut self, a: usize, b: usize) {
        let mate = || Mate::new(Word::None, Kind::Equals);
        self.lines.push((a, b, mate(), mate()));
    }

    fn told(&mut self, at: usize, id: &Id) {
        for (a, b, x, y) in &mut self.lines {
            if *a == at {
                x.tell(id);
            }
            if *b == at {
                y.tell(id);
            }
        }
    }

    /// `most` messages, or until nobody has anything to say.
    fn run(&mut self, most: usize, now: u64) {
        for _ in 0..most {
            let mut quiet = true;
            for i in 0..self.lines.len() {
                for back in [false, true] {
                    let (a, b, x, y) = &mut self.lines[i];
                    let (from, to, x, y) = match back {
                        false => (*a, *b, x, y),
                        true => (*b, *a, y, x),
                    };
                    let Some(m) = x.next(&self.all[from], now) else {
                        continue;
                    };
                    quiet = false;
                    self.sent += m.len();
                    assert!(m.len() <= net::link::MAX_MESSAGE);
                    if let Some(id) = y.hear(&m, &mut self.all[to], now).unwrap() {
                        self.told(to, &id);
                    }
                }
            }
            if quiet {
                return;
            }
        }
    }
}

#[test]
fn messages_survive() {
    let all = [
        Say::Sums(vec![[3; 16]; 256]),
        Say::Heap {
            heap: 9,
            last: true,
            all: vec![([9; 32], [1; 16])],
        },
        Say::Want(vec![[4; 32]; 3]),
        Say::Part {
            id: [5; 32],
            last: false,
            data: vec![6; 100],
        },
    ];
    for s in all {
        let b = s.encode();
        assert_eq!(Say::decode(&b), Some(s));
        assert!((0..b.len()).all(|n| Say::decode(&b[..n]).is_none()));
    }
}

/// One was there only once, and has everything.
#[test]
fn a_copy_and_news_both_ways() {
    let mut w = World::new(3);
    let mut some: Vec<Me> = (0..40).map(|i| Me::new(MARK, &format!("P{i}"))).collect();
    for me in &some {
        me.begin(&mut w.all[0], T);
    }
    w.join(1, 0);
    w.run(1000, T + 1);
    assert_eq!(w.all[1].len(), 40);
    // A third one that only knows the second.
    w.join(2, 1);
    w.run(1000, T + 2);
    assert_eq!(w.all[2].sums(true), w.all[0].sums(true));
    // From either end to the other, at once.
    some[3].renew(&mut w.all[2], T + 3);
    w.told(2, &some[3].id());
    let new = Me::new(MARK, "Zed");
    new.begin(&mut w.all[0], T + 3);
    w.told(0, &new.id());
    w.sent = 0;
    w.run(1000, T + 3);
    assert_eq!(w.all[0].sums(true), w.all[2].sums(true));
    assert_eq!(w.all[2].named("zed"), Some(new.id()));
    println!("two changes for three directories: {} bytes", w.sent);
    assert!(w.sent < 12_000);
    // Nothing new: next to nothing is said.
    w.sent = 0;
    w.run(1000, T + 3 + COMPARE);
    assert_eq!(w.sent, 4 * (3 + 256 * 16 + 3 + 4));
}

#[test]
fn lines_break_and_come_back_and_all_know_the_same() {
    let mut dice = 0x1234_5678_9abc_def1u64;
    let mut to = |n: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice % n as u64) as usize
    };
    let mut w = World::new(5);
    let mut now = T;
    // Two groups, with the same name in both.
    let mut some: Vec<Me> = Vec::new();
    for i in 0..30 {
        let mark = if i % 2 == 0 { MARK } else { [8; 32] };
        some.push(Me::new(mark, &format!("P{}", i / 3)));
    }
    let mut made = [false; 30];
    for _ in 0..400 {
        now += to(400) as u64;
        match to(6) {
            0 => {
                let (a, b) = (to(5), to(5));
                if a != b && w.lines.len() < 6 {
                    w.join(a, b);
                }
            }
            // (In the middle of whatever was being said.)
            1 if !w.lines.is_empty() => {
                let i = to(w.lines.len());
                w.lines.remove(i);
            }
            2 | 3 => {
                let (i, at) = (to(30), to(5));
                if !made[i] {
                    made[i] = true;
                    some[i].begin(&mut w.all[at], now);
                    let id = some[i].id();
                    w.told(at, &id);
                } else if let Some(s) = w.all[at].story(&some[i].id()) {
                    // (He has his password; older ones he forgot.)
                    if s.face().master == some[i].master.id() {
                        some[i].renew(&mut w.all[at], now);
                        let id = some[i].id();
                        w.told(at, &id);
                    }
                }
            }
            _ => w.run(1 + to(5), now),
        }
    }
    assert!(w.all.iter().any(|p| p.sums(true) != w.all[0].sums(true)));
    // Each is reached in the end, though only by way of the others.
    w.lines.clear();
    for i in 1..5 {
        w.join(i - 1, i);
    }
    w.run(100_000, now + 1);
    for p in &w.all {
        assert_eq!(p.sums(true), w.all[0].sums(true));
        assert_eq!(p.len(), made.iter().filter(|m| **m).count());
    }
}

/// Whatever is said, nothing falls over, and nothing false gets in.
#[test]
fn junk_and_lies() {
    let mut p = People::new();
    let me = Me::new(MARK, "Dave");
    me.begin(&mut p, T);
    let good = p.parcel(&me.id()).unwrap().write();
    let mut other = People::new();
    for i in 0..good.len() {
        let mut b = good.clone();
        b[i] ^= 0x41;
        let mut m = Mate::new(Word::None, Kind::Equals);
        let part = Say::Part {
            id: me.id(),
            last: true,
            data: b,
        };
        let r = m.hear(&part.encode(), &mut other, T);
        // (The times a stranger tells don't matter to anybody.)
        if matches!(r, Ok(Some(_))) {
            assert_eq!(other.sums(true), p.sums(true), "byte {i}");
            other = People::new();
        }
    }
    assert!(other.is_empty());
    let mut m = Mate::new(Word::None, Kind::Equals);
    assert!(m.hear(b"\x09hello", &mut other, T).is_err());
    let wrong = Say::Heap {
        heap: 1,
        last: true,
        all: vec![([2; 32], [0; 16])],
    };
    // (Nobody asked for it.)
    assert_eq!(m.hear(&wrong.encode(), &mut other, T), Ok(None));
    assert!(m.wants.is_empty() && m.heap.is_empty());
    let mut sums = vec![[0; 16]; 256];
    sums[1] = [1; 16];
    m.hear(&Say::Sums(sums).encode(), &mut other, T).unwrap();
    assert!(m.hear(&wrong.encode(), &mut other, T).is_err());
}

/// Whoever brings only what is of no use keeps nobody busy for long.
#[test]
fn useless_things_are_looked_at_only_so_long() {
    let mut m = Mate::new(Word::None, Kind::Equals);
    m.waste = (T, WASTE);
    let mut p = People::new();
    let me = Me::new(MARK, "Dave");
    let mut at = People::new();
    me.begin(&mut at, T);
    let part = Say::Part {
        id: me.id(),
        last: true,
        data: at.parcel(&me.id()).unwrap().write(),
    };
    assert_eq!(m.hear(&part.encode(), &mut p, T + 1), Ok(None));
    let done = m.hear(&part.encode(), &mut p, T + SPAN);
    assert_eq!(done, Ok(Some(me.id())), "a minute later again");
}

/// Of a pilot who didn't change since, too; and also after a break.
#[test]
fn time_played_reaches_every_copy() {
    let mut w = World::new(3);
    let me = Me::new(MARK, "Dave");
    me.begin(&mut w.all[0], T);
    w.join(0, 1);
    w.join(1, 2);
    w.run(1000, T);
    let by = Key::from_seed(&[7; 32]);
    let p = Played::new(&by, &me.id(), 3600, T, T + 1);
    w.all[0]
        .take_played(vec![(me.id(), p.clone())], T + 1)
        .unwrap();
    assert_eq!(w.all[0].sums(true), w.all[2].sums(true));
    w.run(1000, T + COMPARE);
    w.run(1000, T + 2 * COMPARE);
    assert_eq!(w.all[2].played(&me.id()), [p]);
}

#[test]
#[ignore = "a measurement"]
fn many_pilots() {
    let mut w = World::new(2);
    for i in 0..300 {
        Me::new(MARK, &format!("P{i}")).begin(&mut w.all[0], T);
    }
    w.join(0, 1);
    let t = std::time::Instant::now();
    w.run(1_000_000, T);
    println!("300 pilots: {:?}, {} bytes", t.elapsed(), w.sent);
    assert_eq!(w.all[1].len(), 300);
}
