//! What a zone's record book holds about its players and matches, and how it
//! is shown (owner, 2026-12-24). Numbers have names, so that later versions
//! can add some and still read older books.

use net::player::Id;
use std::collections::BTreeMap;

/// Every number kept. Those of weapons and ships come in rows: bullets,
/// bombs, mines, thors, bursts, shrapnel; and the nine ships in their order.
macro_rules! numbers {
    ($($name:ident = $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        #[repr(u16)]
        pub enum Number { $($name),+ }
        const NAMES: &[&str] = &[$($text),+];
        const ALL: &[Number] = &[$(Number::$name),+];
    };
}

numbers! {
    KillsPeople = "kills",
    KillsBots = "kills-bots",
    DeathsPeople = "deaths",
    DeathsBots = "deaths-bots",
    DeathsOwn = "deaths-own",
    TeamKills = "team-kills",
    Streak = "streak",
    Given = "damage-given",
    Taken = "damage-taken",
    ShotsBullet = "shots-bullet",
    ShotsBomb = "shots-bomb",
    ShotsMine = "shots-mine",
    ShotsThor = "shots-thor",
    ShotsBurst = "shots-burst",
    ShotsShrapnel = "shots-shrapnel",
    HitsBullet = "hits-bullet",
    HitsBomb = "hits-bomb",
    HitsMine = "hits-mine",
    HitsThor = "hits-thor",
    HitsBurst = "hits-burst",
    HitsShrapnel = "hits-shrapnel",
    WithBullet = "with-bullet",
    WithBomb = "with-bomb",
    WithMine = "with-mine",
    WithThor = "with-thor",
    WithBurst = "with-burst",
    WithShrapnel = "with-shrapnel",
    KillsShip1 = "kills-ship-1",
    KillsShip2 = "kills-ship-2",
    KillsShip3 = "kills-ship-3",
    KillsShip4 = "kills-ship-4",
    KillsShip5 = "kills-ship-5",
    KillsShip6 = "kills-ship-6",
    KillsShip7 = "kills-ship-7",
    KillsShip8 = "kills-ship-8",
    KillsShip9 = "kills-ship-9",
    DeathsShip1 = "deaths-ship-1",
    DeathsShip2 = "deaths-ship-2",
    DeathsShip3 = "deaths-ship-3",
    DeathsShip4 = "deaths-ship-4",
    DeathsShip5 = "deaths-ship-5",
    DeathsShip6 = "deaths-ship-6",
    DeathsShip7 = "deaths-ship-7",
    DeathsShip8 = "deaths-ship-8",
    DeathsShip9 = "deaths-ship-9",
    TimeShip1 = "time-ship-1",
    TimeShip2 = "time-ship-2",
    TimeShip3 = "time-ship-3",
    TimeShip4 = "time-ship-4",
    TimeShip5 = "time-ship-5",
    TimeShip6 = "time-ship-6",
    TimeShip7 = "time-ship-7",
    TimeShip8 = "time-ship-8",
    TimeShip9 = "time-ship-9",
    FlagsTaken = "flags-taken",
    FlagsDropped = "flags-dropped",
    FlagsClaimed = "flags-claimed",
    FlagTime = "flag-time",
    GamesWon = "games-won",
    GamesLost = "games-lost",
    RoundsWon = "rounds-won",
    RoundsLost = "rounds-lost",
    DuelsWon = "duel-rounds-won",
    DuelsLost = "duel-rounds-lost",
    MatchesWon = "matches-won",
    MatchesLost = "matches-lost",
    Tags = "tags",
    Rides = "rides",
    Riders = "riders",
    Repels = "repels",
    Bursts = "bursts",
    Played = "played",
    Watched = "watched",
    KillPoints = "kill-points",
    FlagPoints = "flag-points",
    TeamKillsBots = "team-kills-bots",
    TeamDeaths = "team-deaths",
    FlagsWon = "flags-won",
    FlagDrops = "flag-drops",
    NeutralDrops = "neutral-drops",
    FlagKills = "flag-kills",
    FlagDeaths = "flag-deaths",
    KingRounds = "king-rounds",
    KingWon = "king-won",
    KingLost = "king-lost",
    KingPoints = "king-points",
    CrownsBack = "crowns-back",
    CrownsDied = "crowns-died",
    CrownsExpired = "crowns-expired",
    CrownsLeft = "crowns-left",
    CrownKills = "crown-kills",
    CrownKillsBots = "crown-kills-bots",
    CrownedKills = "crowned-kills",
    CrownTime = "crown-time",
    Reign = "reign",
    Greens = "greens",
    Bricks = "bricks",
    Rockets = "rockets",
    Decoys = "decoys",
    Portals = "portals",
    // Killer Wasp's, in the order of `modes::wasp::stats::Stat`.
    KwMatchesWon = "kw-matches-won",
    KwMatchesLost = "kw-matches-lost",
    KwFromBehind = "kw-matches-won-from-behind",
    KwMatchesDecided = "kw-matches-decided",
    KwWonQueen = "kw-rounds-won-by-queen-kills",
    KwWonCargo = "kw-rounds-won-by-cargo",
    KwWonFreighter = "kw-rounds-won-by-the-freighter",
    KwWonTime = "kw-rounds-won-on-time",
    KwLostQueen = "kw-rounds-lost-by-queen-kills",
    KwLostCargo = "kw-rounds-lost-by-cargo",
    KwLostFreighter = "kw-rounds-lost-by-the-freighter",
    KwLostTime = "kw-rounds-lost-on-time",
    KwDrawn = "kw-rounds-nobody-won",
    KwDecidedQueen = "kw-last-queen-kill-of-a-round",
    KwDecidedCargo = "kw-last-pod-of-a-round",
    KwDecidedFreighter = "kw-freighter-pushed-over-the-line",
    KwPartQueen = "kw-part-in-wins-by-queen-kills",
    KwPartCargo = "kw-part-in-wins-by-cargo",
    KwPartFreighter = "kw-part-in-wins-by-the-freighter",
    KwGaveAway = "kw-rounds-given-away-with-a-pod",
    KwDeathless = "kw-rounds-without-dying",
    KwLeftEarly = "kw-times-left-during-a-match",
    KwAsQueen = "kw-rounds-as-queen",
    KwAsWorker = "kw-rounds-as-worker",
    KwWonAsQueen = "kw-rounds-won-as-queen",
    KwWonAsWorker = "kw-rounds-won-as-worker",
    KwLostHer = "kw-rounds-lost-as-queen-by-dying",
    KwQueenTime = "kw-queen-time",
    KwWorkerTime = "kw-worker-time",
    KwLaserTime = "kw-laser-time",
    KwMaceTime = "kw-mace-time",
    KwSwordTime = "kw-sword-time",
    KwDeadTime = "kw-dead-time",
    KwKilledQueens = "kw-queens-killed",
    KwKilledWarriors = "kw-warriors-killed",
    KwKilledWorkers = "kw-workers-killed",
    KwKillsDash = "kw-kills-with-the-dash",
    KwKillsLaser = "kw-kills-with-the-laser",
    KwKillsMace = "kw-kills-with-the-mace",
    KwKillsSword = "kw-kills-with-the-sword",
    KwKilledCarriers = "kw-pod-carriers-killed",
    KwKilledPushers = "kw-ships-killed-at-the-freighter",
    KwSaves = "kw-own-blockers-saved",
    KwFirstKills = "kw-first-kill-of-a-round",
    KwDoubles = "kw-double-kills",
    KwStreak = "kw-most-kills-in-one-life",
    KwAttacks = "kw-attacks",
    KwStopped = "kw-attacks-stopped-by-a-shield",
    KwDeathsQueen = "kw-deaths-as-queen",
    KwDeathsWarrior = "kw-deaths-as-warrior",
    KwDeathsWorker = "kw-deaths-as-worker",
    KwByQueens = "kw-killed-by-a-queen",
    KwByWarriors = "kw-killed-by-a-warrior",
    KwWithPod = "kw-deaths-with-a-pod",
    KwBurnt = "kw-burnt-at-the-freighter",
    KwShieldStops = "kw-attacks-stopped-with-the-shield",
    KwDelivered = "kw-pods-flown-home",
    KwThrown = "kw-pods-thrown-home",
    KwGifts = "kw-pods-given-to-the-enemy",
    KwPicked = "kw-pods-picked-up",
    KwDropped = "kw-pods-dropped",
    KwPasses = "kw-passes",
    KwCatches = "kw-catches",
    KwKnocked = "kw-enemy-throws-knocked-away",
    KwPodTime = "kw-pod-time",
    KwClaims = "kw-stations-claimed",
    KwTaken = "kw-stations-taken-from-the-enemy",
    KwGotLaser = "kw-laser-upgrades",
    KwGotMace = "kw-mace-upgrades",
    KwGotSword = "kw-sword-upgrades",
    KwGotSpeed = "kw-speed-upgrades",
    KwGotShield = "kw-shield-upgrades",
    KwPutOut = "kw-put-out-of-a-station",
    KwPushTime = "kw-push-time",
    KwPushTiles = "kw-tiles-pushed",
    KwDocked = "kw-times-docked",
    KwBlocks = "kw-freighter-blocks",
    KwSaved = "kw-blocks-survived",
    // Team versus', in the order of `modes::versus_stats::Stat`.
    TvMatchesWon = "tv-matches-won",
    TvMatchesLost = "tv-matches-lost",
    TvDrawn = "tv-matches-drawn",
    TvDecided = "tv-matches-decided",
    TvKills = "tv-kills",
    TvDeaths = "tv-lives-lost",
    TvTeamKills = "tv-team-kills",
    TvAlone = "tv-kills-alone",
    TvAssists = "tv-assists",
    TvForced = "tv-repels-forced",
    TvRepelsLost = "tv-repels-lost",
    TvRocketsLost = "tv-rockets-lost",
    TvGiven = "tv-damage-given",
    TvTaken = "tv-damage-taken",
    TvOut = "tv-knocked-out",
    TvAlive = "tv-alive-at-the-end",
    TvLeft = "tv-times-left",
    TvSubbed = "tv-seats-taken-over",
    TvSeatTime = "tv-seat-time",
    TvRatedKills = "tv-rated-kills",
    TvRatedDeaths = "tv-rated-deaths",
    TvRatingWon = "tv-rating-won",
    TvRatingLost = "tv-rating-lost",
}

const COUNT: usize = ALL.len();

impl Number {
    pub fn name(self) -> &'static str {
        NAMES[self as usize]
    }

    /// Those of Killer Wasp and Team versus.
    pub fn of_modes() -> impl Iterator<Item = Number> {
        ALL[Number::KwMatchesWon as usize..].iter().copied()
    }

    /// The one `i` places after this (a weapon's or a ship's).
    pub fn row(self, i: usize) -> Number {
        ALL[(self as usize + i).min(COUNT - 1)]
    }
}

