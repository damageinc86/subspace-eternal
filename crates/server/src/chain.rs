//! What happened in an arena, entry after entry, so that nobody can change
//! it later without it showing, the host neither (owner, 2026-12-24: every
//! protection there is). Each entry carries a fingerprint of itself and of
//! the entry before it. Everybody present signs the pages their own games
//! agree with; a signature on a fingerprint stands for all that came before
//! it too.
//!
//! Players are known here by a number, a label and a signing key made for
//! this one chain: nobody else's own key can be learnt from it.

use crate::records::{hex, id, plain, Mark, Match, Number, Record, Stats};
use net::msg::Score;
use net::player::{signed, Id, Proof};
use std::collections::{BTreeMap, BTreeSet};

mod sum;
use sum::Was;
pub use sum::{follow, Sum};

pub type Hash = [u8; 32];

const FIRST: &str = "subspace-eternal chain 1";
/// A visit or an unfinished flag game shorter than this (in seconds), with
/// no kill in it, isn't kept as a match.
pub const SHORT: u32 = 60;

/// The fingerprint of an entry after the one with fingerprint `before`.
pub fn link(before: &Hash, digest: &Hash) -> Hash {
    net::cert::sha256(&[&before[..], digest].concat())
}

/// Where a chain starts from.
pub fn root(chain: &Hash) -> Hash {
    net::cert::sha256(&[FIRST.as_bytes(), chain].concat())
}

/// What a player is called in a chain, instead of by his key.
pub fn label(chain: &Hash, who: &Id) -> Id {
    net::cert::sha256(&[b"label\0", &chain[..], who].concat())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonLine {
    pub number: u32,
    pub label: Id,
    /// What he signs with; `None`: his game hasn't said yet.
    pub key: Option<Id>,
    pub name: String,
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// (`key` of an entrant: his label.)
    Match(Match),
    /// Too short, or nobody played: it isn't kept.
    Dropped,
}

/// Somebody something happened to: one with a record, or a name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Party<P> {
    Person(P),
    Bot(String),
    Other(String),
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What<P> {
    /// `weapon`: as in the rows of [`Number`].
    Kill {
        dead: Party<P>,
        by: Party<P>,
        weapon: Option<u8>,
    },
    /// Took flags from the map, or from somebody he killed (`won`).
    Took {
        who: Party<P>,
        count: u32,
        won: bool,
    },
    Dropped {
        who: Party<P>,
        count: u32,
    },
    Claimed {
        who: Party<P>,
    },
    Tag {
        who: Party<P>,
    },
    /// In words: who won a round or the game.
    Told(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deed<P> {
    /// Seconds since the match began.
    pub at: u32,
    pub what: What<P>,
}

impl<P> Party<P> {
    pub fn map<Q>(&self, f: &impl Fn(&P) -> Option<Q>) -> Party<Q> {
        match self {
            Party::Person(p) => f(p).map_or(Party::Other(String::new()), Party::Person),
            Party::Bot(n) => Party::Bot(n.clone()),
            Party::Other(n) => Party::Other(n.clone()),
        }
    }

    pub fn person(&self) -> Option<&P> {
        match self {
            Party::Person(p) => Some(p),
            _ => None,
        }
    }
}

impl<P> Deed<P> {
    pub fn map<Q>(&self, f: &impl Fn(&P) -> Option<Q>) -> Deed<Q> {
        let what = match &self.what {
            What::Kill { dead, by, weapon } => What::Kill {
                dead: dead.map(f),
                by: by.map(f),
                weapon: *weapon,
            },
            What::Took { who, count, won } => What::Took {
                who: who.map(f),
                count: *count,
                won: *won,
            },
            What::Dropped { who, count } => What::Dropped {
                who: who.map(f),
                count: *count,
            },
            What::Claimed { who } => What::Claimed { who: who.map(f) },
            What::Tag { who } => What::Tag { who: who.map(f) },
            What::Told(t) => What::Told(t.clone()),
        };
        Deed { at: self.at, what }
    }
}

const WEAPONS: [&str; 6] = ["bullet", "bomb", "mine", "thor", "burst", "shrapnel"];

fn party(p: &Party<u32>) -> String {
    match p {
        Party::Person(n) => format!("p{n}"),
        Party::Bot(n) => format!("b{}", plain(n)),
        Party::Other(n) => format!("o{}", plain(n)),
    }
}

fn read_party(t: &str) -> Option<Party<u32>> {
    let rest = t.get(1..)?;
    match t.as_bytes()[0] {
        b'p' => Some(Party::Person(rest.parse().ok()?)),
        b'b' => Some(Party::Bot(rest.into())),
        b'o' => Some(Party::Other(rest.into())),
        _ => None,
    }
}

impl Deed<u32> {
    fn write(&self) -> String {
        let what = match &self.what {
            What::Kill { dead, by, weapon } => {
                let w = weapon.map_or("-".into(), |w| w.to_string());
                format!("kill\t{}\t{}\t{w}", party(dead), party(by))
            }
            What::Took { who, count, won } => {
                format!("took\t{}\t{count}\t{}", party(who), u8::from(*won))
            }
            What::Dropped { who, count } => format!("dropped\t{}\t{count}", party(who)),
            What::Claimed { who } => format!("claimed\t{}", party(who)),
            What::Tag { who } => format!("tag\t{}", party(who)),
            What::Told(t) => format!("told\t{}", plain(t)),
        };
        format!("deed\t{}\t{what}\n", self.at)
    }

    fn read(f: &[&str]) -> Option<Deed<u32>> {
        let what = match f[2..] {
            ["kill", dead, by, w] => What::Kill {
                dead: read_party(dead)?,
                by: read_party(by)?,
                weapon: match w {
                    "-" => None,
                    w => Some(w.parse().ok()?),
                },
            },
            ["took", who, count, won] => What::Took {
                who: read_party(who)?,
                count: count.parse().ok()?,
                won: yes(won)?,
            },
            ["dropped", who, count] => What::Dropped {
                who: read_party(who)?,
                count: count.parse().ok()?,
            },
            ["claimed", who] => What::Claimed {
                who: read_party(who)?,
            },
            ["tag", who] => What::Tag {
                who: read_party(who)?,
            },
            ["told", t] => What::Told(t.into()),
            _ => return None,
        };
        Some(Deed {
            at: f[1].parse().ok()?,
            what,
        })
    }
}

/// What is counted again from the deeds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counted {
    people: u64,
    bots: u64,
    deaths: u64,
    took: u64,
    won: u64,
    dropped: u64,
    claimed: u64,
    tags: u64,
}

impl Counted {
    fn of(s: &Stats) -> Counted {
        let (people, bots) = s.kills();
        Counted {
            people,
            bots,
            deaths: s.deaths(),
            took: s.get(Number::FlagsTaken),
            won: s.get(Number::FlagsWon),
            dropped: s.get(Number::FlagsDropped),
            claimed: s.get(Number::FlagsClaimed),
            tags: s.get(Number::Tags),
        }
    }
}

impl Page {
    /// Its totals, added up again from what happened: whether they are the
    /// same.
    pub fn recount(&self) -> bool {
        let Some(deeds) = &self.deeds else {
            return true;
        };
        let mut all: BTreeMap<u32, Counted> = BTreeMap::new();
        let mut pairs: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for d in deeds {
            let mut of = |p: &Party<u32>, f: &dyn Fn(&mut Counted)| {
                if let Party::Person(n) = p {
                    f(all.entry(*n).or_default());
                }
            };
            match &d.what {
                What::Kill { dead, by, .. } => {
                    of(dead, &|c| c.deaths += 1);
                    if dead != by {
                        let bot = matches!(dead, Party::Bot(_));
                        of(by, &|c| {
                            *(if bot { &mut c.bots } else { &mut c.people }) += 1
                        });
                    }
                    if let (Party::Person(d), Party::Person(b)) = (dead, by) {
                        *pairs.entry((*b, *d)).or_default() += 1;
                    }
                }
                What::Took { who, count, won } => of(who, &|c| {
                    c.took += u64::from(*count);
                    c.won += u64::from(*count) * u64::from(*won);
                }),
                What::Dropped { who, count } => of(who, &|c| c.dropped += u64::from(*count)),
                What::Claimed { who } => of(who, &|c| c.claimed += 1),
                What::Tag { who } => of(who, &|c| c.tags += 1),
                What::Told(_) => {}
            }
        }
        let who: BTreeSet<u32> = all.keys().chain(self.did.keys()).copied().collect();
        let same = |n: &u32| {
            let says = self.did.get(n).map(|r| Counted::of(&r.stats));
            says.unwrap_or_default() == all.get(n).copied().unwrap_or_default()
        };
        // (Killing a teammate isn't beating him.)
        let beat = |(b, r): (&u32, &Record<u32>)| {
            let mut all = r.beaten.iter();
            all.all(|(d, n)| pairs.get(&(*b, *d)).is_some_and(|p| n <= p))
        };
        who.iter().all(same) && self.did.iter().all(beat)
    }

    /// Numbers that can't be, whoever says so.
    fn impossible(&self) -> Option<&'static str> {
        let seconds = u64::from(self.seconds);
        for r in self.did.values() {
            let s = &r.stats;
            let played = s.get(Number::Played);
            if played.saturating_add(s.get(Number::Watched)) > seconds * 100 + 200 {
                return Some("somebody played longer than there was time");
            }
            if s.sum(Number::TimeShip1, 9) > played || s.get(Number::FlagTime) > played {
                return Some("more time in ships or with flags than played");
            }
            if s.get(Number::CrownTime) > played {
                return Some("more time with a crown than played");
            }
            let (people, bots) = s.kills();
            let kills = people.saturating_add(bots);
            if s.sum(Number::KillsShip1, 9) > kills || s.sum(Number::WithBullet, 6) > kills {
                return Some("more kills with ships or weapons than kills");
            }
            if s.get(Number::CrownKills) > people
                || s.get(Number::CrownKillsBots) > bots
                || s.get(Number::CrownedKills) > kills
            {
                return Some("more kills with or for crowns than kills");
            }
            if s.deaths() > seconds + 5 {
                return Some("somebody died faster than anybody comes back");
            }
            if kills > (seconds + 5) * 50 {
                return Some("more kills than anybody can make in that time");
            }
        }
        None
    }
}

/// What everybody did since the page before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// Seconds since 1970.
    pub time: u64,
    pub seconds: u32,
    pub season: u32,
    /// The next page is of the same moment.
    pub more: bool,
    /// Who is there now, and whether he is the host.
    pub here: Vec<(u32, bool)>,
    /// And how many without a record.
    pub others: u32,
    pub did: BTreeMap<u32, Record<u32>>,
    pub scores: BTreeMap<u32, Score>,
    /// The match that was on is over.
    pub end: Option<End>,
    /// One begins after this page: its kind, and when.
    pub begin: Option<(String, u64)>,
    /// What happened to people, one by one. (`None`: from before it was
    /// written down.)
    pub deeds: Option<Vec<Deed<u32>>>,
}

/// Totals from before there were chains.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    pub season: Record<u32>,
    pub all: Record<u32>,
    pub reset: Stats,
}

/// Somebody's game agreed with every page from entry `from` to `page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sig {
    pub page: u32,
    pub who: u32,
    pub from: u32,
    pub sig: Proof,
}

