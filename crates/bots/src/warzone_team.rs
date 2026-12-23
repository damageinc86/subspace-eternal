//! Pure tactical planning for one frequency. Inputs must be a current,
//! authoritative snapshot. Caller schedules replanning and executes roles.
use crate::warzone::FlagObjective;
use std::collections::{BTreeMap, BTreeSet};

pub type Tile = (i64, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pilot {
    pub id: u16,
    pub tile: Tile,
    pub carrying: bool,
    pub energy_pct: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Deposit(Tile),
    EnterBase(Tile),
    AwaitBase,
    Defend(Tile),
    /// Every flag is ours: hold this post in the base's corridor...
    Line(Tile),
    /// ...or get back to it, the line further out being broken.
    FallBack(Tile),
    Collect(usize, Tile),
    Attack(usize, Tile),
    Assault(Tile, Tile),
    Anchor(Tile, Tile),
    AssaultMouth(Tile, Tile),
    Stage(Tile),
    Intercept(u16),
    Escort(u16),
    Attach(u16),
    Reinforce(u16, Tile, Tile),
    /// Attach to this pilot to get back to the room (by way of the mouth
    /// when refused): defenders and carriers.
    Rejoin(u16, Tile, Tile),
    /// Attached: recharge, shoot, and let go when it is time.
    Ride(u16),
    Detach(u16),
    Reserve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub pilot: u16,
    pub role: Role,
}

pub struct Snapshot<'a> {
    /// Living, eligible friendly bots only.
    pub bots: &'a [Pilot],
    /// Confirmed friendly room, not an unvalidated map candidate.
    pub home: Option<Tile>,
    pub secured_flags: usize,
    pub enemies_near_home: usize,
    pub humans_defending: usize,
    /// Friendly carrier IDs, including humans; nearest threats first.
    pub threatened_carriers: &'a [(u16, Tile)],
    /// Authoritative available flag objectives.
    pub objectives: &'a [FlagObjective],
    /// Visible enemy carriers and their last current positions.
    pub enemy_carriers: &'a [(u16, Tile)],
}

fn distance(a: Tile, b: Tile) -> i64 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}

fn assign(
    bots: &[Pilot],
    out: &mut Vec<Assignment>,
    used: &mut BTreeSet<u16>,
    target: Tile,
    role: Role,
    previous: &BTreeMap<u16, Role>,
) -> bool {
    let next = bots
        .iter()
        .filter(|p| !used.contains(&p.id))
        .min_by_key(|p| {
            (
                distance(p.tile, target) + i64::from(100u8.saturating_sub(p.energy_pct)) / 2
                    - match role {
                        _ if previous.get(&p.id) != Some(&role) => 0,
                        // Two bases can share a stretch of map: a defender on
                        // his way home passes attackers going out.
                        Role::Defend(_) => 150,
                        _ => 40,
                    },
                p.id,
            )
        });
    if let Some(p) = next {
        used.insert(p.id);
        out.push(Assignment { pilot: p.id, role });
        true
    } else {
        false
    }
}

