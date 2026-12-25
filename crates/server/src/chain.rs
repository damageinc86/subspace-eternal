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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// (`key` of an entrant: his label.)
    Match(Match),
    /// Too short, or nobody played: it isn't kept.
    Dropped,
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
}

/// Totals from before there were chains.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    pub season: Record<u32>,
    pub all: Record<u32>,
    pub reset: Stats,
}

/// One entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// The arena's hidden number and its name (first entry).
    pub arena: Option<(String, String)>,
    pub persons: Vec<PersonLine>,
    pub carry: BTreeMap<u32, Carry>,
    pub carry_scores: BTreeMap<u32, Score>,
    pub page: Option<Page>,
    /// Of which entry, whose.
    pub sigs: Vec<(u32, u32, Proof)>,
    /// The host reset the scores: the new season.
    pub reset: Option<u32>,
    /// Somebody's own `?scorereset`.
    pub cleared: Option<u32>,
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
    pub fn write(&self) -> String {
        let mut t = String::new();
        if let Some((number, name)) = &self.arena {
            t += &format!("arena\t{}\t{}\n", plain(number), plain(name));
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
            match &p.end {
                Some(End::Match(m)) => t += &m.write(true),
                Some(End::Dropped) => t += "dropped\n",
                None => {}
            }
            if let Some((kind, start)) = &p.begin {
                t += &format!("begin\t{}\t{start}\n", plain(kind));
            }
        }
        for (page, who, s) in &self.sigs {
            t += &format!("sig\t{page}\t{who}\t{}\n", hex(s));
        }
        if let Some(n) = self.reset {
            t += &format!("reset\t{n}\n");
        }
        if let Some(n) = self.cleared {
            t += &format!("cleared\t{n}\n");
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
                    b.page.as_mut()?.end = Some(End::Match(m));
                }
                continue;
            }
            match f[..] {
                ["arena", number, name] => b.arena = Some((number.into(), name.into())),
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
                }
                ["beat", n, whom, k] => {
                    let r = b.page.as_mut()?.did.entry(n.parse().ok()?).or_default();
                    r.beaten.insert(whom.parse().ok()?, k.parse().ok()?);
                }
                ["dropped"] => b.page.as_mut()?.end = Some(End::Dropped),
                ["begin", kind, start] => {
                    b.page.as_mut()?.begin = Some((kind.into(), start.parse().ok()?));
                }
                ["sig", page, who, s] => {
                    b.sigs
                        .push((page.parse().ok()?, who.parse().ok()?, proof(s)?));
                }
                ["reset", n] => b.reset = Some(n.parse().ok()?),
                ["cleared", n] => b.cleared = Some(n.parse().ok()?),
                _ => return None,
            }
        }
        a_match.is_empty().then_some(b)
    }
}

/// Somebody in a chain, and what it adds up to for him.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Soul {
    pub label: Id,
    pub key: Option<Id>,
    pub name: String,
    pub seen: u64,
    pub all: Record<u32>,
    pub season: Record<u32>,
    pub reset: Stats,
    pub score: Option<Score>,
}

#[derive(Clone, Debug)]
struct PageInfo {
    entry: u32,
    here: Vec<(u32, bool)>,
    signed: BTreeSet<u32>,
    altered: bool,
    /// Somebody did something in it.
    did: bool,
}

/// A match that is being played.
#[derive(Clone, Debug, Default)]
struct Open {
    kind: String,
    start: u64,
    seconds: u32,
    /// Its first page.
    from: usize,
    sums: BTreeMap<u32, Stats>,
}

/// A match in the chain, and the pages it was played over.
#[derive(Clone, Debug)]
pub struct Played {
    pub game: Match,
    from: usize,
    to: usize,
    altered: bool,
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
    pub season: u32,
    pages: Vec<PageInfo>,
    open: Option<Open>,
    pub matches: Vec<Played>,
    /// What is wrong with it, in words.
    pub flaws: Vec<String>,
}

/// An entry as it stands in the file.
struct Raw<'a> {
    text: &'a str,
    number: u32,
    hash: Hash,
}

