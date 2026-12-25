//! This player's own eye on a beacon's record (owner, 2026-12-24: every
//! protection against a host who alters it). His game counts what it sees,
//! signs the pages that say the same, and remembers how far the record
//! went: next time the host must show that it goes on from there.
//!
//! Only fingerprints are kept for that, no names and no numbers: it is no
//! history that comes along anywhere.

use super::session::Welcome;
use net::link::Link;
use net::msg::{FlagNews, Said, Score, ToClient, ToServer};
use net::player::{signed, ChainKey, Key, Proof};
use server::chain::{label, link, Block, Chain, End, Hash, Page, PersonLine};
use server::records::{Mark, Number, Record, Stats, View};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const FIRST: &str = "subspace-eternal seen 1";
/// Faults kept for one arena.
const MOST_FAULTS: usize = 20;
/// Told in the chat in one visit.
const MOST_TOLD: usize = 3;
/// Pages known for checking the others' signatures.
const PAGES: u32 = 200;
/// An own death the host still hasn't written down after this long is
/// missing.
const LATE: u32 = 6000;

/// What is kept of an arena's record between visits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub chain: Hash,
    /// Up to this entry, and its fingerprint.
    pub at: (u32, Hash),
    /// What was wrong (seconds since 1970, in words).
    pub faults: Vec<(u64, String)>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(t: &str) -> Option<Hash> {
    let mut out = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

impl Memory {
    fn write(&self) -> String {
        let (n, h) = &self.at;
        let mut t = format!(
            "{FIRST}\nchain\t{}\nat\t{n}\t{}\n",
            hex(&self.chain),
            hex(h)
        );
        for (time, what) in &self.faults {
            t += &format!("fault\t{time}\t{}\n", what.replace(['\n', '\t'], " "));
        }
        t + "end\n"
    }

    fn read(t: &str) -> Option<Memory> {
        let mut m = Memory::default();
        let mut lines = t.lines();
        if lines.next()? != FIRST {
            return None;
        }
        for l in lines {
            let f: Vec<&str> = l.split('\t').collect();
            match f[..] {
                ["chain", c] => m.chain = bytes(c)?,
                ["at", n, h] => m.at = (n.parse().ok()?, bytes(h)?),
                ["fault", time, what] => m.faults.push((time.parse().ok()?, what.into())),
                ["end"] => return Some(m),
                _ => return None,
            }
        }
        None
    }

    pub fn load(path: &Path) -> Option<Memory> {
        Memory::read(&std::fs::read_to_string(path).ok()?)
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        // (Two games on one computer may both write it.)
        let new = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::write(&new, self.write())?;
        std::fs::rename(&new, path)
    }
}

/// Where the memory of an arena is kept: known by the beacon's certificate
/// and the zone, so another host's record of the same zone is another one.
pub fn path(dir: &Path, server: &[u8], zone: &str, arena: &str) -> PathBuf {
    let who = [server, b"\0", zone.as_bytes(), b"\0", arena.as_bytes()].concat();
    let name = hex(&net::cert::sha256(&who)[..16]);
    dir.join("seen").join(name + ".txt")
}

/// What one player did since the last page, as told by the beacon to all.
#[derive(Clone, Debug, Default)]
struct Tally {
    people: u64,
    bots: u64,
    deaths: u64,
    taken: u64,
    transferred: u64,
    dropped: u64,
    claimed: u64,
    tags: u64,
    /// Won and lost: flag games, rounds, matches.
    games: [u64; 2],
    rounds: [u64; 2],
    matches: [u64; 2],
    /// Points gained: by kills, by flags. And those in the first score told
    /// of him, which may be from an earlier visit.
    points: [u64; 2],
    first: [u64; 2],
    /// He went or came meanwhile: something may have been left out.
    loose: bool,
}

#[derive(Clone, Debug)]
struct Seen {
    name: String,
    bot: bool,
    freq: u16,
    spectating: bool,
    left: bool,
    score: Option<Score>,
}

pub struct Witness {
    key: Key,
    connection: [u8; 32],
    path: PathBuf,
    /// As it was before this visit, and as it is now.
    before: Option<Memory>,
    pub memory: Memory,
    /// Our own id, name.
    me: u16,
    signer: Option<ChainKey>,
    /// Our number in the chain.
    number: Option<u32>,
    persons: BTreeMap<u32, PersonLine>,
    /// The record's end when we came in, and what the host showed so far to
    /// prove that it goes on from what we remember.
    book: (u32, Hash),
    since: Vec<Hash>,
    entry: Vec<u8>,
    batch: Vec<(u32, Hash, Page)>,
    /// Pages and what we signed.
    pages: BTreeMap<u32, (Hash, Option<Proof>)>,
    seen: BTreeMap<u16, Seen>,
    tally: BTreeMap<String, Tally>,
    /// The zone plays Base Duel: rounds don't end a match there.
    duel: bool,
    /// Matches that were won or ended since the last page.
    results: Vec<Result<String, String>>,
    /// How many games, rounds and matches everybody was told of.
    told_of: [u64; 3],
    /// A match is on, as far as we were told of its beginning.
    playing: bool,
    /// Our deaths (by whom, when) and damage the host hasn't written down.
    deaths: Vec<(String, u32)>,
    hurt: u64,
    reset: bool,
    last_page: u32,
    now: u32,
    /// For the chat, and the session log.
    pub notices: Vec<String>,
    told: usize,
}

fn kills(s: &Stats) -> (u64, u64) {
    let team = s.get(Number::TeamKillsBots);
    (
        (s.get(Number::KillsPeople) + s.get(Number::TeamKills)).saturating_sub(team),
        s.get(Number::KillsBots) + team,
    )
}

impl Witness {
    /// `path`: from [`path`].
    pub fn new(key: Key, link: &dyn Link, path: PathBuf, me: &Welcome, now: u32) -> Witness {
        let before = Memory::load(&path);
        let seen = Seen {
            name: me.name.clone(),
            bot: false,
            freq: me.flying.freq,
            spectating: me.flying.spectating,
            left: false,
            score: None,
        };
        Witness {
            key,
            connection: link.connection().unwrap_or_default(),
            path,
            memory: before.clone().unwrap_or_default(),
            before,
            me: me.id,
            signer: None,
            number: None,
            persons: BTreeMap::new(),
            book: (0, [0; 32]),
            since: Vec::new(),
            entry: Vec::new(),
            batch: Vec::new(),
            pages: BTreeMap::new(),
            seen: [(me.id, seen)].into(),
            tally: BTreeMap::new(),
            duel: false,
            results: Vec::new(),
            told_of: [0; 3],
            playing: false,
            deaths: Vec::new(),
            hurt: 0,
            reset: false,
            last_page: now,
            now,
            notices: Vec::new(),
            told: 0,
        }
    }

    /// Something doesn't fit: kept, and told.
    fn fault(&mut self, what: String) {
        crate::freeze_log::event(format_args!("ERROR lan: record: {what}"));
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.told += 1;
        if self.told <= MOST_TOLD {
            self.notices.push(format!("Records: {what}"));
        }
        self.memory.faults.push((time, what));
        let more = self.memory.faults.len().saturating_sub(MOST_FAULTS);
        self.memory.faults.drain(..more);
        self.keep();
    }

    /// What checking the whole record came to: what is new is told.
    pub fn found(&mut self, c: &Checked) {
        for f in &c.flaws {
            let what = format!("checking all of it: {f}");
            if !self.memory.faults.iter().any(|k| k.1 == what) {
                self.fault(what);
            }
        }
    }

    pub fn keep(&self) {
        if self.memory.chain != [0; 32] {
            if let Err(e) = self.memory.save(&self.path) {
                crate::freeze_log::event(format_args!("ERROR lan: memory of a record: {e}"));
            }
        }
    }

    /// A game that doesn't sign.
    #[cfg(test)]
    pub fn forget(&mut self) {
        self.number = None;
    }

    /// What we tell the beacon about ourselves.
    pub fn sent(&mut self, m: &ToServer) {
        match m {
            ToServer::Died(d) => {
                let by = match self.seen.get(&d.killer) {
                    Some(k) if d.killer != self.me && !k.left => k.name.clone(),
                    _ => String::new(),
                };
                self.deaths.push((by, self.now));
            }
            ToServer::Hurt(all) => {
                self.hurt += all.iter().map(|h| u64::from(h.amount)).sum::<u64>();
            }
            ToServer::Flying(f) => {
                self.fly(self.me, f.freq, f.spectating);
            }
            ToServer::ScoreReset => self.reset = true,
            _ => {}
        }
    }

    fn fly(&mut self, id: u16, freq: u16, spectating: bool) {
        if let Some(s) = self.seen.get_mut(&id) {
            (s.freq, s.spectating) = (freq, spectating);
        }
    }

    /// What `id` did, if he is a person who is there.
    fn of(&mut self, id: u16) -> Option<&mut Tally> {
        let s = self.seen.get(&id).filter(|s| !s.bot && !s.left)?;
        Some(self.tally.entry(s.name.clone()).or_default())
    }

    /// Everybody playing won or lost.
    fn won(&mut self, team: u16, which: impl Fn(&mut Tally) -> &mut [u64; 2]) {
        let playing: Vec<(u16, u16)> = (self.seen.iter())
            .filter(|(_, s)| !s.spectating)
            .map(|(id, s)| (*id, s.freq))
            .collect();
        for (id, freq) in playing {
            if let Some(t) = self.of(id) {
                which(t)[usize::from(freq != team)] += 1;
            }
        }
    }

    /// Everything the beacon says, in order. The answers.
    pub fn hear(&mut self, m: &ToClient, now: u32) -> Vec<ToServer> {
        self.now = now;
        let mut answers = Vec::new();
        match m {
            ToClient::Entered {
                id,
                name,
                flying,
                bot,
                ..
            } => {
                let s = Seen {
                    name: name.clone(),
                    bot: *bot,
                    freq: flying.freq,
                    spectating: flying.spectating,
                    left: false,
                    score: None,
                };
                // (A bot told of again has a new name only.)
                self.seen.insert(*id, s);
            }
            ToClient::Left { id } => {
                if let Some(t) = self.of(*id) {
                    t.loose = true;
                }
                if let Some(s) = self.seen.get_mut(id) {
                    s.left = true;
                }
            }
            ToClient::Flying { id, flying } => self.fly(*id, flying.freq, flying.spectating),
            ToClient::Killed { id, death } => {
                let bot = self.seen.get(id).is_some_and(|s| s.bot);
                if let Some(t) = self.of(*id) {
                    t.deaths += 1;
                }
                if death.killer != *id {
                    if let Some(t) = self.of(death.killer) {
                        *(if bot { &mut t.bots } else { &mut t.people }) += 1;
                    }
                }
            }
            ToClient::Score { id, score } => {
                let Some(s) = self.seen.get_mut(id) else {
                    return answers;
                };
                let had = s.score.replace(*score);
                let of = |s: &Score| [s.kill_points, s.points.saturating_sub(s.kill_points)];
                let (was, is) = (of(&had.unwrap_or_default()), of(score));
                if let Some(t) = self.of(*id) {
                    for i in 0..2 {
                        let more = is[i].saturating_sub(was[i]).max(0) as u64;
                        t.points[i] += more;
                        if had.is_none() {
                            t.first[i] = more;
                        }
                    }
                }
            }
            ToClient::FlagNews(n) => match *n {
                FlagNews::Taken { player, .. } => {
                    self.of(player).into_iter().for_each(|t| t.taken += 1)
                }
                FlagNews::Claimed { player, .. } => {
                    self.of(player).into_iter().for_each(|t| t.claimed += 1)
                }
                FlagNews::Dropped { player, count } => {
                    let t = self.of(player);
                    t.into_iter().for_each(|t| t.dropped += u64::from(count))
                }
                FlagNews::Transferred { to, count, .. } => {
                    if let Some(t) = self.of(to) {
                        t.taken += u64::from(count);
                        t.transferred += u64::from(count);
                    }
                }
                FlagNews::Won { team, points } => {
                    self.told_of[0] += 1;
                    self.won(team, |t| &mut t.games);
                    self.results
                        .push(Ok(format!("Freq {team} won {points} points")));
                }
                FlagNews::Reset => self.results.push(Err("nobody won".into())),
                _ => {}
            },
            ToClient::Match(_) => self.duel = true,
            ToClient::Says(s) => match *s {
                Said::RoundWon { team } => {
                    self.told_of[1] += 1;
                    self.won(team, |t| &mut t.rounds);
                    if !self.duel {
                        self.results.push(Ok(format!("Freq {team} won")));
                    }
                }
                Said::MatchWon { team } => {
                    self.told_of[2] += 1;
                    self.won(team, |t| &mut t.matches);
                    self.results.push(Ok(format!("Freq {team} won ")));
                }
                Said::Tag { player } => self.of(player).into_iter().for_each(|t| t.tags += 1),
                _ => {}
            },
            ToClient::Book {
                id,
                entries,
                head,
                persons,
            } => self.begin(id, *entries, head, persons, &mut answers),
            ToClient::Since { last, all } => {
                self.since.extend(all);
                if *last {
                    self.goes_on();
                }
            }
            ToClient::Entry { last, data } => {
                self.entry.extend(data);
                if *last {
                    let e = std::mem::take(&mut self.entry);
                    self.turn(&String::from_utf8_lossy(&e), &mut answers);
                }
            }
            _ => {}
        }
        answers
    }

    /// We're in: whose record this is, and whether we know it.
    fn begin(
        &mut self,
        id: &Hash,
        entries: u32,
        head: &Hash,
        persons: &str,
        a: &mut Vec<ToServer>,
    ) {
        let signer = self.key.for_chain(id);
        a.push(ToServer::Signer {
            key: signer.id(),
            proof: signer.prove(&self.connection),
        });
        self.signer = Some(signer);
        self.book = (entries, *head);
        let knew = self.memory.at;
        let same = self.memory.chain == *id;
        (self.memory.chain, self.memory.at) = (*id, (entries, *head));
        for p in Block::read(persons).unwrap_or_default().persons {
            self.person(p);
        }
        // What happened before isn't for us to judge.
        self.tally.clear();
        self.results.clear();
        self.told_of = [0; 3];
        self.last_page = self.now;
        match self.before {
            None => {}
            Some(_) if !same => self.fault(
                "this beacon began a new record since you last played here. The old one, with \
                 what was in it, is gone."
                    .into(),
            ),
            Some(_) if knew.0 > entries => self.missing(),
            Some(_) if knew.0 == entries => {
                if knew.1 != *head {
                    self.missing();
                }
            }
            Some(_) => a.push(ToServer::Remembers(knew.0)),
        }
        self.keep();
    }

    fn missing(&mut self) {
        self.fault(
            "this beacon's record isn't the one your computer remembers from last time: something \
             in it was changed or is missing. (If the host's computer lost power, the last \
             entries can be missing too.)"
                .into(),
        );
    }

    /// The host showed what came after the entry we remember.
    fn goes_on(&mut self) {
        let Some(b) = &self.before else { return };
        let (n, hash) = b.at;
        let count = self.book.0.saturating_sub(n) as usize;
        let all = std::mem::take(&mut self.since);
        let whole = all.len() >= count;
        let head = all.iter().take(count).fold(hash, |h, d| link(&h, d));
        if !whole || head != self.book.1 {
            self.missing();
        } else {
            crate::freeze_log::event(format_args!(
                "lan: the record goes on from entry {n} as remembered, now {}",
                self.book.0
            ));
        }
    }

    fn person(&mut self, p: PersonLine) {
        let Some(signer) = &self.signer else { return };
        let mine = p.label == label(&self.memory.chain, &self.key.id());
        let other = |k: &PersonLine| k.label != p.label || k.key.is_some() && k.key != p.key;
        if mine {
            self.number = Some(p.number);
            if p.key.is_some_and(|k| k != signer.id()) {
                self.fault("it names another signing key as yours".into());
            }
        } else if self.persons.get(&p.number).is_some_and(other) {
            self.fault(format!("the signing key of {} was swapped", p.name));
        }
        self.persons.insert(p.number, p);
    }

    /// A new entry of the record.
    fn turn(&mut self, text: &str, a: &mut Vec<ToServer>) {
        if self.signer.is_none() {
            return;
        }
        let end = text.strip_suffix('\n').and_then(|t| {
            let at = t.rfind('\n').map_or(0, |i| i + 1);
            let (n, h) = t[at..].strip_prefix("=\t")?.split_once('\t')?;
            Some((&text[..at], n.parse::<u32>().ok()?, bytes(h)?))
        });
        let (n, before) = self.memory.at;
        let new = end.and_then(|(body, number, hash)| {
            let real = link(&before, &net::cert::sha256(body.as_bytes()));
            (number == n + 1 && hash == real).then_some((body, hash))
        });
        let Some((body, hash)) = new else {
            // (Told once: nothing after it can fit.)
            self.signer = None;
            return self.fault("the host's entries don't follow each other".into());
        };
        let n = n + 1;
        self.memory.at = (n, hash);
        let Some(b) = Block::read(body) else {
            return self.fault(format!("entry {n} can't be read"));
        };
        for p in b.persons {
            self.person(p);
        }
        for (page, who, sig) in &b.sigs {
            let (Some((h, mine)), Some(p)) = (self.pages.get(page), self.persons.get(who)) else {
                continue;
            };
            let good = match Some(*who) == self.number {
                true => *mine == Some(*sig),
                false => {
                    let chain = &self.memory.chain;
                    p.key.is_some_and(|k| signed(&k, chain, h, sig))
                }
            };
            if !good {
                let name = p.name.clone();
                self.fault(format!("a signature in the name of {name} isn't his"));
            }
        }
        if b.cleared.is_some() && b.cleared == self.number && !std::mem::take(&mut self.reset) {
            self.fault("your score was reset, but not by you".into());
        }
        if let Some(p) = b.page {
            let more = p.more;
            self.batch.push((n, hash, p));
            if !more {
                self.judge(a);
                self.keep();
            }
        }
    }

    /// Whether the pages of this moment say what we saw. If so we sign them.
    fn judge(&mut self, a: &mut Vec<ToServer>) {
        let batch = std::mem::take(&mut self.batch);
        let wrong = self.compare(&batch);
        for (_, _, p) in &batch {
            self.playing = p.begin.is_some() || self.playing && p.end.is_none();
        }
        self.tally.clear();
        self.results.clear();
        self.told_of = [0; 3];
        self.last_page = self.now;
        let last = batch.last().map_or(0, |p| p.0);
        if let Some(why) = &wrong {
            let what = format!(
                "the host's record says something else than your game saw ({why}). Your game \
                 didn't sign it."
            );
            self.fault(what);
            a.push(ToServer::Differs {
                page: last,
                why: why.clone(),
            });
        }
        for (n, hash, p) in batch {
            let here = self
                .number
                .is_some_and(|me| p.here.iter().any(|h| h.0 == me));
            let sig = (self.signer.as_ref())
                .filter(|_| here && wrong.is_none())
                .map(|s| s.sign(&hash));
            if let Some(sig) = sig {
                a.push(ToServer::Signed { page: n, sig });
            }
            self.pages.insert(n, (hash, sig));
            self.pages.retain(|k, _| k + PAGES > n);
        }
    }

    /// What is different, in words.
    fn compare(&mut self, batch: &[(u32, Hash, Page)]) -> Option<String> {
        let mut did: BTreeMap<u32, Record<u32>> = BTreeMap::new();
        for (_, _, p) in batch {
            for (n, _) in &p.here {
                did.entry(*n).or_default();
            }
            for (n, r) in &p.did {
                did.entry(*n).or_default().merge(r);
            }
        }
        // Our own deaths: only we know them all.
        let mut wrong = None;
        if let Some(r) = self.number.and_then(|me| did.get(&me)) {
            let s = &r.stats;
            let deaths: u64 = [Number::DeathsPeople, Number::DeathsBots, Number::DeathsOwn]
                .iter()
                .map(|n| s.get(*n))
                .sum();
            let taken = s.get(Number::Taken);
            if deaths > self.deaths.len() as u64 {
                wrong = Some("deaths of yours".to_owned());
            } else if taken > self.hurt {
                wrong = Some("damage you took".to_owned());
            }
            self.hurt = self.hurt.saturating_sub(taken);
        }
        let elapsed = u64::from(self.now.wrapping_sub(self.last_page));
        for (n, r) in &did {
            let Some(p) = self.persons.get(n) else {
                wrong = wrong.or(Some("somebody nobody knows".into()));
                continue;
            };
            let (name, mine) = (p.name.clone(), Some(*n) == self.number);
            let t = self.tally.get(&name).cloned().unwrap_or_default();
            let s = &r.stats;
            let mut check = |what: &str, says: u64, low: u64, high: u64| {
                let low = if t.loose { 0 } else { low };
                if !(low..=high).contains(&says) && wrong.is_none() {
                    let saw = if low == high {
                        low.to_string()
                    } else {
                        format!("{low} to {high}")
                    };
                    wrong = Some(format!("{what} of {name}: {says}, not {saw}"));
                }
            };
            let (people, bots) = kills(s);
            // Those of us he killed: the host may not have them all yet.
            let of_us = self.deaths.iter().filter(|d| d.0 == name).count() as u64;
            check("kills of people", people, t.people, t.people + of_us);
            let beaten = r.beaten.values().map(|k| u64::from(*k)).sum();
            check("people he beat", beaten, 0, people);
            check("kills of bots", bots, t.bots, t.bots);
            if !mine {
                let deaths = s.get(Number::DeathsPeople)
                    + s.get(Number::DeathsBots)
                    + s.get(Number::DeathsOwn);
                check("deaths", deaths, t.deaths, t.deaths);
            }
            for (what, number, saw) in [
                ("flags taken", Number::FlagsTaken, t.taken),
                ("flags won", Number::FlagsWon, t.transferred),
                ("flags dropped", Number::FlagsDropped, t.dropped),
                ("flags claimed", Number::FlagsClaimed, t.claimed),
                ("tiles touched", Number::Tags, t.tags),
            ] {
                check(what, s.get(number), saw, saw);
            }
            let rounds = |a, b| s.get(a) + s.get(b);
            let told_of = self.told_of;
            for (k, (what, says, saw)) in [
                (
                    "games won or lost",
                    [s.get(Number::GamesWon), s.get(Number::GamesLost)],
                    t.games,
                ),
                (
                    "rounds won or lost",
                    [
                        rounds(Number::RoundsWon, Number::DuelsWon),
                        rounds(Number::RoundsLost, Number::DuelsLost),
                    ],
                    t.rounds,
                ),
                (
                    "matches won or lost",
                    [s.get(Number::MatchesWon), s.get(Number::MatchesLost)],
                    t.matches,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                for i in 0..2 {
                    // (Which ship and team we have ourselves the host may not
                    // know yet, or not allow; the others see what he has.)
                    let (low, high) = if mine {
                        (0, told_of[k])
                    } else {
                        (saw[i], saw[i])
                    };
                    check(what, says[i], low, high);
                }
            }
            for (i, number) in [Number::KillPoints, Number::FlagPoints].iter().enumerate() {
                let low = t.points[i] - t.first[i];
                let says = s.get(*number);
                // All of the first score told, or nothing of it.
                let (a, b) = (low, t.points[i]);
                if says != a {
                    check("points", says, b, b);
                }
            }
            // (Told in steps, and it takes a moment to come.)
            let time = s.get(Number::Played) + s.get(Number::Watched);
            check("time", time, 0, elapsed + 500);
        }
        self.deaths_written(&did);
        wrong.or_else(|| self.ends(batch))
    }

    /// Our deaths the host has now are done with.
    fn deaths_written(&mut self, did: &BTreeMap<u32, Record<u32>>) {
        for (n, r) in did {
            let Some(name) = self.persons.get(n).map(|p| p.name.clone()) else {
                continue;
            };
            let seen = self.tally.get(&name).map_or(0, |t| t.people);
            for _ in seen..kills(&r.stats).0 {
                if let Some(i) = self.deaths.iter().position(|d| d.0 == name) {
                    self.deaths.remove(i);
                }
            }
        }
        // Those by bots, and our own doing.
        let own = self.number.and_then(|me| did.get(&me));
        let others = own.map_or(0, |r| {
            r.stats.get(Number::DeathsBots) + r.stats.get(Number::DeathsOwn)
        });
        let known: Vec<&String> = self.persons.values().map(|p| &p.name).collect();
        let mut left = others;
        self.deaths.retain(|d| {
            let done = left > 0 && !known.contains(&&d.0);
            left -= u64::from(done);
            !done
        });
        let (now, before) = (self.now, self.deaths.len());
        self.deaths.retain(|d| now.wrapping_sub(d.1) < LATE);
        let late = before - self.deaths.len();
        // (One can be lost when two things happen in one moment.)
        if late > 2 {
            self.fault(format!("{late} of your deaths aren't in it"));
        }
    }

    /// The results of matches must be those everybody was told.
    fn ends(&self, batch: &[(u32, Hash, Page)]) -> Option<String> {
        let ends: Vec<&End> = batch.iter().filter_map(|p| p.2.end.as_ref()).collect();
        let results: Vec<&str> = (ends.iter())
            .filter_map(|e| match e {
                End::Match(m) => Some(&m.head.result[..]),
                End::Dropped => None,
            })
            .collect();
        let fits = |said: &str, r: &str| match said.strip_suffix(' ') {
            // (The score follows.)
            Some(_) => r.starts_with(said),
            None => r == said,
        };
        for r in &results {
            let told = self.results.iter().any(|s| match s {
                Ok(s) | Err(s) => fits(s, r),
            });
            if !told && !r.is_empty() && *r != "not finished" {
                return Some(format!("a match's result: {r}"));
            }
        }
        for s in self.results.iter().flatten().filter(|_| self.playing) {
            let dropped = ends.contains(&&End::Dropped);
            if !dropped && !results.iter().any(|r| fits(s, r)) {
                return Some(format!("a match that ended isn't in it: {}", s.trim_end()));
            }
        }
        None
    }
}

impl Drop for Witness {
    fn drop(&mut self) {
        self.keep();
    }
}

/// What came of checking a whole record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub good: bool,
    pub lines: Vec<String>,
    /// Those of them that say what is wrong.
    pub flaws: Vec<String>,
    /// How sure its matches are, by our own check.
    pub marks: BTreeMap<u32, Mark>,
}

impl Checked {
    fn bad(&mut self, what: String) {
        self.good = false;
        self.lines.push(what.clone());
        self.flaws.push(what);
    }
}

/// One arena's chain: what to say of it.
pub fn judge_chain(name: &str, c: &Chain, out: &mut Checked) {
    let marks = c.marks();
    let count = |m: Mark| marks.values().filter(|x| **x == m).count();
    out.lines.push(format!(
        "{name}: {} entries. Matches confirmed by everyone: {}, by some: {}, by nobody: {}; \
         altered: {}.",
        c.head().0,
        count(Mark::Everyone),
        count(Mark::Few),
        count(Mark::Nobody),
        count(Mark::Altered)
    ));
    let altered = count(Mark::Altered);
    for f in c.flaws.iter().take(MOST_FAULTS) {
        out.bad(f.clone());
    }
    if altered > 0 && c.flaws.is_empty() {
        out.bad(format!("{altered} matches were altered."));
    }
    out.marks.extend(marks);
}

/// The host sent his whole record of this arena: check all of it, every
/// signature too (on a thread of its own: it can take seconds).
pub fn check(data: &[u8], memory: &Memory) -> Checked {
    let mut out = Checked {
        good: true,
        ..Default::default()
    };
    let text = String::from_utf8_lossy(data);
    let parts = text.split_once('\n').and_then(|(place, rest)| {
        let place: usize = place.strip_prefix("place\t")?.parse().ok()?;
        let at = rest.find("\nend\n")? + 5;
        let view = View::read(&rest[..at])?;
        Some((place, view, Chain::read(&rest[at..], true)?.0))
    });
    let Some((place, view, c)) = parts else {
        out.bad("What the host sent can't be read.".into());
        return out;
    };
    let name = view.arenas.get(place).map_or("this arena", |a| a);
    judge_chain(name, &c, &mut out);
    let (n, hash) = memory.at;
    if c.id == memory.chain && c.hash_at(n) == Some(hash) {
        if c.flaws.is_empty() {
            out.lines
                .push("It holds everything your computer remembers of it.".into());
        }
    } else {
        out.bad("It isn't the record your computer remembers.".into());
    }
    // What the window shows must be what it adds up to.
    let mut real: Vec<&Stats> = c.souls.iter().map(|s| &s.all.stats).collect();
    for p in &view.pilots {
        let Some(r) = p.all.get(&place).filter(|r| !r.stats.is_empty()) else {
            continue;
        };
        match real.iter().position(|s| **s == r.stats) {
            Some(i) => {
                real.swap_remove(i);
            }
            None => {
                let what = "aren't what the record adds up to";
                out.bad(format!("The numbers of {} {what}.", p.name));
            }
        }
    }
    for h in view.matches.iter().filter(|h| h.arena == place) {
        let ours = c.a_match(h.number).map(|m| &m.game.head);
        let same = ours.is_some_and(|o| {
            let shown = server::records::Head {
                mark: Mark::Nobody,
                ..h.clone()
            };
            *o == shown
        });
        if ours.is_some() && !same {
            out.bad(format!("Match {} isn't shown as it is written.", h.number));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_is_kept() {
        let d = crate::lan::testzone::folder("memory");
        let p = path(&d, &[1; 32], "zone", "arena");
        assert_ne!(p, path(&d, &[2; 32], "zone", "arena"), "another host");
        assert_eq!(Memory::load(&p), None);
        let m = Memory {
            chain: [3; 32],
            at: (7, [4; 32]),
            faults: vec![(5, "a\tb".into())],
        };
        m.save(&p).unwrap();
        let back = Memory::load(&p).unwrap();
        assert_eq!((back.chain, back.at), (m.chain, m.at));
        assert_eq!(back.faults, [(5, "a b".into())]);
        let _ = std::fs::remove_dir_all(d);
    }
}
