use super::*;
use crate::people::tests::{Me, MARK, T};

const A: Id = [3; 32];

fn zone() -> Identity {
    Identity::make().unwrap()
}

pub(crate) fn sheet(z: &Identity, pilot: Id, time: u64, all: &str) -> Signed<Sheet> {
    let s = Sheet {
        pilot,
        arena: A,
        zone_name: "Night".into(),
        arena_name: "svs".into(),
        time,
        points: -5,
        season: "kills=1".into(),
        all: all.into(),
    };
    Signed::new(s, z).unwrap()
}

pub(crate) fn game(z: &Identity, number: u32, start: u64, who: &[Id]) -> Signed<Game> {
    let bot = Entrant {
        bot: true,
        name: "Zero".into(),
        team: 1,
        ..Default::default()
    };
    let one = |p: &Id| Entrant {
        pilot: Some(*p),
        name: "x".into(),
        numbers: "kills=3 deaths=2".into(),
        ..Default::default()
    };
    let g = Game {
        arena: A,
        number,
        zone_name: "Night".into(),
        arena_name: "svs".into(),
        kind: "Base Duel".into(),
        result: "Freq 0 won 5 - 3".into(),
        start,
        seconds: 300,
        entrants: who.iter().map(one).chain([bot]).collect(),
    };
    Signed::new(g, z).unwrap()
}

fn two() -> (People, Me, Me) {
    let (mut p, a, b) = (People::new(), Me::new(MARK, "Ann"), Me::new(MARK, "Bob"));
    a.begin(&mut p, T);
    b.begin(&mut p, T);
    (p, a, b)
}

fn with(g: &Signed<Game>, votes: Vec<Vote>) -> Played {
    Played {
        game: g.clone(),
        votes,
    }
}

#[test]
fn a_zone_only_tells_of_who_was_there() {
    let (p, a, b) = two();
    let (z, other) = (zone(), zone());
    let mut r = Results::default();
    let s = sheet(&z, a.id(), T, "kills=9");
    assert!(
        r.sheet(s.clone(), T).is_err(),
        "she never said she was there"
    );
    let been = Been::new(a.id(), z.fingerprint(), &a.pc, T);
    // Not by another's computer, nor for another zone.
    let false_ = Been::new(a.id(), z.fingerprint(), &b.pc, T);
    assert!(r.been(false_, &p, T).is_err());
    assert_eq!(r.been(been.clone(), &p, T), Ok(true));
    assert_eq!(r.been(been, &p, T), Ok(false));
    assert!(r.sheet(sheet(&other, a.id(), T, "kills=99"), T).is_err());
    assert_eq!(r.sheet(s.clone(), T), Ok(true));
    // The newest counts; none from the future; nothing altered.
    assert_eq!(r.sheet(sheet(&z, a.id(), T - 5, "kills=8"), T), Ok(false));
    assert_eq!(
        r.sheet(sheet(&z, a.id(), T + 9 * DAY, "kills=8"), T),
        Ok(false)
    );
    let mut bad = sheet(&z, a.id(), T + 5, "kills=10");
    bad.it.all = "kills=1000".into();
    assert!(r.sheet(bad, T).is_err());
    assert_eq!(r.sheet(sheet(&z, a.id(), T + 5, "kills=10"), T), Ok(true));
    let t = Told::of(&r, &a.id(), "Ann".into());
    assert_eq!(Told::read(&t.write()), Some(t.clone()));
    assert_eq!((t.sheets.len(), &t.sheets[0].1.all[..]), (1, "kills=10"));
    assert_eq!(t.sheets[0].0, z.fingerprint());
}

#[test]
fn a_match_counts_with_votes_of_those_in_it() {
    let (p, a, b) = two();
    let z = zone();
    let mut r = Results::default();
    let g = game(&z, 1, T, &[a.id()]);
    assert!(r.played(with(&g, vec![]), &p, T).is_err());
    // Bob wasn't in it; nor may he vote for Ann, or turn her vote round.
    let bob = Vote::new(&g, b.id(), true, &b.pc);
    let for_her = Vote::new(&g, a.id(), true, &b.pc);
    assert!(r.played(with(&g, vec![bob, for_her]), &p, T).is_err());
    let mut turned = Vote::new(&g, a.id(), true, &a.pc);
    turned.yes = false;
    assert!(r.played(with(&g, vec![turned]), &p, T).is_err());
    let ann = Vote::new(&g, a.id(), true, &a.pc);
    let good = with(&g, vec![ann.clone()]);
    assert_eq!(r.played(good.clone(), &p, T), Ok(true));
    assert_eq!(r.played(good.clone(), &p, T), Ok(false));
    assert_eq!(
        Item::read(&Item::Game(good.clone()).write()),
        Some(Item::Game(good))
    );
    // Another match, with her vote on the first; a zone's hand on neither.
    let mut false_ = game(&z, 2, T, &[a.id()]);
    assert!(r.played(with(&false_, vec![ann.clone()]), &p, T).is_err());
    false_.it.result = "Freq 1 won".into();
    let v = Vote::new(&false_, a.id(), true, &a.pc);
    assert!(r.played(with(&false_, vec![v]), &p, T).is_err());
    // Both were in this one, and don't agree.
    let g = game(&z, 3, T + 9, &[a.id(), b.id()]);
    let votes = vec![
        Vote::new(&g, a.id(), true, &a.pc),
        Vote::new(&g, b.id(), false, &b.pc),
    ];
    for v in votes {
        assert_eq!(r.played(with(&g, vec![v]), &p, T), Ok(true));
    }
    let t = Told::of(&r, &a.id(), String::new());
    assert_eq!(t.games.len(), 2);
    assert_eq!((t.games[0].start, t.games[0].sure), (T + 9, (1, 1, 2)));
}

