//! The queue of a match mode, and how it makes teams (owner, 2026-12-30:
//! "4v4 with lives, limited items and substitutes, as in Gigamon's
//! matchmaking code"; the rules read there, written anew here). It knows
//! nobody but by a key, so one queue can serve several arenas.

use sim::rng::VieRng;

/// One pilot, or a group that wants to stay together.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry<K> {
    who: Vec<K>,
    since: u32,
}

/// Pilots waiting for a match, the first one first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue<K> {
    waiting: Vec<Entry<K>>,
}

impl<K> Default for Queue<K> {
    fn default() -> Self {
        Queue {
            waiting: Vec::new(),
        }
    }
}

impl<K: Copy + PartialEq> Queue<K> {
    /// `who` waits from `now` on, unless one of them does already. Somebody
    /// whose match was called off keeps his place by his old `now`.
    pub fn add(&mut self, who: &[K], now: u32) -> bool {
        if who.is_empty() || who.iter().any(|k| self.has(k)) {
            return false;
        }
        let at = (self.waiting.iter()).position(|e| (now.wrapping_sub(e.since) as i32) < 0);
        let e = Entry {
            who: who.to_vec(),
            since: now,
        };
        self.waiting.insert(at.unwrap_or(self.waiting.len()), e);
        true
    }

    /// He, or his whole group, no longer waits.
    pub fn remove(&mut self, k: &K) -> bool {
        let had = self.waiting.len();
        self.waiting.retain(|e| !e.who.contains(k));
        self.waiting.len() != had
    }

    pub fn has(&self, k: &K) -> bool {
        self.waiting.iter().any(|e| e.who.contains(k))
    }

    /// His place in the line, from 1.
    pub fn place(&self, k: &K) -> Option<usize> {
        (self.waiting.iter())
            .position(|e| e.who.contains(k))
            .map(|i| i + 1)
    }

