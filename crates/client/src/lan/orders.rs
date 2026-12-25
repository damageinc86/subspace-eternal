//! The host's bots: his game shows the beacon's line-up in Zone Admin as if
//! it were his own, and sends it back whenever he changed something.
//!
//! The beacon goes on while he edits, so it never takes his list as it is:
//! [`merge`] finds each bot he left in and keeps what it is doing.

use bots::behaviours::Behaviour;
use bots::lineup::{BringIn, Dispersal, Lineup, LineupBot, State, Teams};
use bots::set::{cut_name, BotSpec, Freq};
use bots::skill::Skill;
use net::msg::{Bot, Bots};
use sim::settings::ShipKind;

/// Most bots a beacon takes.
pub const MOST_BOTS: usize = 200;

/// `lineup` as a message. `there`: a player's number on the other side.
pub fn message(lineup: &Lineup, there: impl Fn(u16) -> Option<u16>) -> Bots {
    let d = &lineup.dispersal;
    Bots {
        teams: d.teams.word().to_owned(),
        keep: d.keep.unwrap_or(0),
        every: match d.bring_in {
            BringIn::AllAtOnce => 0,
            BringIn::Every(n) => n.min(255) as u8,
        },
        deploy: lineup.deploy_all,
        bots: (lineup.bots.iter().take(MOST_BOTS))
            .map(|b| Bot {
                name: b.spec.name.clone(),
                ship: b.spec.ship.index() as u8,
                freq: match b.spec.freq {
                    Freq::Auto => None,
                    Freq::Fixed(f) => Some(f),
                },
                skill: b.spec.skill.name().to_owned(),
                behaviour: b.spec.behaviour.name().to_owned(),
                held: b.held,
                plays: match b.state {
                    State::InPlay { id, freq, .. } => there(id).map(|id| (id, freq)),
                    State::Waiting => None,
                },
            })
            .collect(),
    }
}

/// The line-up in message `m`; `None` when it makes no sense.
pub fn lineup(m: &Bots, here: impl Fn(u16) -> Option<u16>) -> Option<Lineup> {
    let bots = m.bots.iter().map(|b| {
        let name: String = b.name.chars().filter(|c| !c.is_control()).collect();
        Some(LineupBot {
            spec: BotSpec {
                name: cut_name(&name),
                ship: *ShipKind::ALL.get(b.ship as usize)?,
                freq: match b.freq {
                    None => Freq::Auto,
                    Some(f) => Freq::Fixed(f.min(Freq::MAX)),
                },
                skill: Skill::parse(&b.skill)?,
                behaviour: Behaviour::parse(&b.behaviour)?,
            },
            state: match b.plays.and_then(|(id, freq)| Some((here(id)?, freq))) {
                Some((id, freq)) => State::InPlay { id, freq, since: 0 },
                None => State::Waiting,
            },
            held: b.held,
        })
    });
    let bots: Vec<LineupBot> = bots.collect::<Option<_>>()?;
    (bots.len() <= MOST_BOTS).then_some(())?;
    Some(Lineup {
        bots,
        dispersal: Dispersal {
            teams: Teams::parse(&m.teams)?,
            keep: Some(m.keep).filter(|k| (1..=32).contains(k)),
            bring_in: match m.every {
                0 => BringIn::AllAtOnce,
                n => BringIn::Every(n.min(10).into()),
            },
        },
        deploy_all: m.deploy,
    })
}

/// What the beacon does with the line-up its host `wants`, having `now`: his
/// bots and wishes, each bot doing what it really does. One in play that he
/// took out is in no list any more; the runner sends it away.
pub fn merge(now: &Lineup, mut wants: Lineup) -> Lineup {
    let mut playing: Vec<&LineupBot> = (now.bots.iter())
        .filter(|b| b.state != State::Waiting)
        .collect();
    let id = |s: State| match s {
        State::InPlay { id, .. } => Some(id),
        State::Waiting => None,
    };
    let mut take = |same: &dyn Fn(&LineupBot) -> bool| {
        let i = playing.iter().position(|b| same(b))?;
        Some(playing.swap_remove(i).state)
    };
    // By number first: he may have renamed it.
    for b in &mut wants.bots {
        let his = id(b.state);
        b.state = his
            .and_then(|h| take(&|p| id(p.state) == Some(h)))
            .unwrap_or(State::Waiting);
    }
    // Came in while he was editing.
    for b in wants.bots.iter_mut().filter(|b| b.state == State::Waiting) {
        if let Some(s) = take(&|p| p.spec.name == b.spec.name) {
            b.state = s;
        }
    }
    wants
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(name: &str, id: Option<u16>) -> LineupBot {
        LineupBot {
            spec: BotSpec {
                name: name.into(),
                ship: ShipKind::Shark,
                freq: Freq::Fixed(7),
                skill: Skill::Hard,
                behaviour: Behaviour::BaseShark,
            },
            state: match id {
                Some(id) => State::InPlay {
                    id,
                    freq: 7,
                    since: 0,
                },
                None => State::Waiting,
            },
            held: false,
        }
    }

    #[test]
    fn a_lineup_survives_the_trip() {
        let mut l = Lineup::default();
        for (i, b) in Behaviour::ALL.into_iter().enumerate() {
            let mut x = bot(&format!("Bot, =;{i}"), (i % 2 == 0).then_some(i as u16));
            x.spec.behaviour = b;
            x.spec.ship = ShipKind::ALL[i % 9];
            x.spec.skill = Skill::ALL[i % 3];
            x.held = i % 3 == 0;
            if i % 4 == 0 {
                x.spec.freq = Freq::Auto;
            }
            l.bots.push(x);
        }
        for teams in Teams::ALL {
            l.dispersal.teams = teams;
            let m = message(&l, |id| Some(id + 100));
            assert_eq!(lineup(&m, |id| Some(id - 100)), Some(l.clone()));
            l.deploy_all = !l.deploy_all;
            l.dispersal.keep = Some(12);
            l.dispersal.bring_in = BringIn::AllAtOnce;
        }
        let mut m = message(&l, Some);
        m.bots[0].ship = 9;
        assert_eq!(lineup(&m, Some), None);
    }

    #[test]
    fn bots_go_on_while_the_host_edits() {
        let now = Lineup {
            bots: vec![
                bot("Ann", Some(3)),
                bot("Bob", Some(4)),
                bot("Cy", Some(5)),
                bot("Di", None),
            ],
            ..Default::default()
        };
        // He renamed Ann, took Bob out, hadn't seen Cy come in, still
        // thinks that Di plays, and added Ed with a number of his own making.
        let wants = Lineup {
            bots: vec![
                bot("Anna", Some(3)),
                bot("Cy", None),
                bot("Di", Some(6)),
                bot("Ed", Some(3)),
            ],
            deploy_all: true,
            ..Default::default()
        };
        let got = merge(&now, wants);
        let states: Vec<(&str, bool)> = (got.bots.iter())
            .map(|b| (b.spec.name.as_str(), b.state != State::Waiting))
            .collect();
        assert_eq!(
            states,
            [("Anna", true), ("Cy", true), ("Di", false), ("Ed", false)]
        );
        assert_eq!(got.bots[0].state, now.bots[0].state);
        assert!(got.deploy_all && got.bot_of(4).is_none());
    }
}