/// Most players and pages' lines a chain may have: more is no game.
const MOST_SOULS: usize = 20_000;
const MOST_DID: usize = 2_000;
const MOST_ENTRANTS: usize = 200_000;
const MOST_DEEDS: usize = 50_000;

/// One entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// The arena's hidden number and its name (first entry).
    pub arena: Option<(String, String)>,
    /// The key the beacon signs its notes with from now on.
    pub by: Option<Id>,
    /// The host put a copy back.
    pub returned: Vec<Returned>,
    pub persons: Vec<PersonLine>,
    pub carry: BTreeMap<u32, Carry>,
    pub carry_scores: BTreeMap<u32, Score>,
    pub page: Option<Page>,
    pub sigs: Vec<Sig>,
    /// The host reset the scores: the new season.
    pub reset: Option<u32>,
    /// Only its number, when another arena's record came back with a higher
    /// one: nobody loses anything.
    pub season: Option<u32>,
    /// Somebody's own `?scorereset`.
    pub cleared: Option<u32>,
    /// What the pages before it come to.
    pub sum: Option<Sum>,
}

fn proof(t: &str) -> Option<Proof> {
    let (a, b) = (id(t.get(..64)?)?, id(t.get(64..)?)?);
    let mut p = [0; 64];
    p[..32].copy_from_slice(&a);
    p[32..].copy_from_slice(&b);
    Some(p)
}

fn score_line(n: u32, s: &Score) -> String {
    format!(
        "score\t{n}\t{}\t{}\t{}\t{}\n",
        s.points, s.kill_points, s.wins, s.losses
    )
}

fn yes(t: &str) -> Option<bool> {
    match t {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

impl PersonLine {
    pub fn write(&self) -> String {
        format!(
            "person\t{}\t{}\t{}\t{}\n",
            self.number,
            hex(&self.label),
            self.key.map_or("-".into(), |k| hex(&k)),
            plain(&self.name)
        )
    }
}

impl Block {
    /// Whether it stays when details go: anything but pages, signatures and
    /// who is who.
    pub fn stays(&self) -> bool {
        let old = !self.carry.is_empty() || !self.carry_scores.is_empty();
        old || self.arena.is_some()
            || self.by.is_some()
            || !self.returned.is_empty()
            || self.reset.is_some()
            || self.season.is_some()
            || self.cleared.is_some()
            || self.sum.is_some()
    }

    pub fn write(&self) -> String {
        let mut t = String::new();
        if let Some((number, name)) = &self.arena {
            t += &format!("arena\t{}\t{}\n", plain(number), plain(name));
        }
        if let Some(k) = &self.by {
            t += &format!("by\t{}\n", hex(k));
        }
        for r in &self.returned {
            let (id, n) = (hex(&r.id), r.entries);
            t += &format!("returned\t{id}\t{n}\t{}\t{}\t{}\n", r.time, r.at, r.era);
        }
        for p in &self.persons {
            t += &p.write();
        }
        for (n, c) in &self.carry {
            for (of, r) in [("season", &c.season), ("all", &c.all)] {
                if !r.stats.is_empty() {
                    t += &format!("carry\t{n}\t{of}\t{}\n", r.stats.write());
                }
                for (whom, k) in &r.beaten {
                    t += &format!("carry-beat\t{n}\t{of}\t{whom}\t{k}\n");
                }
            }
            if !c.reset.is_empty() {
                t += &format!("carry\t{n}\treset\t{}\n", c.reset.write());
            }
        }
        for (n, s) in &self.carry_scores {
            t += &score_line(*n, s);
        }
        if let Some(p) = &self.page {
            t += &format!(
                "page\t{}\t{}\t{}\t{}\t{}\n",
                p.time,
                p.seconds,
                p.season,
                u8::from(p.more),
                p.others
            );
            for (n, host) in &p.here {
                t += &format!("here\t{n}\t{}\n", u8::from(*host));
            }
            for (n, r) in &p.did {
                t += &format!("did\t{n}\t{}\n", r.stats.write());
                for (whom, k) in &r.beaten {
                    t += &format!("beat\t{n}\t{whom}\t{k}\n");
                }
            }
            for (n, s) in &p.scores {
                t += &score_line(*n, s);
            }
            if let Some(all) = &p.deeds {
                t += &format!("deeds\t{}\n", all.len());
                t.extend(all.iter().map(Deed::write));
            }
            match &p.end {
                Some(End::Match(m)) => t += &m.write(true),
                Some(End::Dropped) => t += "dropped\n",
                None => {}
            }
            if let Some((kind, start)) = &p.begin {
                t += &format!("begin\t{}\t{start}\n", plain(kind));
            }
        }
        for s in &self.sigs {
            t += &format!("sig\t{}\t{}\t{}\t{}\n", s.page, s.who, s.from, hex(&s.sig));
        }
        if let Some(n) = self.reset {
            t += &format!("reset\t{n}\n");
        }
        if let Some(n) = self.season {
            t += &format!("season\t{n}\n");
        }
        if let Some(n) = self.cleared {
            t += &format!("cleared\t{n}\n");
        }
        if let Some(s) = &self.sum {
            t += &s.write();
        }
        t
    }

    /// `None`: not an entry of this version.
    pub fn read(text: &str) -> Option<Block> {
        let mut b = Block::default();
        let mut a_match = String::new();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            // (A match's own lines, up to its "end".)
            if !a_match.is_empty() || f[0] == "match" {
                a_match += line;
                a_match.push('\n');
                if line == "end" {
                    let m = Match::read(&std::mem::take(&mut a_match))?;
                    match &mut b.sum {
                        Some(s) => s.matches.last_mut()?.game = m,
                        None => b.page.as_mut()?.end = Some(End::Match(m)),
                    }
                }
                continue;
            }
            if let Some(s) = &mut b.sum {
                s.line(&f)?;
                continue;
            }
            match f[..] {
                ["sum", ..] if b.page.is_none() => b.sum = Some(Sum::begin(&f)?),
                ["arena", number, name] => b.arena = Some((number.into(), name.into())),
                ["by", k] => b.by = Some(id(k)?),
                ["returned", old, n, time, at, era] => {
                    b.returned.push(Returned {
                        id: id(old)?,
                        entries: n.parse().ok()?,
                        time: time.parse().ok()?,
                        at: at.parse().ok()?,
                        era: era.parse().ok()?,
                    });
                }
                ["person", n, l, key, name] => b.persons.push(PersonLine {
                    number: n.parse().ok()?,
                    label: id(l)?,
                    key: match key {
                        "-" => None,
                        k => Some(id(k)?),
                    },
                    name: name.into(),
                }),
                ["carry", n, of, stats] => {
                    let c = b.carry.entry(n.parse().ok()?).or_default();
                    let s = Stats::read(stats)?;
                    match of {
                        "season" => c.season.stats = s,
                        "all" => c.all.stats = s,
                        "reset" => c.reset = s,
                        _ => return None,
                    }
                }
                ["carry-beat", n, of, whom, k] => {
                    let c = b.carry.entry(n.parse().ok()?).or_default();
                    let r = match of {
                        "season" => &mut c.season,
                        "all" => &mut c.all,
                        _ => return None,
                    };
                    r.beaten.insert(whom.parse().ok()?, k.parse().ok()?);
                }
                ["score", n, points, kill_points, wins, losses] => {
                    let s = Score {
                        points: points.parse().ok()?,
                        kill_points: kill_points.parse().ok()?,
                        wins: wins.parse().ok()?,
                        losses: losses.parse().ok()?,
                    };
                    let all = match &mut b.page {
                        Some(p) => &mut p.scores,
                        None => &mut b.carry_scores,
                    };
                    all.insert(n.parse().ok()?, s);
                }
                ["page", time, seconds, season, more, others] if b.page.is_none() => {
                    b.page = Some(Page {
                        time: time.parse().ok()?,
                        seconds: seconds.parse().ok()?,
                        season: season.parse().ok()?,
                        more: yes(more)?,
                        others: others.parse().ok()?,
                        ..Default::default()
                    });
                }
                ["here", n, host] => {
                    let p = b.page.as_mut()?;
                    p.here.push((n.parse().ok()?, yes(host)?));
                }
                ["did", n, stats] => {
                    let r = b.page.as_mut()?.did.entry(n.parse().ok()?).or_default();
                    r.stats = Stats::read(stats)?;
                    if b.page.as_ref()?.did.len() > MOST_DID {
                        return None;
                    }
                }
                ["beat", n, whom, k] => {
                    let r = b.page.as_mut()?.did.entry(n.parse().ok()?).or_default();
                    r.beaten.insert(whom.parse().ok()?, k.parse().ok()?);
                }
                ["deeds", n] => {
                    let n: usize = n.parse().ok()?;
                    b.page.as_mut()?.deeds = Some(Vec::with_capacity(n.min(1000)));
                }
                ["deed", _, _, ..] => {
                    let all = b.page.as_mut()?.deeds.as_mut()?;
                    all.push(Deed::read(&f)?);
                    if all.len() > MOST_DEEDS {
                        return None;
                    }
                }
                ["dropped"] => b.page.as_mut()?.end = Some(End::Dropped),
                ["begin", kind, start] => {
                    b.page.as_mut()?.begin = Some((kind.into(), start.parse().ok()?));
                }
                ["sig", page, who, from, s] => b.sigs.push(Sig {
                    page: page.parse().ok()?,
                    who: who.parse().ok()?,
                    from: from.parse().ok()?,
                    sig: proof(s)?,
                }),
                ["reset", n] => b.reset = Some(n.parse().ok()?),
                ["season", n] => b.season = Some(n.parse().ok()?),
                ["cleared", n] => b.cleared = Some(n.parse().ok()?),
                _ => return None,
            }
        }
        a_match.is_empty().then_some(b)
    }
}

/// A player's copy was put in this chain's place: which one was there until
/// then, how far it went, and when that was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Returned {
    pub id: Hash,
    pub entries: u32,
    pub time: u64,
    /// The entry that says so: what the copy didn't have was from here on.
    /// 0: taken over from the chain that was replaced, about one before it.
    pub at: u32,
    /// How many times that was done to this record, this one included.
    pub era: u32,
}

/// Why entry `n` of chain `id`, known when the record was of `era`, isn't in
/// chain `here` any more: a copy was put back since.
pub fn replaced<'a>(
    returned: &'a [Returned],
    here: &Hash,
    id: &Hash,
    n: u32,
    era: u32,
) -> Option<&'a Returned> {
    returned.iter().find(|r| match id == here {
        true => r.at != 0 && r.era > era && r.at <= n,
        false => r.id == *id && n <= r.entries,
    })
}

/// Somebody in a chain, and what it adds up to for him.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Soul {
    pub label: Id,
    pub key: Option<Id>,
    pub name: String,
    /// Names he had here before.
    names: BTreeSet<String>,
    pub seen: u64,
    pub all: Record<u32>,
    pub season: Record<u32>,
    pub reset: Stats,
    pub score: Option<Score>,
    /// More time played, deaths and kills than there was time for, so far;
    /// and at which second of the record.
    over: (u64, u64, u64),
    over_at: u64,
}

/// What totals that stand for pages say of them.
#[derive(Clone, Debug)]
struct Total {
    here: BTreeMap<u32, Was>,
    /// When the first of them was written.
    since: u64,
    /// Who agreed, from which entry, up to which.
    agreed: Vec<(u32, u32, u32)>,
    unseen: BTreeMap<u32, (u64, u64)>,
    /// Matches (by the entry they began after) nobody can confirm all of.
    alone: BTreeSet<u32>,
}

