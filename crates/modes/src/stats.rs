//! Base Duel stats (owner, 2026-12-10): what every player did in each round
//! and match, as the legacy end-of-match readout showed it (columns ST K D
//! TK KS KS# KSE R KPM Time DG DT Att AtBy Rep Brst, and the highlights).

use crate::turf::Out;
use sim::world::World;

/// One player's (or a team's) numbers for a round or a match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub id: u16,
    pub name: String,
    pub team: u16,
    /// Safe touches (tags).
    pub st: u32,
    pub k: u32,
    pub d: u32,
    pub tk: u32,
    /// Best run of kills without dying.
    pub ks: u32,
    /// Times a run reached 5.
    pub ks_count: u32,
    /// Enemy runs of 5+ ended.
    pub kse: u32,
    pub dg: u64,
    pub dt: u64,
    pub att: u32,
    pub atby: u32,
    pub rep: u32,
    pub brst: u32,
    /// Ticks in play.
    pub ticks: u32,
    pub bounty: u16,
    pub left_fight: bool,
    pub left_arena: bool,
}

impl Line {
    /// R = (K - TK) / (D + 1), two decimals.
    pub fn rating(&self) -> String {
        hundredths(self.rating_x100())
    }

    /// The rating in hundredths, rounded (for comparing).
    fn rating_x100(&self) -> u64 {
        let top = self.k.saturating_sub(self.tk) as u64 * 100;
        let bottom = self.d as u64 + 1;
        (top * 2 + bottom) / (bottom * 2)
    }

    /// Kills per minute in play, two decimals.
    pub fn kpm(&self) -> String {
        if self.ticks == 0 {
            return hundredths(0);
        }
        // k / (ticks / 6000) minutes, in hundredths, rounded.
        let top = self.k as u64 * 6000 * 100;
        let t = self.ticks as u64;
        hundredths((top * 2 + t) / (t * 2))
    }

    /// "m:ss (p%)" of a period of `period` ticks.
    pub fn time(&self, period: u32) -> String {
        let secs = self.ticks / 100;
        let pct = (self.ticks as u64 * 100)
            .checked_div(period as u64)
            .unwrap_or(0);
        format!("{}:{:02} ({pct}%)", secs / 60, secs % 60)
    }
}

/// A round's or a match's numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub lines: Vec<Line>,
    /// Ticks the period ran.
    pub ticks: u32,
    pub winner: Option<u16>,
}

impl Table {
    /// The sums of team `team` (named "Team").
    pub fn team_total(&self, team: u16) -> Line {
        let mut t = Line {
            name: "Team".into(),
            team,
            ..Line::default()
        };
        for l in self.lines.iter().filter(|l| l.team == team) {
            t.st += l.st;
            t.k += l.k;
            t.d += l.d;
            t.tk += l.tk;
            t.ks = t.ks.max(l.ks);
            t.ks_count += l.ks_count;
            t.kse += l.kse;
            t.dg += l.dg;
            t.dt += l.dt;
            t.att += l.att;
            t.atby += l.atby;
            t.rep += l.rep;
            t.brst += l.brst;
            t.ticks += l.ticks;
            t.bounty = t.bounty.max(l.bounty);
        }
        t
    }

    /// How many players team `team` had (for its Time %).
    pub fn team_size(&self, team: u16) -> u32 {
        self.lines.iter().filter(|l| l.team == team).count() as u32
    }

    /// Players, the winning team first, then by kills, then by id.
    pub fn sorted(&self) -> Vec<&Line> {
        let mut v: Vec<&Line> = self.lines.iter().collect();
        let w = self.winner;
        v.sort_by_key(|l| (Some(l.team) != w, l.team, std::cmp::Reverse(l.k), l.id));
        v
    }

