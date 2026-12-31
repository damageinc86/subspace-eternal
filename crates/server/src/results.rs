//! What an online zone tells the directories of its records
//! ([`accounts::results`]): each pilot's sums, and matches when they are over;
//! and how a player's game compares such a match with what it saw.

use crate::book::Book;
use crate::chain::label;
use crate::records::{Head, Match, Number, Stats};
use accounts::results::{Entrant, Game, Sheet, Signed, MOST_ENTRANTS, MOST_HIS, MOST_NUMBERS};
use net::cert::Identity;
use net::player::Id;

/// What a final table says of everybody: the columns of the Records window.
const TABLE: [Number; 16] = [
    Number::KillsPeople,
    Number::DeathsPeople,
    Number::KillsBots,
    Number::DeathsBots,
    Number::Played,
    Number::FlagsTaken,
    Number::FlagsClaimed,
    Number::Tags,
    Number::KillPoints,
    Number::FlagPoints,
    Number::Given,
    Number::Taken,
    Number::TeamKills,
    Number::KingWon,
    Number::CrownKills,
    Number::CrownKillsBots,
];
/// All of it must fit into one message.
const MOST: usize = 48 << 10;

fn numbers(s: &Stats) -> String {
    let mut out = Stats::default();
    // (A mode's own numbers, if it was one of those.)
    let all: Vec<Number> = TABLE.into_iter().chain(Number::of_modes()).collect();
    for n in &all {
        // (So that they can't get too long.)
        out.add(*n, s.get(*n).min(9_999_999_999));
    }
    // (Absurdly high ones: without the last of the table.)
    for n in all.iter().rev() {
        if out.write().len() <= MOST_HIS {
            break;
        }
        out.clear(*n);
    }
    out.write()
}

/// `m`: with people's own keys; `pilot`: whether such a key is a pilot's.
/// `None`: nobody would want to know of that one.
pub fn game_of(
    m: &Match,
    h: &Head,
    arena: Id,
    zone_name: &str,
    pilot: impl Fn(&Id) -> bool,
) -> Option<Game> {
    if m.head.kind == "Visit" {
        return None;
    }
    let one = |e: &crate::records::Entrant| Entrant {
        pilot: e.key.filter(|k| !e.bot && pilot(k)),
        bot: e.bot,
        name: net::directory::plain(&e.name, 32),
        team: e.team,
        numbers: numbers(&e.stats),
    };
    let mut entrants: Vec<Entrant> = m.entrants.iter().map(one).collect();
    let mut size: usize = entrants.iter().map(size_of).sum();
    // (Of very many, the last bots are left out.)
    while size > MOST || entrants.len() > MOST_ENTRANTS {
        let last = entrants.iter().rposition(|e| e.bot)?;
        size -= size_of(&entrants.remove(last));
    }
    entrants.iter().any(|e| e.pilot.is_some()).then(|| Game {
        arena,
        number: h.number,
        zone_name: net::directory::plain(zone_name, 32),
        arena_name: net::directory::plain(&h.arena_name, 32),
        kind: h.kind.clone(),
        result: h.result.clone(),
        start: h.start,
        seconds: h.seconds,
        entrants,
    })
}

fn size_of(e: &Entrant) -> usize {
    e.name.len() + e.numbers.len() + 40
}

/// Whether that is the match our game saw in the zone's record: `m`, with the
/// labels of the arena's chain.
pub fn is_match(g: &Game, m: &Match, chain: &Id) -> bool {
    let h = &m.head;
    if (g.arena, g.number, g.start, g.seconds) != (*chain, h.number, h.start, h.seconds)
        || (&g.kind, &g.result) != (&h.kind, &h.result)
    {
        return false;
    }
    let mut all = g.entrants.iter().peekable();
    for e in &m.entrants {
        let same = |x: &&Entrant| {
            (x.bot, x.team) == (e.bot, e.team)
                && x.name == net::directory::plain(&e.name, 32)
                && x.numbers == numbers(&e.stats)
                && x.pilot.is_none_or(|p| e.key == Some(label(chain, &p)))
        };
        if all.next_if(same).is_none() && !e.bot {
            return false;
        }
    }
    all.next().is_none()
}

impl Book {
    /// Whose records there are here, in the arena at which place, and when
    /// they changed last.
    pub fn known(&self) -> Vec<(Id, usize, u64)> {
        self.each(|id, p| p.arenas().map(|a| (*id, a, p.seen())).collect())
    }

    /// What this pilot did there, for the directories.
    pub fn sheet(
        &self,
        who: &Id,
        place: usize,
        (zone, name): (&Identity, &str),
    ) -> Option<Signed<Sheet>> {
        let arena = self.head(place)?.0;
        let mut s = self.sheet_of(who, place)?;
        s.arena = arena;
        s.zone_name = net::directory::plain(name, 32);
        if s.season.len() > MOST_NUMBERS || s.all.len() > MOST_NUMBERS {
            return None;
        }
        Signed::new(s, zone).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::Entrant as One;

    #[test]
    fn a_game_must_be_the_match_that_was_seen() {
        let chain = [5; 32];
        let mut s = Stats::default();
        s.add(Number::KillsPeople, 7);
        s.add(Number::ShotsBomb, 9);
        let one = |n: u8, bot: bool| One {
            key: (!bot).then_some([n; 32]),
            bot,
            name: format!("P{n}"),
            team: u16::from(n),
            stats: s.clone(),
        };
        let mut m = Match {
            entrants: vec![one(1, false), one(2, false), one(3, true)],
            ..Default::default()
        };
        m.head.kind = "Base Duel".into();
        m.head.result = "Freq 1 won".into();
        m.head.number = 4;
        // (The second one is no pilot.)
        let g = game_of(&m, &m.head, chain, "Night", |k| k[0] == 1).unwrap();
        assert_eq!(g.entrants[0].numbers, "kills=7");
        assert_eq!((g.entrants[1].pilot, g.entrants.len()), (None, 3));
        for e in &mut m.entrants {
            e.key = e.key.map(|k| label(&chain, &k));
        }
        assert!(is_match(&g, &m, &chain));
        let changes: [fn(&mut Game); 6] = [
            |g| g.result = "Freq 2 won".into(),
            |g| g.entrants[0].numbers = "kills=8".into(),
            |g| g.entrants[0].pilot = Some([9; 32]),
            |g| drop(g.entrants.remove(1)),
            |g| g.entrants.push(Entrant::default()),
            |g| g.arena = [1; 32],
        ];
        for c in changes {
            let mut bad = g.clone();
            c(&mut bad);
            assert!(!is_match(&bad, &m, &chain));
        }
        m.head.kind = "Visit".into();
        assert!(game_of(&m, &m.head, chain, "Night", |_| true).is_none());
        // So does a record with a billion of everything.
        let mut all = Stats::default();
        for i in 0..1000 {
            let n = Number::KillsPeople.row(i);
            if all.get(n) == 0 {
                all.add(n, 1_000_000_000);
            }
        }
        let long = all.write().len();
        assert!(long <= MOST_NUMBERS, "{long}");
        // Everybody and everything at its longest still fits.
        let mut all = Stats::default();
        TABLE.iter().for_each(|n| all.add(*n, u64::MAX));
        assert!(numbers(&all).len() <= MOST_HIS, "{}", numbers(&all).len());
    }
}