/// Carriers cannot be reassigned until they deposit. Defenders are reserved
/// before discretionary tasks, with a reserve that grows under pressure.
/// Distances are cheap heuristics; the movement layer must validate routes.
pub fn plan(s: &Snapshot<'_>, previous: &BTreeMap<u16, Role>) -> Vec<Assignment> {
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    for p in s.bots.iter().filter(|p| p.carrying) {
        used.insert(p.id);
        out.push(Assignment {
            pilot: p.id,
            role: s.home.map_or(Role::AwaitBase, Role::Deposit),
        });
    }
    if let Some(home) = s.home {
        if s.secured_flags > 0 || !used.is_empty() {
            // A full team keeps two back even when all is quiet.
            let quiet = if s.bots.len() >= 8 { 2 } else { 1 };
            let need = (quiet + s.enemies_near_home)
                .saturating_sub(s.humans_defending)
                // Somebody always keeps the enemy busy.
                .min(s.bots.len() - s.bots.len() / 4);
            for _ in 0..need {
                if !assign(
                    s.bots,
                    &mut out,
                    &mut used,
                    home,
                    Role::Defend(home),
                    previous,
                ) {
                    break;
                }
            }
        }
    }
    for &(id, tile) in s.threatened_carriers {
        assign(
            s.bots,
            &mut out,
            &mut used,
            tile,
            Role::Escort(id),
            previous,
        );
    }
    let mut intercepted = BTreeSet::new();
    for &(id, tile) in s.enemy_carriers {
        if intercepted.insert(id) {
            assign(
                s.bots,
                &mut out,
                &mut used,
                tile,
                Role::Intercept(id),
                previous,
            );
        }
    }
    let mut collected = BTreeSet::new();
    // One collector per neutral flag before committing surplus to attacks.
    for &objective in s.objectives {
        if let FlagObjective::Collect { flag, tile } = objective {
            if collected.insert(flag) {
                assign(
                    s.bots,
                    &mut out,
                    &mut used,
                    tile,
                    Role::Collect(flag, tile),
                    previous,
                );
            }
        }
    }
    // Multiple attackers may converge on a single enemy flag objective.
    // V1 chooses the nearest enemy objective to home; actual attack staging
    // and pressure/failure feedback belong to the execution layer.
    let enemy = s
        .objectives
        .iter()
        .filter_map(|o| match *o {
            FlagObjective::Recover { flag, tile } => Some((flag, tile)),
            _ => None,
        })
        .min_by_key(|&(flag, tile)| (s.home.map_or(0, |h| distance(h, tile)), flag));
    for p in s.bots {
        if used.insert(p.id) {
            // Spare pilots are not sent home: the live planner finds them an
            // enemy base (flags may be in hand there, not on the map).
            let role = enemy.map_or(Role::Reserve, |(flag, tile)| Role::Attack(flag, tile));
            out.push(Assignment { pilot: p.id, role });
        }
    }
    out.sort_unstable_by_key(|a| a.pilot);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_reserves_defenders_and_never_reassigns_carrier() {
        let bots: Vec<_> = (0..6)
            .map(|id| Pilot {
                id,
                tile: (i64::from(id), 0),
                carrying: id == 0,
                energy_pct: 100,
            })
            .collect();
        let mut s = Snapshot {
            bots: &bots,
            home: Some((0, 0)),
            secured_flags: 2,
            enemies_near_home: 0,
            humans_defending: 0,
            threatened_carriers: &[],
            objectives: &[FlagObjective::Recover {
                flag: 3,
                tile: (100, 0),
            }],
            enemy_carriers: &[],
        };
        let low = plan(&s, &BTreeMap::new());
        s.enemies_near_home = 3;
        let high = plan(&s, &BTreeMap::new());
        let defenders = |a: &[Assignment]| {
            a.iter()
                .filter(|a| matches!(a.role, Role::Defend(_)))
                .count()
        };
        assert!(defenders(&high) > defenders(&low));
        assert_eq!(high[0].role, Role::Deposit((0, 0)));
        assert_eq!(high.len(), bots.len());
        assert_eq!(
            high.iter()
                .filter(|a| matches!(a.role, Role::Attack(..)))
                .count(),
            1
        );
    }

    #[test]
    fn existing_interceptor_survives_small_distance_changes() {
        let bots = [
            Pilot {
                id: 1,
                tile: (20, 0),
                carrying: false,
                energy_pct: 100,
            },
            Pilot {
                id: 2,
                tile: (10, 0),
                carrying: false,
                energy_pct: 100,
            },
        ];
        let mut s = Snapshot {
            bots: &bots,
            home: None,
            secured_flags: 0,
            enemies_near_home: 0,
            humans_defending: 0,
            threatened_carriers: &[],
            objectives: &[],
            enemy_carriers: &[(9, (0, 0))],
        };
        let previous = BTreeMap::from([(1, Role::Intercept(9))]);
        assert_eq!(plan(&s, &previous)[0].role, Role::Intercept(9));
        s.enemy_carriers = &[];
        assert_eq!(plan(&s, &previous)[0].role, Role::Reserve);
    }

    #[test]
    fn base_loss_releases_defenders_to_recapture_and_new_carrier_deposits() {
        let mut bots: Vec<_> = (0..8)
            .map(|id| Pilot {
                id,
                tile: (10 + i64::from(id), 10),
                carrying: false,
                energy_pct: 100,
            })
            .collect();
        let home = (10, 10);
        let mut previous = BTreeMap::new();
        let defended = plan(
            &Snapshot {
                bots: &bots,
                home: Some(home),
                secured_flags: 2,
                enemies_near_home: 3,
                humans_defending: 0,
                threatened_carriers: &[],
                objectives: &[],
                enemy_carriers: &[],
            },
            &previous,
        );
        assert_eq!(defended.len(), 8);
        // Enough for the threat; the rest are free to attack (owner,
        // 2026-12-22: attacking was "sorely lacking").
        let guards = |a: &[Assignment]| a.iter().filter(|a| a.role == Role::Defend(home)).count();
        assert_eq!(guards(&defended), 5);
        assert_eq!(
            defended.iter().filter(|a| a.role == Role::Reserve).count(),
            3
        );
        previous.extend(defended.iter().map(|a| (a.pilot, a.role)));
        let lost = plan(
            &Snapshot {
                bots: &bots,
                home: None,
                secured_flags: 0,
                enemies_near_home: 0,
                humans_defending: 0,
                threatened_carriers: &[],
                objectives: &[FlagObjective::Recover {
                    flag: 0,
                    tile: home,
                }],
                enemy_carriers: &[],
            },
            &previous,
        );
        assert_eq!(lost.len(), 8);
        assert!(lost.iter().all(|a| a.role == Role::Attack(0, home)));
        previous.extend(lost.iter().map(|a| (a.pilot, a.role)));
        bots[0].carrying = true;
        let recovered = plan(
            &Snapshot {
                bots: &bots,
                home: Some(home),
                secured_flags: 0,
                enemies_near_home: 2,
                humans_defending: 0,
                threatened_carriers: &[],
                objectives: &[],
                enemy_carriers: &[],
            },
            &previous,
        );
        assert_eq!(recovered.len(), 8);
        assert_eq!(recovered[0].role, Role::Deposit(home));
        assert_eq!(guards(&recovered), 4);
    }

    #[test]
    fn neutral_flags_are_not_double_assigned() {
        let bots = [
            Pilot {
                id: 1,
                tile: (0, 0),
                carrying: false,
                energy_pct: 100,
            },
            Pilot {
                id: 2,
                tile: (100, 0),
                carrying: false,
                energy_pct: 100,
            },
        ];
        let s = Snapshot {
            bots: &bots,
            home: None,
            secured_flags: 0,
            enemies_near_home: 0,
            humans_defending: 0,
            threatened_carriers: &[],
            objectives: &[FlagObjective::Collect {
                flag: 0,
                tile: (1, 0),
            }],
            enemy_carriers: &[],
        };
        assert_eq!(plan(&s, &BTreeMap::new())[0].role, Role::Collect(0, (1, 0)));
        assert_eq!(plan(&s, &BTreeMap::new())[1].role, Role::Reserve);
    }
}