    /// The highlights lines (`Label : Names (value)`), in the legacy order;
    /// lines whose best value is 0 are left out.
    pub fn highlights(&self) -> Vec<String> {
        type Get = fn(&Line) -> u64;
        type Show = fn(u64) -> String;
        let list: [(&str, Get, Show); 16] = [
            ("Highest rated", |l| l.rating_x100(), hundredths),
            ("Most kills", |l| l.k as u64, plain),
            ("Most deaths", |l| l.d as u64, plain),
            ("Most team kills", |l| l.tk as u64, plain),
            ("Best kill streak", |l| l.ks as u64, plain),
            ("Most kill streaks", |l| l.ks_count as u64, plain),
            ("Most streaks ended", |l| l.kse as u64, plain),
            ("Most safe touches", |l| l.st as u64, plain),
            ("Most damage given", |l| l.dg, plain),
            ("Most damage taken", |l| l.dt, plain),
            ("Most attaches", |l| l.att as u64, plain),
            ("Most attached to", |l| l.atby as u64, plain),
            ("Most repels fired", |l| l.rep as u64, plain),
            ("Most bursts fired", |l| l.brst as u64, plain),
            ("Highest bounty", |l| l.bounty as u64, plain),
            ("Most field time", |l| l.ticks as u64, field_time),
        ];
        let mut out = Vec::new();
        for (label, get, show) in list {
            let best = self.lines.iter().map(get).max().unwrap_or(0);
            if best == 0 {
                continue;
            }
            let names: Vec<&str> = self
                .lines
                .iter()
                .filter(|l| get(l) == best)
                .map(|l| l.name.as_str())
                .collect();
            let mut who = names.iter().take(3).copied().collect::<Vec<_>>().join(", ");
            if names.len() > 3 {
                who.push_str(&format!(" +{} more", names.len() - 3));
            }
            out.push(format!("{label:<20}: {who} ({})", show(best)));
        }
        out
    }
}

fn hundredths(v: u64) -> String {
    format!("{}.{:02}", v / 100, v % 100)
}

fn plain(v: u64) -> String {
    v.to_string()
}

/// "24m 16s" from ticks.
fn field_time(ticks: u64) -> String {
    let s = ticks / 100;
    format!("{}m {}s", s / 60, s % 60)
}

/// Records rounds and matches as they are played.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    pub last_round: Option<Table>,
    pub this_match: Option<Table>,
    pub last_match: Option<Table>,
    /// The round being played.
    round: Option<Table>,
    /// Each player's run of kills without dying (by id).
    runs: std::collections::BTreeMap<u16, u32>,
}

impl Recorder {
    /// After a world tick and the mode's tick: the world's events, the
    /// mode's outs and the players.
    pub fn tick(&mut self, world: &World, outs: &[Out], name: &dyn Fn(u16) -> String) {
        if outs.contains(&Out::RoundStarted) {
            if self.this_match.is_none() {
                self.this_match = Some(Table::default());
                self.runs.clear();
            }
            self.round = Some(Table::default());
        }
        // Between rounds nothing counts.
        if self.round.is_some() {
            self.sweep(world, name);
            for e in &world.events {
                self.event(world, e);
            }
        }
        for o in outs {
            match *o {
                Out::Tag { player } => self.each(player, |l| l.st += 1),
                Out::RoundWon { team } => {
                    if let Some(mut t) = self.round.take() {
                        t.winner = Some(team);
                        self.last_round = Some(t);
                    }
                }
                Out::MatchWon { team } => {
                    if let Some(mut t) = self.this_match.take() {
                        t.winner = Some(team);
                        self.last_match = Some(t);
                    }
                    self.round = None;
                }
                _ => {}
            }
        }
    }

    /// The open round and match tables.
    fn tables(&mut self) -> impl Iterator<Item = &mut Table> {
        self.round.iter_mut().chain(self.this_match.iter_mut())
    }

    /// Change player `id`'s line in both tables.
    fn each(&mut self, id: u16, f: impl Fn(&mut Line)) {
        for t in self.tables() {
            if let Some(l) = t.lines.iter_mut().find(|l| l.id == id && !l.left_arena) {
                f(l);
            }
        }
    }

