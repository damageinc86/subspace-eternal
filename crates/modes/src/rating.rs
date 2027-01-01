//! Ratings of Team versus (owner, 2026-12-30): only a person who kills a
//! person moves them, each kill a small duel: the winner gets what the loser
//! gives. More when the lower one wins, and more while they are new. Nothing
//! is kept here but what a pilot won and lost so far, so the record book adds
//! it up like any other number.

/// What everybody begins with; bots always have it.
pub const START: i64 = 1500;
/// Points a kill of equals is worth between old hands, and how much more
/// between new ones.
const LEAST: f64 = 4.0;
const NEW: f64 = 12.0;
/// After so many rated kills and deaths one is half as new.
const HALF: f64 = 40.0;
/// So far ahead, one is expected to win ten times as often.
const AHEAD: f64 = 400.0;

/// One pilot's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rating {
    pub points: i64,
    /// Rated kills and deaths so far.
    pub seen: u64,
}

impl Default for Rating {
    fn default() -> Self {
        Rating {
            points: START,
            seen: 0,
        }
    }
}

impl Rating {
    pub fn new(won: u64, lost: u64, seen: u64) -> Rating {
        let n = |v: u64| i64::try_from(v).unwrap_or(i64::MAX / 4).min(i64::MAX / 4);
        Rating {
            points: START + n(won) - n(lost),
            seen,
        }
    }
}

/// What a kill of `loser` by `winner` is worth, 1 at least: the winner gains
/// it, the loser loses it.
pub fn worth(winner: Rating, loser: Rating) -> u32 {
    let ahead = (winner.points - loser.points) as f64 / AHEAD;
    let expected = 1.0 / (1.0 + 10f64.powf(-ahead));
    let new = |r: Rating| HALF / (HALF + r.seen as f64);
    let most = 2.0 * (LEAST + NEW * (new(winner) + new(loser)) / 2.0);
    ((most * (1.0 - expected)).round() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(points: i64, seen: u64) -> Rating {
        Rating { points, seen }
    }

    #[test]
    fn who_beats_a_better_one_wins_more() {
        let new = Rating::default();
        assert_eq!(worth(new, new), 16);
        assert_eq!(worth(r(1500, 100_000), r(1500, 100_000)), 4);
        assert!(worth(r(1300, 50), r(1700, 50)) > worth(r(1500, 50), r(1500, 50)));
        assert!(worth(r(1700, 50), r(1300, 50)) < worth(r(1500, 50), r(1500, 50)));
        // Never nothing, never very much.
        assert_eq!(worth(r(4000, 9), r(100, 9)), 1);
        assert!(worth(r(100, 0), r(4000, 0)) <= 32);
        assert_eq!(Rating::new(30, 12, 5), r(1518, 5));
    }

    /// The better one of two ends up above, by about what he is better.
    #[test]
    fn it_settles_where_it_belongs() {
        let (mut a, mut b) = (Rating::default(), Rating::default());
        for i in 0..4000 {
            // Three of four go to the first one.
            let first = i % 4 != 0;
            let (w, l) = if first { (a, b) } else { (b, a) };
            let n = i64::from(worth(w, l));
            let n = if first { n } else { -n };
            (a.points, b.points) = (a.points + n, b.points - n);
            (a.seen, b.seen) = (a.seen + 1, b.seen + 1);
        }
        // (400 ahead is ten to one; three to one is 191.)
        let ahead = a.points - b.points;
        assert!((150..230).contains(&ahead), "{ahead}");
        assert_eq!(a.points + b.points, 2 * START);
    }
}