fn split(text: &str) -> Option<(Hash, Vec<Raw<'_>>, usize)> {
    let (first, _) = text.split_once('\n')?;
    let chain = id(first.strip_prefix(FIRST)?.strip_prefix('\t')?)?;
    let mut out = Vec::new();
    let mut at = first.len() + 1;
    let mut from = at;
    for line in text[at..].split_inclusive('\n') {
        let start = at;
        at += line.len();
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
            n => self.hashes.get(n as usize - 1).copied(),
        }
    }

    /// To show that the chain goes on from entry `n`.
    pub fn digests_after(&self, n: u32) -> &[Hash] {
        self.digests.get(n as usize..).unwrap_or_default()
    }

    pub fn number_of(&self, label: &Id) -> Option<u32> {
        let i = self.souls.iter().position(|s| s.label == *label)?;
        Some(i as u32)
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
        let sigs: Vec<_> = b.sigs.iter().map(|s| (s.0, s.1)).collect();
        for (page, who) in sigs {
            self.confirm(page, who);
        }
        format!("{text}=\t{}\t{}\n", self.hashes.len(), hex(&hash))
    }

    /// `good`: what it says counts.
    fn push(&mut self, b: &Block, digest: Hash, hash: Hash, good: bool) {
        self.digests.push(digest);
        self.hashes.push(hash);
        self.head = hash;
        self.apply(b, good);
    }

    fn page_at(&mut self, entry: u32) -> Option<&mut PageInfo> {
        let i = self.pages.binary_search_by_key(&entry, |p| p.entry).ok()?;
        Some(&mut self.pages[i])
    }

    fn confirm(&mut self, page: u32, who: u32) {
        if let Some(p) = self.page_at(page) {
            p.signed.insert(who);
        }
    }

    fn soul(&mut self, n: u32) -> Option<&mut Soul> {
        self.souls.get_mut(n as usize)
    }

    fn apply(&mut self, b: &Block, good: bool) {
        if let Some(a) = &b.arena {
            self.arena.clone_from(a);
        }
        for p in &b.persons {
            let count = self.souls.len();
            match self.souls.get_mut(p.number as usize) {
                // Only his name can be new, and his key if there was none:
                // he always has the same.
                Some(s) if s.label == p.label => {
                    let other = s.key.is_some() && p.key.is_some() && s.key != p.key;
                    s.key = s.key.or(p.key);
                    s.name.clone_from(&p.name);
                    if other {
                        self.flaw("a player's signing key was swapped");
                    }
                }
                None if p.number as usize == count => self.souls.push(Soul {
                    label: p.label,
                    key: p.key,
                    name: p.name.clone(),
                    ..Default::default()
                }),
                _ => self.flaw("a player takes another one's place"),
            }
        }
        for (n, c) in b.carry.iter().filter(|_| good) {
            if let Some(s) = self.soul(*n) {
                s.season.merge(&c.season);
                s.all.merge(&c.all);
                s.reset.merge(&c.reset);
            }
        }
        for (n, score) in b.carry_scores.iter().filter(|_| good) {
            if let Some(s) = self.soul(*n) {
                s.score = Some(*score);
            }
        }
        if let Some(p) = &b.page {
            self.turn(p, good);
        }
        if let Some(n) = b.reset {
            self.season = n;
            for s in &mut self.souls {
                s.season = Record::default();
                s.reset = Stats::default();
                s.score = None;
            }
        }
        if let Some(s) = b.cleared.and_then(|n| self.soul(n)) {
            s.reset = Stats::default();
            s.score = None;
        }
    }

    fn flaw(&mut self, what: &str) {
        let n = self.hashes.len();
        self.flaws.push(format!("Entry {n}: {what}."));
    }

    fn turn(&mut self, p: &Page, good: bool) {
        let index = self.pages.len();
        self.pages.push(PageInfo {
            entry: self.hashes.len() as u32,
            here: p.here.clone(),
            signed: BTreeSet::new(),
            altered: !good,
            did: !p.did.is_empty(),
        });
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
                ..Default::default()
            });
        }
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
        // Its table must be what its pages say.
        let table: BTreeMap<Id, &Stats> = (m.entrants.iter())
            .filter_map(|e| Some((e.key?, &e.stats)))
            .collect();
        let of_pages: BTreeMap<Id, &Stats> = (o.sums.iter())
            .filter(|(_, s)| !s.is_empty())
            .filter_map(|(n, s)| Some((self.souls.get(*n as usize)?.label, s)))
            .collect();
        let altered = table != of_pages || m.head.kind != o.kind || m.head.start != o.start;
        if altered {
            self.flaw("a match's table isn't what its pages say");
        }
        self.matches.push(Played {
            game: m.clone(),
            from: o.from,
            to,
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
        let (mut any, mut all) = (false, true);
        for p in pages {
            let others: Vec<u32> = p.here.iter().filter(|h| !h.1).map(|h| h.0).collect();
            let signed = others.iter().filter(|n| p.signed.contains(n)).count();
            any |= signed > 0;
            all &= signed == others.len() && (signed > 0 || !p.did);
        }
        match (any, all) {
            (true, true) => Mark::Everyone,
            (true, false) => Mark::Few,
            _ => Mark::Nobody,
        }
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
            for (n, _) in p.here.iter().filter(|h| !h.1) {
                *who.entry(*n).or_insert(true) &= p.signed.contains(n);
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
    /// `every`: check every single signature. (A player's newest one stands
    /// for his earlier ones: it is on a fingerprint of all of them, and his
    /// game knew them.) `None`: not a chain.
    pub fn read(text: &str, every: bool) -> Option<(Chain, usize)> {
        let (chain, raw, whole) = split(text)?;
        let mut bad: BTreeMap<u32, &'static str> = BTreeMap::new();
        let mut c = Chain::new(chain);
        let mut blocks = Vec::with_capacity(raw.len());
        // By player and key: what he signed.
        let mut sigs: BTreeMap<(u32, Id), Vec<(u32, Proof)>> = BTreeMap::new();
        let mut keys: BTreeMap<u32, Id> = BTreeMap::new();
        for (i, r) in raw.iter().enumerate() {
            let n = i as u32 + 1;
            let digest = net::cert::sha256(r.text.as_bytes());
            if r.number != n {
                bad.insert(n, "entries before it were taken out or put in");
            } else if link(&c.head, &digest) != r.hash {
                bad.insert(n, "it was changed");
            }
            let block = Block::read(r.text);
            if block.is_none() {
                bad.entry(n).or_insert("it can't be read");
            }
            let block = block.unwrap_or_default();
            for p in &block.persons {
                if let Some(k) = p.key {
                    keys.entry(p.number).or_insert(k);
                }
            }
            for (page, who, s) in &block.sigs {
                match keys.get(who) {
                    Some(k) => sigs.entry((*who, *k)).or_default().push((*page, *s)),
                    None => {
                        bad.insert(n, "a signature of nobody");
                    }
                }
            }
            c.digests.push(digest);
            c.hashes.push(r.hash);
            c.head = r.hash;
            blocks.push(block);
        }
        for ((_, key), list) in &sigs {
            let good = |(page, s): &(u32, Proof)| {
                let hash = page.checked_sub(1).and_then(|i| c.hashes.get(i as usize));
                hash.is_some_and(|h| signed(key, &c.id, h, s))
            };
            if !every && list.last().is_some_and(good) {
                continue;
            }
            for one in list.iter().filter(|s| !good(s)) {
                bad.entry(one.0).or_insert(
                    "a player's signature doesn't fit: it, or one before it, was changed",
                );
            }
        }
        // Now what it adds up to, without what was altered.
        let mut out = Chain::new(chain);
        for (i, b) in blocks.iter().enumerate() {
            let why = bad.get(&(i as u32 + 1));
            out.push(b, c.digests[i], c.hashes[i], why.is_none());
            if let Some(why) = why {
                out.flaw(why);
            }
        }
        for ((who, _), list) in &sigs {
            for (page, _) in list {
                out.confirm(*page, *who);
            }
        }
        Some((out, whole))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use net::player::{ChainKey, Key};

    pub fn key(name: &str) -> Key {
        let d = std::env::temp_dir().join(format!("sse-chain-{name}-{}", std::process::id()));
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
                time: 1000,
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
                    .map(|w| (page, *w, self.keys[*w as usize].sign(&hash)))
                    .collect(),
                ..Default::default()
            };
            self.add(&b);
        }
    }

    /// Three matches of two pages: signed by all, by some, by nobody but
    /// the host.
    fn made() -> Made {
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
        for every in [false, true] {
            let (c, whole) = Chain::read(&m.text, every).unwrap();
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
        let (c, whole) = Chain::read(&m.text[..m.text.len() - 9], true).unwrap();
        assert!(c.flaws.is_empty() && whole < m.text.len());
        assert_eq!(c.head().0, m.chain.head().0 - 1);
        assert!(Chain::read("junk", true).is_none());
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
        let (c, _) = Chain::read(&edited, false).unwrap();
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
        for every in [false, true] {
            let (c, _) = Chain::read(&again, every).unwrap();
            assert_eq!(marks(&c)[..2], [Altered, Altered]);
        }
        // Who saw the real one knows at once.
        let (n, real) = m.chain.head();
        let (c, _) = Chain::read(&again, false).unwrap();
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
            let (c, _) = Chain::read(&text, false).unwrap();
            assert!(!c.flaws.is_empty(), "entry {gone}");
            // Renumbered and made anew as well.
            let (c, _) = Chain::read(&again(&text), false).unwrap();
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
        let theirs = line.split('\t').nth(3).unwrap();
        let mut c = m.chain.clone();
        let mut text = m.text.clone();
        text += &c.add(&Block {
            sigs: vec![(8, 2, proof(theirs).unwrap())],
            ..Default::default()
        });
        let (c, _) = Chain::read(&text, false).unwrap();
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

    #[test]
    fn resets_and_old_totals() {
        let mut m = made();
        let score = Score {
            points: 40,
            kill_points: 30,
            wins: 3,
            losses: 1,
        };
        m.add(&Block {
            carry: [(
                2,
                Carry {
                    all: did(100),
                    ..Default::default()
                },
            )]
            .into(),
            carry_scores: [(2, score)].into(),
            ..Default::default()
        });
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
        let (c, _) = Chain::read(&m.text, true).unwrap();
        assert_eq!(c.souls, m.chain.souls);
        assert!(c.souls[1].season.is_empty());
        assert_eq!(c.souls[1].all.stats.get(Number::KillsPeople), 13);
        assert_eq!(c.souls[2].all.stats.get(Number::KillsPeople), 100);
        assert_eq!((c.season, c.souls[2].score), (1, None));
    }
}
