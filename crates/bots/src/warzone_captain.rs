//! The team's captain: how to attack (owner, 2026-12-23: "still not very
//! dynamic"). Four plays, after two old Warzone strategy guides he sent:
//! go in as they come, gather and go in together, send one ahead for the
//! others to attach to, or make a noise at the door while a cloaked ship
//! takes the flags. What works is tried more often; the same thing is
//! seldom done twice running. All pure: facts in, a decision out.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Play {
    /// In as they come: for an open door, or no time.
    Rush,
    /// Meet out of sight, then all at once.
    Wave,
    /// One sneaks in; when he is deep or seen, the others attach to him.
    Caller,
    /// The others keep them busy at the entrance; one cloaked ship goes for
    /// the flags.
    Thief,
}

pub const PLAYS: [Play; 4] = [Play::Rush, Play::Wave, Play::Caller, Play::Thief];

/// Nobody waits longer than this (ticks) for a play to get going.
pub const PATIENCE: u32 = 3000;
/// And this long at most for one attack, before trying something else.
pub const ATTACK: u32 = 7000;
/// Nobody left in their base for this long (ticks): it has failed.
pub const FAILED: u32 = 1200;
/// And this long (ticks) is allowed for getting in there at all.
pub const GETTING_IN: u32 = 4500;
/// So many together make a wave.
pub const WAVE: usize = 4;

/// An attack under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attack {
    pub play: Play,
    pub room: (i64, i64),
    pub since: u32,
    /// Everybody goes in since then.
    pub go: Option<u32>,
    /// The one sent ahead.
    pub lead: Option<u16>,
    /// The team's flags when it began.
    pub had: usize,
    /// Somebody of ours was last in their base then (`None`: not yet).
    pub inside: Option<u32>,
}

/// What the captain looks at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Board {
    pub tick: u32,
    /// Attackers alive, those of them inside, and those at the meeting
    /// place with energy to fight.
    pub team: usize,
    pub inside: usize,
    pub gathered: usize,
    /// Enemies seen, or likely, in their base.
    pub guards: usize,
    pub flags: usize,
    /// The one sent ahead: tiles still to go as a share of the corridor
    /// (over 1: not in yet), and whether they have seen him.
    pub lead: Option<(f32, bool)>,
    /// They win any moment.
    pub hurry: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Captain {
    pub attack: Option<Attack>,
    /// How well each play has gone lately, 0-1 (`None`: not tried).
    record: [Option<f32>; 4],
    last: Option<Play>,
    count: u32,
}

/// What came of an attack this time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    Go,
    Won,
    Failed(Play),
}

impl Captain {
    /// Which play next, of those `possible`. `seed`: any number.
    pub fn choose(&mut self, possible: &[Play], seed: u32) -> Play {
        self.count += 1;
        let weight = |p: Play| {
            let base = match p {
                Play::Rush => 0.5,
                Play::Wave | Play::Caller => 1.0,
                Play::Thief => 0.7,
            };
            let went = self.record[p as usize].unwrap_or(0.6);
            let again = if self.last == Some(p) { 0.3 } else { 1.0 };
            base * (0.25 + went) * again
        };
        let total: f32 = possible.iter().map(|&p| weight(p)).sum();
        let roll = (seed ^ self.count.wrapping_mul(0x9e37_79b9)).wrapping_mul(2_654_435_761);
        let mut left = (roll >> 16) as f32 / 65536.0 * total;
        let mut pick = possible.last().copied().unwrap_or(Play::Rush);
        for &p in possible {
            left -= weight(p);
            if left < 0.0 {
                pick = p;
                break;
            }
        }
        self.last = Some(pick);
        pick
    }

    pub fn begin(&mut self, play: Play, room: (i64, i64), lead: Option<u16>, b: &Board) {
        self.attack = Some(Attack {
            play,
            room,
            since: b.tick,
            go: (play == Play::Rush).then_some(b.tick),
            lead,
            had: b.flags,
            inside: None,
        });
    }

    fn finish(&mut self, how: f32) {
        if let Some(a) = self.attack.take() {
            let r = &mut self.record[a.play as usize];
            *r = Some(r.map_or(how, |old| old * 0.6 + how * 0.4));
        }
    }

    /// Called every plan while an attack is on.
    pub fn follow(&mut self, b: &Board) -> Option<News> {
        let a = self.attack.as_mut()?;
        let play = a.play;
        if b.inside > 0 {
            a.inside = Some(b.tick);
        }
        if b.flags > a.had {
            self.finish(1.0);
            return Some(News::Won);
        }
        let waited = b.tick.wrapping_sub(a.since);
        let Some(go) = a.go else {
            let ready = match play {
                Play::Rush => true,
                Play::Wave => {
                    b.gathered > 0 && (b.gathered >= WAVE.min(b.team) || waited >= PATIENCE)
                }
                // Deep enough, or found out: now or never.
                Play::Caller => b
                    .lead
                    .is_some_and(|(left, seen)| left <= 0.6 || (left < 1.0 && seen)),
                // The thief needs the time; found out, they all go.
                Play::Thief => b.lead.is_none_or(|(left, seen)| left < 1.0 && seen),
            };
            // Hardly anybody home (both guides: strike the moment their
            // defenders are dead or gone), no time, or no use waiting.
            let open =
                b.guards * 2 <= b.gathered + b.inside && b.team >= 2 && b.gathered + b.inside >= 2;
            let limit = if play == Play::Thief {
                ATTACK / 2
            } else {
                PATIENCE * 3 / 2
            };
            if ready || open || b.hurry || waited >= limit {
                a.go = Some(b.tick);
                return Some(News::Go);
            }
            return None;
        };
        let since_go = b.tick.wrapping_sub(go);
        let gone = match a.inside {
            Some(t) => b.tick.wrapping_sub(t) >= FAILED,
            None => since_go >= GETTING_IN,
        };
        if gone || since_go >= ATTACK {
            // (Still in there: not that bad.)
            self.finish(if gone { 0.0 } else { 0.35 });
            return Some(News::Failed(play));
        }
        None
    }
}

