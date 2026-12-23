//! Holding a base's corridor (owner, 2026-12-22 and 2026-12-23): some near
//! the entrance, some half way. Pushed off the entrance, they do not run for
//! the flag room: they make a stand at every corner on the way, give one up
//! only when they really can't hold it, and take ground back when they can.
//! All pure: numbers in, orders out.

/// The places people talk about, from the entrance in.
pub const NAMES: [&str; 4] = [
    "the entrance",
    "the middle",
    "the 3/4 point",
    "the last corner",
];
/// Shorter corridors (tiles) have no room for lines.
pub const SHORTEST: f32 = 60.0;
/// From one stand to the next (tiles of corridor), about.
pub const STEP: f32 = 70.0;
/// Fighting for a stand happens this near it (tiles of corridor)...
const REACH: f32 = 60.0;
/// ...and an enemy this much further in has slipped past.
const PAST: f32 = 25.0;
/// Those on a post have the better of it: this much stronger the enemy must
/// be, for this long (ticks), before it is given up.
const TOO_MANY: f32 = 1.6;
const PRESSED: u32 = 150;
/// A stand once made lasts at least this long (ticks), unless they are all
/// dead or cut off.
pub const STAND: u32 = 500;
/// Clear for this long (ticks), and they move out again.
pub const RETAKE: u32 = 200;

/// Who stands where: at the front, half way, behind the entrance to help
/// it, or a little behind the front to recharge.
pub const FRONT: usize = 0;
pub const MIDDLE: usize = 1;
pub const SUPPORT: usize = 2;
pub const REST: usize = 3;

/// Tiles of corridor from each named place to the flag room, for a corridor
/// `length` tiles long.
pub fn stops(length: f32) -> [f32; 4] {
    [
        length - (length * 0.08).clamp(8.0, 60.0),
        length * 0.5,
        length * 0.25,
        (length * 0.15).min(35.0),
    ]
}

/// Every stand from the entrance to the last corner. `corner(d)`: a better
/// spot near `d`.
pub fn stands(length: f32, corner: &dyn Fn(f32) -> f32) -> Vec<f32> {
    let [first, .., last] = stops(length);
    let n = ((first - last) / STEP).round().max(1.0) as usize;
    let gap = (first - last) / n as f32;
    let mut out = vec![first];
    for i in 1..n {
        let at = corner(first - gap * i as f32);
        // In order, and not on top of each other.
        if at < out[out.len() - 1] - 25.0 && at > last + 25.0 {
            out.push(at);
        }
    }
    out.push(last);
    out
}

/// What people call the place `at` tiles before the flag room.
pub fn name(length: f32, at: f32) -> &'static str {
    let s = stops(length);
    let near = |i: &usize| (s[*i] - at).abs();
    let i = (0..4).min_by(|a, b| near(a).total_cmp(&near(b)));
    NAMES[i.unwrap_or(0)]
}

/// While flags are being brought home, or waited on, this many of `free`
/// pilots (those without flags) watch the way in (owner, 2026-12-23: "a few
/// non-flag carriers should be breaking off right away into the entrance and
/// middle of base"). The others go on fetching.
pub fn watch(free: usize) -> usize {
    (free * 3).div_ceil(5).min(4)
}

/// A living pilot in the corridor: tiles to the flag room, and how strong he
/// is (`power`).
pub type Man = (f32, f32);

/// How much a pilot with this share of his energy counts.
pub fn power(energy: f32) -> f32 {
    0.35 + 0.65 * energy.clamp(0.0, 1.0)
}

/// How one base's defence stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Defence {
    /// Stands given up: the one held is `stands[fallen]`.
    pub fallen: usize,
    /// The whole team holds it: every flag is ours. Before that a few do.
    pub full: bool,
    /// Those at the entrance are at it: the middle comes up to help.
    pub support: bool,
    /// They made this stand then.
    since: Option<u32>,
    /// Outmatched since.
    pressed: Option<u32>,
    /// No enemy in the way since.
    quiet: Option<u32>,
}

/// Has an enemy at `d` slipped past those who stand at `line`?
pub fn past(line: f32, d: f32) -> bool {
    d < line - PAST
}

