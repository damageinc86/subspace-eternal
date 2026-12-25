//! Keys that repeat while held.

/// A held key that repeats, as Windows repeats a held key: one step when
/// pressed, then after [`KeyRepeat::DELAY`] a step every
/// [`KeyRepeat::RATE`] seconds while it stays down (the roster's PgUp /
/// PgDn: owner, 2026-12-03).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyRepeat {
    /// Seconds held so far.
    held_for: f32,
    /// Steps taken since it was pressed (the first included).
    steps: u32,
}

impl KeyRepeat {
    /// Windows' default keyboard delay (the second of four settings).
    pub const DELAY: f32 = 0.5;
    /// Windows' default repeat rate, about 30 a second.
    pub const RATE: f32 = 1.0 / 30.0;

    /// Steps to take this frame of `dt` seconds.
    pub fn update(&mut self, pressed: bool, held: bool, dt: f32) -> u32 {
        if pressed {
            *self = Self {
                held_for: 0.0,
                steps: 1,
            };
            return 1;
        }
        if !held || self.steps == 0 {
            *self = Self::default();
            return 0;
        }
        self.held_for += dt;
        if self.held_for < Self::DELAY {
            return 0;
        }
        // Steps due so far: the first, then one per RATE after DELAY.
        let due = 1 + ((self.held_for - Self::DELAY) / Self::RATE) as u32 + 1;
        let n = due.saturating_sub(self.steps);
        self.steps = due;
        n
    }
}

#[cfg(test)]
mod repeat_tests {
    use super::KeyRepeat;

    #[test]
    fn a_tap_steps_once() {
        let mut r = KeyRepeat::default();
        assert_eq!(r.update(true, true, 0.016), 1);
        assert_eq!(r.update(false, false, 0.016), 0);
        assert_eq!(r.update(false, false, 0.016), 0);
    }

    #[test]
    fn holding_repeats_after_the_delay() {
        let mut r = KeyRepeat::default();
        let dt = 1.0 / 60.0;
        let mut steps = r.update(true, true, dt);
        // Nothing more until half a second has passed.
        for _ in 0..29 {
            steps += r.update(false, true, dt);
        }
        assert_eq!(steps, 1);
        // Then about 30 a second.
        for _ in 0..60 {
            steps += r.update(false, true, dt);
        }
        assert!((30..=33).contains(&steps), "{steps}");
        // Let go: it stops.
        assert_eq!(r.update(false, false, dt), 0);
        assert_eq!(r.update(false, true, dt), 0, "held without a new press");
    }
}