/// Attackers inside, `ours` against `theirs` (energy counted in): no use
/// going on one by one; back to the last corner until the others are here.
pub fn dig_in(ours: f32, theirs: f32, more_coming: usize) -> bool {
    more_coming > 0 && theirs > ours * 1.7
}

/// How many watch the way in when all is quiet, `carriers` being there
/// anyway: a light guard, so that the others can make something happen.
pub fn light_guard(watchers: usize, carriers: usize, quiet: u32) -> usize {
    if quiet < 1500 {
        watchers
    } else {
        watchers.min(if carriers >= 3 { 1 } else { 2 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: (i64, i64) = (1, 1);

    #[test]
    fn plays_vary_and_what_works_comes_back() {
        let mut c = Captain::default();
        let picks: Vec<Play> = (0..200).map(|i| c.choose(&PLAYS, i * 77)).collect();
        for p in PLAYS {
            assert!(picks.iter().filter(|&&q| q == p).count() > 10, "{p:?}");
        }
        let twice = picks.windows(2).filter(|w| w[0] == w[1]).count();
        assert!(twice < 40, "{twice}");
        let share = |c: &mut Captain| {
            let n = (0..400)
                .filter(|&i| c.choose(&PLAYS, i * 31) == Play::Caller)
                .count();
            n as f32 / 400.0
        };
        let before = share(&mut c);
        c.record = [Some(0.0), Some(0.0), Some(1.0), Some(0.0)];
        assert!(share(&mut c) > before + 0.1);
        assert_eq!(c.choose(&[Play::Rush], 5), Play::Rush);
    }

    #[test]
    fn a_wave_waits_for_company_but_not_for_ever() {
        let mut c = Captain::default();
        let mut b = Board {
            team: 5,
            gathered: 2,
            guards: 4,
            ..Board::default()
        };
        c.begin(Play::Wave, ROOM, None, &b);
        assert_eq!(c.follow(&b), None);
        b.gathered = 4;
        assert_eq!(c.follow(&b), Some(News::Go));
        c.begin(Play::Wave, ROOM, None, &b);
        b.gathered = 2;
        b.tick = PATIENCE;
        assert_eq!(c.follow(&b), Some(News::Go));
        // Nobody home: at once.
        c.begin(Play::Wave, ROOM, None, &b);
        b.guards = 0;
        assert_eq!(c.follow(&b), Some(News::Go));
    }

    #[test]
    fn a_thinly_guarded_base_is_struck_at_once() {
        for (guards, go) in [(2, false), (1, true)] {
            let mut c = Captain::default();
            let b = Board {
                team: 5,
                gathered: 2,
                guards,
                ..Board::default()
            };
            c.begin(Play::Wave, ROOM, None, &b);
            assert_eq!(c.follow(&b).is_some(), go, "{guards} guards");
        }
    }

    #[test]
    fn the_caller_calls_when_deep_or_seen() {
        for (lead, go) in [
            ((1.4, true), false),
            ((0.9, false), false),
            ((0.9, true), true),
            ((0.5, false), true),
        ] {
            let mut c = Captain::default();
            let b = Board {
                team: 4,
                guards: 3,
                lead: Some(lead),
                ..Board::default()
            };
            c.begin(Play::Caller, ROOM, Some(3), &b);
            assert_eq!(c.follow(&b).is_some(), go, "{lead:?}");
        }
    }

    #[test]
    fn an_attack_ends_with_flags_or_with_nobody_left() {
        let mut c = Captain::default();
        let mut b = Board {
            team: 4,
            guards: 3,
            flags: 2,
            ..Board::default()
        };
        c.begin(Play::Rush, ROOM, None, &b);
        b.tick = 3000;
        b.inside = 2;
        assert_eq!(c.follow(&b), None, "it takes time to get there");
        b.inside = 0;
        b.tick += FAILED;
        assert_eq!(c.follow(&b), Some(News::Failed(Play::Rush)));
        assert!(c.attack.is_none());
        c.begin(Play::Rush, ROOM, None, &b);
        b.flags = 4;
        assert_eq!(c.follow(&b), Some(News::Won));
        assert!(c.record[0].unwrap() > 0.3);
    }

    #[test]
    fn quiet_means_a_light_guard() {
        assert_eq!(light_guard(4, 0, 100), 4);
        assert_eq!(light_guard(4, 1, 2000), 2);
        assert_eq!(light_guard(4, 5, 2000), 1);
    }
}
