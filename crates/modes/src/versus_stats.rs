//! Team versus stats: what every pilot did in a match, bots too. The
//! columns are those of Gigamon's team versus as far as they fit here;
//! how a kill alone, an assist and a forced repel are told is ours.

use crate::wire::{Reader, Writer};
use sim::weapon::{Class, WeaponKind};
use sim::world::{Event, World};

/// Damage this old (ticks) still counts for who helped with a kill.
const HELPED: u32 = 500;
/// And for who made somebody use a repel.
const FORCED: u32 = 150;

/// The numbers of a line in this order ([`Line::numbers`]); the zone's record
/// book keeps them under these names ("tv-...", times in ticks).
pub const NUMBERS: [&str; 23] = [
    "matches won",
    "matches lost",
    "matches drawn",
    "matches decided",
    "kills",
    "lives lost",
    "team kills",
    "kills alone",
    "assists",
    "repels forced",
    "repels lost",
    "rockets lost",
    "damage given",
    "damage taken",
    "knocked out",
    "alive at the end",
    "times left",
    "seats taken over",
    "seat time",
    "rated kills",
    "rated deaths",
    "rating won",
    "rating lost",
];
pub const COUNT: usize = NUMBERS.len();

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
    /// How the match ended for him: won, lost, drawn; and whether his was the
    /// last kill of a match won.
    pub result: [bool; 3],
    pub decided: bool,
    /// He lost his last life; or had some left at the end.
    pub out: bool,
    pub alive: bool,
    /// He took over a seat in a match that was on.
    pub subbed: bool,
    /// Kills between people: his, and of him; what they won and cost him
    /// ([`crate::rating`]).
    pub rated: [u32; 2],
    pub rating: [u32; 2],
}

impl Line {
    /// In the order of [`NUMBERS`].
    pub fn numbers(&self) -> [u64; COUNT] {
        [
            self.result[0].into(),
            self.result[1].into(),
            self.result[2].into(),
            self.decided.into(),
            self.kills.into(),
            self.deaths.into(),
            self.team_kills.into(),
            self.alone.into(),
            self.assists.into(),
            self.forced.into(),
            self.repels_lost.into(),
            self.rockets_lost.into(),
            self.given,
            self.taken,
            self.out.into(),
            self.alive.into(),
            self.outs.into(),
            self.subbed.into(),
            self.ticks.into(),
            self.rated[0].into(),
            self.rated[1].into(),
            self.rating[0].into(),
            self.rating[1].into(),
        ]
    }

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
            for i in 0..2 {
                t.rated[i] += l.rated[i];
                t.rating[i] += l.rating[i];
            }
            t.ticks += l.ticks;
        }
        t
    }

    /// For the wire, and back.
    pub fn told(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u32(self.ticks);
        w.u32(self.score[0]);
        w.u32(self.score[1]);
        w.u8(self.winner.map_or(2, |t| t as u8));
        w.u16(self.lines.len().min(MOST_LINES) as u16);
        for l in self.lines.iter().take(MOST_LINES) {
            w.u16(l.id);
            w.text(&l.name);
            w.u8(l.team as u8);
            let flags = [
                l.gone,
                l.result[0],
                l.result[1],
                l.result[2],
                l.decided,
                l.out,
                l.alive,
                l.subbed,
            ];
            w.bits(&flags);
            for n in [
                l.kills,
                l.deaths,
                l.team_kills,
                l.alone,
                l.assists,
                l.forced,
                l.repels_lost,
                l.rockets_lost,
                l.given.min(u32::MAX.into()) as u32,
                l.taken.min(u32::MAX.into()) as u32,
                l.shots[0],
                l.shots[1],
                l.hits[0],
                l.hits[1],
                l.outs,
                l.ticks,
                l.rated[0],
                l.rated[1],
                l.rating[0],
                l.rating[1],
            ] {
                w.u32(n);
            }
        }
        w.0
    }

    /// `here`: a player of the host's, on this computer.
    pub fn hear(b: &[u8], here: &dyn Fn(u16) -> Option<u16>) -> Option<Table> {
        let mut r = Reader { left: b, ids: here };
        let mut t = Table {
            ticks: r.u32()?,
            score: [r.u32()?, r.u32()?],
            winner: Some(r.u8()?).filter(|t| *t < 2).map(u16::from),
            ..Default::default()
        };
        for _ in 0..usize::from(r.u16()?).min(MOST_LINES) {
            let mut l = Line {
                id: r.id()?.unwrap_or(u16::MAX),
                name: r.text()?,
                team: r.team()?,
                ..Default::default()
            };
            let f = r.bits(8)?;
            l.gone = f[0];
            l.result = [f[1], f[2], f[3]];
            (l.decided, l.out, l.alive, l.subbed) = (f[4], f[5], f[6], f[7]);
            for n in [
                &mut l.kills,
                &mut l.deaths,
                &mut l.team_kills,
                &mut l.alone,
                &mut l.assists,
                &mut l.forced,
                &mut l.repels_lost,
                &mut l.rockets_lost,
            ] {
                *n = r.u32()?;
            }
            (l.given, l.taken) = (r.u32()?.into(), r.u32()?.into());
            l.shots = [r.u32()?, r.u32()?];
            l.hits = [r.u32()?, r.u32()?];
            (l.outs, l.ticks) = (r.u32()?, r.u32()?);
            l.rated = [r.u32()?, r.u32()?];
            l.rating = [r.u32()?, r.u32()?];
            t.lines.push(l);
        }
        r.left.is_empty().then_some(t)
    }
}