/// One player's numbers. Times are in hundredths of a second.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stats([u64; COUNT]);

impl Default for Stats {
    fn default() -> Self {
        Stats([0; COUNT])
    }
}

impl Stats {
    pub fn get(&self, n: Number) -> u64 {
        self.0[n as usize]
    }

    /// `n` more; a best streak or longest reign only grows to it.
    pub fn add(&mut self, which: Number, n: u64) {
        let v = &mut self.0[which as usize];
        *v = match which {
            Number::Streak | Number::Reign | Number::KwStreak => (*v).max(n),
            _ => v.saturating_add(n),
        };
    }

    pub fn clear(&mut self, which: Number) {
        self.0[which as usize] = 0;
    }

    pub fn merge(&mut self, other: &Stats) {
        for n in ALL {
            self.add(*n, other.get(*n));
        }
    }

    /// Raised to what `other` says, where that is more.
    pub fn at_least(&mut self, other: &Stats) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a = (*a).max(*b);
        }
    }

    pub fn deaths(&self) -> u64 {
        let all = [Number::DeathsPeople, Number::DeathsBots, Number::DeathsOwn];
        all.iter().fold(0, |s, n| s.saturating_add(self.get(*n)))
    }

    /// Kills on people and on bots, teammates too.
    pub fn kills(&self) -> (u64, u64) {
        let team = self.get(Number::TeamKillsBots);
        let people = self
            .get(Number::KillsPeople)
            .saturating_add(self.get(Number::TeamKills));
        (
            people.saturating_sub(team),
            self.get(Number::KillsBots).saturating_add(team),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|n| *n == 0)
    }

    pub fn sum(&self, from: Number, count: usize) -> u64 {
        (0..count).fold(0, |s, i| s.saturating_add(self.get(from.row(i))))
    }

    pub fn write(&self) -> String {
        let some = ALL.iter().filter(|n| self.get(**n) != 0);
        let all: Vec<String> = some
            .map(|n| format!("{}={}", NAMES[*n as usize], self.get(*n)))
            .collect();
        all.join(" ")
    }

    /// Numbers of a later version are passed over.
    pub fn read(text: &str) -> Option<Stats> {
        let mut s = Stats::default();
        for part in text.split_whitespace() {
            let (name, n) = part.split_once('=')?;
            let n: u64 = n.parse().ok()?;
            if let Some(i) = NAMES.iter().position(|x| *x == name) {
                // Room to count on.
                s.0[i] = n.min(1 << 60);
            }
        }
        Some(s)
    }
}

