//! What every pilot did in a round and in the match (owner, 2026-12-29: a
//! stats window as in Base Duel).

/// One pilot's (or a team's) numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub id: u16,
    pub name: String,
    pub team: u16,
    pub kills: u32,
    /// Of these, the enemy's queen.
    pub queens: u32,
    pub deaths: u32,
    /// Pods flown into his own team's bays, and thrown into them.
    pub delivered: u32,
    pub thrown: u32,
    /// Pods of his that landed in the enemy's bays.
    pub gifts: u32,
    pub upgrades: u32,
    /// Ticks he pushed the freighter, and times he blocked it.
    pub pushed: u32,
    pub blocks: u32,
    pub claims: u32,
    /// Ticks in play.
    pub ticks: u32,
    pub left: bool,
}

impl Line {
    fn numbers(&mut self) -> [&mut u32; 11] {
        [
            &mut self.kills,
            &mut self.queens,
            &mut self.deaths,
            &mut self.delivered,
            &mut self.thrown,
            &mut self.gifts,
            &mut self.upgrades,
            &mut self.pushed,
            &mut self.blocks,
            &mut self.claims,
            &mut self.ticks,
        ]
    }

    /// For the wire: its numbers in a row, and back.
    pub fn counts(&self) -> [u32; 11] {
        self.clone().numbers().map(|n| *n)
    }

    pub fn set_counts(&mut self, from: [u32; 11]) {
        for (n, v) in self.numbers().into_iter().zip(from) {
            *n = v;
        }
    }

    fn add(&mut self, o: &Line) {
        for (n, v) in self.numbers().into_iter().zip(o.counts()) {
            *n = n.saturating_add(v);
        }
    }

    pub fn pods(&self) -> u32 {
        self.delivered + self.thrown
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub lines: Vec<Line>,
    pub ticks: u32,
    pub winner: Option<u16>,
}

type Best = (&'static str, fn(&Line) -> u32, fn(u32) -> String);

impl Table {
    /// Player `id`'s line on team `team`; a new one when he has none.
    pub fn line(&mut self, id: u16, team: u16, name: &dyn Fn(u16) -> String) -> &mut Line {
        let at = (self.lines.iter()).position(|l| l.id == id && l.team == team && !l.left);
        let at = at.unwrap_or_else(|| {
            self.lines.push(Line {
                id,
                team,
                name: name(id),
                ..Line::default()
            });
            self.lines.len() - 1
        });
        &mut self.lines[at]
    }

    pub fn total(&self, team: u16) -> Line {
        let mut t = Line {
            name: "Team".into(),
            team,
            ..Line::default()
        };
        for l in self.lines.iter().filter(|l| l.team == team) {
            t.add(l);
        }
        t
    }

    /// A round's numbers added to the match's.
    fn join(&mut self, round: &Table) {
        self.ticks += round.ticks;
        for l in &round.lines {
            let same = |m: &&mut Line| (m.id, m.team, &m.name) == (l.id, l.team, &l.name);
            match self.lines.iter_mut().find(same) {
                Some(m) => {
                    m.add(l);
                    m.left = l.left;
                }
                None => self.lines.push(l.clone()),
            }
        }
    }

    /// The winning team first, then who did most.
    pub fn sorted(&self) -> Vec<&Line> {
        let worth = |l: &Line| l.kills + 2 * l.queens + l.pods() + l.claims + l.pushed / 500;
        let mut v: Vec<&Line> = self.lines.iter().collect();
        v.sort_by_key(|l| {
            let lost = Some(l.team) != self.winner;
            (lost, l.team, std::cmp::Reverse(worth(l)), l.id)
        });
        v
    }

    /// Who was best at what; nothing where nobody did it.
    pub fn highlights(&self) -> Vec<String> {
        let plain = |v: u32| v.to_string();
        let list: [Best; 8] = [
            ("Most kills", |l| l.kills, plain),
            ("Most queen kills", |l| l.queens, plain),
            ("Most pods home", Line::pods, plain),
            ("Longest pushing", |l| l.pushed, seconds),
            ("Most blocks", |l| l.blocks, plain),
            ("Most claims", |l| l.claims, plain),
            ("Most deaths", |l| l.deaths, plain),
            (
                "Most generous",
                |l| l.gifts,
                |v| format!("{v} into the enemy's hive"),
            ),
        ];
        let mut out = Vec::new();
        for (label, get, show) in list {
            let best = self.lines.iter().map(get).max().unwrap_or(0);
            if best == 0 {
                continue;
            }
            let names: Vec<&str> = (self.lines.iter())
                .filter(|l| get(l) == best)
                .map(|l| l.name.as_str())
                .collect();
            let mut who = names[..names.len().min(3)].join(", ");
            if names.len() > 3 {
                who += &format!(" +{} more", names.len() - 3);
            }
            out.push(format!("{label:<20}: {who} ({})", show(best)));
        }
        out
    }
}

/// "1:05" from ticks.
pub fn seconds(ticks: u32) -> String {
    format!("{}:{:02}", ticks / 6000, ticks / 100 % 60)
}

/// The numbers of the running match and the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recorder {
    pub last_match: Option<Table>,
    /// All rounds so far, the running one too.
    pub this_match: Option<Table>,
    pub last_round: Option<Table>,
    /// The rounds before this one, and this one.
    before: Table,
    pub(super) round: Table,
}

impl Recorder {
    pub fn match_begins(&mut self) {
        (self.before, self.round) = Default::default();
        self.this_match = Some(Table::default());
    }

