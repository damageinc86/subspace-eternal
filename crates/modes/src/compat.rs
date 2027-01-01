//! What each flag game needs from a settings file (owner, 2026-12-09):
//! a game mode is a recipe; the values stay in the `.conf` (`[Flag]`,
//! `[Periodic]`). Rules from ASSS `doc/flagstuff.txt` (subgame-era keys),
//! `py/fg_wz.py`, `py/fg_turf.py` and `scoring/periodic.c`.

use crate::ModeKind;

/// What a value must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Equals(i64),
    AtLeast(i64),
}

/// One value a mode needs from a settings file.
#[derive(Clone, Debug)]
pub struct Requirement {
    pub section: &'static str,
    pub key: &'static str,
    pub need: Need,
}

impl Requirement {
    pub fn allows(&self, v: i64) -> bool {
        match self.need {
            Need::Equals(n) => v == n,
            Need::AtLeast(n) => v >= n,
        }
    }

    /// The closest value the mode accepts.
    pub fn nearest(&self, v: i64) -> i64 {
        match self.need {
            Need::Equals(n) => n,
            Need::AtLeast(n) => v.max(n),
        }
    }

    /// Why `v` doesn't do, in plain words.
    pub fn reason(&self, v: i64) -> String {
        match self.need {
            Need::AtLeast(_) if self.key == "RewardDelay" => {
                format!("turf rewards are off (RewardDelay {v})")
            }
            Need::Equals(n) => format!("{} is {v}, needs {n}", self.key),
            Need::AtLeast(n) => format!("{} is {v}, needs {n} or more", self.key),
        }
    }
}

/// What a settings file needs to run `kind` (Free play: nothing).
pub fn requirements(kind: &ModeKind) -> Vec<Requirement> {
    let r = |section, key, need| Requirement { section, key, need };
    let flag_mode = |n| r("Flag", "FlagMode", Need::Equals(n));
    match kind {
        // Base Duel uses no flags; any settings file fits (owner).
        // Team versus has none either; start spots are looked at with the
        // map.
        ModeKind::None
        | ModeKind::BaseDuel(_)
        | ModeKind::KillerWasp(_)
        | ModeKind::TeamVersus(_) => Vec::new(),
        ModeKind::Carry | ModeKind::Warzone => vec![
            flag_mode(if *kind == ModeKind::Carry { 0 } else { 1 }),
            r("Flag", "MaxFlags", Need::AtLeast(1)),
            // 0 means flags can't be picked up.
            r("Flag", "CarryFlags", Need::AtLeast(1)),
        ],
        ModeKind::TurfFlags => vec![
            flag_mode(2),
            // ASSS flagstuff.txt: "be sure to set CarryFlags=0" for turf.
            r("Flag", "CarryFlags", Need::Equals(0)),
            r("Periodic", "RewardDelay", Need::AtLeast(1)),
        ],
        // 0 means there are no crowns.
        ModeKind::King => vec![r("King", "ExpireTime", Need::AtLeast(1))],
        // Trench Wars rounds are won by holding the flag room; periodic
        // points are optional.
        ModeKind::Turf(_) => vec![flag_mode(2), r("Flag", "CarryFlags", Need::Equals(0))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TurfRules;

    #[test]
    fn requirements_per_kind() {
        let keys = |k: &ModeKind| {
            requirements(k)
                .iter()
                .map(|r| (r.key, r.need))
                .collect::<Vec<_>>()
        };
        assert!(requirements(&ModeKind::None).is_empty());
        assert_eq!(
            keys(&ModeKind::Carry),
            [
                ("FlagMode", Need::Equals(0)),
                ("MaxFlags", Need::AtLeast(1)),
                ("CarryFlags", Need::AtLeast(1))
            ]
        );
        assert_eq!(
            keys(&ModeKind::Warzone),
            [
                ("FlagMode", Need::Equals(1)),
                ("MaxFlags", Need::AtLeast(1)),
                ("CarryFlags", Need::AtLeast(1))
            ]
        );
        assert_eq!(
            keys(&ModeKind::TurfFlags),
            [
                ("FlagMode", Need::Equals(2)),
                ("CarryFlags", Need::Equals(0)),
                ("RewardDelay", Need::AtLeast(1))
            ]
        );
        assert_eq!(
            keys(&ModeKind::Turf(TurfRules::default())),
            [
                ("FlagMode", Need::Equals(2)),
                ("CarryFlags", Need::Equals(0))
            ]
        );
        assert_eq!(keys(&ModeKind::King), [("ExpireTime", Need::AtLeast(1))]);
        assert_eq!(requirements(&ModeKind::TurfFlags)[2].section, "Periodic");
        assert_eq!(requirements(&ModeKind::Carry)[0].section, "Flag");
    }

    #[test]
    fn reasons_and_nearest() {
        let r = &requirements(&ModeKind::Carry);
        assert_eq!(r[0].reason(2), "FlagMode is 2, needs 0");
        assert_eq!(r[1].reason(0), "MaxFlags is 0, needs 1 or more");
        assert_eq!(
            (r[0].nearest(2), r[1].nearest(0), r[1].nearest(9)),
            (0, 1, 9)
        );
        assert!(r[1].allows(16) && !r[1].allows(0));
        let t = &requirements(&ModeKind::TurfFlags);
        assert_eq!(t[2].reason(0), "turf rewards are off (RewardDelay 0)");
    }
}