/// What `?stats` tells about: ASSS's intervals (`stats.c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Period {
    Forever,
    /// Since the scores were last reset.
    Reset,
    /// Since the last game ended.
    Game,
}

impl Period {
    /// What was typed behind `?stats`: as ASSS, anything else is `Reset`.
    pub fn of(typed: &str) -> Period {
        match typed.trim().to_ascii_lowercase().as_str() {
            "forever" => Period::Forever,
            "game" => Period::Game,
            _ => Period::Reset,
        }
    }

    pub fn from_number(n: u8) -> Period {
        match n {
            0 => Period::Forever,
            2 => Period::Game,
            _ => Period::Reset,
        }
    }
}

impl Stats {
    /// The answer to `?stats`: what ASSS counts, under its names and in its
    /// order (`statcodes.c`, `basicstats.c`); times in seconds. Bots stand
    /// apart (owner, 2026-12-24).
    pub fn lines(&self) -> Vec<String> {
        use Number::*;
        let n = |x| self.get(x);
        let team = n(TeamKills).saturating_sub(n(TeamKillsBots));
        // As ASSS: who kills himself has killed a teammate too.
        let own = n(DeathsOwn);
        let all = [
            ("kill points", n(KillPoints)),
            ("flag points", n(FlagPoints)),
            ("kills", n(KillsPeople) + team + own),
            ("kills on bots", n(KillsBots) + n(TeamKillsBots)),
            ("deaths", n(DeathsPeople) + own),
            ("deaths by bots", n(DeathsBots)),
            ("team kills", n(TeamKills) + own),
            ("team deaths", n(TeamDeaths) + own),
            ("total time (this arena)", (n(Played) + n(Watched)) / 100),
            ("flag pickups", n(FlagsTaken).saturating_sub(n(FlagsWon))),
            ("flag time", n(FlagTime) / 100),
            ("flag drops", n(FlagDrops)),
            ("neutral drops", n(NeutralDrops)),
            ("flag kills", n(FlagKills)),
            ("flag deaths", n(FlagDeaths)),
            ("flag games won", n(GamesWon)),
            ("flag games lost", n(GamesLost)),
            ("turf flags tagged", n(FlagsClaimed)),
            ("king rounds played", n(KingRounds)),
            ("king rounds won", n(KingWon)),
            ("king points", n(KingPoints)),
            ("crowns earned back", n(CrownsBack)),
            ("crowns lost by dying", n(CrownsDied)),
            ("crowns lost by time", n(CrownsExpired)),
            ("crowns lost by leaving", n(CrownsLeft)),
            ("crown kills", n(CrownKills)),
            ("crown kills on bots", n(CrownKillsBots)),
            ("kills with a crown", n(CrownedKills)),
            ("crown time", n(CrownTime) / 100),
            ("longest crown time", n(Reign) / 100),
            ("greens", n(Greens)),
            ("bricks", n(Bricks)),
            ("rockets", n(Rockets)),
            ("decoys", n(Decoys)),
            ("portals", n(Portals)),
        ];
        let mut out: Vec<String> = (all.iter().filter(|(_, n)| *n > 0))
            .map(|(name, n)| format!("  {name}: {n}"))
            .collect();
        out.extend(self.mode_lines("kw-", "killer wasp"));
        out.extend(self.mode_lines("tv-", "team versus"));
        out
    }