/// Lines told of one table.
const MOST_LINES: usize = 300;

/// The match being played and the last one.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    pub this_match: Option<Table>,
    pub last_match: Option<Table>,
    /// (hurt, by, tick) of late.
    hurt: Vec<(u16, u16, u32)>,
    /// Each line's numbers as the record book has them.
    told: Vec<[u64; COUNT]>,
    /// (Player, place in [`NUMBERS`], how much) gained since the last tick.
    pub fresh: Vec<(u16, usize, u64)>,
}

impl Recorder {
    pub fn begin(&mut self) {
        self.this_match = Some(Table::default());
        self.hurt.clear();
        self.told.clear();
    }

    /// What was gained since this was asked last, for the record book.
    pub fn settle(&mut self) {
        let Some(t) = &self.this_match else {
            return;
        };
        self.told.resize(t.lines.len(), [0; COUNT]);
        for (l, had) in t.lines.iter().zip(&mut self.told) {
            let now = l.numbers();
            for i in 0..COUNT {
                if now[i] > had[i] {
                    self.fresh.push((l.id, i, now[i] - had[i]));
                }
            }
            *had = now;
        }
    }

    /// Player `id` had his last life.
    pub fn knocked_out(&mut self, id: u16) {
        self.each(id, |l| l.out = true);
    }

    /// A person killed a person, for so many points of rating.
    pub fn rated(&mut self, by: u16, dead: u16, points: u32) {
        for (id, i) in [(by, 0), (dead, 1)] {
            self.each(id, |l| {
                l.rated[i] += 1;
                l.rating[i] += points;
            });
        }
    }

    pub fn took_over(&mut self, id: u16) {
        self.each(id, |l| l.subbed = true);
    }

    /// `last`: whose kill decided it; `alive`: who has lives left.
    pub fn end(&mut self, winner: Option<u16>, last: Option<u16>, alive: &[u16]) {
        for l in self.this_match.iter_mut().flat_map(|t| &mut t.lines) {
            if l.gone {
                continue;
            }
            l.result = match winner {
                Some(w) => [w == l.team, w != l.team, false],
                None => [false, false, true],
            };
            l.decided = winner == Some(l.team) && last == Some(l.id);
            l.alive = alive.contains(&l.id);
        }
        self.settle();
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
        r.end(Some(1), None, &[]);
        assert!(r.this_match.is_none());
        let t = r.last_match.unwrap();
        assert_eq!((t.lines.len(), t.winner, t.ticks), (5, Some(1), 3));
        assert_eq!((t.lines[0].ticks, t.lines[0].outs), (1, 1));
        assert_eq!(t.team_total(0).ticks, 1 + 1 + 3);
    }

    #[test]
    fn numbers_survive_the_wire() {
        let mut l = Line {
            name: "Ann".into(),
            team: 1,
            kills: 3,
            given: 70_000,
            taken: 9,
            shots: [5, 6],
            hits: [1, 2],
            outs: 2,
            rated: [2, 1],
            rating: [15, 7],
            ticks: 900,
            decided: true,
            alive: true,
            result: [true, false, false],
            ..Default::default()
        };
        let mut t = Table {
            ticks: 900,
            score: [1, 3],
            winner: Some(1),
            lines: vec![l.clone()],
        };
        l.gone = true;
        t.lines.push(l);
        let b = t.told();
        assert_eq!(Table::hear(&b, &Some), Some(t));
        for n in 0..b.len() {
            assert_eq!(Table::hear(&b[..n], &Some), None);
        }
    }

    #[test]
    fn the_record_book_hears_of_everything_once() {
        let mut r = Recorder::default();
        r.begin();
        r.sits(3, "Ann", 0);
        r.each(3, |l| l.kills = 2);
        r.settle();
        r.each(3, |l| l.kills = 3);
        r.end(Some(0), Some(3), &[3]);
        let sum = |n: &str| {
            let i = NUMBERS.iter().position(|x| *x == n).unwrap();
            let all = r.fresh.iter().filter(|f| (f.0, f.1) == (3, i));
            all.map(|f| f.2).sum::<u64>()
        };
        assert_eq!((sum("kills"), sum("matches won")), (3, 1));
        assert_eq!((sum("matches decided"), sum("alive at the end")), (1, 1));
        assert_eq!(sum("matches lost") + sum("knocked out"), 0);
    }
}
