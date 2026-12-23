//! Defence in depth (owner, 2026-12-22): while a team has every flag and
//! only waits for them to drop, those without flags hold the base's
//! corridor in lines: some near the entrance, some half way. A line that is
//! broken falls back to the next: half way, three quarters, and last the
//! corner before the flag room. All pure: numbers in, orders out.

/// The lines, from the entrance in.
pub const NAMES: [&str; 4] = [
    "the entrance",
    "the middle",
    "the 3/4 point",
    "the last corner",
];
pub const LAST: usize = 3;
/// The middle's pilots, come up behind the entrance.
pub const SUPPORT: usize = 4;
/// Shorter corridors (tiles) have no room for lines.
pub const SHORTEST: f32 = 60.0;
/// Fighting for a line happens this near it (tiles of corridor); an enemy
/// further in than that has got clean through.
const REACH: f32 = 40.0;
/// Quiet for this long (ticks), and the line further out is manned again.
pub const RETAKE: u32 = 500;

/// Tiles of corridor from each line to the flag room, for a corridor
/// `length` tiles long.
pub fn stops(length: f32) -> [f32; 4] {
    [
        length - (length * 0.08).clamp(8.0, 60.0),
        length * 0.5,
        length * 0.25,
        (length * 0.15).min(35.0),
    ]
}

/// While flags are being brought home, or waited on, this many of `free`
/// pilots (those without flags) watch the way in (owner, 2026-12-23: "a few
/// non-flag carriers should be breaking off right away into the entrance and
/// middle of base"). The others go on fetching.
pub fn watch(free: usize) -> usize {
    (free * 3).div_ceil(5).min(4)
}

/// How one base's defence stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Defence {
    /// Lines given up: the one held furthest out is `NAMES[fallen]`.
    pub fallen: usize,
    /// The whole team holds it: every flag is ours. Before that a few do.
    pub full: bool,
    /// Those at the entrance are at it: the middle comes up to help.
    pub support: bool,
    /// No enemy near the line before it since.
    quiet: Option<u32>,
}

impl Defence {
    /// `enemies` and `mates`: living pilots in the base, each as tiles of
    /// corridor to the flag room. `coming`: enemies outside, near the mouth.
    pub fn update(
        &mut self,
        stops: &[f32; 4],
        enemies: &[f32],
        coming: usize,
        mates: &[f32],
        tick: u32,
    ) {
        let before = self.fallen;
        while self.fallen < LAST {
            let line = stops[self.fallen];
            let near = |who: &[f32]| who.iter().filter(|&&d| (d - line).abs() <= REACH).count();
            let (attackers, holding) = (near(enemies), near(mates));
            // (Half way to the next line, where they are close together.)
            let clean = REACH.min((line - stops[self.fallen + 1]) / 2.0);
            let past = enemies.iter().any(|&d| d < line - clean);
            // Nobody left there, or hopelessly outnumbered. The entrance has
            // the middle to call on, and falls back to it in time.
            let help = if self.fallen == 0 && holding > 0 {
                mates
                    .iter()
                    .filter(|&&d| d < line - REACH && d >= stops[1] - REACH)
                    .count()
            } else {
                holding
            };
            if past || attackers > holding + help {
                self.fallen += 1;
            } else {
                break;
            }
        }
        let first = stops[0];
        let at_first = |who: &[f32]| who.iter().any(|&d| (d - first).abs() <= REACH);
        self.support = self.fallen == 0 && at_first(mates) && (at_first(enemies) || coming > 0);
        if self.fallen != before || self.fallen == 0 {
            self.quiet = None;
            return;
        }
        // Beaten off: out again, a line at a time, each once the one behind
        // it is held.
        let out = stops[self.fallen - 1] + REACH;
        let line = stops[self.fallen];
        let held = mates.iter().any(|&d| (d - line).abs() <= REACH);
        if !held || enemies.iter().any(|&d| d < out) {
            self.quiet = None;
        } else if tick.wrapping_sub(*self.quiet.get_or_insert(tick)) >= RETAKE {
            self.fallen -= 1;
            self.quiet = None;
        }
    }
}