    /// The numbers of a mode, several in a line: there are many.
    fn mode_lines(&self, first: &str, mode: &str) -> Vec<String> {
        const WIDE: usize = 90;
        let mut out: Vec<String> = Vec::new();
        for (n, name) in ALL.iter().zip(NAMES) {
            let (Some(name), v) = (name.strip_prefix(first), self.get(*n)) else {
                continue;
            };
            if v == 0 {
                continue;
            }
            let v = if name.ends_with("-time") { v / 100 } else { v };
            let one = format!("{}: {v}", name.replace('-', " "));
            match out.last_mut().filter(|l| l.len() + one.len() < WIDE) {
                Some(l) => *l += &format!(", {one}"),
                None => out.push(format!("  {mode}: {one}")),
            }
        }
        out
    }
}

/// A person's numbers in one arena, and whom he killed how often. `P`: how
/// people are told apart: by key in the book, by name where it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record<P: Ord> {
    pub stats: Stats,
    pub beaten: BTreeMap<P, u32>,
}

impl<P: Ord> Default for Record<P> {
    fn default() -> Self {
        Record {
            stats: Stats::default(),
            beaten: BTreeMap::new(),
        }
    }
}

impl<P: Ord + Clone> Record<P> {
    pub fn merge(&mut self, other: &Record<P>) {
        self.stats.merge(&other.stats);
        for (who, n) in &other.beaten {
            let v = self.beaten.entry(who.clone()).or_default();
            *v = v.saturating_add(*n);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.stats.is_empty() && self.beaten.is_empty()
    }
}

/// Somebody in a match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entrant {
    /// `None`: a bot, or somebody without a record.
    pub key: Option<Id>,
    pub bot: bool,
    pub name: String,
    pub team: u16,
    pub stats: Stats,
}