    pub fn round_begins(&mut self) {
        self.round = Table::default();
    }

    /// Player `id` left team or arena; `now`: the team he is on now.
    pub(super) fn gone(&mut self, id: u16, now: Option<u16>) {
        for l in (self.round.lines.iter_mut()).chain(&mut self.before.lines) {
            if l.id == id && Some(l.team) != now {
                l.left = true;
            }
        }
    }

    /// Bring the match's table up to date.
    pub fn sum(&mut self) {
        if let Some(t) = &mut self.this_match {
            *t = self.before.clone();
            t.join(&self.round);
        }
    }

    pub fn round_ends(&mut self, winner: Option<u16>) {
        self.round.winner = winner;
        self.last_round = Some(self.round.clone());
        self.before.join(&self.round);
        self.round = Table::default();
        self.sum();
    }

    /// `winner` `None`: given up.
    pub fn match_ends(&mut self, winner: Option<u16>) {
        if let Some(mut t) = self.this_match.take() {
            if winner.is_some() {
                t.winner = winner;
                self.last_match = Some(t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(id: u16) -> String {
        format!("P{id}")
    }

    #[test]
    fn rounds_add_up_to_a_match() {
        let mut r = Recorder::default();
        r.match_begins();
        for round in 0..2 {
            r.round_begins();
            r.round.line(3, 1, &name).kills += 2;
            r.round.line(3, 1, &name).queens += 1;
            r.round.line(4, 0, &name).delivered += 5 + round;
            r.round.ticks = 1000;
            r.sum();
            r.round_ends(Some(1));
        }
        let t = r.this_match.clone().unwrap();
        assert_eq!((t.ticks, t.lines.len()), (2000, 2));
        assert_eq!((t.total(1).kills, t.total(1).queens), (4, 2));
        assert_eq!(t.total(0).pods(), 11);
        assert_eq!(r.last_round.as_ref().unwrap().total(0).pods(), 6);
        r.match_ends(Some(1));
        assert!(r.this_match.is_none());
        let t = r.last_match.unwrap();
        assert_eq!(t.sorted()[0].name, "P3");
        assert_eq!(t.highlights()[0], "Most kills          : P3 (4)");
        assert!(!t.highlights().iter().any(|h| h.contains("blocks")));
    }

    #[test]
    fn numbers_survive_the_wire() {
        let mut a = Line {
            kills: 1,
            pushed: 700,
            ticks: 9,
            ..Line::default()
        };
        let c = a.counts();
        let mut b = Line::default();
        b.set_counts(c);
        assert_eq!(a, b);
        a.add(&b);
        assert_eq!((a.kills, a.pushed), (2, 1400));
    }
}
