//! An arena's bots ("the lineup") and how they are dispersed: teams, how
//! many pilots to keep in the arena, and how fast bots come in.

use crate::set::{BotSet, BotSpec, Freq, MAX_NAME};

/// Where a lineup bot is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    /// In the arena as player `id` on frequency `freq`, since tick `since`.
    InPlay {
        id: u16,
        freq: u16,
        since: u32,
    },
}

/// One bot of an arena's lineup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineupBot {
    pub spec: BotSpec,
    pub state: State,
    /// Recalled by the admin: stays out until "Deploy all".
    pub held: bool,
}

/// How bots are split into teams.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Teams {
    #[default]
    Even,
    One,
    Own,
    AsSet,
}

impl Teams {
    pub const ALL: [Teams; 4] = [Teams::Even, Teams::One, Teams::Own, Teams::AsSet];

    pub fn name(self) -> &'static str {
        match self {
            Teams::Even => "Even out with players",
            Teams::One => "All on one freq",
            Teams::Own => "Each on own freq",
            Teams::AsSet => "As the set says",
        }
    }

    /// The short word used in commands and files.
    pub fn word(self) -> &'static str {
        match self {
            Teams::Even => "even",
            Teams::One => "one",
            Teams::Own => "own",
            Teams::AsSet => "set",
        }
    }

    pub fn parse(s: &str) -> Option<Teams> {
        let s = s.trim();
        Teams::ALL
            .into_iter()
            .find(|t| t.word().eq_ignore_ascii_case(s) || t.name().eq_ignore_ascii_case(s))
    }
}

/// How fast bots come in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BringIn {
    AllAtOnce,
    /// One bot every this many seconds (1-10).
    Every(u32),
}

impl BringIn {
    pub fn name(self) -> String {
        match self {
            BringIn::AllAtOnce => "All at once".into(),
            BringIn::Every(n) => format!("One every {n} s"),
        }
    }
}

/// How an arena's bots are dispersed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dispersal {
    pub teams: Teams,
    /// Keep this many pilots (players + bots) in the arena; `None` = off.
    pub keep: Option<u8>,
    pub bring_in: BringIn,
}

impl Default for Dispersal {
    fn default() -> Self {
        Self {
            teams: Teams::Even,
            keep: None,
            bring_in: BringIn::Every(3),
        }
    }
}

/// An arena's bots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lineup {
    pub bots: Vec<LineupBot>,
    pub dispersal: Dispersal,
    /// "Deploy all" is on: every bot not held comes in.
    pub deploy_all: bool,
}

/// A change for the runner to make in the arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Enter { bot: usize, freq: u16 },
    Leave { bot: usize },
}

impl Lineup {
    /// Replace the bots with `set`'s, all waiting.
    pub fn load(&mut self, set: &BotSet) {
        self.bots.clear();
        self.add_set(set);
    }

    /// Add `set`'s bots (waiting); repeated names get " 2", " 3"...
    pub fn add_set(&mut self, set: &BotSet) {
        for b in &set.bots {
            self.add(b.clone());
        }
    }

    /// Add one bot (waiting), renamed if its name is taken. Returns its index.
    pub fn add(&mut self, mut spec: BotSpec) -> usize {
        spec.name = self.unique_name(&spec.name);
        self.bots.push(LineupBot {
            spec,
            state: State::Waiting,
            held: false,
        });
        self.bots.len() - 1
    }

    /// `name`, or `name 2`, `name 3`... (cut to fit 12 letters) if taken.
    pub fn unique_name(&self, name: &str) -> String {
        let taken = |n: &str| {
            self.bots
                .iter()
                .any(|b| b.spec.name.eq_ignore_ascii_case(n))
        };
        if !taken(name) {
            return name.to_string();
        }
        (2..)
            .map(|k| {
                let suffix = format!(" {k}");
                let base: String = name.chars().take(MAX_NAME - suffix.len()).collect();
                format!("{}{suffix}", base.trim_end())
            })
            .find(|n| !taken(n))
            .expect("some number is free")
    }

