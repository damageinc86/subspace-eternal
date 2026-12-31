//! Team versus stats: what every pilot did in a match, bots too. The
//! columns are those of Gigamon's team versus as far as they fit here;
//! how a kill alone, an assist and a forced repel are told is ours.

use sim::weapon::{Class, WeaponKind};
use sim::world::{Event, World};

/// Damage this old (ticks) still counts for who helped with a kill.
const HELPED: u32 = 500;
/// And for who made somebody use a repel.
const FORCED: u32 = 150;

/// One pilot's numbers in a match (or his team's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub id: u16,
    pub name: String,
    pub team: u16,
    pub kills: u32,
    pub deaths: u32,
    pub team_kills: u32,
    /// Kills nobody helped with, and enemies killed after his hits.
    pub alone: u32,
    pub assists: u32,
    /// Repels enemies had to use because of him.
    pub forced: u32,
    /// Items lost unused with his ships.
    pub repels_lost: u32,
    pub rockets_lost: u32,
    pub given: u64,
    pub taken: u64,
    pub shots: [u32; 2],
    pub hits: [u32; 2],
    /// Times he left his seat, and ticks in it.
    pub outs: u32,
    pub ticks: u32,
    /// He has the seat no longer.
    pub gone: bool,
}

impl Line {
    /// Of 100 bullets (0) or bombs (1), how many hit.
    pub fn accuracy(&self, which: usize) -> u32 {
        (self.hits[which] * 100)
            .checked_div(self.shots[which])
            .unwrap_or(0)
            .min(100)
    }

    /// "12:41".
    pub fn time(&self) -> String {
        crate::versus::clock(self.ticks)
    }
}

/// A match's numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub lines: Vec<Line>,
    pub ticks: u32,
    pub score: [u32; 2],
    /// `None`: still on, or a draw.
    pub winner: Option<u16>,
}

impl Table {
    pub fn team_total(&self, team: u16) -> Line {
        let mut t = Line {
            name: "Team".into(),
            team,
            ..Default::default()
        };
        for l in self.lines.iter().filter(|l| l.team == team) {
            t.kills += l.kills;
            t.deaths += l.deaths;
            t.team_kills += l.team_kills;
            t.alone += l.alone;
            t.assists += l.assists;
            t.forced += l.forced;
            t.repels_lost += l.repels_lost;
            t.rockets_lost += l.rockets_lost;
            t.given += l.given;
            t.taken += l.taken;
            for i in 0..2 {
                t.shots[i] += l.shots[i];
                t.hits[i] += l.hits[i];
            }
            t.outs += l.outs;
            t.ticks += l.ticks;
        }
        t
    }
}

/// The match being played and the last one.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    pub this_match: Option<Table>,
    pub last_match: Option<Table>,
    /// (hurt, by, tick) of late.
    hurt: Vec<(u16, u16, u32)>,
}

impl Recorder {
    pub fn begin(&mut self) {
        self.this_match = Some(Table::default());
        self.hurt.clear();
    }

    pub fn end(&mut self, winner: Option<u16>) {
        if let Some(mut t) = self.this_match.take() {
            t.winner = winner;
            self.last_match = Some(t);
        }
    }

    /// Player `id` has a seat on `team` from now on.
    pub fn sits(&mut self, id: u16, name: &str, team: u16) {
        let Some(t) = &mut self.this_match else {
            return;
        };
        // (A number may be somebody else's by now.)
        for l in t.lines.iter_mut().filter(|l| l.id == id) {
            l.gone = true;
        }
        // Back in his seat: his line goes on.
        let same = |l: &&mut Line| l.id == id && l.name == name && l.team == team;
        if let Some(l) = t.lines.iter_mut().find(same) {
            l.gone = false;
            return;
        }
        t.lines.push(Line {
            id,
            name: name.to_owned(),
            team,
            ..Default::default()
        });
    }