    /// Pilots waiting.
    pub fn len(&self) -> usize {
        self.waiting.iter().map(|e| e.who.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Since when the first one waits.
    pub fn first_since(&self) -> Option<u32> {
        self.waiting.first().map(|e| e.since)
    }

    /// Take the pilots of the next match out of the queue: two teams of at
    /// most `size`. Only full teams, unless `bots`: then whoever waits,
    /// and bots of this strength are to fill up. A group of `size` is a
    /// team; the others are split so that both teams are as strong as each
    /// other, all ways to do it compared (as Gigamon's for 4 v 4).
    pub fn make(
        &mut self,
        size: usize,
        bots: Option<i64>,
        strength: &dyn Fn(&K) -> i64,
        rng: &mut VieRng,
    ) -> Option<[Vec<K>; 2]> {
        let groups: Vec<usize> = (0..self.waiting.len())
            .filter(|&i| self.waiting[i].who.len() == size && size > 1)
            .collect();
        let single: Vec<usize> = (0..self.waiting.len())
            .filter(|&i| self.waiting[i].who.len() == 1)
            .collect();
        // With no, one or two groups; the match nobody waited longest for
        // is made.
        let full = (0..=2usize)
            .filter_map(|g| {
                let alone = size * (2 - g);
                (groups.len() >= g && single.len() >= alone)
                    .then(|| [&groups[..g], &single[..alone]].concat())
            })
            .min_by_key(|picked| picked.iter().max().copied());
        let mut picked = match (full, bots) {
            (Some(p), _) => p,
            (None, Some(_)) => {
                // In the order they came, as far as there is room.
                let (mut p, mut g, mut s) = (Vec::new(), 0, 0);
                for i in 0..self.waiting.len() {
                    if groups.contains(&i) && g < 2 && s <= size * (1 - g) {
                        g += 1;
                    } else if single.contains(&i) && s < size * (2 - g) {
                        s += 1;
                    } else {
                        continue;
                    }
                    p.push(i);
                }
                p
            }
            (None, None) => return None,
        };
        if picked.is_empty() {
            return None;
        }
        picked.sort_unstable();
        let mut teams = [Vec::new(), Vec::new()];
        let mut alone = Vec::new();
        for i in picked.into_iter().rev() {
            let e = self.waiting.remove(i);
            match teams.iter_mut().find(|t| t.is_empty()) {
                Some(t) if e.who.len() == size && size > 1 => *t = e.who,
                _ => alone.extend(e.who),
            }
        }
        // Groups on random sides.
        if rng.next().is_multiple_of(2) {
            teams.swap(0, 1);
        }
        self.split(&mut teams, alone, size, bots.unwrap_or(0), strength, rng);
        Some(teams)
    }

    fn split(
        &self,
        teams: &mut [Vec<K>; 2],
        alone: Vec<K>,
        size: usize,
        bot: i64,
        strength: &dyn Fn(&K) -> i64,
        rng: &mut VieRng,
    ) {
        let room = [size - teams[0].len(), size - teams[1].len()];
        let worth: Vec<i64> = alone.iter().map(strength).collect();
        let base = |t: &[K]| t.iter().map(strength).sum::<i64>();
        let base = [base(&teams[0]), base(&teams[1])];
        let mut best: Option<((i64, usize), u32)> = None;
        let mut equals = 0;
        for way in 0..1u32 << alone.len() {
            let ones = way.count_ones() as usize;
            let n = [alone.len() - ones, ones];
            if n[0] > room[0] || n[1] > room[1] {
                continue;
            }
            let mut sum = base;
            for (i, w) in worth.iter().enumerate() {
                sum[(way >> i & 1) as usize] += w;
            }
            for t in 0..2 {
                sum[t] += (room[t] - n[t]) as i64 * bot;
            }
            let how = ((sum[0] - sum[1]).abs(), n[0].abs_diff(n[1]));
            match best {
                Some((b, _)) if how > b => continue,
                Some((b, _)) if how == b => equals += 1,
                _ => equals = 1,
            }
            // One of the equally good ways, by chance.
            if equals == 1 || rng.next().is_multiple_of(equals) {
                best = Some((how, way));
            }
        }
        let way = best.map_or(0, |b| b.1);
        for (i, k) in alone.into_iter().enumerate() {
            teams[(way >> i & 1) as usize].push(k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(entries: &[&[u16]]) -> Queue<u16> {
        let mut q = Queue::default();
        for (i, e) in entries.iter().enumerate() {
            assert!(q.add(e, i as u32));
        }
        q
    }

    fn sorted(t: &[u16]) -> Vec<u16> {
        let mut t = t.to_vec();
        t.sort_unstable();
        t
    }

    #[test]
    fn places_and_leaving() {
        let mut q = queue(&[&[1], &[2], &[3, 4]]);
        assert!(!q.add(&[2], 9), "once is enough");
        assert_eq!(
            (q.place(&2), q.place(&4), q.place(&9)),
            (Some(2), Some(3), None)
        );
        assert!(q.remove(&3) && !q.has(&4), "a group goes together");
        // Back with his old time, he has his old place.
        q.remove(&1);
        q.add(&[7], 50);
        q.add(&[1], 0);
        assert_eq!(q.place(&1), Some(1));
        assert_eq!((q.len(), q.first_since()), (3, Some(0)));
    }

    #[test]
    fn full_teams_or_none_without_bots() {
        let mut rng = VieRng::new(1);
        let mut q = queue(&[&[1], &[2], &[3], &[4], &[5], &[6], &[7]]);
        assert_eq!(q.make(4, None, &|_| 1500, &mut rng), None);
        assert_eq!(q.len(), 7);
        q.add(&[8], 8);
        q.add(&[9], 9);
        let t = q.make(4, None, &|_| 1500, &mut rng).unwrap();
        assert_eq!((t[0].len(), t[1].len()), (4, 4));
        assert_eq!(sorted(&t.concat()), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(q.place(&9), Some(1));
    }

    #[test]
    fn a_group_is_a_team() {
        let mut rng = VieRng::new(2);
        let mut q = queue(&[&[1], &[10, 11, 12, 13], &[2], &[3], &[4]]);
        let t = q.make(4, None, &|_| 1500, &mut rng).unwrap();
        let all = [sorted(&t[0]), sorted(&t[1])];
        assert!(all.contains(&vec![1, 2, 3, 4]) && all.contains(&vec![10, 11, 12, 13]));
        // Two groups don't wait for the single pilot before them.
        let mut q = queue(&[&[1], &[10, 11, 12, 13], &[20, 21, 22, 23]]);
        assert!(q.make(4, None, &|_| 1500, &mut rng).is_some());
        assert!(q.has(&1));
        // A group and bots; nobody is torn from it.
        let mut q = queue(&[&[10, 11, 12, 13], &[1]]);
        let t = q.make(4, Some(1500), &|_| 1500, &mut rng).unwrap();
        let all = [sorted(&t[0]), sorted(&t[1])];
        assert!(all.contains(&vec![1]) && all.contains(&vec![10, 11, 12, 13]));
    }

    #[test]
    fn teams_are_as_even_as_can_be() {
        let mut rng = VieRng::new(3);
        let strength = |k: &u16| [2000, 1900, 1200, 1100, 1500, 1500, 1500, 1500][*k as usize];
        let mut q = queue(&[&[0], &[1], &[2], &[3], &[4], &[5], &[6], &[7]]);
        let t = q.make(4, None, &strength, &mut rng).unwrap();
        let sum = |t: &[u16]| t.iter().map(strength).sum::<i64>();
        assert_eq!(sum(&t[0]), sum(&t[1]));
    }

    #[test]
    fn two_friends_and_bots_meet_as_opponents() {
        let mut sides = [0; 2];
        for seed in 0..40 {
            let mut rng = VieRng::new(seed * 7919 + 1);
            let mut q = queue(&[&[1], &[2]]);
            let t = q.make(4, Some(1500), &|_| 1500, &mut rng).unwrap();
            assert_eq!((t[0].len(), t[1].len()), (1, 1));
            sides[usize::from(t[0] == [1])] += 1;
        }
        assert!(sides[0] > 5 && sides[1] > 5, "{sides:?}");
        let mut q = queue(&[]);
        assert_eq!(q.make(4, Some(1500), &|_| 1500, &mut VieRng::new(1)), None);
    }
}