/// Whichever way round they heard it, also of a zone that says two things.
#[test]
fn everybody_comes_to_the_same() {
    let (p, a, b) = two();
    let z = zone();
    let been = |m: &Me, t| Been::new(m.id(), z.fingerprint(), &m.pc, t);
    let one = game(&z, 1, T, &[a.id(), b.id()]);
    let other = game(&z, 1, T + 1, &[a.id(), b.id()]);
    let vote =
        |g: &Signed<Game>, m: &Me| Item::Game(with(g, vec![Vote::new(g, m.id(), true, &m.pc)]));
    let his = |m: &Me, been, sheets| Item::His(m.id(), His { been, sheets });
    let all = [
        his(&a, vec![been(&a, T)], vec![sheet(&z, a.id(), T, "kills=1")]),
        his(
            &a,
            vec![been(&a, T + 7)],
            vec![sheet(&z, a.id(), T + 5, "kills=2")],
        ),
        his(&b, vec![been(&b, T)], vec![]),
        vote(&one, &a),
        vote(&one, &b),
        vote(&other, &a),
        vote(&other, &b),
    ];
    let mut x = Results::default();
    let mut y = Results::default();
    all.iter().for_each(|i| drop(x.take(i.clone(), &p, T)));
    all.iter()
        .rev()
        .for_each(|i| drop(y.take(i.clone(), &p, T)));
    assert_eq!(x.sums, y.sums);
    // Two with a half each, over the exchange.
    let (mut x, mut y) = (Results::default(), Results::default());
    all[..4].iter().for_each(|i| drop(x.take(i.clone(), &p, T)));
    all[4..].iter().for_each(|i| drop(y.take(i.clone(), &p, T)));
    let (mut ex, mut ey) = (Exchange::default(), Exchange::default());
    for i in 0..40 {
        let now = T + i * 10;
        while let Some(m) = ex.next(&x, now) {
            ey.hear(&m, &mut y, &p, now).unwrap();
        }
        while let Some(m) = ey.next(&y, now) {
            ex.hear(&m, &mut x, &p, now).unwrap();
        }
    }
    assert_eq!(x.sums, y.sums);
    assert_eq!((x.len(), x.his.len()), (1, 2));
}

#[test]
fn it_is_kept_and_old_games_go() {
    let (p, a, _) = two();
    let z = zone();
    let dir = std::env::temp_dir().join(format!("sse-results-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let at = dir.join("results.bin");
    let (mut r, wrong) = Results::open(&at);
    assert!(wrong.is_none() && !at.exists());
    r.been(Been::new(a.id(), z.fingerprint(), &a.pc, T), &p, T)
        .unwrap();
    for i in 0..MOST_GAMES as u32 + 20 {
        let g = game(&z, i, T + u64::from(i), &[a.id()]);
        let v = Vote::new(&g, a.id(), true, &a.pc);
        r.played(with(&g, vec![v]), &p, T).unwrap();
        r.sheet(sheet(&z, a.id(), T + u64::from(i), "kills=1"), T)
            .unwrap();
        if i % 10 == 0 {
            r.save().unwrap();
        }
    }
    r.save().unwrap();
    assert_eq!(r.len(), MOST_GAMES);
    assert_eq!(r.games_of(&a.id()).last().unwrap().game.it.number, 20);
    let g = game(&z, 1, T + 1, &[a.id()]);
    let v = Vote::new(&g, a.id(), true, &a.pc);
    assert_eq!(r.played(with(&g, vec![v]), &p, T), Ok(false), "too old");
    let (again, wrong) = Results::open(&at);
    assert!(wrong.is_none());
    assert_eq!(
        (again.len(), &again.sums, again.bytes),
        (r.len(), &r.sums, r.bytes)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