    /// He left it, `out` if by himself.
    pub fn stands(&mut self, id: u16, out: bool) {
        self.each(id, |l| {
            l.gone = true;
            l.outs += u32::from(out);
        });
    }

    fn each(&mut self, id: u16, f: impl FnOnce(&mut Line)) {
        let lines = self.this_match.iter_mut().flat_map(|t| &mut t.lines);
        if let Some(l) = { lines }.find(|l| l.id == id && !l.gone) {
            f(l);
        }
    }

    /// One tick of a match, with what happened in the world, before the
    /// seats learn of it.
    pub fn tick(&mut self, world: &World, score: [u32; 2]) {
        let Some(t) = &mut self.this_match else {
            return;
        };
        t.ticks += 1;
        t.score = score;
        for l in t.lines.iter_mut().filter(|l| !l.gone) {
            l.ticks += 1;
        }
        let now = world.tick;
        self.hurt.retain(|h| now.wrapping_sub(h.2) <= HELPED);
        for e in &world.events {
            self.event(world, e);
        }
    }

    fn event(&mut self, world: &World, e: &Event) {
        let now = world.tick;
        let team = |id: u16| world.players.get(id as usize).map(|p| p.frequency);
        match *e {
            Event::Killed { player, killer } => {
                let ship = &world.players[player as usize].ship;
                let (repels, rockets) = (ship.repels, ship.rockets);
                self.each(player, |l| {
                    l.deaths += 1;
                    l.repels_lost += u32::from(repels);
                    l.rockets_lost += u32::from(rockets);
                });
                let mut helped: Vec<u16> = (self.hurt.iter())
                    .filter(|h| h.0 == player && h.1 != killer && h.1 != player)
                    .filter(|h| team(h.1) != team(player))
                    .map(|h| h.1)
                    .collect();
                helped.sort_unstable();
                helped.dedup();
                self.hurt.retain(|h| h.0 != player);
                if killer == player {
                    return;
                }
                if team(killer) == team(player) {
                    self.each(killer, |l| l.team_kills += 1);
                    return;
                }
                self.each(killer, |l| {
                    l.kills += 1;
                    l.alone += u32::from(helped.is_empty());
                });
                for h in helped {
                    self.each(h, |l| l.assists += 1);
                }
            }
            Event::Damaged {
                player,
                amount,
                by,
                weapon,
                ..
            } => {
                self.each(player, |l| l.taken += u64::from(amount));
                if by == player || team(by) == team(player) {
                    return;
                }
                self.hurt.push((player, by, now));
                self.each(by, |l| {
                    l.given += u64::from(amount);
                    match weapon {
                        Class::Bullet => l.hits[0] += 1,
                        Class::Bomb | Class::Mine | Class::Thor => l.hits[1] += 1,
                        _ => {}
                    }
                });
            }
            Event::Fired { player, kind } => match kind {
                WeaponKind::Repel => {
                    let mut by: Vec<u16> = (self.hurt.iter())
                        .filter(|h| h.0 == player && now.wrapping_sub(h.2) <= FORCED)
                        .map(|h| h.1)
                        .collect();
                    by.sort_unstable();
                    by.dedup();
                    for b in by {
                        self.each(b, |l| l.forced += 1);
                    }
                }
                WeaponKind::Bullet(_) | WeaponKind::BouncingBullet(_) => {
                    self.each(player, |l| l.shots[0] += 1);
                }
                WeaponKind::Bomb(_) | WeaponKind::ProximityBomb(_) | WeaponKind::Thor(_) => {
                    self.each(player, |l| l.shots[1] += 1);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;
    use sim::settings::ShipKind;

    /// Ann and Cid against Bob and Dee.
    fn started() -> (World, Recorder) {
        let mut w = World::new(TileMap::empty());
        for f in [0, 1, 0, 1] {
            w.add_player(ShipKind::Warbird, f);
        }
        w.step(&[]);
        let mut r = Recorder::default();
        r.begin();
        for (i, n) in ["Ann", "Bob", "Cid", "Dee"].iter().enumerate() {
            r.sits(i as u16, n, i as u16 % 2);
        }
        (w, r)
    }

    fn feed(w: &mut World, r: &mut Recorder, events: Vec<Event>, later: u32) {
        w.tick += later;
        w.events = events;
        r.tick(w, [0, 0]);
    }

    fn hit(player: u16, by: u16) -> Event {
        Event::Damaged {
            player,
            bomb: false,
            amount: 100,
            by,
            weapon: Class::Bullet,
        }
    }

    fn line(r: &Recorder, id: u16) -> Line {
        let t = r.this_match.as_ref().or(r.last_match.as_ref()).unwrap();
        t.lines.iter().find(|l| l.id == id).unwrap().clone()
    }

    #[test]
    fn alone_helped_and_team_kills() {
        let (mut w, mut r) = started();
        let killed = |player, killer| Event::Killed { player, killer };
        w.players[1].ship.repels = 2;
        w.players[1].ship.rockets = 3;
        feed(&mut w, &mut r, vec![hit(1, 2), hit(1, 0), killed(1, 0)], 1);
        assert_eq!((line(&r, 0).kills, line(&r, 0).alone), (1, 0));
        assert_eq!((line(&r, 2).assists, line(&r, 2).kills), (1, 0));
        let bob = line(&r, 1);
        assert_eq!((bob.deaths, bob.repels_lost, bob.rockets_lost), (1, 2, 3));
        // Hits of long ago help nobody.
        feed(&mut w, &mut r, vec![hit(3, 2)], 1);
        feed(&mut w, &mut r, vec![killed(3, 0)], HELPED + 1);
        assert_eq!((line(&r, 0).alone, line(&r, 2).assists), (1, 1));
        feed(&mut w, &mut r, vec![killed(2, 0), killed(0, 0)], 1);
        let ann = line(&r, 0);
        assert_eq!((ann.team_kills, ann.kills, ann.deaths), (1, 2, 1));
    }

    #[test]
    fn repels_damage_and_accuracy() {
        let (mut w, mut r) = started();
        let shot = Event::Fired {
            player: 0,
            kind: WeaponKind::Bullet(sim::weapon::BulletWeapon {
                level: 0,
                multi: false,
                link: None,
            }),
        };
        let repel = Event::Fired {
            player: 1,
            kind: WeaponKind::Repel,
        };
        feed(&mut w, &mut r, vec![shot.clone(), shot], 1);
        feed(&mut w, &mut r, vec![hit(1, 0), hit(2, 0)], 1);
        feed(&mut w, &mut r, vec![repel.clone()], FORCED);
        feed(&mut w, &mut r, vec![repel], 1);
        let ann = line(&r, 0);
        assert_eq!((ann.forced, ann.given, ann.accuracy(0)), (1, 100, 50));
        assert_eq!(ann.accuracy(1), 0);
        assert_eq!(line(&r, 2).taken, 100, "a teammate's too");
    }

    #[test]
    fn who_comes_back_goes_on_in_his_line() {
        let (mut w, mut r) = started();
        r.stands(0, true);
        feed(&mut w, &mut r, vec![], 1);
        r.sits(0, "Bot", 0);
        feed(&mut w, &mut r, vec![], 1);
        r.stands(0, false);
        r.sits(0, "Ann", 0);
        feed(&mut w, &mut r, vec![], 1);
        r.end(Some(1));
        assert!(r.this_match.is_none());
        let t = r.last_match.unwrap();
        assert_eq!((t.lines.len(), t.winner, t.ticks), (5, Some(1), 3));
        assert_eq!((t.lines[0].ticks, t.lines[0].outs), (1, 1));
        assert_eq!(t.team_total(0).ticks, 1 + 1 + 3);
    }
}