/// A match that is over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Match {
    pub head: Head,
    pub entrants: Vec<Entrant>,
    /// Who was there besides the host, and whether he confirmed it. (Not
    /// part of what is signed.)
    pub signers: Vec<(String, bool)>,
    /// What happened, in words, and how many seconds after it began.
    pub story: Vec<(u32, String)>,
}

/// How sure a match is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    /// Nobody but the host was there, or nobody signed.
    #[default]
    Nobody,
    Few,
    Everyone,
    Altered,
    /// Its numbers can't be.
    Odd,
}

impl Mark {
    const ALL: [(Mark, &'static str); 5] = [
        (Mark::Nobody, "nobody"),
        (Mark::Few, "some"),
        (Mark::Everyone, "everyone"),
        (Mark::Altered, "altered"),
        (Mark::Odd, "odd"),
    ];
    fn word(self) -> &'static str {
        Mark::ALL[self as usize].1
    }
    fn read(t: &str) -> Option<Mark> {
        Mark::ALL.iter().find(|m| m.1 == t).map(|m| m.0)
    }
}

/// What a list of matches shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub number: u32,
    /// Seconds since 1970.
    pub start: u64,
    pub seconds: u32,
    pub season: u32,
    /// The arena's place in the book, and its name then.
    pub arena: usize,
    pub arena_name: String,
    /// The zone as it was: a short fingerprint of its files.
    pub version: String,
    /// "Base Duel", "Turf round", "Flag game", [`KING`], "Visit".
    pub kind: String,
    /// "Freq 0 won 5 - 3".
    pub result: String,
    pub people: u32,
    /// Not part of what is signed: found by checking.
    pub mark: Mark,
}

/// The kind of a round of King of the Hill that is a match of its own.
pub const KING: &str = "King round";

/// The result of such a round.
pub fn kings(names: &[String]) -> String {
    match names {
        [one] => format!("{one} is king"),
        [some @ .., last] if some.len() < 3 => {
            format!("{} and {last} share the crown", some.join(", "))
        }
        all => format!("{} pilots share the crown", all.len()),
    }
}

