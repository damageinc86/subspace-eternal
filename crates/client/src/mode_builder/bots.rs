//! The Game mode builder's Bots section (owner, 2026-12-15): Base Duel
//! bot teams for the test arena. Each team's first bot is its anchor, the
//! rest rushers; one anchor a team; a lone bot (no teammate, the owner
//! included) is a rusher. For Killer Wasp (owner, 2026-12-30) only names and
//! teams: the match gives out the roles.

use ::bots::behaviours::Behaviour;
use ::bots::set::{BotSpec, Freq};
use ::bots::skill::Skill;
use sim::settings::ShipKind;

/// Most bots a team.
pub const MAX_PER_TEAM: u8 = 8;
/// A Killer Wasp team, the owner counted.
pub const WASP_TEAM: u8 = 5;
/// Rows of bots shown at once (the wheel scrolls the rest).
pub const SHOWN_ROWS: usize = 6;
/// Names given to new bots, in order (a name in use is skipped).
pub const NAMES: [&str; 16] = [
    "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India", "Juliet",
    "Kilo", "Lima", "Mike", "November", "Oscar", "Papa",
];

/// One bot in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotRow {
    pub name: String,
    pub ship: ShipKind,
    pub team: u16,
    pub anchor: bool,
}

/// Default ships (owner, 2026-12-16): Terrier anchors, Spider rushers.
pub const ANCHOR_SHIP: ShipKind = ShipKind::Terrier;
pub const RUSHER_SHIP: ShipKind = ShipKind::Spider;

/// The section's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotTeams {
    /// Bots a team (the owner not counted).
    pub sizes: [u8; 2],
    pub skill: Skill,
    pub rows: Vec<BotRow>,
    pub scroll: usize,
    /// The team the owner flies on (0 or 1), if either.
    pub owner: Option<u16>,
    /// Names for new bots, in order: the Bot set editor's "Base Duel bots"
    /// set (owner, 2026-12-16), then [`NAMES`].
    pub names: Vec<String>,
    /// Killer Wasp's teams: no ships and roles, five a side with the owner.
    pub wasp: bool,
}

impl Default for BotTeams {
    /// 5 v 5 (owner, 2026-12-16): the owner and four bots on team 0, five
    /// on team 1; each team a Terrier anchor and Spider rushers; Normal.
    fn default() -> Self {
        Self::with_names(Vec::new())
    }
}

impl BotTeams {
    /// The usual teams, new bots named from `names` first.
    pub fn with_names(names: Vec<String>) -> Self {
        let mut t = BotTeams {
            sizes: [0, 0],
            skill: Skill::Normal,
            rows: Vec::new(),
            scroll: 0,
            owner: Some(0),
            names,
            wasp: false,
        };
        t.set_size(0, 4);
        t.set_size(1, 5);
        t
    }

    /// The usual teams for the mode picked in the builder; the same mode's stay.
    pub fn for_mode(&mut self, wasp: bool) {
        if self.wasp == wasp {
            return;
        }
        let set = if wasp {
            ::bots::set::KILLER_WASP_SET
        } else {
            ::bots::set::BASE_DUEL_SET
        };
        let owner = self.owner;
        *self = Self::with_names(Self::names_of(set));
        if wasp {
            // Named after their team's colour.
            self.wasp = true;
            self.rows.clear();
            self.owner = owner;
            for t in 0..2 {
                self.set_size(t, WASP_TEAM);
            }
        } else {
            self.set_owner(owner.unwrap_or(9));
        }
    }

    /// Most bots team `team` may have.
    fn most(&self, team: u16) -> u8 {
        if self.wasp {
            WASP_TEAM - u8::from(self.owner == Some(team))
        } else {
            MAX_PER_TEAM
        }
    }

    /// The names in the library's "Base Duel bots" set (a copy saved by the
    /// Bot set editor wins over the built-in one).
    pub fn library_names() -> Vec<String> {
        Self::names_of(::bots::set::BASE_DUEL_SET)
    }