impl Total {
    /// Whether he agreed with all he was there for between two entries.
    fn agreed(&self, who: u32, from: u32, to: u32) -> bool {
        let Some(w) = self.here.get(&who) else {
            return false;
        };
        let (from, to) = (from.max(w.first), to.min(w.last));
        let mut all = self.agreed.iter();
        all.any(|a| a.0 == who && a.1 <= from && a.2 >= to)
    }
}

/// A page, or totals in the place of many.
#[derive(Clone, Debug)]
struct PageInfo {
    entry: u32,
    /// The first entry it stands for: itself, if it is a page.
    first: u32,
    seconds: u64,
    /// Of the season that was on.
    now: bool,
    full: BTreeMap<u32, Record<u32>>,
    total: Option<Total>,
    time: u64,
    here: Vec<(u32, bool)>,
    signed: BTreeSet<u32>,
    altered: bool,
    /// How many were there without a record.
    others: u32,
    /// Who did something in it: his kills on people and bots, his deaths.
    did: Vec<(u32, u64, u64, u64)>,
    deeds: Vec<Deed<u32>>,
    /// Its numbers can't be.
    odd: bool,
}

/// A match that is being played.
#[derive(Clone, Debug, Default)]
struct Open {
    kind: String,
    start: u64,
    seconds: u32,
    /// Its first page.
    from: usize,
    /// It goes on after this entry.
    begin: u32,
    sums: BTreeMap<u32, Stats>,
}

/// A match in the chain, and the pages it was played over.
#[derive(Clone, Debug)]
pub struct Played {
    pub game: Match,
    from: usize,
    to: usize,
    /// Entries: it went on after the first, up to the second.
    begin: u32,
    end: u32,
    altered: bool,
    /// Some of its numbers can't be.
    odd: bool,
}

/// Since the last entry that stays, for the next totals.
#[derive(Clone, Debug, Default)]
struct Run {
    persons: Vec<PersonLine>,
    scores: BTreeMap<u32, Score>,
    sigs: Vec<Sig>,
    odd: Vec<String>,
}

/// A chain as far as it goes, added up.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    pub id: Hash,
    head: Hash,
    /// The entries' own fingerprints, without what came before.
    digests: Vec<Hash>,
    hashes: Vec<Hash>,
    pub arena: (String, String),
    pub souls: Vec<Soul>,
    /// Where each of them is in it, by label: looked up for everybody the zone knows,
    /// while an arena waits.
    index: std::collections::HashMap<Id, u32>,
    /// Every key the beacon ever signed with, and the era it began in.
    pub keys: Vec<(Id, u32)>,
    /// How often a copy was put back.
    pub era: u32,
    /// Copies the host put back.
    pub returned: Vec<Returned>,
    pub season: u32,
    /// Seconds played over in all.
    seconds: u64,
    pages: Vec<PageInfo>,
    open: Option<Open>,
    pub matches: Vec<Played>,
    /// Entry, whose score was cleared.
    clears: Vec<(u32, u32)>,
    /// Everybody who was ever the host.
    hosts: BTreeSet<u32>,
    entrants: usize,
    /// Its pages say what happened, one by one.
    lists: bool,
    /// What is wrong with it, in words.
    pub flaws: Vec<String>,
    /// The first entry that is.
    first_flaw: Option<u32>,
    /// Entries that stay; the last of them, and what came after it.
    stay: Vec<u32>,
    kept: u32,
    /// Totals, and who signed right under them.
    sealed: BTreeSet<(u32, u32)>,
    run: Run,
    /// Entries that totals stand for: first and last.
    gaps: Vec<(u32, u32)>,
    /// Those totals as written, and the fingerprint before each.
    totals: BTreeMap<u32, (Hash, String)>,
    /// The last entry said that a copy was put back.
    pub just_returned: bool,
    /// Numbers that can't be, in words. Nobody changed them afterwards: a
    /// player's or the host's game said so while they played.
    pub odd: Vec<String>,
}

/// An entry as it stands in the file.
struct Raw<'a> {
    text: &'a str,
    number: u32,
    hash: Hash,
    /// Left out before it: first and last entry, and the last one's
    /// fingerprint.
    gap: Option<(u32, u32, Hash)>,
}

/// Whether a chain's file was cut off in its first entry (or never got
/// there: a disk without power leaves zeros).
pub fn hardly_begun(file: &[u8]) -> bool {
    let first = FIRST.as_bytes();
    let n = file.len().min(first.len());
    let starts = file[..n] == first[..n] || file.iter().all(|b| *b == 0);
    let end = file.windows(3).position(|w| w == b"\n=\t");
    let whole = end.is_some_and(|i| file[i + 1..].contains(&b'\n'));
    starts && !whole
}

fn split(text: &str) -> Option<(Hash, Vec<Raw<'_>>, usize)> {
    let (first, _) = text.split_once('\n')?;
    let chain = id(first.strip_prefix(FIRST)?.strip_prefix('\t')?)?;
    let mut out = Vec::new();
    let mut at = first.len() + 1;
    let mut from = at;
    let mut gap = None;
    for line in text[at..].split_inclusive('\n') {
        let start = at;
        at += line.len();
        if let Some(l) = line.strip_prefix("~\t").filter(|_| start == from) {
            let f: Vec<&str> = l.trim_end().split('\t').collect();
            let read = || {
                let [a, b, h] = f[..] else { return None };
                Some((a.parse().ok()?, b.parse().ok()?, id(h)?))
            };
            if let Some(g) = read().filter(|_| line.ends_with('\n')) {
                (gap, from) = (Some(g), at);
                continue;
            }
        }
        if let Some(l) = line.strip_prefix("=\t").and_then(|l| l.strip_suffix('\n')) {
            let ends = l.split_once('\t').and_then(|(n, h)| {
                let number = n.parse().ok()?;
                Some((number, id(h)?))
            });
            // (One that can't be read shows as altered.)
            let (number, hash) = ends.unwrap_or_default();
            out.push(Raw {
                text: &text[from..start],
                number,
                hash,
                gap: gap.take(),
            });
            from = at;
        }
    }
    // What was being written when the computer went off isn't an entry.
    Some((chain, out, from))
}

impl Chain {
    pub fn new(id: Hash) -> Chain {
        Chain {
            id,
            head: root(&id),
            ..Default::default()
        }
    }

    /// The chain's file as it was after entry `n`.
    pub fn up_to(text: &str, n: u32) -> Option<&str> {
        let from = text.find(&format!("\n=\t{n}\t"))? + 1;
        let end = from + text[from..].find('\n')? + 1;
        Some(&text[..end])
    }

    pub fn first_line(&self) -> String {
        format!("{FIRST}\t{}\n", hex(&self.id))
    }

    /// How many entries, and the fingerprint of the last.
    pub fn head(&self) -> (u32, Hash) {
        (self.hashes.len() as u32, self.head)
    }

    /// The fingerprint of entry `n` (0: the chain's start).
    pub fn hash_at(&self, n: u32) -> Option<Hash> {
        match n {
            0 => Some(root(&self.id)),
            // (Of one that totals stand for only its beginning is known.)
            n if self.in_gap(n) => None,
            n => self.hashes.get(n as usize - 1).copied(),
        }
    }

    pub fn number_of(&self, label: &Id) -> Option<u32> {
        self.index.get(label).copied()
    }

    /// How many entries both have in common, as they were written.
    pub fn common(&self, other: &Chain) -> u32 {
        if self.id != other.id {
            return 0;
        }
        let last = self.head().0.min(other.head().0);
        // (What comes before an entry both have is the same too.)
        let same = (1..=last).rev().find(|n| self.both_hold(other, *n));
        let sound = |c: &Chain| c.first_flaw.map_or(u32::MAX, |n| n.saturating_sub(1));
        same.unwrap_or(0).min(sound(self)).min(sound(other))
    }

    /// Matches that ended after entry `n`.
    pub fn matches_after(&self, n: u32) -> impl Iterator<Item = &Played> {
        self.matches.iter().filter(move |m| m.end > n)
    }

    /// The last page he was there for, and the last such one he signed.
    pub fn last_page_of(&self, who: u32) -> Option<u32> {
        let mut pages = self.pages.iter().rev();
        let his = pages.find(|p| p.here.iter().any(|h| h.0 == who));
        his.map(|p| p.entry)
    }

    pub fn signed_to(&self, who: u32) -> Option<u32> {
        let mut pages = self.pages.iter().rev();
        pages.find_map(|p| match &p.total {
            None => p.signed.contains(&who).then_some(p.entry),
            Some(t) => (t.agreed.iter().filter(|a| a.0 == who)).map(|a| a.2).max(),
        })
    }

    /// How much was done after entry `n`: matches, and seconds played (and
    /// one for each entry).
    pub fn after(&self, n: u32) -> (usize, u64) {
        let pages = self.pages.iter().rev().take_while(|p| p.entry > n);
        let pages = pages.filter(|p| !p.altered);
        // (Of totals, a part.)
        let weigh = |p: &PageInfo| {
            let all = u64::from(p.entry - p.first) + 1;
            let new = u64::from(p.entry - p.first.max(n + 1)) + 1;
            (p.seconds.saturating_add(all) as f64 * new as f64 / all as f64) as u64
        };
        let seconds = pages.fold(0u64, |s, p| s.saturating_add(weigh(p)));
        // (One broken off weighs no more than its pages.)
        let whole = |m: &&Played| {
            let h = &m.game.head;
            h.kind == "Visit" || !["not finished", "broken off"].contains(&&h.result[..])
        };
        let matches = self.matches_after(n).filter(whole);
        let matches = matches.filter(|m| self.mark(m) != Mark::Altered);
        (matches.count(), seconds)
    }

    /// Whether `copy` has more that this one lacks than the other way round.
    pub fn wins_by(&self, copy: &Chain) -> bool {
        let both = self.common(copy);
        copy.after(both) > self.after(both)
    }

    /// Why entry `n` of chain `id`, known in `era`, isn't here any more.
    pub fn replaced(&self, id: &Hash, n: u32, era: u32) -> Option<&Returned> {
        replaced(&self.returned, &self.id, id, n, era)
    }

    /// When the last thing in it happened.
    pub fn last_time(&self) -> u64 {
        self.souls.iter().map(|s| s.seen).max().unwrap_or(0)
    }