/// On one line, between tabs.
pub(crate) fn plain(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).take(120).collect()
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn id(t: &str) -> Option<Id> {
    let mut out = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

impl Head {
    fn write(&self) -> String {
        format!(
            "match\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}{}\n",
            self.number,
            self.start,
            self.seconds,
            self.season,
            self.arena,
            plain(&self.arena_name),
            plain(&self.version),
            plain(&self.kind),
            plain(&self.result),
            self.people,
            match self.mark {
                Mark::Nobody => String::new(),
                m => format!("\t{}", m.word()),
            }
        )
    }

    fn read(line: &str) -> Option<Head> {
        let f: Vec<&str> = line.split('\t').collect();
        let ["match", number, start, seconds, season, arena, arena_name, version, kind, result, people, ref mark @ ..] =
            f[..]
        else {
            return None;
        };
        Some(Head {
            number: number.parse().ok()?,
            start: start.parse().ok()?,
            seconds: seconds.parse().ok()?,
            season: season.parse().ok()?,
            arena: arena.parse().ok()?,
            arena_name: arena_name.to_owned(),
            version: version.to_owned(),
            kind: kind.to_owned(),
            result: result.to_owned(),
            people: people.parse().ok()?,
            mark: match mark {
                [] => Mark::Nobody,
                [m] => Mark::read(m)?,
                _ => return None,
            },
        })
    }
}

impl Match {
    /// `keys`: for the book; others are told names only.
    pub fn write(&self, keys: bool) -> String {
        let mut t = self.head.write();
        for e in &self.entrants {
            let who = match (&e.key, e.bot) {
                (_, true) => "bot".to_owned(),
                (Some(k), _) if keys => hex(k),
                _ => "-".to_owned(),
            };
            let stats = e.stats.write();
            t += &format!("who\t{who}\t{}\t{}\t{stats}\n", plain(&e.name), e.team);
        }
        for (name, did) in &self.signers {
            t += &format!("signer\t{}\t{}\n", plain(name), u8::from(*did));
        }
        for (at, what) in self.story.iter().take(MOST_STORY) {
            t += &format!("story\t{at}\t{}\n", plain(what));
        }
        t + "end\n"
    }

    pub fn read(text: &str) -> Option<Match> {
        read_matches(text).into_iter().next()
    }
}

/// All whole matches in a text; what was cut off in the middle is left out.
pub fn read_matches(text: &str) -> Vec<Match> {
    let mut out = Vec::new();
    let mut now: Option<Match> = None;
    for line in text.lines() {
        if line.starts_with("match\t") {
            now = Head::read(line).map(|head| Match {
                head,
                ..Default::default()
            });
        } else if line == "end" {
            out.extend(now.take());
        } else if let Some(m) = &mut now {
            let f: Vec<&str> = line.split('\t').collect();
            if let (["signer", name, did], true) = (&f[..], m.signers.len() < 1000) {
                m.signers.push(((*name).to_owned(), *did == "1"));
                continue;
            }
            if let (["story", at, what], true) = (&f[..], m.story.len() < MOST_STORY) {
                m.story.push((at.parse().unwrap_or(0), (*what).to_owned()));
                continue;
            }
            let who = match f[..] {
                ["who", who, name, team, stats] if m.entrants.len() < MOST_ENTRANTS => {
                    let parsed = (team.parse().ok()).zip(Stats::read(stats));
                    parsed.map(|(team, stats)| Entrant {
                        key: id(who),
                        bot: who == "bot",
                        name: name.to_owned(),
                        team,
                        stats,
                    })
                }
                _ => None,
            };
            match who {
                Some(e) => m.entrants.push(e),
                None => now = None,
            }
        }
    }
    out
}

/// A pilot in the records window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pilot {
    pub name: String,
    pub seen: u64,
    /// By arena; this season's and all time's.
    pub season: BTreeMap<usize, Record<String>>,
    pub all: BTreeMap<usize, Record<String>>,
    /// Of all time: kills on people and bots that somebody besides the host
    /// confirmed.
    pub sure: BTreeMap<usize, (u64, u64)>,
}

/// A book as it is shown: names, no keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub zone: String,
    pub season: u32,
    pub arenas: Vec<String>,
    pub pilots: Vec<Pilot>,
    /// The newest first.
    pub matches: Vec<Head>,
}

/// Most of each that are shown.
pub const MOST_PILOTS: usize = 300;
pub const MOST_MATCHES: usize = 500;
/// Most in one match.
const MOST_ENTRANTS: usize = 20_000;
/// Most lines of its story that are shown.
const MOST_STORY: usize = 5000;
/// Longest text of records taken from a host.
pub const MOST_TEXT: usize = 8 << 20;

/// A record's lines, `who` naming the beaten.
pub(crate) fn write_record<P: Ord>(
    r: &Record<P>,
    arena: usize,
    of: &str,
    who: impl Fn(&P) -> String,
) -> String {
    let mut t = String::new();
    if !r.stats.is_empty() {
        t += &format!("stats\t{arena}\t{of}\t{}\n", r.stats.write());
    }
    for (p, n) in &r.beaten {
        t += &format!("beat\t{arena}\t{of}\t{}\t{n}\n", who(p));
    }
    t
}