    fn names_of(set: &str) -> Vec<String> {
        let (sets, _) = crate::bot_files::library();
        sets.into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(set))
            .map(|s| s.bots.into_iter().map(|b| b.name).collect())
            .unwrap_or_default()
    }

    /// The team line that shows "You +": the owner's freq when it is 0 or
    /// 1.
    pub fn owner_line(owner_freq: u16) -> Option<u16> {
        (owner_freq <= 1).then_some(owner_freq)
    }

    /// The owner now flies on `freq`.
    pub fn set_owner(&mut self, freq: u16) {
        let owner = Self::owner_line(freq);
        if owner != self.owner {
            let from = std::mem::replace(&mut self.owner, owner);
            // Five a side: one of theirs makes room for him. (In the arena
            // the match does the same when he picks his place.)
            if let (true, Some(to)) = (self.wasp, owner) {
                if self.count(to) > self.most(to) as usize {
                    if let Some(i) = self.rows.iter().rposition(|r| r.team == to) {
                        match from {
                            Some(t) => self.rows[i].team = t,
                            None => drop(self.rows.remove(i)),
                        }
                    }
                }
            }
            self.fix_anchors();
        }
    }

    /// Team `team` gets `n` bots (0..=8): new ones at its end (Spider
    /// rushers, the next free name), the last ones go.
    pub fn set_size(&mut self, team: u16, n: u8) {
        let n = n.min(self.most(team));
        loop {
            let have = self.rows.iter().filter(|r| r.team == team).count();
            if have == n as usize {
                break;
            }
            if have < n as usize {
                let name = self.free_name(team);
                self.rows.push(BotRow {
                    name,
                    ship: RUSHER_SHIP,
                    team,
                    anchor: false,
                });
            } else if let Some(i) = self.rows.iter().rposition(|r| r.team == team) {
                self.rows.remove(i);
            }
        }
        self.fix_anchors();
    }

    /// Make bot `row` its team's anchor (the old one rushes). A lone bot
    /// stays a rusher.
    pub fn set_anchor(&mut self, row: usize) {
        let Some(team) = self.rows.get(row).map(|r| r.team) else {
            return;
        };
        if !self.needs_anchor(team) {
            return;
        }
        for (i, r) in self.rows.iter_mut().enumerate() {
            if r.team == team {
                r.anchor = i == row;
            }
        }
        self.fix_anchors();
    }

    /// Bot `row` flies the next ship.
    pub fn cycle_ship(&mut self, row: usize) {
        if let Some(r) = self.rows.get_mut(row) {
            let i = ShipKind::ALL.iter().position(|&k| k == r.ship).unwrap_or(0);
            r.ship = ShipKind::ALL[(i + 1) % ShipKind::ALL.len()];
        }
    }

    /// Bot `row` changes team (if the other has room); anchors follow the
    /// rules on both teams.
    pub fn cycle_team(&mut self, row: usize) {
        let Some(team) = self.rows.get(row).map(|r| r.team) else {
            return;
        };
        let other = 1 - team;
        if self.count(other) >= self.most(other) as usize {
            return;
        }
        self.rows[row].team = other;
        self.rows[row].anchor = false;
        self.fix_anchors();
    }

    /// The lineup: fixed freqs, behaviour by role, the chosen skill.
    pub fn specs(&self) -> Vec<BotSpec> {
        self.rows
            .iter()
            .map(|r| BotSpec {
                name: r.name.clone(),
                ship: r.ship,
                freq: Freq::Fixed(r.team),
                skill: self.skill,
                behaviour: if self.wasp {
                    Behaviour::KillerWasp
                } else if r.anchor {
                    Behaviour::BaseDuelAnchor
                } else {
                    Behaviour::BaseDuelRusher
                },
            })
            .collect()
    }

    fn count(&self, team: u16) -> usize {
        self.rows.iter().filter(|r| r.team == team).count()
    }

    /// A team needs an anchor when it has a bot and more than one player
    /// (the owner counts).
    fn needs_anchor(&self, team: u16) -> bool {
        let bots = self.count(team);
        let players = bots + usize::from(self.owner == Some(team));
        !self.wasp && bots > 0 && players > 1
    }

    /// One anchor on each team that needs one (the existing anchor, else
    /// the first bot, which flies a Terrier as it becomes one); none on a
    /// team that doesn't. Sizes follow the rows.
    fn fix_anchors(&mut self) {
        for team in 0..2u16 {
            let need = self.needs_anchor(team);
            let mut kept = false;
            let first_anchor = self.rows.iter().position(|r| r.team == team && r.anchor);
            let first = self.rows.iter().position(|r| r.team == team);
            let pick = if need { first_anchor.or(first) } else { None };
            for (i, r) in self.rows.iter_mut().enumerate() {
                if r.team != team {
                    continue;
                }
                let now = Some(i) == pick && !kept;
                if now && !r.anchor && first_anchor.is_none() && r.ship == RUSHER_SHIP {
                    r.ship = ANCHOR_SHIP;
                }
                r.anchor = now;
                kept |= now;
            }
            self.sizes[team as usize] = self.count(team) as u8;
        }
    }

    fn free_name(&self, team: u16) -> String {
        // Killer Wasp's second five are Blue's.
        let first = if self.wasp && team == 1 { 5 } else { 0 };
        self.names
            .iter()
            .skip(first)
            .chain(&self.names)
            .map(String::as_str)
            .chain(NAMES)
            .find(|n| !self.rows.iter().any(|r| r.name == *n))
            .map_or_else(|| format!("Bot {}", self.rows.len() + 1), |n| n.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bots_take_their_names_from_the_base_duel_set() {
        // Owner, 2026-12-16: names changed in the Bot set editor show here.
        let mut set = bots::set::builtin_sets()
            .into_iter()
            .find(|s| s.name == bots::set::BASE_DUEL_SET)
            .unwrap();
        set.bots[0].name = "Tank".into();
        let t = BotTeams::with_names(set.bots.iter().map(|b| b.name.clone()).collect());
        assert_eq!(t.rows[0].name, "Tank");
        assert_eq!(t.rows.len(), 9, "the usual 4 v 5");
        let names: std::collections::BTreeSet<_> = t.rows.iter().map(|r| &r.name).collect();
        assert_eq!(names.len(), 9, "all different");
    }

    #[test]
    fn killer_wasp_has_five_a_side_without_roles() {
        let mut t = BotTeams::default();
        t.for_mode(true);
        assert_eq!(t.sizes, [4, 5]);
        assert!(t.rows.iter().all(|r| !r.anchor));
        assert_eq!(team(&t, 1)[0].name, "Azure");
        assert!(t
            .specs()
            .iter()
            .all(|s| s.behaviour == Behaviour::KillerWasp));
        t.set_size(1, 8);
        assert_eq!(t.sizes, [4, 5], "no sixth");
        // The owner goes over to Blue: one of theirs makes room.
        t.set_owner(1);
        assert_eq!(t.sizes, [5, 4]);
        // Watching: nobody comes or goes by himself.
        t.set_owner(5);
        assert_eq!(t.sizes, [5, 4]);
        t.set_size(1, 5);
        t.set_owner(0);
        assert_eq!(t.sizes, [4, 5]);
        t.for_mode(false);
        assert_eq!((t.sizes, anchors(&t, 0)), ([4, 5], 1));
    }

    fn team(t: &BotTeams, f: u16) -> Vec<&BotRow> {
        t.rows.iter().filter(|r| r.team == f).collect()
    }

    fn anchors(t: &BotTeams, f: u16) -> usize {
        team(t, f).iter().filter(|r| r.anchor).count()
    }

    #[test]
    fn defaults_five_v_five() {
        let t = BotTeams::default();
        assert_eq!(t.sizes, [4, 5]);
        assert_eq!((team(&t, 0).len(), team(&t, 1).len()), (4, 5));
        assert_eq!(t.skill, Skill::Normal);
        assert_eq!(t.owner, Some(0));
        let first = team(&t, 1)[0];
        assert!(first.anchor && first.ship == ShipKind::Terrier);
        assert!(team(&t, 1)[1..]
            .iter()
            .all(|r| !r.anchor && r.ship == ShipKind::Spider));
        assert!(team(&t, 0)[0].anchor && team(&t, 0)[0].ship == ShipKind::Terrier);
        let names: Vec<&str> = t.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India"]
        );
    }

    #[test]
    fn one_anchor_per_team() {
        let mut t = BotTeams::default();
        t.set_size(1, 8);
        t.set_size(1, 8);
        assert_eq!((anchors(&t, 0), anchors(&t, 1)), (1, 1));
        t.set_size(1, 9);
        assert_eq!(team(&t, 1).len(), 8, "at most 8");
    }

    #[test]
    fn set_anchor_moves_it() {
        let mut t = BotTeams::default();
        let i = t
            .rows
            .iter()
            .position(|r| r.team == 1 && !r.anchor)
            .unwrap();
        t.set_anchor(i);
        assert!(t.rows[i].anchor);
        assert_eq!(anchors(&t, 1), 1, "the old anchor is a rusher now");
    }

    #[test]
    fn team_of_one_bot_is_rusher() {
        let mut t = BotTeams::default();
        t.set_size(1, 1);
        assert_eq!(anchors(&t, 1), 0, "a lone bot rushes");
        let i = t.rows.iter().position(|r| r.team == 1).unwrap();
        t.set_anchor(i);
        assert_eq!(anchors(&t, 1), 0, "and can't be made an anchor");
    }

    #[test]
    fn owner_on_team_anchor_still_a_bot() {
        let mut t = BotTeams::default();
        t.set_size(0, 1);
        assert_eq!(anchors(&t, 0), 1, "the owner counts as a teammate");
        assert_eq!(BotTeams::owner_line(0), Some(0));
        assert_eq!(BotTeams::owner_line(1), Some(1));
    }

    #[test]
    fn owner_on_other_freq_both_teams_bots() {
        let mut t = BotTeams::default();
        t.set_owner(5);
        assert_eq!(t.owner, None);
        assert_eq!(BotTeams::owner_line(5), None);
        t.set_size(0, 1);
        assert_eq!(anchors(&t, 0), 0, "now alone");
    }

    #[test]
    fn cycle_team_reapplies_anchors() {
        let mut t = BotTeams::default();
        let a = t.rows.iter().position(|r| r.team == 1 && r.anchor).unwrap();
        t.cycle_team(a);
        assert_eq!(t.rows[a].team, 0);
        assert_eq!(t.sizes, [5, 4]);
        assert_eq!((anchors(&t, 0), anchors(&t, 1)), (1, 1));
    }

    #[test]
    fn cycle_ship_goes_round() {
        let mut t = BotTeams::default();
        let s = t.rows[0].ship;
        for _ in 0..ShipKind::ALL.len() {
            t.cycle_ship(0);
        }
        assert_eq!(t.rows[0].ship, s);
    }

    #[test]
    fn specs_have_fixed_freqs_and_roles() {
        let t = BotTeams {
            skill: Skill::Hard,
            ..Default::default()
        };
        let specs = t.specs();
        assert_eq!(specs.len(), 9);
        for (s, r) in specs.iter().zip(&t.rows) {
            assert_eq!(s.freq, Freq::Fixed(r.team));
            assert_eq!(s.skill, Skill::Hard);
            assert_eq!(s.name, r.name);
            let want = if r.anchor {
                Behaviour::BaseDuelAnchor
            } else {
                Behaviour::BaseDuelRusher
            };
            assert_eq!(s.behaviour, want);
        }
    }
}