    /// Time, bounty, lines for new players, and who left.
    fn sweep(&mut self, world: &World, name: &dyn Fn(u16) -> String) {
        let mut gone = Vec::new();
        for t in self.tables() {
            t.ticks += 1;
            for p in &world.players {
                let playing = !p.left && !p.spectating && p.frequency <= 1;
                // A line closes when its player leaves; a slot reused by
                // someone new (another name) closes it too.
                if let Some(l) = t
                    .lines
                    .iter_mut()
                    .find(|l| l.id == p.id && !l.left_arena && (p.left || l.name != name(p.id)))
                {
                    l.left_arena = true;
                    gone.push(p.id);
                    continue;
                }
                match t.lines.iter_mut().find(|l| l.id == p.id && !l.left_arena) {
                    Some(l) if playing && !l.left_arena => {
                        l.ticks += 1;
                        l.bounty = l.bounty.max(p.ship.bounty);
                    }
                    Some(l) => l.left_fight = true,
                    None if playing => t.lines.push(Line {
                        id: p.id,
                        name: name(p.id),
                        team: p.frequency,
                        ticks: 1,
                        bounty: p.ship.bounty,
                        ..Line::default()
                    }),
                    None => {}
                }
            }
        }
        // A new player in that slot starts without the old one's run.
        for id in gone {
            self.runs.remove(&id);
        }
    }