/// Such a line read into the record it belongs to.
pub(crate) fn read_record<P: Ord>(
    f: &[&str],
    season: &mut BTreeMap<usize, Record<P>>,
    all: &mut BTreeMap<usize, Record<P>>,
    who: impl Fn(&str) -> Option<P>,
) -> Option<usize> {
    let (arena, of) = (f.get(1)?.parse().ok()?, *f.get(2)?);
    let r = match of {
        "season" => season.entry(arena).or_default(),
        "all" => all.entry(arena).or_default(),
        _ => return None,
    };
    match f {
        ["stats", _, _, stats] => r.stats = Stats::read(stats)?,
        ["beat", _, _, p, n] => {
            r.beaten.insert(who(p)?, n.parse().ok()?);
        }
        _ => return None,
    }
    Some(arena)
}

impl View {
    pub fn write(&self) -> String {
        let mut t = format!("zone\t{}\nseason\t{}\n", plain(&self.zone), self.season);
        for a in &self.arenas {
            t += &format!("arena\t{}\n", plain(a));
        }
        for p in self.pilots.iter().take(MOST_PILOTS) {
            t += &format!("pilot\t{}\t{}\n", plain(&p.name), p.seen);
            for (of, all) in [("season", &p.season), ("all", &p.all)] {
                for (arena, r) in all {
                    t += &write_record(r, *arena, of, |n| plain(n));
                }
            }
            for (arena, (people, bots)) in &p.sure {
                t += &format!("sure\t{arena}\t{people}\t{bots}\n");
            }
        }
        for m in self.matches.iter().take(MOST_MATCHES) {
            t += &m.write();
        }
        t + "end\n"
    }