/// Which line each pilot holds. `pilots`: id, tiles to the room, and
/// whether he was one of the entrance's. Half (the smaller) go to the
/// entrance while it stands, the others to the middle; after that all hold
/// the same line.
pub fn posts(pilots: &[(u16, f32, Option<bool>)], fallen: usize) -> Vec<(u16, usize)> {
    if fallen > 0 {
        return pilots.iter().map(|p| (p.0, fallen.min(LAST))).collect();
    }
    let quota = pilots.len() / 2;
    let mut order: Vec<&(u16, f32, Option<bool>)> = pilots.iter().collect();
    // Those who were there stay; then whoever is furthest out already.
    order.sort_by(|a, b| {
        let rank = |p: &(u16, f32, Option<bool>)| match p.2 {
            Some(true) => 0,
            None => 1,
            Some(false) => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then(b.1.total_cmp(&a.1))
            .then(a.0.cmp(&b.0))
    });
    order
        .iter()
        .enumerate()
        .map(|(i, p)| (p.0, usize::from(i >= quota)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTH: f32 = 1000.0;

    #[test]
    fn lines_run_from_the_entrance_to_the_last_corner() {
        let s = stops(LENGTH);
        assert_eq!(s, [940.0, 500.0, 250.0, 35.0]);
        for length in [SHORTEST, 100.0, 300.0, 1170.0] {
            assert!(stops(length).windows(2).all(|w| w[0] > w[1]), "{length}");
        }
    }

    #[test]
    fn a_few_watch_and_the_rest_go_on() {
        assert_eq!([0, 1, 2, 3, 5, 6, 7].map(watch), [0, 1, 2, 2, 3, 4, 4]);
    }

    #[test]
    fn the_middle_helps_the_entrance_or_takes_it_in() {
        let s = stops(LENGTH);
        let mates = [940.0, 500.0, 505.0];
        let mut d = Defence::default();
        d.update(&s, &[], 0, &mates, 0);
        assert!(!d.support);
        d.update(&s, &[], 2, &mates, 50);
        assert!(d.support, "two on their way in");
        d.update(&s, &[950.0, 945.0], 0, &mates, 100);
        assert!(d.support && d.fallen == 0, "three against two: hold it");
        d.update(&s, &[950.0; 4], 0, &mates, 150);
        assert!(!d.support && d.fallen == 1, "four: together in the middle");
    }

    #[test]
    fn some_hold_the_entrance_and_some_the_middle() {
        let p: Vec<_> = (0..7).map(|i| (i, f32::from(i) * 10.0, None)).collect();
        let got = posts(&p, 0);
        let front: Vec<u16> = got.iter().filter(|x| x.1 == 0).map(|x| x.0).collect();
        assert_eq!(front, [6, 5, 4], "the furthest out go");
        assert_eq!(got.iter().filter(|x| x.1 == 1).count(), 4);
        // They keep it, wherever they fly.
        let p: Vec<_> = (0..7)
            .map(|i| (i, 500.0 - f32::from(i), Some(i >= 4)))
            .collect();
        let mut front: Vec<u16> = posts(&p, 0)
            .iter()
            .filter(|x| x.1 == 0)
            .map(|x| x.0)
            .collect();
        front.sort_unstable();
        assert_eq!(front, [4, 5, 6]);
        assert_eq!(
            posts(&[(3, 0.0, None)], 0),
            [(3, 1)],
            "one alone: the middle"
        );
        assert!(posts(&p, 2).iter().all(|x| x.1 == 2), "all fall back");
    }

    #[test]
    fn a_broken_line_falls_back_to_the_next() {
        let s = stops(LENGTH);
        let mut d = Defence::default();
        let mates = [940.0, 935.0, 930.0, 500.0, 505.0, 495.0, 490.0];
        d.update(&s, &[], 0, &mates, 0);
        assert_eq!(d.fallen, 0);
        d.update(&s, &[960.0, 950.0], 0, &mates, 50);
        assert_eq!(d.fallen, 0, "holding");
        d.update(&s, &[915.0, 950.0], 0, &mates, 80);
        assert_eq!(
            d.fallen, 0,
            "one a little past three of ours: still a fight"
        );
        d.update(&s, &[890.0, 950.0], 0, &mates, 100);
        assert_eq!(d.fallen, 1, "one got through");
        d.update(&s, &[530.0, 520.0], 0, &mates[3..], 150);
        assert_eq!(d.fallen, 1);
        d.update(&s, &[530.0, 520.0], 0, &[250.0], 200);
        assert_eq!(d.fallen, 2, "nobody left in the middle");
        d.update(&s, &[200.0], 0, &[250.0], 250);
        assert_eq!(d.fallen, 3);
        d.update(&s, &[2.0], 0, &[0.0], 300);
        assert_eq!(d.fallen, 3, "nowhere further to go");
    }

    #[test]
    fn beaten_off_they_move_out_again_a_line_at_a_time() {
        let s = stops(LENGTH);
        let mut d = Defence {
            fallen: 2,
            ..Defence::default()
        };
        d.update(&s, &[], 0, &[35.0], 0);
        d.update(&s, &[], 0, &[35.0], 5000);
        assert_eq!(d.fallen, 2, "not there yet themselves");
        let mates = [250.0; 4];
        d.update(&s, &[520.0], 0, &mates, 0);
        d.update(&s, &[520.0], 0, &mates, 5000);
        assert_eq!(d.fallen, 2, "still by the middle");
        d.update(&s, &[], 0, &mates, 5050);
        d.update(&s, &[], 0, &mates, 5500);
        assert_eq!(d.fallen, 2);
        d.update(&s, &[], 0, &mates, 5550);
        assert_eq!(d.fallen, 1);
        let mates = [500.0; 4];
        d.update(&s, &[], 0, &mates, 5600);
        d.update(&s, &[], 0, &mates, 6100);
        assert_eq!(d.fallen, 0);
    }
}