    /// The bot whose name is `prefix` or starts with it (any letter case).
    pub fn find(&self, prefix: &str) -> Result<usize, String> {
        let p = prefix.trim().to_lowercase();
        if let Some(i) = self
            .bots
            .iter()
            .position(|b| b.spec.name.to_lowercase() == p)
        {
            return Ok(i);
        }
        let hits: Vec<usize> = (0..self.bots.len())
            .filter(|&i| self.bots[i].spec.name.to_lowercase().starts_with(&p))
            .collect();
        match hits.as_slice() {
            [] => Err(format!("No bot called {}.", prefix.trim())),
            [one] => Ok(*one),
            many => {
                let names: Vec<&str> = many
                    .iter()
                    .map(|&i| self.bots[i].spec.name.as_str())
                    .collect();
                Err(format!(
                    "{} matches {}: type more of the name.",
                    prefix.trim(),
                    names.join(", ")
                ))
            }
        }
    }

    /// Bot `bot` entered as player `id` on `freq` at `tick`.
    pub fn entered(&mut self, bot: usize, id: u16, freq: u16, tick: u32) {
        self.bots[bot].state = State::InPlay {
            id,
            freq,
            since: tick,
        };
    }

    /// Bot `bot` left the arena.
    pub fn left(&mut self, bot: usize) {
        self.bots[bot].state = State::Waiting;
    }

    pub fn in_play(&self) -> usize {
        self.bots
            .iter()
            .filter(|b| matches!(b.state, State::InPlay { .. }))
            .count()
    }

    pub fn waiting(&self) -> usize {
        self.bots.len() - self.in_play()
    }

    /// The bot playing as player `id`.
    pub fn bot_of(&self, id: u16) -> Option<usize> {
        self.bots
            .iter()
            .position(|b| matches!(b.state, State::InPlay { id: i, .. } if i == id))
    }
}