    /// From a host: nothing in it is trusted. `None`: not such a text.
    pub fn read(text: &str) -> Option<View> {
        let mut v = View::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f[..] {
                ["zone", z] => v.zone = z.to_owned(),
                ["season", n] => v.season = n.parse().ok()?,
                ["arena", a] => v.arenas.push(a.to_owned()),
                ["pilot", name, seen] => v.pilots.push(Pilot {
                    name: name.to_owned(),
                    seen: seen.parse().ok()?,
                    ..Default::default()
                }),
                ["stats" | "beat", ..] => {
                    let p = v.pilots.last_mut()?;
                    let arena = read_record(&f, &mut p.season, &mut p.all, |n| Some(n.into()))?;
                    if arena >= v.arenas.len() {
                        return None;
                    }
                }
                ["sure", arena, people, bots] => {
                    let sure = (people.parse().ok()?, bots.parse().ok()?);
                    v.pilots.last_mut()?.sure.insert(arena.parse().ok()?, sure);
                }
                ["match", ..] => v.matches.push(Head::read(line)?),
                ["end"] => return Some(v),
                _ => return None,
            }
            if v.arenas.len() > 1000 || v.pilots.len() > 1000 || v.matches.len() > 1000 {
                return None;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn stats(list: &[(Number, u64)]) -> Stats {
        let mut s = Stats::default();
        for (n, v) in list {
            s.add(*n, *v);
        }
        s
    }

    /// ASSS's names and order; suicides as ASSS counts them; bots apart.
    #[test]
    fn stats_read_as_in_asss() {
        let mut s = Stats::default();
        for (n, v) in [
            (Number::KillsPeople, 5),
            (Number::KillsBots, 7),
            (Number::TeamKills, 2),
            (Number::TeamKillsBots, 1),
            (Number::DeathsOwn, 1),
            (Number::FlagsTaken, 6),
            (Number::FlagsWon, 4),
            (Number::Played, 12_050),
            (Number::Watched, 1_000),
        ] {
            s.add(n, v);
        }
        let want = [
            "  kills: 7",
            "  kills on bots: 8",
            "  deaths: 1",
            "  team kills: 3",
            "  team deaths: 1",
            "  total time (this arena): 130",
            "  flag pickups: 2",
        ];
        assert_eq!(s.lines(), want);
        for (typed, p) in [
            ("Forever ", Period::Forever),
            ("game", Period::Game),
            ("reset", Period::Reset),
            ("", Period::Reset),
            ("x", Period::Reset),
        ] {
            assert_eq!(Period::of(typed), p);
            assert_eq!(Period::from_number(p as u8), p);
        }
    }

    #[test]
    fn numbers_add_up_and_survive() {
        let mut a = stats(&[(Number::KillsPeople, 5), (Number::Streak, 4)]);
        a.merge(&stats(&[
            (Number::KillsPeople, 2),
            (Number::Streak, 3),
            (Number::HitsBullet.row(5), 9),
            (Number::TimeShip1.row(8), 100),
        ]));
        assert_eq!((a.get(Number::KillsPeople), a.get(Number::Streak)), (7, 4));
        assert_eq!(a.get(Number::HitsShrapnel), 9);
        assert_eq!(a.get(Number::TimeShip9), 100);
        assert_eq!(a.sum(Number::HitsBullet, 6), 9);
        assert_eq!(Stats::read(&a.write()), Some(a.clone()));
        // One a later version added; and nonsense.
        assert_eq!(Stats::read(&format!("{} new=3", a.write())), Some(a));
        assert_eq!(Stats::read("kills=x"), None);
        let names: std::collections::BTreeSet<_> = NAMES.iter().collect();
        assert_eq!(names.len(), COUNT, "each name once");
    }

    fn a_match(number: u32) -> Match {
        let who = |name: &str, key, bot, team| Entrant {
            key,
            bot,
            name: name.into(),
            team,
            stats: stats(&[(Number::KillsPeople, 3)]),
        };
        Match {
            head: Head {
                number,
                start: 1_798_162_915,
                seconds: 300,
                season: 1,
                arena: 0,
                arena_name: "duel".into(),
                version: "abcd".into(),
                kind: "Base Duel".into(),
                result: "Freq 0 won 5 - 3".into(),
                people: 2,
                mark: Mark::Few,
            },
            entrants: vec![
                who("Ann", Some([1; 32]), false, 0),
                who("Bob", None, false, 1),
                who("Anvil", None, true, 1),
            ],
            signers: vec![("Bob".into(), true)],
            story: vec![(65, "Ann killed Bob (bomb)".into())],
        }
    }

    #[test]
    fn matches_survive_and_a_cut_one_is_left_out() {
        let (a, b) = (a_match(1), a_match(2));
        let text = a.write(true) + &b.write(true);
        assert_eq!(read_matches(&text), [a.clone(), b.clone()]);
        assert_eq!(
            read_matches(&text[..text.len() - 6]),
            std::slice::from_ref(&a)
        );
        // A cut one in the middle, as after a crash, spoils only itself.
        let torn = format!("{}{}", &text[..text.len() - 40], "\n") + &a.write(true);
        assert_eq!(read_matches(&torn), [a.clone(), a.clone()]);
        // Nobody else learns the keys.
        let told = a.write(false);
        assert!(!told.contains(&hex(&[1; 32])));
        assert_eq!(Match::read(&told).unwrap().entrants[0].key, None);
        assert!(Match::read(&told).unwrap().entrants[2].bot);
    }

    #[test]
    fn a_view_survives_and_nonsense_is_refused() {
        let mut p = Pilot {
            name: "Ann".into(),
            seen: 9,
            ..Default::default()
        };
        let r = Record {
            stats: stats(&[(Number::KillsBots, 3)]),
            beaten: BTreeMap::from([("Bob".to_owned(), 4)]),
        };
        p.season.insert(1, r.clone());
        p.all.insert(0, r);
        let v = View {
            zone: "Night".into(),
            season: 2,
            arenas: vec!["a".into(), "b".into()],
            pilots: vec![p],
            matches: vec![a_match(7).head],
        };
        let t = v.write();
        assert_eq!(View::read(&t), Some(v));
        for bad in [
            &t[..t.len() - 4],
            "",
            &t.replace("stats\t1", "stats\t2"),
            &t.replace("season\t2", "season\tx"),
            &format!("stats\t0\tall\tkills=1\n{t}"),
        ] {
            assert_eq!(View::read(bad), None);
        }
    }

    #[test]
    fn stats_of_the_modes_with_many_numbers() {
        let mut s = Stats::default();
        assert_eq!(s.lines(), Vec::<String>::new());
        s.add(Number::KwWonCargo, 3);
        s.add(Number::KwPushTime, 6_500);
        s.add(Number::TvKills, 7);
        assert_eq!(
            s.lines(),
            [
                "  killer wasp: rounds won by cargo: 3, push time: 65",
                "  team versus: kills: 7"
            ]
        );
        // Not more than a chat line holds, however much there is.
        for n in Number::of_modes() {
            s.add(n, 1_000_000);
        }
        assert!(s.lines().iter().all(|l| l.len() < 130), "{:#?}", s.lines());
        assert!(s.lines().len() < 60);
        // A best is no sum.
        s.add(Number::KwStreak, 5);
        assert_eq!(s.get(Number::KwStreak), 1_000_000);
        assert_eq!(Stats::read(&s.write()), Some(s));
    }
}
