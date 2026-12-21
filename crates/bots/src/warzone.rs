//! Warzone objective and team-chat primitives. No simulation mutations.
//! Callers must authenticate team chat and supply the current frequency roster.

use sim::flaggame::FlagState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    HoldGrid(Grid),
    HoldPosition,
    DefendBase,
    PushBase,
    Regroup,
    GetFlag,
    KillCarrier,
    Focus(u16),
    ProtectCarrier,
    ClearCarrier,
    Help,
    Cover,
    Attach,
    Detach,
    ReportIn,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Enemy(Grid),
    BaseClear,
    HaveFlag,
    GoingIn,
    LowEnergy,
    Dead,
    EnRoute,
    Holding,
    OurBase(Grid),
    TheirBase(Grid),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub col: u8,
    pub row: u8,
}
impl Grid {
    /// Matches client radar A1–T20. Row and column are zero-based.
    pub fn parse(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        let col = b.first()?.to_ascii_uppercase();
        if !(b'A'..=b'T').contains(&col)
            || b.len() < 2
            || b.len() > 3
            || !b[1..].iter().all(|c| c.is_ascii_digit())
            || b[1] == b'0'
        {
            return None;
        }
        let row: u8 = s.get(1..)?.parse().ok()?;
        if !(1..=20).contains(&row) {
            return None;
        }
        Some(Self {
            col: col - b'A',
            row: row - 1,
        })
    }
    /// Center in tiles; caller must resolve a reachable destination.
    pub fn center(self) -> (i64, i64) {
        (
            (2 * i64::from(self.col) + 1) * 1024 / 40,
            (2 * i64::from(self.row) + 1) * 1024 / 40,
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Order {
        recipient: Option<u16>,
        order: Order,
    },
    Report(Report),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    UnknownPilot,
    AmbiguousPilot,
    InvalidGrid,
}
pub type Roster<'a> = &'a [(u16, &'a str)];

pub fn resolve(name: &str, roster: Roster<'_>) -> Result<u16, ParseError> {
    let name = name.trim().to_lowercase();
    let exact: Vec<_> = roster
        .iter()
        .filter(|p| p.1.to_lowercase() == name)
        .collect();
    match exact.as_slice() {
        [p] => return Ok(p.0),
        [] => (),
        _ => return Err(ParseError::AmbiguousPilot),
    }
    if name.chars().count() != 3 {
        return Err(ParseError::UnknownPilot);
    }
    let mut matches = roster
        .iter()
        .filter(|p| p.1.to_lowercase().starts_with(&name));
    let first = matches.next().ok_or(ParseError::UnknownPilot)?;
    if matches.next().is_some() {
        Err(ParseError::AmbiguousPilot)
    } else {
        Ok(first.0)
    }
}
fn grid(s: &str) -> Result<Grid, ParseError> {
    Grid::parse(s).ok_or(ParseError::InvalidGrid)
}

fn order(s: &str, enemies: Roster<'_>) -> Result<Option<Order>, ParseError> {
    use Order::*;
    let o = match s {
        "hold position" => HoldPosition,
        "defend base" => DefendBase,
        "push their base" => PushBase,
        "regroup on me" => Regroup,
        "get the flag" => GetFlag,
        "kill the carrier" => KillCarrier,
        "protect our carrier" => ProtectCarrier,
        "clear our carrier" => ClearCarrier,
        "help me" => Help,
        "cover me" => Cover,
        "attach" => Attach,
        "detach" => Detach,
        "report in" => ReportIn,
        _ => {
            if let Some(t) = s.strip_prefix("go to ").or_else(|| s.strip_prefix("hold ")) {
                HoldGrid(grid(t)?)
            } else if let Some(t) = s.strip_prefix("focus ") {
                Focus(resolve(t, enemies)?)
            } else {
                return Ok(None);
            }
        }
    };
    Ok(Some(o))
}
fn report(s: &str) -> Result<Option<Report>, ParseError> {
    use Report::*;
    let r = match s {
        "base clear" => BaseClear,
        "i have the flag" => HaveFlag,
        "going in" => GoingIn,
        "low energy" => LowEnergy,
        "im dead" => Dead,
        "on my way" => EnRoute,
        "holding here" => Holding,
        _ => {
            if let Some(t) = s.strip_prefix("enemy in ") {
                Enemy(grid(t)?)
            } else if let Some(t) = s.strip_prefix("our base is ") {
                OurBase(grid(t)?)
            } else if let Some(t) = s.strip_prefix("their base is ") {
                TheirBase(grid(t)?)
            } else {
                return Ok(None);
            }
        }
    };
    Ok(Some(r))
}
/// Pure parser: None means conversation. Never turn a failed addressed
/// command into a team-wide order.
pub fn parse(
    line: &str,
    friendly: Roster<'_>,
    enemies: Roster<'_>,
) -> Result<Option<Message>, ParseError> {
    let s = line
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let addressed = |name: &str, o: Order| -> Result<Option<Message>, ParseError> {
        Ok(Some(Message::Order {
            recipient: Some(resolve(name.trim_start_matches('@'), friendly)?),
            order: o,
        }))
    };
    if let Some((a, b)) = s.split_once(',') {
        if let Some(o) = order(b.trim(), enemies)? {
            return addressed(a.trim(), o);
        }
        if let Some(o) = order(a.trim(), enemies)? {
            return addressed(b.trim(), o);
        }
        return Ok(None);
    }
    if let Some(o) = order(&s, enemies)? {
        return Ok(Some(Message::Order {
            recipient: None,
            order: o,
        }));
    }
    if let Some(r) = report(&s)? {
        return Ok(Some(Message::Report(r)));
    }
    // Try each word boundary so full callsigns containing spaces work.
    for (i, _) in s.match_indices(' ').rev() {
        if let Some(o) = order(&s[i + 1..], enemies)? {
            return addressed(&s[..i], o);
        }
    }
    Ok(None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagObjective {
    Collect { flag: usize, tile: (i64, i64) },
    Recover { flag: usize, tile: (i64, i64) },
    Intercept { player: u16 },
}
/// Derive objectives from authoritative flags; carried flags are classified
/// using the caller's current live player-to-frequency lookup.
pub fn objectives(
    flags: &[FlagState],
    freq: u16,
    frequency: impl Fn(u16) -> Option<u16>,
) -> Vec<FlagObjective> {
    flags
        .iter()
        .enumerate()
        .filter_map(|(flag, state)| match *state {
            FlagState::OnMap { x, y, owner: None } => {
                Some(FlagObjective::Collect { flag, tile: (x, y) })
            }
            FlagState::OnMap {
                x,
                y,
                owner: Some(owner),
            } if owner != freq => Some(FlagObjective::Recover { flag, tile: (x, y) }),
            FlagState::Carried { player } if frequency(player).is_some_and(|f| f != freq) => {
                Some(FlagObjective::Intercept { player })
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_and_conversation() {
        let roster = [(7, "Rogue"), (8, "Warbird 1")];
        for s in [
            "rog, hold e5",
            "rog hold e5",
            "@rog hold e5",
            "hold e5, rog",
            "ROGUE hold E5",
        ] {
            assert_eq!(
                parse(s, &roster, &[]),
                Ok(Some(Message::Order {
                    recipient: Some(7),
                    order: Order::HoldGrid(Grid { col: 4, row: 4 })
                }))
            );
        }
        assert_eq!(parse("rog nice shot", &roster, &[]), Ok(None));
        assert_eq!(
            parse("warbird 1 attach", &roster, &[]),
            Ok(Some(Message::Order {
                recipient: Some(8),
                order: Order::Attach
            }))
        );
        assert_eq!(
            parse("rog attach", &[(7, "Rogue"), (9, "RogueOne")], &[]),
            Err(ParseError::AmbiguousPilot)
        );
        assert_eq!(resolve("rog", &[(7, "Rog"), (9, "RogueOne")]), Ok(7));
        assert_eq!(
            parse("xyz attach", &roster, &[]),
            Err(ParseError::UnknownPilot)
        );
        assert_eq!(
            parse("focus rog", &roster, &[(10, "RogEnemy")]),
            Ok(Some(Message::Order {
                recipient: None,
                order: Order::Focus(10)
            }))
        );
    }
    #[test]
    fn grids_and_reports() {
        assert!(Grid::parse("T20").is_some());
        for s in ["aa3", "a0", "u1", "a21", "a01", "a+1"] {
            assert!(Grid::parse(s).is_none());
        }
        assert_eq!(
            parse("enemy in e5", &[], &[]),
            Ok(Some(Message::Report(Report::Enemy(Grid {
                col: 4,
                row: 4
            }))))
        );
    }
    #[test]
    fn flag_ownership() {
        let flags = [
            FlagState::OnMap {
                x: 1,
                y: 2,
                owner: None,
            },
            FlagState::OnMap {
                x: 3,
                y: 4,
                owner: Some(1),
            },
            FlagState::OnMap {
                x: 5,
                y: 6,
                owner: Some(2),
            },
            FlagState::Carried { player: 8 },
        ];
        assert_eq!(
            objectives(&flags, 1, |_| Some(2)),
            vec![
                FlagObjective::Collect {
                    flag: 0,
                    tile: (1, 2)
                },
                FlagObjective::Recover {
                    flag: 2,
                    tile: (5, 6)
                },
                FlagObjective::Intercept { player: 8 }
            ]
        );
    }
}