/// What to change now so the arena matches the lineup's dispersal.
/// `humans` are the frequencies of the people in the arena. Returns the
/// actions and, when the wish can't be met, a note for Zone Admin.
pub fn plan(
    lineup: &Lineup,
    humans: &[u16],
    max_per_team: Option<u16>,
    tick: u32,
    last_entry_tick: u32,
) -> (Vec<Action>, Option<String>) {
    let mut actions = Vec::new();
    let mut note = None;
    // Recalled bots that are still in the arena leave first.
    for (i, b) in lineup.bots.iter().enumerate() {
        if b.held && matches!(b.state, State::InPlay { .. }) {
            actions.push(Action::Leave { bot: i });
        }
    }
    if !actions.is_empty() {
        return (actions, note);
    }
    let in_play = lineup.in_play();
    let available = lineup
        .bots
        .iter()
        .filter(|b| !b.held || matches!(b.state, State::InPlay { .. }))
        .count();
    let target = match lineup.dispersal.keep {
        Some(k) => {
            let want = (k as usize).saturating_sub(humans.len());
            if want > lineup.bots.len() {
                note = Some(format!(
                    "Only {} bots in the lineup; keeping {k} pilots needs {want}.",
                    lineup.bots.len()
                ));
            }
            want.min(available)
        }
        None if lineup.deploy_all => available,
        None => in_play,
    };

    if in_play > target {
        // Newest first.
        let mut playing: Vec<(u32, usize)> = lineup
            .bots
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match b.state {
                State::InPlay { since, .. } => Some((since, i)),
                State::Waiting => None,
            })
            .collect();
        playing.sort_by(|a, b| b.cmp(a));
        for &(_, i) in playing.iter().take(in_play - target) {
            actions.push(Action::Leave { bot: i });
        }
        return (actions, note);
    }

    let mut room = target - in_play;
    // "One every N s" paces the bots, except a zero turret team, which
    // comes in all at once so its riders find their Terrier (owner,
    // 2026-12-03: "deploy them all at once"), and Warzone teams, so neither
    // gets to the flags first (owner, 2026-12-22).
    let mut paced_room = match lineup.dispersal.bring_in {
        BringIn::AllAtOnce => usize::MAX,
        BringIn::Every(secs)
            if tick.wrapping_sub(last_entry_tick) < secs * 100 && last_entry_tick != 0 =>
        {
            0
        }
        BringIn::Every(_) => 1,
    };
    // Everyone's frequencies, as bots get placed.
    let mut freqs: Vec<u16> = humans.to_vec();
    let mut human_freqs: Vec<u16> = humans.to_vec();
    human_freqs.sort_unstable();
    for b in &lineup.bots {
        if let State::InPlay { freq, .. } = b.state {
            freqs.push(freq);
        }
    }
    let count = |freqs: &[u16], f: u16| freqs.iter().filter(|&&x| x == f).count() as u16;
    let full = |freqs: &[u16], f: u16| max_per_team.is_some_and(|m| count(freqs, f) >= m);
    for (i, b) in lineup.bots.iter().enumerate() {
        if room == 0 {
            break;
        }
        if b.state != State::Waiting || b.held {
            continue;
        }
        let team = matches!(
            b.spec.behaviour,
            crate::behaviours::Behaviour::ZeroTurret
                | crate::behaviours::Behaviour::WarzoneFlagging
                | crate::behaviours::Behaviour::VersusFighter
        );
        if !team && paced_room == 0 {
            continue;
        }
        // A bot with a fixed team keeps it; the rule fills `auto` ones.
        let rule = match (lineup.dispersal.teams, b.spec.freq) {
            (_, Freq::Fixed(f)) => Some(f),
            (Teams::AsSet, Freq::Auto) | (Teams::Even, _) => {
                let (a, c) = (count(&freqs, 0), count(&freqs, 1));
                let order = if c < a { [1, 0] } else { [0, 1] };
                // (King of the Hill's zone has room for four in each: its
                // bots go on to the next team, as in the original.)
                use crate::behaviours::Behaviour::{KingDuelist, KingFighter};
                let king = matches!(b.spec.behaviour, KingFighter | KingDuelist);
                let more = king && lineup.dispersal.teams == Teams::AsSet;
                (order.into_iter())
                    .chain((2..10).filter(|_| more))
                    .find(|&f| !full(&freqs, f))
            }
            (Teams::One, _) => (0u16..).find(|f| !human_freqs.contains(f)),
            (Teams::Own, _) => (2u16..).find(|f| !freqs.contains(f)),
        };
        // (A match gives its bots their seats, whatever `MaxPerTeam`.)
        let seated = b.spec.behaviour == crate::behaviours::Behaviour::VersusFighter;
        let Some(f) = rule.filter(|&f| seated || !full(&freqs, f)) else {
            note = Some("Teams are full.".into());
            continue;
        };
        freqs.push(f);
        actions.push(Action::Enter { bot: i, freq: f });
        room -= 1;
        if !team {
            paced_room -= 1;
        }
    }
    (actions, note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behaviours::Behaviour;
    use crate::set::{BotSet, BotSpec, Freq};
    use crate::skill::Skill;
    use sim::settings::ShipKind;

    fn spec(name: &str, freq: Freq) -> BotSpec {
        BotSpec {
            name: name.into(),
            ship: ShipKind::Warbird,
            freq,
            skill: Skill::Normal,
            behaviour: Behaviour::PubFighter,
        }
    }

    fn lineup(n: usize, teams: Teams, bring_in: BringIn) -> Lineup {
        let set = BotSet {
            name: "t".into(),
            bots: (0..n).map(|i| spec(&format!("B{i}"), Freq::Auto)).collect(),
        };
        let mut l = Lineup::default();
        l.load(&set);
        l.dispersal = Dispersal {
            teams,
            keep: None,
            bring_in,
        };
        l
    }

    /// Apply Enter actions as the runner would (ids from 100 up).
    fn apply(l: &mut Lineup, actions: &[Action], tick: u32) -> Vec<u16> {
        let mut freqs = Vec::new();
        for a in actions {
            match *a {
                Action::Enter { bot, freq } => {
                    l.entered(bot, 100 + bot as u16, freq, tick);
                    freqs.push(freq);
                }
                Action::Leave { bot } => l.left(bot),
            }
        }
        freqs
    }

    #[test]
    fn turret_team_ignores_the_pace() {
        let mut l = lineup(2, Teams::Even, BringIn::Every(3));
        for name in ["T1", "T2", "T3"] {
            l.add(BotSpec {
                behaviour: Behaviour::ZeroTurret,
                ..spec(name, Freq::Fixed(4))
            });
        }
        l.deploy_all = true;
        // One paced bot and the whole team at once.
        let (a, _) = plan(&l, &[], None, 10, 0);
        assert_eq!(apply(&mut l, &a, 10), vec![0, 4, 4, 4]);
        // The next paced bot waits its 3 s.
        let (a, _) = plan(&l, &[], None, 100, 10);
        assert!(a.is_empty());
        let (a, _) = plan(&l, &[], None, 310, 10);
        assert_eq!(a.len(), 1);
    }

    #[test]
    fn both_warzone_teams_come_in_at_once() {
        // Owner, 2026-12-22: his team was nearly complete, and off with the
        // flags, while only a few of the other had come in.
        let sets = crate::set::builtin_sets();
        let set = sets
            .iter()
            .find(|s| s.name == crate::set::WARZONE_SET)
            .unwrap();
        let mut l = Lineup::default();
        l.load(set);
        l.deploy_all = true;
        assert_eq!(l.dispersal.bring_in, BringIn::Every(3), "as in the game");
        let (a, _) = plan(&l, &[0], None, 10, 5);
        let freqs = apply(&mut l, &a, 10);
        for f in [0, 1] {
            assert_eq!(freqs.iter().filter(|&&x| x == f).count(), 8, "freq {f}");
        }
    }

    #[test]
    fn even_splits_with_human() {
        let mut l = lineup(4, Teams::Even, BringIn::AllAtOnce);
        l.deploy_all = true;
        let (a, note) = plan(&l, &[0], None, 0, 0);
        assert_eq!(note, None);
        assert_eq!(apply(&mut l, &a, 0), vec![1, 0, 1, 0]);
    }

    #[test]
    fn one_freq_avoids_humans() {
        let mut l = lineup(3, Teams::One, BringIn::AllAtOnce);
        l.deploy_all = true;
        let (a, _) = plan(&l, &[0, 1], None, 0, 0);
        assert_eq!(apply(&mut l, &a, 0), vec![2, 2, 2]);
    }

    #[test]
    fn own_freq_each() {
        let mut l = lineup(3, Teams::Own, BringIn::AllAtOnce);
        l.deploy_all = true;
        let (a, _) = plan(&l, &[2], None, 0, 0);
        assert_eq!(apply(&mut l, &a, 0), vec![3, 4, 5]);
    }

    #[test]
    fn as_set_keeps_fixed() {
        let mut l = lineup(0, Teams::AsSet, BringIn::AllAtOnce);
        l.add_set(&BotSet {
            name: "x".into(),
            bots: vec![spec("A", Freq::Fixed(7)), spec("B", Freq::Auto)],
        });
        l.deploy_all = true;
        let (a, _) = plan(&l, &[0], None, 0, 0);
        assert_eq!(apply(&mut l, &a, 0), vec![7, 1]);
    }

    #[test]
    fn keep_counts_humans() {
        let mut l = lineup(8, Teams::Even, BringIn::AllAtOnce);
        l.dispersal.keep = Some(8);
        let (a, note) = plan(&l, &[0], None, 0, 0);
        assert_eq!(a.len(), 7);
        assert_eq!(note, None);
    }

    #[test]
    fn keep_too_many_reports_shortfall() {
        let mut l = lineup(8, Teams::Even, BringIn::AllAtOnce);
        l.dispersal.keep = Some(12);
        let (a, note) = plan(&l, &[0], None, 0, 0);
        assert_eq!(a.len(), 8);
        assert_eq!(
            note.as_deref(),
            Some("Only 8 bots in the lineup; keeping 12 pilots needs 11.")
        );
    }

    #[test]
    fn bring_in_pace() {
        let mut l = lineup(2, Teams::Even, BringIn::Every(3));
        l.deploy_all = true;
        let (a, _) = plan(&l, &[], None, 1000, 0);
        assert_eq!(a.len(), 1);
        apply(&mut l, &a, 1000);
        assert!(plan(&l, &[], None, 1100, 1000).0.is_empty());
        assert_eq!(plan(&l, &[], None, 1300, 1000).0.len(), 1);
    }

    #[test]
    fn over_target_leaves_newest_first() {
        let mut l = lineup(3, Teams::Even, BringIn::AllAtOnce);
        l.entered(0, 10, 0, 10);
        l.entered(1, 11, 1, 30);
        l.entered(2, 12, 0, 20);
        l.dispersal.keep = Some(2);
        let (a, _) = plan(&l, &[], None, 40, 30);
        assert_eq!(a, vec![Action::Leave { bot: 1 }]);
    }

    #[test]
    fn max_per_team_respected() {
        let mut l = lineup(4, Teams::Even, BringIn::AllAtOnce);
        l.deploy_all = true;
        let (a, note) = plan(&l, &[0], Some(2), 0, 0);
        assert_eq!(apply(&mut l, &a, 0), vec![1, 0, 1]);
        assert_eq!(note.as_deref(), Some("Teams are full."));
    }

    #[test]
    fn a_set_goes_on_to_the_next_team() {
        let mut l = lineup(4, Teams::AsSet, BringIn::AllAtOnce);
        for b in &mut l.bots {
            b.spec.freq = Freq::Auto;
        }
        l.deploy_all = true;
        // As ever; only King of the Hill's bots go on.
        let (_, note) = plan(&l, &[0], Some(2), 0, 0);
        assert_eq!(note.as_deref(), Some("Teams are full."));
        for b in &mut l.bots {
            b.spec.behaviour = crate::behaviours::Behaviour::KingFighter;
        }
        let (a, note) = plan(&l, &[0], Some(2), 0, 0);
        assert_eq!(apply(&mut l, &a, 0), vec![1, 0, 1, 2]);
        assert_eq!(note, None);
    }

    #[test]
    fn held_bots_stay_out() {
        let mut l = lineup(2, Teams::Even, BringIn::AllAtOnce);
        l.deploy_all = true;
        l.bots[0].held = true;
        let (a, _) = plan(&l, &[], None, 0, 0);
        assert_eq!(a, vec![Action::Enter { bot: 1, freq: 0 }]);
    }

    #[test]
    fn fixed_freq_kept_whatever_the_rule() {
        let mut l = lineup(0, Teams::One, BringIn::AllAtOnce);
        l.add_set(&BotSet {
            name: "x".into(),
            bots: vec![spec("A", Freq::Fixed(5)), spec("B", Freq::Auto)],
        });
        l.deploy_all = true;
        let (a, _) = plan(&l, &[0], None, 0, 0);
        assert_eq!(apply(&mut l, &a, 0), vec![5, 1]);
    }

    #[test]
    fn held_bot_in_play_leaves() {
        let mut l = lineup(2, Teams::Even, BringIn::AllAtOnce);
        l.deploy_all = true;
        l.entered(0, 10, 0, 5);
        l.entered(1, 11, 1, 6);
        l.bots[0].held = true;
        let (a, _) = plan(&l, &[], None, 10, 6);
        assert_eq!(a, vec![Action::Leave { bot: 0 }]);
    }

    #[test]
    fn find_prefix() {
        let l = lineup(0, Teams::Even, BringIn::AllAtOnce);
        let mut l = l;
        l.add_set(&BotSet {
            name: "x".into(),
            bots: vec![spec("Raptor", Freq::Auto), spec("Viper", Freq::Auto)],
        });
        assert_eq!(l.find("rap"), Ok(0));
        assert_eq!(l.find("VIPER"), Ok(1));
        assert_eq!(l.find("zed"), Err("No bot called zed.".to_string()));
    }

    #[test]
    fn ambiguous_name_is_reported() {
        let mut l = lineup(0, Teams::Even, BringIn::AllAtOnce);
        l.add_set(&BotSet {
            name: "x".into(),
            bots: vec![spec("Raptor", Freq::Auto), spec("Ranger", Freq::Auto)],
        });
        assert_eq!(
            l.find("ra"),
            Err("ra matches Raptor, Ranger: type more of the name.".to_string())
        );
        // An exact name wins even if it starts another name.
        l.add_set(&BotSet {
            name: "y".into(),
            bots: vec![spec("Ra", Freq::Auto)],
        });
        assert_eq!(l.find("ra"), Ok(2));
    }

    #[test]
    fn duplicate_names_get_numbers() {
        let mut l = lineup(0, Teams::Even, BringIn::AllAtOnce);
        let set = BotSet {
            name: "x".into(),
            bots: vec![spec("Raptor", Freq::Auto)],
        };
        l.add_set(&set);
        l.add_set(&set);
        l.add_set(&BotSet {
            name: "y".into(),
            bots: vec![spec("Abcdefghijkl", Freq::Auto); 2],
        });
        let names: Vec<&str> = l.bots.iter().map(|b| b.spec.name.as_str()).collect();
        assert_eq!(
            names,
            ["Raptor", "Raptor 2", "Abcdefghijkl", "Abcdefghij 2"]
        );
    }
}