impl Defence {
    /// `coming`: enemies outside, near the mouth.
    pub fn update(
        &mut self,
        stands: &[f32],
        foes: &[Man],
        coming: usize,
        mates: &[Man],
        tick: u32,
    ) {
        let last = stands.len() - 1;
        self.fallen = self.fallen.min(last);
        let line = stands[self.fallen];
        let near = |who: &[Man], further_in: f32| -> f32 {
            who.iter()
                .filter(|m| m.0 <= line + REACH && m.0 >= line - further_in)
                .map(|m| m.1)
                .sum()
        };
        let theirs = near(foes, REACH);
        // Ours on their way up from the stand before count too.
        let ours = near(mates, REACH + STEP);
        let held = near(mates, PAST) > 0.0;
        let through = foes.iter().filter(|m| past(line, m.0)).count();
        let behind = mates.iter().filter(|m| past(line, m.0)).count();
        // One or two past them are hunted down; most of them, and the stand
        // is pointless.
        let cut_off = through >= 2 && through * 2 > foes.len() && through > behind;
        // Nobody is left there, and somebody is there to walk through.
        let empty = ours == 0.0 && (theirs > 0.0 || through > 0);
        if self.fallen < last && (cut_off || empty) {
            // On to where the living are, but in front of the enemy.
            let mut at: Vec<f32> = foes.iter().map(|m| m.0).collect();
            at.sort_by(f32::total_cmp);
            let head = at[(at.len() - 1) / 2];
            let next = mates
                .iter()
                .map(|m| m.0)
                .filter(|&d| d < head - 10.0)
                .max_by(f32::total_cmp)
                .unwrap_or(head - 30.0);
            // They are running through: far enough ahead of them to be set
            // when they come, not a step at a time with them at our heels.
            let next = if cut_off { next.min(head - 90.0) } else { next };
            let i = stands
                .iter()
                .position(|&s| s <= next + 15.0)
                .unwrap_or(last);
            if i > self.fallen {
                self.stand_at(i, tick);
            }
        } else if self.fallen < last && theirs > ours * TOO_MANY {
            let pressed = tick.wrapping_sub(*self.pressed.get_or_insert(tick)) >= PRESSED;
            if pressed && self.since.is_none_or(|t| tick.wrapping_sub(t) >= STAND) {
                // One step, no more.
                self.stand_at(self.fallen + 1, tick);
            }
        } else {
            self.pressed = None;
        }
        // Out again: when nobody is in the way, or they are clearly weaker.
        if self.fallen > 0 && self.since != Some(tick) {
            let out = stands[self.fallen - 1];
            let clear = !foes.iter().any(|m| m.0 < out + REACH);
            // (Not a step up and a step back every other moment.)
            let settled = self.since.is_none_or(|t| tick.wrapping_sub(t) >= STAND);
            let winning = ours > theirs * 1.6 && through == 0 && settled;
            if held && (clear || winning) {
                let wait = if clear { RETAKE } else { 2 * RETAKE };
                if tick.wrapping_sub(*self.quiet.get_or_insert(tick)) >= wait {
                    // With the whole base clear they need not creep.
                    let steps = if foes.is_empty() { 3 } else { 1 };
                    self.stand_at(self.fallen.saturating_sub(steps), tick);
                }
            } else {
                self.quiet = None;
            }
        }
        let first = stands[0];
        let at_first = |who: &[Man]| who.iter().any(|m| (m.0 - first).abs() <= REACH);
        self.support = self.fallen == 0 && at_first(mates) && (at_first(foes) || coming > 0);
    }

    fn stand_at(&mut self, i: usize, tick: u32) {
        self.fallen = i;
        self.since = Some(tick);
        self.pressed = None;
        self.quiet = None;
    }
}

