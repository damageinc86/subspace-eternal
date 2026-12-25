//! Reading the server's clock from here (100 ticks a second).
//!
//! As Continuum's client does it (C nullspace `Connection`): ask now and
//! then; the server's time at arrival is its answer plus three fifths of the
//! round trip; the last answers are averaged. The clocks start at unrelated
//! numbers, so all sums wrap around.
//!
//! Answers are read once a frame, so one that arrived during a slow frame
//! (loading a map) looks late: only the quickest answers count.

const KEPT: usize = 16;

#[derive(Clone, Copy, Debug)]
struct Answer {
    round_trip: u32,
    /// Server clock minus ours.
    difference: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Clock {
    answers: Vec<Answer>,
    next: usize,
}

impl Clock {
    /// The server answered: we asked at `asked`, its clock said `server`,
    /// and it is `now` here. (Asked and now on our clock.)
    pub fn answer(&mut self, asked: u32, server: u32, now: u32) {
        let round_trip = now.wrapping_sub(asked);
        if round_trip > 1000 {
            return; // from the future, or hopelessly late
        }
        let a = Answer {
            round_trip,
            difference: server.wrapping_add(round_trip * 3 / 5).wrapping_sub(now),
        };
        if self.answers.len() < KEPT {
            self.answers.push(a);
        } else {
            self.answers[self.next] = a;
        }
        self.next = (self.next + 1) % KEPT;
    }

    /// The server's clock when ours says `now` (None before any answer).
    pub fn server_tick(&self, now: u32) -> Option<u32> {
        let quickest = self.answers.iter().map(|a| a.round_trip).min()?;
        let good: Vec<u32> = self
            .answers
            .iter()
            .filter(|a| a.round_trip <= quickest + 2)
            .map(|a| a.difference)
            .collect();
        let first = good[0];
        let sum: i64 = good
            .iter()
            .map(|d| i64::from(d.wrapping_sub(first) as i32))
            .sum();
        let average = (sum as f64 / good.len() as f64).round() as i32;
        Some(now.wrapping_add(first).wrapping_add(average as u32))
    }

    /// Round trips in milliseconds: latest, average, lowest, highest.
    pub fn ping_ms(&self) -> Option<[u32; 4]> {
        let latest = if self.answers.len() < KEPT {
            self.answers.last()?
        } else {
            &self.answers[(self.next + KEPT - 1) % KEPT]
        };
        let all = || self.answers.iter().map(|a| a.round_trip * 10);
        Some([
            latest.round_trip * 10,
            all().sum::<u32>() / self.answers.len() as u32,
            all().min()?,
            all().max()?,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Rng;

    #[test]
    fn right_within_two_ticks_whatever_the_clocks_say() {
        for (ours, theirs) in [(0u32, 0u32), (u32::MAX - 40, 123_456), (9_000_000, 5)] {
            let mut c = Clock::default();
            let mut r = Rng(11);
            assert_eq!(c.server_tick(ours), None);
            for i in 0..20u32 {
                let asked = ours.wrapping_add(i * 30);
                // 75 ms each way, up to 20 ms more now and then.
                let (there, back) = (7 + r.below(3), 7 + r.below(3));
                let server = theirs.wrapping_add(i * 30 + there);
                c.answer(asked, server, asked.wrapping_add(there + back));
            }
            let t = 5000;
            let got = c.server_tick(ours.wrapping_add(t)).unwrap();
            let off = got.wrapping_sub(theirs.wrapping_add(t)) as i32;
            assert!(off.abs() <= 2, "off by {off}");
        }
    }

    #[test]
    fn an_answer_read_late_does_not_count() {
        let mut c = Clock::default();
        // Same clocks; the first answer waited 40 ticks for a slow frame.
        c.answer(0, 0, 40);
        c.answer(50, 50, 51);
        c.answer(70, 70, 70);
        assert_eq!(c.server_tick(100), Some(100));
    }

    #[test]
    fn silly_answers_are_ignored() {
        let mut c = Clock::default();
        c.answer(100, 5, 50);
        c.answer(100, 5, 5000);
        assert_eq!(c.server_tick(1), None);
        assert_eq!(c.ping_ms(), None);
        c.answer(100, 5, 104);
        assert_eq!(c.ping_ms(), Some([40, 40, 40, 40]));
    }
}