    /// Who hosted last.
    pub fn host(&self) -> Option<&str> {
        let mut pages = self.pages.iter().rev();
        let host = pages.find_map(|p| p.here.iter().find(|h| h.1))?;
        self.souls.get(host.0 as usize).map(|s| &s.name[..])
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// One more entry; its text as it goes into the file.
    pub fn add(&mut self, b: &Block) -> String {
        let text = b.write();
        let digest = net::cert::sha256(text.as_bytes());
        let hash = link(&self.head, &digest);
        self.push(b, digest, hash, true);
        for s in &b.sigs {
            self.confirm(s);
        }
        format!("{text}=\t{}\t{}\n", self.hashes.len(), hex(&hash))
    }

    /// `good`: what it says counts.
    fn push(&mut self, b: &Block, digest: Hash, hash: Hash, good: bool) {
        // (Before it is there itself.)
        let before = b.sum.as_ref().and_then(|_| self.sum_up());
        self.digests.push(digest);
        self.hashes.push(hash);
        self.head = hash;
        self.apply(b, before, good);
        self.just_returned = !b.returned.is_empty();
        if b.stays() {
            self.kept = self.hashes.len() as u32;
            self.stay.push(self.kept);
            self.run = Run::default();
        } else {
            for p in &b.persons {
                if self.run.persons.last() != Some(p) {
                    self.run.persons.push(p.clone());
                }
            }
            self.run.sigs.extend(&b.sigs);
        }
    }

    /// One more entry as somebody else wrote it, in the file's words, by one
    /// who has checked that it follows. False: something is wrong with it.
    pub fn hear(&mut self, body: &str) -> bool {
        let had = self.flaws.len();
        let digest = net::cert::sha256(body.as_bytes());
        let hash = link(&self.head, &digest);
        let b = Block::read(body);
        self.push(&b.clone().unwrap_or_default(), digest, hash, b.is_some());
        for s in b.iter().flat_map(|b| &b.sigs) {
            self.confirm(s);
        }
        b.is_some() && self.flaws.len() == had
    }

    /// (Only pages he was there for are his to confirm.)
    fn confirm(&mut self, s: &Sig) {
        if self.stay.binary_search(&s.page).is_ok() {
            self.sealed.insert((s.page, s.who));
        }
        let first = self.pages.partition_point(|p| p.entry < s.from);
        for p in &mut self.pages[first..] {
            if p.first > s.page {
                break;
            }
            if let Some(t) = &mut p.total {
                // (Only right under them: who signs a page after them may
                // not have counted them.)
                if s.page <= p.entry {
                    t.agreed.push((s.who, s.from, s.page));
                }
            } else if p.here.iter().any(|h| h.0 == s.who) {
                p.signed.insert(s.who);
            }
        }
    }

    fn soul(&mut self, n: u32) -> Option<&mut Soul> {
        self.souls.get_mut(n as usize)
    }

    fn apply(&mut self, b: &Block, before: Option<Block>, good: bool) {
        if let Some(a) = &b.arena {
            self.arena.clone_from(a);
        }
        let n = self.hashes.len() as u32;
        for r in &b.returned {
            // (The totals of what the copy had may stand before it.)
            let here = r.at == n || r.at + 1 == n && self.kept == r.at;
            if r.at != 0 && (!here || r.era <= self.era) {
                self.flaw("it says wrongly when a copy was put back");
                continue;
            }
            self.era = self.era.max(if r.at == 0 { 0 } else { r.era });
            self.returned.push(*r);
        }
        self.keys.extend(b.by.map(|k| (k, self.era)));
        // (Said already, if the pages before are there.)
        let again = b.sum.is_some() && !self.in_gap(n - 1);
        for p in b.persons.iter().filter(|_| !again) {
            let count = self.souls.len();
            match self.souls.get_mut(p.number as usize) {
                // Only his name can be new, and his key if there was none:
                // he always has the same.
                Some(s) if s.label == p.label => {
                    let other = s.key.is_some() && p.key.is_some() && s.key != p.key;
                    s.key = s.key.or(p.key);
                    if s.name != p.name {
                        s.names
                            .insert(std::mem::replace(&mut s.name, p.name.clone()));
                    }
                    if other {
                        self.flaw("a player's signing key was swapped");
                    }
                }
                None if p.number as usize == count && count < MOST_SOULS => {
                    // (The first of that label, should somebody write it twice.)
                    self.index.entry(p.label).or_insert(p.number);
                    self.souls.push(Soul {
                        label: p.label,
                        key: p.key,
                        name: p.name.clone(),
                        ..Default::default()
                    });
                }
                _ => self.flaw("a player takes another one's place"),
            }
        }
        // What was there before the chain stands in its first entry only.
        let first = self.hashes.len() == 1;
        if !first && (!b.carry.is_empty() || !b.carry_scores.is_empty()) {
            self.flaw("totals were put in from outside");
        }
        if let (true, Some(n)) = (first, b.reset) {
            self.season = n;
        }
        for (n, c) in b.carry.iter().filter(|_| good && first) {
            if let Some(s) = self.soul(*n) {
                s.season.merge(&c.season);
                s.all.merge(&c.all);
                s.reset.merge(&c.reset);
            }
        }
        for (n, score) in b.carry_scores.iter().filter(|_| good && first) {
            if let Some(s) = self.soul(*n) {
                s.score = Some(*score);
            }
        }
        if let Some(p) = &b.page {
            self.turn(p, good);
        }
        if let Some(s) = &b.sum {
            self.total(b, s, before, good);
        }
        if let Some(n) = b.reset.filter(|_| !first) {
            self.season = n;
            for s in &mut self.souls {
                s.season = Record::default();
                s.reset = Stats::default();
                s.score = None;
            }
        }
        if let Some(n) = b.season {
            if n <= self.season {
                self.flaw("a season comes again");
            }
            self.season = n;
        }
        if let Some(n) = b.cleared {
            self.clears.push((self.hashes.len() as u32, n));
        }
        if let Some(s) = b.cleared.and_then(|n| self.soul(n)) {
            s.reset = Stats::default();
            s.score = None;
        }
    }

    fn flaw(&mut self, what: &str) {
        let n = self.hashes.len();
        self.flaws.push(format!("Entry {n}: {what}."));
        self.first_flaw.get_or_insert(n as u32);
    }

    fn turn(&mut self, p: &Page, good: bool) {
        let index = self.pages.len();
        self.lists |= p.deeds.is_some();
        if self.lists && p.deeds.is_none() && !p.did.is_empty() {
            self.flaw("it doesn't say what happened");
        }
        let counted = p.recount();
        if !counted {
            self.flaw("counted again from what happened, it comes to something else");
        }
        // (Older pages were never held to that.)
        let new = p.deeds.is_some();
        // (That one keeps count: always.)
        let too_much = self.too_much(p);
        let odd = p
            .impossible()
            .or_else(|| self.long_streak(p))
            .or(too_much)
            .filter(|_| new);
        if let Some(why) = odd {
            let n = self.hashes.len();
            if self.odd.len() < 20 {
                let what = format!("Entry {n}: impossible numbers: {why}.");
                self.run.odd.push(what.clone());
                self.odd.push(what);
            }
        }
        let good = good && counted;
        self.pages.push(PageInfo {
            deeds: p.deeds.clone().unwrap_or_default(),
            odd: odd.is_some(),
            time: p.time,
            entry: self.hashes.len() as u32,
            first: self.hashes.len() as u32,
            seconds: p.seconds.into(),
            now: p.season == self.season,
            full: p.did.clone(),
            total: None,
            here: p.here.clone(),
            signed: BTreeSet::new(),
            altered: !good,
            others: p.others,
            did: (p.did.iter())
                .map(|(n, r)| {
                    let (people, bots) = r.stats.kills();
                    (*n, people, bots, r.stats.deaths())
                })
                .collect(),
        });
        let hosts = p.here.iter().filter(|h| h.1);
        self.hosts.extend(hosts.map(|h| h.0));
        let (now, time) = (p.season == self.season, p.time);
        for (n, r) in p.did.iter().filter(|_| good) {
            let Some(s) = self.soul(*n) else {
                self.flaw("somebody nobody knows did something");
                continue;
            };
            s.seen = time;
            s.all.merge(r);
            if now {
                s.season.merge(r);
                s.reset.merge(&r.stats);
            }
        }
        for (n, score) in p.scores.iter().filter(|_| good && now) {
            if let Some(s) = self.soul(*n) {
                s.score = Some(*score);
                self.run.scores.insert(*n, *score);
            }
        }
        if let Some(o) = &mut self.open {
            o.seconds = o.seconds.saturating_add(p.seconds);
            for (n, r) in &p.did {
                o.sums.entry(*n).or_default().merge(&r.stats);
            }
        }
        if let Some(end) = &p.end {
            self.finish(end, index);
        }
        if let Some((kind, start)) = &p.begin {
            if self.open.is_some() {
                self.flaw("a match begins before the one before it ended");
            }
            self.open = Some(Open {
                kind: kind.clone(),
                start: *start,
                from: index + 1,
                begin: self.hashes.len() as u32,
                ..Default::default()
            });
        }
    }

    /// Many short pages must not add up to what one long one may not say.
    fn too_much(&mut self, p: &Page) -> Option<&'static str> {
        self.seconds = self.seconds.saturating_add(p.seconds.into());
        let now = self.seconds;
        let mut odd = false;
        for (n, r) in &p.did {
            let Some(s) = self.souls.get_mut(*n as usize) else {
                continue;
            };
            let since = now - std::mem::replace(&mut s.over_at, now);
            let st = &r.stats;
            let (a, b) = st.kills();
            let time = st.get(Number::Played);
            let time = time.saturating_add(st.get(Number::Watched));
            let grown = |had: u64, more: u64, a_second: u64| {
                let all = had.saturating_add(more);
                all.saturating_sub(since.saturating_mul(a_second))
            };
            s.over = (
                grown(s.over.0, time, 100),
                grown(s.over.1, st.deaths(), 1),
                grown(s.over.2, a.saturating_add(b), 50),
            );
            odd |= s.over.0 > 400 || s.over.1 > 10 || s.over.2 > 500;
        }
        odd.then_some("more time, deaths or kills than there was time for")
    }