/// Who holds the front and who the middle. `pilots`: id, tiles to the room,
/// and whether he was one of the entrance's. Half (the smaller) go to the
/// entrance while it stands, the others to the middle; after that all make
/// their stand together.
pub fn posts(pilots: &[(u16, f32, Option<bool>)], fallen: usize) -> Vec<(u16, usize)> {
    if fallen > 0 {
        return pilots.iter().map(|p| (p.0, FRONT)).collect();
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
        .map(|(i, p)| (p.0, if i >= quota { MIDDLE } else { FRONT }))
        .collect()
}

/// Most of the enemy is in our base: how many of our `free` pilots go for
/// theirs, where `guards` are left (owner, 2026-12-23)? Enough stay to hold.
pub fn raid(free: usize, attackers: usize, foes: usize, guards: usize) -> usize {
    if attackers < 2 || attackers * 2 < foes {
        return 0;
    }
    let keep = attackers.div_ceil(2).max(2);
    (guards + 1).clamp(2, 3).min(free.saturating_sub(keep))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTH: f32 = 1000.0;

    fn men(at: &[f32]) -> Vec<Man> {
        at.iter().map(|&d| (d, 1.0)).collect()
    }

    fn line() -> Vec<f32> {
        stands(LENGTH, &|d| d)
    }

    #[test]
    fn a_stand_at_every_corner_not_four_far_apart() {
        let s = line();
        assert_eq!((s[0], s[s.len() - 1]), (940.0, 35.0));
        assert!(s.windows(2).all(|w| w[0] - w[1] <= 80.0 && w[0] > w[1]));
        assert_eq!(name(LENGTH, s[0]), "the entrance");
        assert_eq!(name(LENGTH, 480.0), "the middle");
    }

    #[test]
    fn a_few_watch_and_the_rest_go_on() {
        assert_eq!([0, 1, 2, 3, 5, 6, 7].map(watch), [0, 1, 2, 2, 3, 4, 4]);
    }

    #[test]
    fn one_who_slips_past_does_not_break_the_line() {
        // Owner: they constantly retreated all the way back to the flagroom.
        let s = line();
        let mut d = Defence::default();
        let mates = men(&[940.0, 935.0, 930.0]);
        for t in 0..40 {
            d.update(&s, &men(&[800.0, 960.0, 950.0]), 0, &mates, t * 50);
            assert_eq!(d.fallen, 0);
        }
    }

    #[test]
    fn an_even_fight_is_held_and_a_lost_one_costs_one_step() {
        let s = line();
        let mut d = Defence::default();
        for t in 0..60 {
            d.update(&s, &men(&[950.0; 4]), 0, &men(&[935.0; 3]), t * 50);
        }
        assert_eq!(d.fallen, 0, "three hold against four");
        let t0 = 3000;
        let mates = men(&[935.0; 2]);
        d.update(&s, &men(&[950.0; 5]), 0, &mates, t0);
        assert_eq!(d.fallen, 0, "not at the first sight of them");
        d.update(&s, &men(&[950.0; 5]), 0, &mates, t0 + PRESSED);
        assert_eq!(d.fallen, 1);
        // Chased, they turn and stand there: no running on.
        let mates = men(&[s[1]; 2]);
        for t in 1..STAND / 50 {
            d.update(&s, &men(&[900.0; 5]), 0, &mates, t0 + PRESSED + t * 50);
            assert_eq!(d.fallen, 1, "{t}");
        }
        d.update(&s, &men(&[900.0; 5]), 0, &mates, t0 + PRESSED + STAND);
        assert_eq!(d.fallen, 2);
    }

    #[test]
    fn with_nobody_left_the_next_make_their_stand_where_they_are() {
        let s = line();
        let mut d = Defence::default();
        d.update(&s, &men(&[930.0; 3]), 0, &men(&[500.0, 505.0]), 0);
        assert!((s[d.fallen] - 500.0).abs() < 50.0, "{}", s[d.fallen]);
        // Nobody at all: just ahead of them, not the flag room.
        let mut d = Defence::default();
        d.update(&s, &men(&[930.0; 3]), 0, &[], 0);
        assert!(s[d.fallen] > 800.0);
        // Most of them past: behind them there is nothing to hold.
        let mut d = Defence::default();
        d.update(
            &s,
            &men(&[700.0, 710.0, 940.0]),
            0,
            &men(&[940.0, 935.0]),
            0,
        );
        assert!(d.fallen > 0 && s[d.fallen] < 650.0 && s[d.fallen] > 500.0);
    }

    #[test]
    fn ground_is_taken_back() {
        let s = line();
        let start = Defence {
            fallen: 6,
            ..Defence::default()
        };
        let mates = men(&[s[6]; 4]);
        let mut d = start;
        d.update(&s, &[], 0, &mates, 0);
        d.update(&s, &[], 0, &mates, RETAKE);
        assert_eq!(d.fallen, 3, "all clear: quickly");
        // One weak enemy left in front of four: they push him out.
        let mut d = start;
        let foe = [(s[6] + 30.0, 0.5)];
        for t in 0..=8 {
            d.update(&s, &foe, 0, &mates, t * 50);
        }
        assert_eq!(d.fallen, 5);
        // Nobody there yet: not yet.
        let mut d = start;
        d.update(&s, &[], 0, &men(&[35.0]), 0);
        d.update(&s, &[], 0, &men(&[35.0]), 5000);
        assert_eq!(d.fallen, 6);
    }

    #[test]
    fn the_middle_helps_the_entrance() {
        let s = line();
        let mates = men(&[940.0, 500.0, 505.0]);
        let mut d = Defence::default();
        d.update(&s, &[], 0, &mates, 0);
        assert!(!d.support);
        d.update(&s, &[], 2, &mates, 50);
        assert!(d.support, "two on their way in");
    }

    #[test]
    fn half_at_the_entrance_half_in_the_middle() {
        let p = |id, d| (id, d, None);
        let team = [p(1, 100.0), p(2, 900.0), p(3, 500.0), p(4, 950.0)];
        let got = posts(&team, 0);
        assert_eq!(got.iter().filter(|x| x.1 == FRONT).count(), 2);
        assert!(got.contains(&(2, FRONT)) && got.contains(&(4, FRONT)));
        assert!(posts(&team, 2).iter().all(|x| x.1 == FRONT));
    }

    #[test]
    fn a_raid_goes_out_when_most_of_them_are_here() {
        assert_eq!(raid(7, 6, 8, 1), 2);
        assert_eq!(raid(7, 6, 8, 2), 3);
        assert_eq!(raid(7, 3, 8, 4), 0, "most are at home");
        assert_eq!(raid(3, 6, 8, 0), 0, "all needed here");
    }
}