    fn event(&mut self, world: &World, e: &sim::world::Event) {
        use sim::weapon::WeaponKind;
        use sim::world::Event;
        match *e {
            Event::Killed { player, killer } => {
                self.each(player, |l| l.d += 1);
                let run = self.runs.insert(player, 0).unwrap_or(0);
                if killer == player {
                    return;
                }
                let freq = |id: u16| world.players.get(id as usize).map(|p| p.frequency);
                let team_kill = freq(player) == freq(killer);
                let mine = self.runs.entry(killer).or_insert(0);
                *mine += 1;
                let now = *mine;
                self.each(killer, |l| {
                    l.k += 1;
                    if team_kill {
                        l.tk += 1;
                    }
                    l.ks = l.ks.max(now);
                    if now == 5 {
                        l.ks_count += 1;
                    }
                    if run >= 5 {
                        l.kse += 1;
                    }
                });
            }
            Event::Damaged {
                player, amount, by, ..
            } => {
                self.each(player, |l| l.dt += amount as u64);
                if by != player {
                    self.each(by, |l| l.dg += amount as u64);
                }
            }
            Event::Attached { player, carrier } => {
                self.each(player, |l| l.att += 1);
                self.each(carrier, |l| l.atby += 1);
            }
            Event::Fired {
                player,
                kind: WeaponKind::Repel,
            } => self.each(player, |l| l.rep += 1),
            Event::Fired {
                player,
                kind: WeaponKind::Burst { .. },
            } => self.each(player, |l| l.brst += 1),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::map::TileMap;
    use sim::settings::ShipKind;
    use sim::weapon::WeaponKind;
    use sim::world::Event;

    fn name(id: u16) -> String {
        ["Ann", "Bob", "Cid", "Dee", "Eve"][id as usize].to_owned()
    }

    /// Players 0 and 2 on freq 0, 1 and 3 on freq 1.
    fn world() -> World {
        let mut w = World::new(TileMap::empty());
        for f in [0, 1, 0, 1] {
            w.add_player(ShipKind::Warbird, f);
        }
        w.step(&[]);
        w
    }

    /// Feed one tick with these events and outs.
    fn feed(r: &mut Recorder, w: &mut World, events: Vec<Event>, outs: &[Out]) {
        w.events = events;
        r.tick(w, outs, &name);
    }

    fn started() -> (World, Recorder) {
        let (mut w, mut r) = (world(), Recorder::default());
        feed(&mut r, &mut w, vec![], &[Out::RoundStarted]);
        (w, r)
    }

    fn line(t: &Table, id: u16) -> &Line {
        t.lines.iter().find(|l| l.id == id).unwrap()
    }

    fn kill(player: u16, killer: u16) -> Event {
        Event::Killed { player, killer }
    }

    #[test]
    fn rating_and_kpm_match_the_legacy_screenshot() {
        let mm = Line {
            k: 84,
            tk: 1,
            d: 8,
            ticks: 145_600,
            ..Line::default()
        };
        assert_eq!(mm.rating(), "9.22");
        assert_eq!(mm.kpm(), "3.46");
        assert_eq!(mm.time(145_600), "24:16 (100%)");
        assert_eq!(mm.time(291_200), "24:16 (50%)");
        let lil = Line {
            k: 88,
            tk: 2,
            d: 13,
            ..Line::default()
        };
        assert_eq!(lil.rating(), "6.14");
        let m5 = Line {
            k: 316,
            tk: 4,
            d: 296,
            ..Line::default()
        };
        assert_eq!(m5.rating(), "1.05");
    }

    #[test]
    fn zero_time_is_safe() {
        let l = Line::default();
        assert_eq!(l.kpm(), "0.00");
        assert_eq!(l.time(0), "0:00 (0%)");
        assert_eq!(l.rating(), "0.00");
    }

    #[test]
    fn kills_deaths_streaks() {
        let (mut w, mut r) = started();
        for _ in 0..5 {
            feed(&mut r, &mut w, vec![kill(1, 0)], &[]);
        }
        feed(&mut r, &mut w, vec![kill(0, 1)], &[]);
        feed(&mut r, &mut w, vec![kill(2, 0)], &[]); // a team kill
        feed(&mut r, &mut w, vec![kill(3, 3)], &[]); // his own bomb
        let t = r.this_match.as_ref().unwrap();
        let (ann, bob, dee) = (line(t, 0), line(t, 1), line(t, 3));
        assert_eq!(
            (ann.k, ann.d, ann.tk, ann.ks, ann.ks_count),
            (6, 1, 1, 5, 1)
        );
        assert_eq!((bob.k, bob.d, bob.kse), (1, 5, 1));
        assert_eq!((dee.k, dee.d), (0, 1));
    }

    #[test]
    fn damage_attaches_repels_bursts_tags() {
        let (mut w, mut r) = started();
        feed(
            &mut r,
            &mut w,
            vec![
                Event::Damaged {
                    player: 1,
                    bomb: false,
                    amount: 300,
                    by: 0,
                    weapon: sim::weapon::Class::Bullet,
                },
                Event::Damaged {
                    player: 2,
                    bomb: true,
                    amount: 50,
                    by: 2,
                    weapon: sim::weapon::Class::Bomb,
                },
                Event::Attached {
                    player: 0,
                    carrier: 2,
                },
                Event::Fired {
                    player: 1,
                    kind: WeaponKind::Repel,
                },
                Event::Fired {
                    player: 3,
                    kind: WeaponKind::Burst { active: false },
                },
            ],
            &[Out::Tag { player: 0 }],
        );
        let t = r.this_match.as_ref().unwrap();
        assert_eq!((line(t, 0).dg, line(t, 1).dt), (300, 300));
        assert_eq!((line(t, 2).dg, line(t, 2).dt), (0, 50));
        assert_eq!((line(t, 0).att, line(t, 2).atby), (1, 1));
        assert_eq!((line(t, 1).rep, line(t, 3).brst), (1, 1));
        assert_eq!(line(t, 0).st, 1);
    }

    #[test]
    fn rounds_and_matches() {
        let (mut w, mut r) = started();
        assert!(r.this_match.is_some() && r.last_round.is_none());
        feed(&mut r, &mut w, vec![kill(0, 1)], &[]);
        feed(&mut r, &mut w, vec![], &[Out::RoundWon { team: 1 }]);
        let lr = r.last_round.clone().unwrap();
        assert_eq!(lr.winner, Some(1));
        assert_eq!(line(&lr, 1).k, 1);
        assert_eq!(lr.sorted()[0].team, 1, "winners first");
        // Between rounds nothing counts.
        feed(&mut r, &mut w, vec![kill(1, 0)], &[]);
        feed(&mut r, &mut w, vec![], &[Out::RoundStarted]);
        feed(&mut r, &mut w, vec![], &[Out::RoundWon { team: 0 }]);
        assert_eq!(line(r.last_round.as_ref().unwrap(), 1).k, 0, "a new round");
        assert_eq!(
            line(r.this_match.as_ref().unwrap(), 1).k,
            1,
            "the match keeps it"
        );
        feed(&mut r, &mut w, vec![], &[Out::MatchWon { team: 0 }]);
        assert!(r.this_match.is_none());
        assert_eq!(r.last_match.as_ref().unwrap().winner, Some(0));
        feed(&mut r, &mut w, vec![], &[Out::RoundStarted]);
        assert_eq!(line(r.this_match.as_ref().unwrap(), 1).k, 0, "a new match");
    }

    #[test]
    fn late_joiners_and_leavers() {
        let (mut w, mut r) = started();
        for _ in 0..49 {
            feed(&mut r, &mut w, vec![], &[]);
        }
        let late = w.add_player(ShipKind::Warbird, 0);
        w.step(&[]);
        for _ in 0..50 {
            feed(&mut r, &mut w, vec![], &[]);
        }
        w.spectate(1, true);
        w.remove_player(3);
        feed(&mut r, &mut w, vec![], &[]);
        let t = r.this_match.as_ref().unwrap();
        assert_eq!(t.ticks, 101);
        assert_eq!(line(t, late).time(t.ticks), "0:00 (50%)");
        assert!(line(t, 1).left_fight && !line(t, 1).left_arena);
        assert!(line(t, 3).left_arena);
        let total = t.team_total(0);
        assert_eq!((total.name.as_str(), total.ticks), ("Team", 101 + 101 + 51));
    }

    #[test]
    fn a_new_player_in_a_reused_slot_gets_his_own_line() {
        let (mut w, mut r) = started();
        for _ in 0..5 {
            feed(&mut r, &mut w, vec![kill(1, 3)], &[]);
        }
        w.remove_player(3);
        feed(&mut r, &mut w, vec![], &[]);
        let id = w.add_player(ShipKind::Warbird, 0);
        assert_eq!(id, 3, "the slot is reused");
        w.step(&[]);
        feed(&mut r, &mut w, vec![kill(1, 3)], &[]);
        let t = r.this_match.as_ref().unwrap();
        let lines: Vec<&Line> = t.lines.iter().filter(|l| l.id == 3).collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].left_arena && lines[0].k == 5 && lines[0].team == 1);
        assert!(!lines[1].left_arena && lines[1].k == 1 && lines[1].team == 0);
        assert_eq!(lines[1].ks, 1, "no streak carried over");
    }

    #[test]
    fn highlights_list() {
        let t = Table {
            lines: (0..5)
                .map(|id| Line {
                    id,
                    name: name(id),
                    k: if id == 4 { 0 } else { 3 },
                    d: 1,
                    ticks: 6000,
                    ..Line::default()
                })
                .collect(),
            ticks: 6000,
            winner: Some(0),
        };
        let h = t.highlights();
        assert_eq!(h[0], "Highest rated       : Ann, Bob, Cid +1 more (1.50)");
        assert_eq!(h[1], "Most kills          : Ann, Bob, Cid +1 more (3)");
        assert_eq!(h[2], "Most deaths         : Ann, Bob, Cid +2 more (1)");
        assert!(
            !h.iter().any(|l| l.starts_with("Most team kills")),
            "zero left out"
        );
        assert_eq!(
            h.last().unwrap(),
            "Most field time     : Ann, Bob, Cid +2 more (1m 0s)"
        );
    }
}