    /// Nobody kills more in a row than he ever killed.
    fn long_streak(&self, p: &Page) -> Option<&'static str> {
        let long = p.did.iter().any(|(n, r)| {
            let before = self.souls.get(*n as usize).map(|s| s.all.stats.kills());
            let (a, b) = before.unwrap_or_default();
            let (c, d) = r.stats.kills();
            let all = a.saturating_add(b).saturating_add(c).saturating_add(d);
            r.stats.get(Number::Streak) > all
        });
        long.then_some("more kills in a row than kills")
    }

    /// What happened in a match, in words, with the seconds since it began.
    pub fn story(&self, m: &Played) -> Vec<(u32, String)> {
        let pages = self.pages.get(m.from..=m.to).unwrap_or_default();
        let name = |p: &Party<u32>| match p {
            Party::Person(n) => {
                (self.souls.get(*n as usize)).map_or_else(String::new, |s| s.name.clone())
            }
            Party::Bot(n) => format!("{n} (b)"),
            Party::Other(n) if n.is_empty() => "somebody".into(),
            Party::Other(n) => n.clone(),
        };
        let flags = |n: &u32| match n {
            1 => "a flag".to_owned(),
            n => format!("{n} flags"),
        };
        let words = |w: &What<u32>| match w {
            What::Kill { dead, by, .. } if dead == by => format!("{} killed himself", name(dead)),
            What::Kill { dead, by, weapon } => {
                let with = weapon.and_then(|w| WEAPONS.get(w as usize));
                let with = with.map_or(String::new(), |w| format!(" ({w})"));
                format!("{} killed {}{with}", name(by), name(dead))
            }
            What::Took {
                who,
                count,
                won: true,
            } => format!("{} won {} with that kill", name(who), flags(count)),
            What::Took { who, count, .. } => format!("{} took {}", name(who), flags(count)),
            What::Dropped { who, count } => format!("{} dropped {}", name(who), flags(count)),
            What::Claimed { who } => format!("{} claimed a flag", name(who)),
            What::Tag { who } => format!("{} touched the warp-in tile", name(who)),
            What::Told(t) => t.clone(),
        };
        let all = pages.iter().flat_map(|p| &p.deeds);
        all.map(|d| (d.at, words(&d.what))).collect()
    }

    fn finish(&mut self, end: &End, to: usize) {
        let Some(o) = self.open.take() else {
            return self.flaw("a match ends that never began");
        };
        let m = match end {
            End::Match(m) => m,
            End::Dropped => {
                let kills = |s: &Stats| s.get(Number::KillsPeople) + s.get(Number::KillsBots) > 0;
                let played = o.sums.values().any(|s| s.get(Number::Played) > 0);
                // (Times are told a little apart from what was done.)
                if played && (o.seconds > SHORT + 2 || o.sums.values().any(kills)) {
                    self.flaw("a match was left out");
                }
                return;
            }
        };
        self.entrants += m.entrants.len();
        if self.entrants > MOST_ENTRANTS {
            return self.flaw("more matches and players than there can be");
        }
        // Its table must be what its pages say.
        let table: BTreeMap<Id, &Stats> = (m.entrants.iter())
            .filter_map(|e| Some((e.key?, &e.stats)))
            .collect();
        let of_pages: BTreeMap<Id, &Stats> = (o.sums.iter())
            .filter(|(_, s)| !s.is_empty())
            .filter_map(|(n, s)| Some((self.souls.get(*n as usize)?.label, s)))
            .collect();
        // With the names they had here.
        let named = |e: &crate::records::Entrant| {
            let Some(k) = e.key else { return true };
            let s = self.souls.iter().find(|s| s.label == k);
            s.is_some_and(|s| s.name == e.name || s.names.contains(&e.name))
        };
        let named = m.entrants.iter().all(named);
        let altered =
            !named || table != of_pages || m.head.kind != o.kind || m.head.start != o.start;
        if altered {
            self.flaw("a match's table isn't what its pages say");
        }
        self.matches.push(Played {
            game: m.clone(),
            odd: self.pages[o.from.min(to)..=to].iter().any(|p| p.odd),
            from: o.from,
            to,
            begin: o.begin,
            end: self.hashes.len() as u32,
            altered,
        });
    }

    /// The match that is on, for one that was broken off: what its pages
    /// say of it.
    pub fn broken_off(&self, version: &str) -> Option<Match> {
        let o = self.open.as_ref()?;
        let mut m = Match::default();
        for (n, s) in &o.sums {
            if let Some(soul) = self.souls.get(*n as usize).filter(|_| !s.is_empty()) {
                m.entrants.push(crate::records::Entrant {
                    key: Some(soul.label),
                    name: soul.name.clone(),
                    stats: s.clone(),
                    ..Default::default()
                });
            }
        }
        m.head.kind.clone_from(&o.kind);
        m.head.start = o.start;
        m.head.seconds = o.seconds;
        m.head.version = version.into();
        m.head.result = "broken off".into();
        let played = m.entrants.iter();
        m.head.people = played.filter(|e| e.stats.get(Number::Played) > 0).count() as u32;
        (m.head.people > 0).then_some(m)
    }

    /// How sure a match is: over all its pages, by those who were there
    /// besides the host.
    pub fn mark(&self, m: &Played) -> Mark {
        let Some(pages) = self.pages.get(m.from..=m.to) else {
            return Mark::Altered;
        };
        if m.altered || pages.iter().any(|p| p.altered) {
            return Mark::Altered;
        }
        if m.odd {
            return Mark::Odd;
        }
        let (mut any, mut all) = (false, true);
        for (i, p) in pages.iter().enumerate() {
            let here = self.there(p, m);
            // (None of those pages were of this match.)
            if p.total.is_some() && here.is_empty() {
                continue;
            }
            all &= !p.total.as_ref().is_some_and(|t| t.alone.contains(&m.begin));
            let others: Vec<u32> = here.iter().map(|h| h.0).collect();
            let others: Vec<u32> = others
                .into_iter()
                .filter(|n| !self.hosts.contains(n))
                .collect();
            let signed = others.iter().filter(|n| self.agreed(p, m, **n)).count();
            any |= signed > 0;
            // The end says who won: somebody must have seen that.
            let end = i + 1 == pages.len();
            all &= signed == others.len()
                && (signed > 0 || p.did.is_empty() && !end)
                && p.others == 0
                && here.iter().filter(|h| self.hosts.contains(&h.0)).count() < 2;
        }
        match (any, all) {
            (true, true) => Mark::Everyone,
            (true, false) => Mark::Few,
            _ => Mark::Nobody,
        }
    }

    /// Who was there on that page of a match (whoever was the host once
    /// doesn't count as another one, whatever a page says of him).
    fn there(&self, p: &PageInfo, m: &Played) -> Vec<(u32, bool)> {
        match &p.total {
            None => p.here.clone(),
            Some(t) => {
                let during = |w: &&Was| w.last > m.begin && w.first <= m.end;
                let all = t.here.iter().filter(|(_, w)| during(w));
                all.map(|(n, w)| (*n, w.host)).collect()
            }
        }
    }

    fn agreed(&self, p: &PageInfo, m: &Played, who: u32) -> bool {
        match &p.total {
            None => p.signed.contains(&who),
            Some(t) => self.vouched(p, t) && t.agreed(who, m.begin + 1, m.end),
        }
    }

    /// Those on a page besides the host. (Whoever was the host once doesn't
    /// count, whatever a page says of him.)
    fn others(&self, p: &PageInfo) -> Vec<u32> {
        let all = p.here.iter().map(|h| h.0);
        all.filter(|n| !self.hosts.contains(n)).collect()
    }

    /// Whether for every time anybody besides the host was there one of them
    /// agreed.
    fn covered(&self, t: &Total) -> bool {
        let others = |n: &u32| !self.hosts.contains(n);
        let mut good: Vec<(u32, u32)> = (t.agreed.iter().filter(|a| others(&a.0)))
            .filter_map(|a| {
                let w = t.here.get(&a.0)?;
                Some((a.1.max(w.first), a.2.min(w.last)))
            })
            .collect();
        good.sort_unstable();
        let all = t.here.iter().filter(|h| others(h.0));
        all.map(|h| h.1).all(|w| {
            let mut at = w.first;
            for (a, b) in &good {
                if *a <= at && *b >= at {
                    at = b.saturating_add(1);
                }
            }
            at > w.last
        })
    }

    /// Totals nobody but the host signed are his word only, whatever was
    /// signed before.
    fn vouched(&self, p: &PageInfo, t: &Total) -> bool {
        let mut all = t.agreed.iter();
        all.any(|a| a.2 >= p.entry && !self.hosts.contains(&a.0))
    }

    /// Kills on people and on bots that somebody besides the host
    /// confirmed, by player.
    pub fn sure(&self) -> Vec<(u64, u64)> {
        let mut out = vec![(0u64, 0u64); self.souls.len()];
        for p in self.pages.iter().filter(|p| !p.altered) {
            let sure = match &p.total {
                None => p.signed.iter().any(|n| !self.hosts.contains(n)),
                // (If at every moment somebody was there who did.)
                Some(t) => self.vouched(p, t) && self.covered(t),
            };
            if sure {
                for (n, people, bots, _) in &p.did {
                    // (What the host did alone nobody saw.)
                    let alone = p.total.as_ref().and_then(|t| t.unseen.get(n));
                    let (a, b) = alone.copied().unwrap_or_default();
                    let (people, bots) = (people.saturating_sub(a), bots.saturating_sub(b));
                    if let Some(o) = out.get_mut(*n as usize) {
                        *o = (o.0.saturating_add(people), o.1.saturating_add(bots));
                    }
                }
            }
        }
        out
    }

    /// Whether more stands there of player `who` between entries `after` and
    /// `until`, when he was away, than what he had done before he left:
    /// `rest` at most (kills on people and bots, deaths). If he doesn't know
    /// that: whether there is anything but on the pages right after.
    pub fn while_away(
        &self,
        who: u32,
        after: u32,
        until: u32,
        rest: Option<(u64, u64, u64)>,
    ) -> bool {
        let (mut first, mut sum) = (None, (0u64, 0u64, 0u64));
        for p in &self.pages {
            // (Totals that he knows a part of say nothing about that.)
            if p.first <= after || p.entry > until {
                continue;
            }
            first.get_or_insert(p.total.as_ref().map_or(p.time, |t| t.since));
            for d in p.did.iter().filter(|d| d.0 == who) {
                // (The beacon waits half a minute for one who is silent.)
                let late = p.time.saturating_sub(first.unwrap_or(p.time)) > 90;
                if rest.is_none() && late && (d.1, d.2, d.3) != (0, 0, 0) {
                    return true;
                }
                sum.0 = sum.0.saturating_add(d.1);
                sum.1 = sum.1.saturating_add(d.2);
                sum.2 = sum.2.saturating_add(d.3);
            }
        }
        // (His own reset may have been on its way when he left.)
        let mut clears = self.clears.iter();
        rest.is_some_and(|r| sum.0 > r.0 || sum.1 > r.1 || sum.2 > r.2)
            || clears.any(|c| c.1 == who && c.0 > after + 20 && c.0 <= until)
    }

    pub fn marks(&self) -> BTreeMap<u32, Mark> {
        let all = self.matches.iter();
        all.map(|m| (m.game.head.number, self.mark(m))).collect()
    }

    pub fn a_match(&self, number: u32) -> Option<&Played> {
        let all = self.matches.iter();
        all.rev().find(|m| m.game.head.number == number)
    }

    /// Who confirmed a match on all its pages he was there for, and who
    /// was there and didn't.
    pub fn signers(&self, m: &Played) -> (Vec<&str>, Vec<&str>) {
        let pages = self.pages.get(m.from..=m.to).unwrap_or_default();
        let mut who: BTreeMap<u32, bool> = BTreeMap::new();
        for p in pages {
            let here = self.there(p, m).into_iter().map(|h| h.0);
            for n in here.filter(|n| !self.hosts.contains(n)) {
                *who.entry(n).or_insert(true) &= self.agreed(p, m, n);
            }
        }
        let name = |n: &u32| self.souls.get(*n as usize).map(|s| &s.name[..]);
        let these = |did: bool| {
            (who.iter().filter(|w| *w.1 == did))
                .filter_map(|w| name(w.0))
                .collect()
        };
        (these(true), these(false))
    }

    /// A chain's file, checked and added up; also how much of it is whole.
    /// `None`: not a chain.
    pub fn read(text: &str) -> Option<(Chain, usize)> {
        let (chain, raw, whole) = split(text)?;
        let mut bad: BTreeMap<u32, &'static str> = BTreeMap::new();
        let mut c = Chain::new(chain);
        let mut blocks = Vec::with_capacity(raw.len());
        // By player and key: what he signed.
        let mut sigs: BTreeMap<(u32, Id), Vec<Sig>> = BTreeMap::new();
        let mut keys: BTreeMap<u32, Id> = BTreeMap::new();
        let mut old: Vec<Sig> = Vec::new();
        let mut skipped: BTreeMap<u32, (u32, u32, Hash)> = BTreeMap::new();
        for r in &raw {
            let digest = net::cert::sha256(r.text.as_bytes());
            let block = Block::read(r.text);
            let unread = block.is_none();
            let block = block.unwrap_or_default();
            // Entries that are left out: the totals after them must stand
            // for them, and for no others.
            let mut wrong_gap = false;
            if let Some((a, b, hash)) = r.gap {
                let next = c.hashes.len() as u32 + 1;
                let s = block.sum.as_ref().filter(|s| {
                    a == next && s.stands_for(a, b, &hash) && c.hash_at(s.from) == Some(s.hash)
                });
                match s {
                    Some(s) => {
                        c.skip(a, b, hash, s);
                        skipped.insert(b + 1, (a, b, hash));
                    }
                    None => wrong_gap = true,
                }
            }
            let n = c.hashes.len() as u32 + 1;
            if r.number != n || wrong_gap {
                bad.insert(n, "entries before it were taken out or put in");
            } else if link(&c.head, &digest) != r.hash {
                bad.insert(n, "it was changed");
            }
            if unread {
                bad.entry(n).or_insert("it can't be read");
            }
            for p in &block.persons {
                if let Some(k) = p.key {
                    keys.entry(p.number).or_insert(k);
                }
            }
            // Signatures from what is left out bring what they are under.
            for (s, hash) in block.sum.iter().flat_map(|s| &s.sigs) {
                let good = keys.get(&s.who).is_some_and(|k| {
                    let fits = s.page < n && s.from <= s.page && c.holds(s.page, hash);
                    fits && signed(k, &c.id, hash, s.from, &s.sig)
                });
                if !good {
                    bad.entry(n).or_insert("a signature that can't be");
                } else if skipped.contains_key(&n) {
                    old.push(*s);
                }
            }
            for s in &block.sigs {
                match keys.get(&s.who) {
                    // (Nobody signs what isn't written yet.)
                    Some(_) if s.page >= n || s.from > s.page => {
                        bad.insert(n, "a signature that can't be");
                    }
                    Some(k) => sigs.entry((s.who, *k)).or_default().push(*s),
                    None => {
                        bad.insert(n, "a signature of nobody");
                    }
                }
            }
            c.digests.push(digest);
            c.hashes.push(r.hash);
            c.head = r.hash;
            blocks.push((n, r, block));
        }
        for ((_, key), list) in &sigs {
            let good = |s: &Sig| {
                let hash = c.hash_at(s.page);
                hash.is_some_and(|h| signed(key, &c.id, &h, s.from, &s.sig))
            };
            for one in list.iter().filter(|s| !good(s)) {
                bad.entry(one.page).or_insert(
                    "a player's signature doesn't fit: it, or one before it, was changed",
                );
            }
        }
        // Now what it adds up to, without what was altered.
        let mut out = Chain::new(chain);
        for (n, r, b) in &blocks {
            let (i, why) = (*n as usize - 1, bad.get(n));
            if let (Some((first, last, hash)), Some(s)) = (skipped.get(n), &b.sum) {
                out.skip(*first, *last, *hash, s);
                out.totals.insert(*n, (*hash, r.text.to_owned()));
            }
            out.push(b, c.digests[i], c.hashes[i], why.is_none());
            if let Some(why) = why {
                out.flaw(why);
            }
        }
        // (What doesn't fit confirms nothing: its pages are altered.)
        for s in sigs.values().flatten().chain(&old) {
            out.confirm(s);
        }
        Some((out, whole))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use net::player::{ChainKey, Key};

    pub fn key(name: &str) -> Key {
        // (A folder for each: tests run side by side.)
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("sse-chain-{name}-{}-{n}", std::process::id()));
        let k = Key::load_or_make(&d).unwrap();
        let _ = std::fs::remove_dir_all(d);
        k
    }

    fn did(kills: u64) -> Record<u32> {
        let mut r = Record::default();
        r.stats.add(Number::KillsPeople, kills);
        r.stats.add(Number::Played, 100);
        r
    }

    struct Made {
        chain: Chain,
        text: String,
        /// The host, Ann, Bob.
        keys: [ChainKey; 3],
    }

    impl Made {
        fn add(&mut self, b: &Block) -> u32 {
            self.text += &self.chain.add(b);
            self.chain.head().0
        }

        fn page(&mut self, kills: u64, end: Option<&str>, begin: bool) -> u32 {
            let mut p = Page {
                time: 1000 + 60 * u64::from(self.chain.head().0),
                seconds: 30,
                here: vec![(0, true), (1, false), (2, false)],
                did: [(0, did(1)), (1, did(kills))].into(),
                begin: begin.then(|| ("Duel".into(), 7)),
                ..Default::default()
            };
            if let Some(result) = end {
                let mut m = self.chain.broken_off("v").unwrap_or_default();
                for (n, r) in &p.did {
                    let label = self.chain.souls[*n as usize].label;
                    match m.entrants.iter_mut().find(|e| e.key == Some(label)) {
                        Some(e) => e.stats.merge(&r.stats),
                        None => m.entrants.push(crate::records::Entrant {
                            key: Some(label),
                            name: self.chain.souls[*n as usize].name.clone(),
                            stats: r.stats.clone(),
                            ..Default::default()
                        }),
                    }
                }
                m.head.kind = "Duel".into();
                m.head.start = 7;
                m.head.result = result.into();
                m.head.number = self.chain.matches.len() as u32 + 1;
                p.end = Some(End::Match(m));
            }
            self.add(&Block {
                page: Some(p),
                ..Default::default()
            })
        }

        fn sign(&mut self, page: u32, who: &[u32]) {
            let hash = self.chain.hash_at(page).unwrap();
            let sigs = who.iter();
            let b = Block {
                sigs: sigs
                    .map(|w| Sig {
                        page,
                        who: *w,
                        from: page,
                        sig: self.keys[*w as usize].sign(&hash, page),
                    })
                    .collect(),
                ..Default::default()
            };
            self.add(&b);
        }
    }

    /// The host, Ann and Bob are there.
    fn begun() -> Made {
        let id = [9; 32];
        let keys = ["host", "ann", "bob"].map(|n| key(n).for_chain(&id));
        let chain = Chain::new(id);
        let mut m = Made {
            text: chain.first_line(),
            chain,
            keys,
        };
        let persons = (0..3).map(|n| PersonLine {
            number: n,
            label: [n as u8; 32],
            key: Some(m.keys[n as usize].id()),
            name: ["Host", "Ann", "Bob"][n as usize].into(),
        });
        let b = Block {
            arena: Some(("n1".into(), "duel".into())),
            persons: persons.collect(),
            ..Default::default()
        };
        m.add(&b);
        m
    }

    /// Three matches of two pages: signed by all, by some, by nobody but
    /// the host.
    fn made() -> Made {
        let mut m = begun();
        m.page(0, None, true);
        for who in [&[0, 1, 2][..], &[0, 1], &[0]] {
            for end in [None, Some("won")] {
                let p = m.page(2, end, false);
                m.sign(p, who);
            }
            m.page(0, None, true);
        }
        m
    }

    fn marks(c: &Chain) -> Vec<Mark> {
        c.marks().into_values().collect()
    }

    use Mark::*;

    #[test]
    fn a_chain_is_read_as_it_was_written() {
        let m = made();
        {
            let (c, whole) = Chain::read(&m.text).unwrap();
            assert_eq!(whole, m.text.len());
            assert_eq!(c.flaws, [""; 0]);
            assert_eq!(c.head(), m.chain.head());
            assert_eq!(c.souls, m.chain.souls);
            assert_eq!(c.souls[1].all.stats.get(Number::KillsPeople), 12);
            assert_eq!(marks(&c), [Everyone, Few, Nobody]);
            assert_eq!(marks(&c), marks(&m.chain));
            let one = c.a_match(2).unwrap();
            assert_eq!(c.signers(one), (vec!["Ann"], vec!["Bob"]));
        }
        // Cut off in the middle of an entry: that one never was.
        let (c, whole) = Chain::read(&m.text[..m.text.len() - 9]).unwrap();
        assert!(c.flaws.is_empty() && whole < m.text.len());
        assert_eq!(c.head().0, m.chain.head().0 - 1);
        assert!(Chain::read("junk").is_none());
    }

    #[test]
    fn a_file_cut_off_at_its_start() {
        let text = made().text;
        for n in [0, 5, 30, 200] {
            assert!(hardly_begun(&text.as_bytes()[..n]), "{n}");
        }
        assert!(hardly_begun(&[0; 4096]) && !hardly_begun(b"junk"));
        assert!(!hardly_begun(text.as_bytes()));
    }

    #[test]
    fn a_changed_number_shows() {
        let m = made();
        // Simply edited: that match alone is altered, and counts no more.
        let kills = "did\t1\tkills=2 played=100\n";
        let at = m.text.find(kills).unwrap();
        let edited = [
            &m.text[..at],
            "did\t1\tkills=9 played=100\n",
            &m.text[at + kills.len()..],
        ]
        .concat();
        let (c, _) = Chain::read(&edited).unwrap();
        assert_eq!(marks(&c), [Altered, Few, Nobody]);
        assert_eq!(c.souls[1].all.stats.get(Number::KillsPeople), 10);
        assert!(
            c.flaws.iter().any(|f| f.contains("changed")),
            "{:?}",
            c.flaws
        );

        // By somebody clever, who makes all fingerprints anew: then no
        // signature after it fits any more.
        let again = again(&edited);
        {
            let (c, _) = Chain::read(&again).unwrap();
            assert_eq!(marks(&c)[..2], [Altered, Altered]);
        }
        // Who saw the real one knows at once.
        let (n, real) = m.chain.head();
        let (c, _) = Chain::read(&again).unwrap();
        assert_ne!(c.hash_at(n), Some(real));
    }

    /// All fingerprints made anew.
    fn again(text: &str) -> String {
        let (id, raw, _) = split(text).unwrap();
        let mut c = Chain::new(id);
        let mut out = c.first_line();
        for r in raw {
            let digest = net::cert::sha256(r.text.as_bytes());
            c.head = link(&c.head, &digest);
            c.hashes.push(c.head);
            out += &format!("{}=\t{}\t{}\n", r.text, c.hashes.len(), hex(&c.head));
        }
        out
    }

    #[test]
    fn a_missing_entry_shows() {
        let m = made();
        let (id, raw, _) = split(&m.text).unwrap();
        let line = |r: &Raw| format!("{}=\t{}\t{}\n", r.text, r.number, hex(&r.hash));
        for gone in 1..raw.len() - 1 {
            let some = raw.iter().enumerate().filter(|(i, _)| *i != gone);
            let text: String = some.map(|(_, r)| line(r)).collect();
            let text = Chain::new(id).first_line() + &text;
            let (c, _) = Chain::read(&text).unwrap();
            assert!(!c.flaws.is_empty(), "entry {gone}");
            // Renumbered and made anew as well.
            let (c, _) = Chain::read(&again(&text)).unwrap();
            let last_signed = raw.iter().rposition(|r| r.text.contains("sig\t")).unwrap();
            if gone < last_signed {
                assert!(!c.flaws.is_empty(), "entry {gone}, made anew");
            }
        }
    }

    #[test]
    fn false_signatures_and_tables_show() {
        let m = made();
        // Bob's signature under the match he didn't sign, made up.
        let at = m.text.find("sig\t").unwrap();
        let line = m.text[at..].lines().nth(2).unwrap();
        let theirs = line.split('\t').nth(4).unwrap();
        let mut c = m.chain.clone();
        let mut text = m.text.clone();
        text += &c.add(&Block {
            sigs: vec![Sig {
                page: 8,
                who: 2,
                from: 8,
                sig: proof(theirs).unwrap(),
            }],
            ..Default::default()
        });
        let (c, _) = Chain::read(&text).unwrap();
        assert!(
            c.flaws.iter().any(|f| f.contains("signature")),
            "{:?}",
            c.flaws
        );
        assert!(!marks(&c).contains(&Everyone) || marks(&c)[1] == Altered);

        // A table that isn't what the pages say.
        let mut made = self::made();
        let mut game = made.chain.broken_off("v").unwrap_or_default();
        game.head.kind = "Duel".into();
        game.head.start = 7;
        game.head.number = 4;
        game.entrants.push(crate::records::Entrant {
            key: Some([1; 32]),
            stats: did(50).stats,
            ..Default::default()
        });
        made.add(&Block {
            page: Some(Page {
                end: Some(End::Match(game)),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert_eq!(marks(&made.chain)[3], Altered);
        // One left out although something happened in it.
        made.page(1, None, true);
        made.page(1, None, false);
        made.add(&Block {
            page: Some(Page {
                end: Some(End::Dropped),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert!(made.chain.flaws.last().unwrap().contains("left out"));
    }

    /// Added behind the last entry with a text editor and right
    /// fingerprints: it proves nothing.
    #[test]
    fn a_forged_end_isnt_confirmed() {
        // A match whose end nobody saw.
        let mut m = made();
        let p = m.page(2, None, false);
        m.sign(p, &[0, 1, 2]);
        let mut game = m.chain.broken_off("v").unwrap();
        game.head.number = 4;
        game.head.result = "Freq 0 won".into();
        let end = |game: Match| Block {
            page: Some(Page {
                end: Some(End::Match(game)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut c = m.chain.clone();
        c.add(&end(game.clone()));
        assert_eq!(marks(&c)[3], Few);
        // Other names in its table.
        game.entrants[0].name = "Zed".into();
        let mut c = m.chain.clone();
        c.add(&end(game));
        assert_eq!(marks(&c)[3], Altered);
        // Somebody without a record was there; or another one is the host
        // all of a sudden.
        for here in [
            vec![(0, true), (1, false)],
            vec![(0, false), (1, true), (2, false)],
        ] {
            let mut m = made();
            let mut last = 0;
            for _ in 0..1 {
                let stats = m.chain.broken_off("v");
                assert!(stats.is_none());
                last = m.add(&Block {
                    page: Some(Page {
                        others: u32::from(here.len() == 2),
                        here: here.clone(),
                        end: Some(End::Match(Match {
                            head: crate::records::Head {
                                kind: "Duel".into(),
                                start: 7,
                                number: 4,
                                ..Default::default()
                            },
                            ..Default::default()
                        })),
                        ..Default::default()
                    }),
                    ..Default::default()
                });
            }
            m.sign(last, &[0, 1, 2]);
            assert_ne!(marks(&m.chain)[3], Everyone, "{here:?}");
        }
        // Somebody's deeds while he was away.
        let n = m.chain.head().0;
        let none = Some((0, 0, 0));
        assert!(!m.chain.while_away(1, n, n + 9, none));
        m.page(3, None, false);
        assert!(m.chain.while_away(1, n, n + 9, none));
        assert!(!m.chain.while_away(1, n, n + 9, Some((3, 0, 0))));
        assert!(!m.chain.while_away(1, n, n + 9, None));
        for _ in 0..3 {
            m.page(1, None, false);
        }
        assert!(m.chain.while_away(1, n, n + 9, None), "long after");
    }

    #[test]
    fn pages_are_counted_again_from_what_happened() {
        let kill = |dead, by, weapon| Deed {
            at: 5,
            what: What::Kill { dead, by, weapon },
        };
        let (ann, bob) = (Party::Person(1), Party::Person(2));
        let bot = Party::Bot("Anvil".into());
        let mut a = did(2);
        a.stats.add(Number::KillsBots, 1);
        a.stats.add(Number::FlagsTaken, 3);
        a.beaten.insert(2, 2);
        let mut b = Record::default();
        b.stats.add(Number::DeathsPeople, 2);
        b.stats.add(Number::DeathsOwn, 1);
        let page = Page {
            seconds: 30,
            here: vec![(0, true), (1, false), (2, false)],
            did: [(1, a), (2, b)].into(),
            deeds: Some(vec![
                kill(bob.clone(), ann.clone(), Some(1)),
                kill(bob.clone(), ann.clone(), None),
                kill(bot, ann.clone(), Some(0)),
                kill(bob.clone(), bob.clone(), None),
                Deed {
                    at: 7,
                    what: What::Took {
                        who: ann.clone(),
                        count: 3,
                        won: false,
                    },
                },
                Deed {
                    at: 9,
                    what: What::Told("Freq 0 won the round".into()),
                },
            ]),
            ..Default::default()
        };
        assert!(page.recount());
        let block = Block {
            page: Some(page.clone()),
            ..Default::default()
        };
        assert_eq!(Block::read(&block.write()), Some(block.clone()));
        // Another killer, one more kill, one less flag: it doesn't add up.
        let lies: [fn(&mut Page); 4] = [
            |p| p.did.get_mut(&1).unwrap().stats.add(Number::KillsPeople, 1),
            |p| {
                drop(
                    p.deeds
                        .as_mut()
                        .unwrap()
                        .pop()
                        .and(p.deeds.as_mut().unwrap().pop()),
                )
            },
            |p| drop(p.deeds.as_mut().unwrap().remove(1)),
            |p| {
                p.did.get_mut(&1).unwrap().beaten.insert(2, 3);
            },
        ];
        for (i, lie) in lies.iter().enumerate() {
            let mut p = page.clone();
            lie(&mut p);
            assert!(!p.recount(), "{i}");
            let mut m = made();
            m.add(&block);
            let kills = m.chain.souls[1].all.stats.get(Number::KillsPeople);
            m.add(&Block {
                page: Some(p),
                ..Default::default()
            });
            assert!(m.chain.flaws[0].contains("counted again"));
            let now = m.chain.souls[1].all.stats.get(Number::KillsPeople);
            assert_eq!(kills, now, "it doesn't count");
        }
        // Left out altogether, once they are written down.
        let mut m = made();
        m.add(&block);
        m.page(1, None, false);
        assert!(m.chain.flaws[0].contains("doesn't say what happened"));
    }

    #[test]
    fn impossible_numbers_are_odd() {
        let lies = [
            (Number::Played, 5000),
            (Number::TimeShip1, 200),
            (Number::FlagTime, 200),
            (Number::CrownTime, 200),
            (Number::CrownKills, 5),
            (Number::CrownKillsBots, 5),
            (Number::CrownedKills, 5),
            (Number::KillsShip1, 5),
            (Number::WithBomb, 5),
            (Number::Streak, 500),
            (Number::DeathsBots, 40),
            (Number::KillsBots, 1800),
        ];
        for (n, v) in lies {
            let mut m = made();
            // (Of what goes on at the end of `made`.)
            let mut p = Page {
                seconds: 30,
                here: vec![(0, true), (1, false), (2, false)],
                did: [(0, did(0)), (1, did(0))].into(),
                ..Default::default()
            };
            p.did.get_mut(&1).unwrap().stats.add(n, v);
            // (Told in as many words, so that they add up.)
            let (me, bot) = (Party::Person(1), Party::Bot("Anvil".into()));
            let kill = |dead: &Party<u32>, by: &Party<u32>| Deed {
                at: 1,
                what: What::Kill {
                    dead: dead.clone(),
                    by: by.clone(),
                    weapon: None,
                },
            };
            p.deeds = Some(match n {
                Number::DeathsBots => vec![kill(&me, &bot); v as usize],
                Number::KillsBots => vec![kill(&bot, &me); v as usize],
                _ => Vec::new(),
            });
            m.add(&Block {
                page: Some(p),
                ..Default::default()
            });
            m.page(1, Some("won"), false);
            assert_eq!(marks(&m.chain)[3], Odd, "{n:?}");
            assert!(m.chain.odd[0].contains("impossible"), "{n:?}");
            // (Nobody altered it.)
            assert!(!m.chain.flaws.iter().any(|f| f.contains("impossible")));
        }
    }

    /// An evening: Ann and Bob play three matches, all of it signed; Bob
    /// goes in the middle, after totals that both sign. Then the end.
    fn an_evening() -> Made {
        let mut m = begun();
        let first = m.chain.head().0 + 1;
        m.page(1, None, true);
        m.page(1, Some("won"), true);
        m.page(3, Some("won"), true);
        m.page(2, None, false);
        let sum = |m: &mut Made| {
            let b = m.chain.sum_up().unwrap();
            m.add(&b)
        };
        let n = sum(&mut m);
        let sign = |m: &mut Made, from: u32, page: u32, who: &[u32]| {
            let hash = m.chain.hash_at(page).unwrap();
            let one = |w: &u32| Sig {
                page,
                who: *w,
                from,
                sig: m.keys[*w as usize].sign(&hash, from),
            };
            let sigs = who.iter().map(one).collect();
            m.add(&Block {
                sigs,
                ..Default::default()
            });
        };
        sign(&mut m, first, n, &[0, 1, 2]);
        m.page(4, None, false);
        m.page(2, Some("won"), false);
        let n = sum(&mut m);
        sign(&mut m, first, n, &[0, 1]);
        m
    }

    fn same(a: &Chain, b: &Chain) {
        assert_eq!((&a.flaws, &b.flaws), (&vec![], &vec![]));
        assert!(a.souls == b.souls);
        assert_eq!((a.head(), a.season), (b.head(), b.season));
        let games =
            |c: &Chain| -> Vec<Match> { c.matches.iter().map(|m| m.game.clone()).collect() };
        assert_eq!(games(a), games(b));
        assert_eq!((&a.keys, a.is_open()), (&b.keys, b.is_open()));
    }

    /// The details go; everything else stays as it was, and the record goes
    /// on.
    #[test]
    fn totals_take_the_place_of_pages() {
        let mut m = an_evening();
        let (full, _) = Chain::read(&m.text).unwrap();
        same(&full, &m.chain);
        let short = Chain::shrink(&m.text, None).unwrap();
        assert!(short.len() < m.text.len() && !short.contains("\npage\t"));
        let (c, whole) = Chain::read(&short).unwrap();
        assert_eq!(whole, short.len());
        same(&c, &m.chain);
        assert_eq!(
            Chain::shrink(&short, None),
            None,
            "nothing more to leave out"
        );
        // The matches of the evening: Bob wasn't there for all of the last.
        assert_eq!(marks(&c), [Everyone, Everyone, Few]);
        assert_eq!(marks(&full), [Everyone, Everyone, Few]);
        let last = c.a_match(3).unwrap();
        assert_eq!(c.signers(last), (vec!["Ann"], vec!["Bob"]));
        assert_eq!(c.host(), Some("Host"));
        // Both know each other's entries, and what is new.
        let n = m.chain.head().0;
        assert_eq!((c.common(&full), full.common(&c)), (n, n));
        for k in 1..=n {
            assert!(c.holds(k, &full.hash_at(k).unwrap()), "{k}");
            assert!(!c.holds(k, &[3; 32]));
        }
        // From any entry one can see that both go on from there.
        for c in [&c, &full] {
            for k in 0..=n {
                let from = (k, full.hash_at(k).unwrap());
                assert_eq!(follow(from, &c.proof_after(k, n)), Some(full.head()), "{k}");
                if k > 0 {
                    assert_ne!(
                        follow((k, [3; 32]), &c.proof_after(k, n)),
                        Some(full.head())
                    );
                }
            }
        }
        // It goes on after it, open match, signatures and all.
        let mut both = [m.chain.clone(), c.clone()];
        let mut texts = [m.text.clone(), short];
        m.page(0, None, true);
        for (c, t) in both.iter_mut().zip(&mut texts) {
            let id = c.id;
            let mut other = Made {
                chain: std::mem::take(c),
                text: std::mem::take(t),
                keys: ["host", "ann", "bob"].map(|n| key(n).for_chain(&id)),
            };
            other.page(0, None, true);
            other.page(2, None, false);
            let b = other.chain.sum_up().unwrap();
            other.add(&b);
            other.page(2, Some("won"), false);
            let b = other.chain.sum_up().unwrap();
            other.add(&b);
            (*c, *t) = (other.chain, other.text);
        }
        assert_eq!(both[0].head(), both[1].head());
        for t in &texts {
            let (a, _) = Chain::read(&Chain::shrink(t, None).unwrap()).unwrap();
            same(&a, &both[0]);
            assert_eq!(a.matches.len(), 4);
        }
        // An entry somebody needs stays, with all around it.
        let kept = Chain::shrink(&m.text, Some(n - 3)).unwrap();
        assert!(Chain::up_to(&kept, n - 3).is_some());
    }

    /// Totals the host makes up, before the details go and after.
    #[test]
    fn false_totals_show() {
        let m = an_evening();
        // In the entry itself, with the pages there: whoever counts sees it.
        let mut c = m.chain.clone();
        let mut chain = made();
        chain.page(1, Some("won"), false);
        let mut b = chain.chain.sum_up().unwrap();
        let ann = |b: &mut Block| {
            let s = b.sum.as_mut().unwrap().did.get_mut(&1).unwrap();
            s.stats.add(Number::KillsPeople, 1);
        };
        ann(&mut b);
        assert!(!chain.chain.hear(&b.write()));
        assert!(chain.chain.flaws[0].contains("totals"));
        // Afterwards, without them: her signature doesn't fit any more.
        let short = Chain::shrink(&m.text, None).unwrap();
        let at = short.rfind("total\t1\t1\t").unwrap();
        let changed = short[at..].replacen("kills=6", "kills=2", 1);
        assert_ne!(changed, short[at..]);
        let lie = short[..at].to_owned() + &changed;
        let (l, _) = Chain::read(&lie).unwrap();
        assert!(l.flaws[0].contains("changed"), "{:?}", l.flaws);
        // With all fingerprints made anew.
        let (_, raw, _) = split(&lie).unwrap();
        let mut head = root(&c.id);
        let mut out = c.first_line();
        for r in raw {
            if let Some((a, b, h)) = r.gap {
                out += &format!("~\t{a}\t{b}\t{}\n", hex(&h));
                head = h;
            }
            head = link(&head, &net::cert::sha256(r.text.as_bytes()));
            out += &format!("{}=\t{}\t{}\n", r.text, r.number, hex(&head));
        }
        let (l, _) = Chain::read(&out).unwrap();
        assert!(
            l.flaws.iter().any(|f| f.contains("signature")),
            "{:?}",
            l.flaws
        );
        // Had nobody signed: her own details know better.
        let unsigned = Chain::up_to(&out, m.chain.head().0 - 1).unwrap();
        let (l, _) = Chain::read(unsigned).unwrap();
        assert_eq!(l.flaws, [""; 0]);
        c = Chain::read(&m.text).unwrap().0;
        assert_eq!(Chain::read(&short).unwrap().0.falls_short(&c), None);
        let last = m.chain.head().0 - 2;
        let mut half = Made {
            text: Chain::up_to(&m.text, last).unwrap().into(),
            chain: Chain::default(),
            keys: ["host", "ann", "bob"].map(|n| key(n).for_chain(&c.id)),
        };
        half.chain = Chain::read(&half.text).unwrap().0;
        assert!(l.falls_short(&half.chain).unwrap().contains("Ann"));
        // An entry of totals for others than those left out.
        let gap = short.find("~\t").unwrap();
        let odd = short[..gap].to_owned() + &short[gap..].replacen("~\t2\t", "~\t3\t", 1);
        assert!(!Chain::read(&odd).unwrap().0.flaws.is_empty());
    }

    fn sign_from(m: &mut Made, page: u32, who: &[u32], from: u32) {
        let hash = m.chain.hash_at(page).unwrap();
        let one = |w: &u32| Sig {
            page,
            who: *w,
            from,
            sig: m.keys[*w as usize].sign(&hash, from),
        };
        let sigs = who.iter().map(one).collect();
        m.add(&Block {
            sigs,
            ..Default::default()
        });
    }

    /// What was confirmed stays confirmed: pages whose totals nobody signed
    /// stay where they are, until the end of days.
    #[test]
    fn nothing_confirmed_is_lost() {
        let mut m = made();
        let b = m.chain.sum_up().unwrap();
        m.add(&b);
        assert_eq!(Chain::shrink(&m.text, None), None);
        // The next evening's go all the same.
        m.page(1, Some("won"), false);
        let first = m.chain.head().0;
        let b = m.chain.sum_up().unwrap();
        let n = m.add(&b);
        sign_from(&mut m, n, &[1, 2], first);
        let short = Chain::shrink(&m.text, None).unwrap();
        let (c, _) = Chain::read(&short).unwrap();
        same(&c, &m.chain);
        assert_eq!((marks(&c), c.sure()), (marks(&m.chain), m.chain.sure()));
        assert_eq!(marks(&c)[..3], [Everyone, Few, Nobody]);
        // Nobody else was there at all: they go, as the host's word.
        let mut m = begun();
        m.add(&Block {
            page: Some(Page {
                seconds: 9,
                here: vec![(0, true)],
                did: [(0, did(1))].into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        let b = m.chain.sum_up().unwrap();
        m.add(&b);
        assert!(Chain::shrink(&m.text, None).is_some());
    }

    /// An odd page doesn't keep a record from getting small.
    #[test]
    fn odd_numbers_shrink_too() {
        let mut m = begun();
        let mut p = Page {
            seconds: 30,
            here: vec![(0, true), (1, false)],
            did: [(1, did(0))].into(),
            deeds: Some(Vec::new()),
            ..Default::default()
        };
        p.did.get_mut(&1).unwrap().stats.add(Number::Streak, 500);
        let from = m.add(&Block {
            page: Some(p),
            ..Default::default()
        });
        assert_eq!(m.chain.odd.len(), 1);
        let b = m.chain.sum_up().unwrap();
        let n = m.add(&b);
        sign_from(&mut m, n, &[1], from);
        let short = Chain::shrink(&m.text, None).unwrap();
        assert_eq!(Chain::read(&short).unwrap().0.odd, m.chain.odd);
    }

    /// The host writes false totals, nobody signs them, and he cuts the
    /// pages out of his file himself: the signatures after them don't make
    /// them true.
    #[test]
    fn a_later_signature_confirms_no_totals() {
        let mut m = begun();
        m.page(0, None, true);
        m.page(2, Some("won"), false);
        let mut b = m.chain.sum_up().unwrap();
        b.sum.as_mut().unwrap().did.insert(0, did(9999));
        let t = m.add(&b);
        let p = m.page(0, None, false);
        sign_from(&mut m, p, &[1, 2], 2);
        let (_, raw, _) = split(&m.text).unwrap();
        let mut out = m.chain.first_line();
        for r in raw.iter().filter(|r| r.number == 1 || r.number >= t) {
            if r.number == t {
                let hash = hex(&m.chain.hashes[t as usize - 2]);
                out += &format!("~\t2\t{}\t{hash}\n", t - 1);
            }
            out += &format!("{}=\t{}\t{}\n", r.text, r.number, hex(&r.hash));
        }
        let (c, _) = Chain::read(&out).unwrap();
        // (One kill of his is on the page after them.)
        assert_eq!((marks(&c), c.sure()[0]), (vec![Nobody], (1, 0)));
    }

    /// The host puts one gap over the whole past, with prints that are right
    /// and totals that aren't: whoever was there has something in his copy
    /// that can't be in a gap.
    #[test]
    fn a_gap_over_everything_shows() {
        let m = an_evening();
        let copy = Chain::shrink(&m.text, None).unwrap();
        let (copy, _) = Chain::read(&copy).unwrap();
        let (n, head) = m.chain.head();
        let (_, raw, _) = split(&m.text).unwrap();
        let mut c = Chain::new(m.chain.id);
        let mut out = c.first_line() + &c.add(&Block::read(raw[0].text).unwrap());
        let s = Sum {
            from: 1,
            hash: c.head().1,
            prints: m.chain.hashes[1..].iter().map(sum::print).collect(),
            here: [(
                0,
                Was {
                    host: false,
                    first: 2,
                    last: n,
                },
            )]
            .into(),
            did: [(0, did(9999))].into(),
            ..Default::default()
        };
        let b = Block {
            sum: Some(s),
            ..Default::default()
        };
        let text = b.write();
        let hash = link(&head, &net::cert::sha256(text.as_bytes()));
        out += &format!(
            "~\t2\t{n}\t{}\n{text}=\t{}\t{}\n",
            hex(&head),
            n + 1,
            hex(&hash)
        );
        let (l, _) = Chain::read(&out).unwrap();
        assert!(l.holds(n, &head));
        assert!(l.falls_short(&copy).unwrap().contains("always stays"));
        assert_eq!(copy.falls_short(&copy), None);
        assert_eq!(copy.falls_short(&m.chain), None);
    }

    #[test]
    fn resets_and_old_totals() {
        let mut m = made();
        let score = Score {
            points: 40,
            kill_points: 30,
            wins: 3,
            losses: 1,
        };
        // Totals from outside, later on, count for nothing.
        let old = Block {
            persons: vec![PersonLine {
                number: 0,
                label: [7; 32],
                key: None,
                name: "Old".into(),
            }],
            carry: [(
                0,
                Carry {
                    all: did(100),
                    ..Default::default()
                },
            )]
            .into(),
            carry_scores: [(0, score)].into(),
            reset: Some(4),
            ..Default::default()
        };
        let mut c = Chain::new([1; 32]);
        c.add(&old);
        assert_eq!((c.season, c.souls[0].score), (4, Some(score)));
        assert_eq!(c.souls[0].all.stats.get(Number::KillsPeople), 100);
        let mut c = m.chain.clone();
        let late = Block {
            persons: Vec::new(),
            reset: None,
            ..old
        };
        c.add(&late);
        assert_eq!(c.souls, m.chain.souls);
        assert!(c.flaws[0].contains("from outside"));
        m.add(&Block {
            cleared: Some(1),
            ..Default::default()
        });
        assert!(m.chain.souls[1].reset.is_empty() && !m.chain.souls[1].season.is_empty());
        m.add(&Block {
            reset: Some(1),
            ..Default::default()
        });
        // (Written before the reset was heard of: for all time only.)
        m.page(1, None, false);
        let (c, _) = Chain::read(&m.text).unwrap();
        assert_eq!(c.souls, m.chain.souls);
        assert!(c.souls[1].season.is_empty());
        assert_eq!(c.souls[1].all.stats.get(Number::KillsPeople), 13);
        assert_eq!((c.season, c.souls[2].score), (1, None));
    }
}
