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
use std::collections::{BTreeMap, BTreeSet};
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
const LATE: u32 = 12_000;
/// The host has this long to show what we ask for.
const PATIENCE: u32 = 6000;
/// Times are the host's and ours: they may be this far apart in all.
const APART: u64 = 3000;
/// Longest entry, in bytes, and most fingerprints taken.
const MOST_ENTRY: usize = 8 << 20;
const MOST_SINCE: usize = 4_000_000;

/// What is kept of an arena's record between visits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub chain: Hash,
    /// Up to this entry, and its fingerprint.
    pub at: (u32, Hash),
    /// What we did after that entry, before we left (kills on people and
    /// bots, deaths); `None`: our game didn't end properly.
    pub rest: Option<(u64, u64, u64)>,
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
        if let Some((people, bots, deaths)) = self.rest {
            t += &format!("rest\t{people}\t{bots}\t{deaths}\n");
        }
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
                ["rest", a, b, c] => {
                    m.rest = Some((a.parse().ok()?, b.parse().ok()?, c.parse().ok()?));
                }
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

/// What the check of a whole record is held against.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub chain: Hash,
    /// What we remember from earlier visits, and what we saw in this one.
    before: Option<Memory>,
    pub now: (u32, Hash),
    /// Our label, name, and the entries there were when we came in.
    label: Hash,
    name: String,
    came: u32,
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
    /// Its id.
    id: Hash,
    book: (u32, Hash),
    since: Vec<Hash>,
    /// The record as it goes on now. It is remembered for next time once
    /// the host showed that it goes on from what we remember.
    head: (u32, Hash),
    /// He was asked for that then.
    proving: Option<u32>,
    /// Whether we are the host.
    host: bool,
    /// Every page since this one we agreed with.
    agreed: Option<u32>,
    /// Time (in ticks) written down for each name, and when we came in.
    times: BTreeMap<String, u64>,
    began: u32,
    entry: Vec<u8>,
    batch: Vec<(u32, Hash, Page)>,
    /// Pages and what we signed.
    pages: BTreeMap<u32, (Hash, Option<(u32, Proof)>)>,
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
    now: u32,
    /// For the chat, and the session log.
    pub notices: Vec<String>,
    told: usize,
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
            id: [0; 32],
            book: (0, [0; 32]),
            since: Vec::new(),
            head: (0, [0; 32]),
            proving: None,
            host: me.host,
            agreed: None,
            times: BTreeMap::new(),
            began: now,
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
            self.once(&format!("checking all of it: {f}"));
        }
    }

    /// A fault that would be told anew each time.
    pub fn once(&mut self, what: &str) {
        if !self.memory.faults.iter().any(|k| k.1 == what) {
            self.fault(what.to_owned());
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
                // (We may die before we hear of the record; or never do.)
                if self.signer.is_none() && self.deaths.len() > 100 {
                    self.deaths.remove(0);
                }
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
        let watching = self.signer.is_some();
        let s = self
            .seen
            .get(&id)
            .filter(|s| watching && !s.bot && !s.left)?;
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
        if self.signer.is_none() {
            self.results.clear();
        }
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
                if self.proving.is_some() && self.since.len() < MOST_SINCE {
                    self.since.extend(all);
                }
                if *last && self.proving.is_some() {
                    self.goes_on();
                }
            }
            ToClient::Entry { last, data } => {
                self.entry.extend(data);
                if self.entry.len() > MOST_ENTRY {
                    self.entry.clear();
                    self.stop("the host sends entries without end".into());
                }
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
        self.id = *id;
        (self.book, self.head) = ((entries, *head), (entries, *head));
        for p in Block::read(persons).unwrap_or_default().persons {
            self.person(p);
        }
        // What happened before isn't for us to judge.
        self.tally.clear();
        self.results.clear();
        let knew = self.before.as_ref().map(|b| (b.chain == *id, b.at));
        match knew {
            Some((true, (n, _))) if n < entries => {
                // Remembered once he showed that it goes on from there.
                self.proving = Some(self.now);
                a.push(ToServer::Remembers(n));
                return;
            }
            Some((true, at)) if at != self.head => self.missing(),
            Some((false, _)) => self.fault(
                "this beacon began a new record since you last played here. The old one, with \
                 what was in it, is gone."
                    .into(),
            ),
            _ => {}
        }
        self.remember(*id);
    }

    /// From now on this is the record we know.
    fn remember(&mut self, chain: Hash) {
        (self.memory.chain, self.memory.at) = (chain, self.head);
        self.memory.rest = None;
        self.keep();
    }

    /// Nothing after this can be judged.
    fn stop(&mut self, what: String) {
        self.signer = None;
        self.tally.clear();
        self.fault(what);
    }

    /// Every tick.
    pub fn tick(&mut self, now: u32) {
        self.now = now;
        let late = |t: u32| now.wrapping_sub(t) >= PATIENCE;
        if self.proving.is_some_and(late) {
            self.proving = None;
            self.fault(
                "the host doesn't show that this beacon's record goes on from what your computer \
                 remembers."
                    .into(),
            );
        }
    }

    /// The chain we are in.
    fn chain(&self) -> Hash {
        self.id
    }

    /// For checking the whole record as it is now.
    pub fn known(&self) -> Known {
        Known {
            chain: self.id,
            before: self.before.clone(),
            now: self.head,
            label: label(&self.id, &self.key.id()),
            name: self
                .seen
                .get(&self.me)
                .map_or(String::new(), |s| s.name.clone()),
            came: self.book.0,
        }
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
        self.proving = None;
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
        self.remember(self.id);
    }

    fn person(&mut self, p: PersonLine) {
        let Some(signer) = &self.signer else { return };
        let mine = p.label == label(&self.chain(), &self.key.id());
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
        let (n, before) = self.head;
        let new = end.and_then(|(body, number, hash)| {
            let real = link(&before, &net::cert::sha256(body.as_bytes()));
            (number == n + 1 && hash == real).then_some((body, hash))
        });
        let Some((body, hash)) = new else {
            // (Told once: nothing after it can fit.)
            return self.stop("the host's entries don't follow each other".into());
        };
        let n = n + 1;
        self.head = (n, hash);
        if self.proving.is_none() && self.memory.chain == self.id {
            self.memory.at = self.head;
        }
        let Some(b) = Block::read(body) else {
            return self.fault(format!("entry {n} can't be read"));
        };
        for p in b.persons {
            self.person(p);
        }
        for g in &b.sigs {
            let (Some((h, mine)), Some(p)) = (self.pages.get(&g.page), self.persons.get(&g.who))
            else {
                continue;
            };
            let good = match Some(g.who) == self.number {
                true => *mine == Some((g.from, g.sig)),
                false => {
                    let good = |k: net::player::Id| signed(&k, &self.id, h, g.from, &g.sig);
                    p.key.is_some_and(good)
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
            if !here || wrong.is_some() {
                self.agreed = None;
                self.pages.insert(n, (hash, None));
                continue;
            }
            let from = *self.agreed.get_or_insert(n);
            let sig = self.signer.as_ref().map(|s| (from, s.sign(&hash, from)));
            if let Some((from, sig)) = sig {
                a.push(ToServer::Signed { page: n, from, sig });
            }
            self.pages.insert(n, (hash, sig));
        }
        self.pages.retain(|k, _| k + PAGES > last);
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
            let deaths = s.deaths();
            let taken = s.get(Number::Taken);
            if deaths > self.deaths.len() as u64 {
                wrong = Some("deaths of yours".to_owned());
            } else if taken > self.hurt {
                wrong = Some("damage you took".to_owned());
            }
            self.hurt = self.hurt.saturating_sub(taken);
        }
        wrong = wrong.or_else(|| self.present(batch));
        let elapsed = u64::from(self.now.wrapping_sub(self.began));
        let mut times = Vec::new();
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
            let (people, bots) = s.kills();
            // Those of us he killed: the host may not have them all yet.
            let of_us = self.deaths.iter().filter(|d| d.0 == name).count() as u64;
            check("kills of people", people, t.people, t.people + of_us);
            let beaten = r.beaten.values().map(|k| u64::from(*k)).sum();
            check("people he beat", beaten, 0, people);
            check("kills of bots", bots, t.bots, t.bots);
            if !mine {
                let deaths = s.deaths();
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
            let time = s.get(Number::Played).saturating_add(s.get(Number::Watched));
            let sum = self
                .times
                .get(&name)
                .copied()
                .unwrap_or(0)
                .saturating_add(time);
            check("time", sum, 0, elapsed + APART);
            times.push((name, sum));
        }
        if wrong.is_none() {
            self.times.extend(times);
        }
        self.deaths_written(&did);
        wrong.or_else(|| self.ends(batch))
    }

    /// Who was there, who is the host, and the scoreboard: as we see it.
    fn present(&self, batch: &[(u32, Hash, Page)]) -> Option<String> {
        let (_, _, page) = batch.last()?;
        let name = |n: &u32| self.persons.get(n).map(|p| &p.name[..]);
        let here: BTreeSet<&str> = page.here.iter().filter_map(|h| name(&h.0)).collect();
        let seen: BTreeSet<&str> = (self.seen.values())
            .filter(|s| !s.bot && !s.left)
            .map(|s| &s.name[..])
            .collect();
        if here.len() != page.here.len() || !here.is_subset(&seen) {
            return Some("somebody was there you don't see".into());
        }
        if here.len() + page.others as usize != seen.len() {
            return Some("somebody who is there is left out".into());
        }
        let hosts = page.here.iter().filter(|h| h.1).count();
        let mine = page.here.iter().find(|h| Some(h.0) == self.number);
        if hosts > 1 || mine.is_some_and(|m| m.1 != self.host) {
            return Some("who the host is".into());
        }
        for (_, _, p) in batch {
            for (n, says) in &p.scores {
                let there = |s: &&Seen| Some(&s.name[..]) == name(n) && !s.left && !s.bot;
                let told = self.seen.values().find(there);
                if told.is_some_and(|s| s.score.unwrap_or_default() != *says) {
                    return Some(format!("the score of {}", name(n)?));
                }
            }
        }
        None
    }

    /// Our deaths the host has now are done with.
    fn deaths_written(&mut self, did: &BTreeMap<u32, Record<u32>>) {
        let own = self.number.and_then(|me| did.get(&me));
        let mut left = own.map_or(0, |r| r.stats.deaths()).min(1 << 20) as usize;
        for (n, r) in did {
            let Some(name) = self.persons.get(n).map(|p| p.name.clone()) else {
                continue;
            };
            let seen = self.tally.get(&name).map_or(0, |t| t.people);
            // (He can't have killed us more often than we died.)
            let most = r
                .stats
                .kills()
                .0
                .saturating_sub(seen)
                .min(self.deaths.len() as u64);
            for _ in 0..most {
                let his = self.deaths.iter().position(|d| d.0 == name);
                if let Some(i) = his.filter(|_| left > 0) {
                    self.deaths.remove(i);
                    left -= 1;
                }
            }
        }
        // As many as the page has: those by bots and our own doing first,
        // then whoever's (a killer who has left counts as ourselves).
        let known: Vec<&String> = self.persons.values().map(|p| &p.name).collect();
        for any in [false, true] {
            let left = &mut left;
            self.deaths.retain(|d| {
                let done = *left > 0 && (any || !known.contains(&&d.0));
                *left -= usize::from(done);
                !done
            });
        }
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
        if self.signer.is_some() && self.proving.is_none() {
            let me = self.seen.get(&self.me).map(|s| s.name.clone());
            let t = me
                .and_then(|n| self.tally.get(&n).cloned())
                .unwrap_or_default();
            // (And what we haven't heard of yet.)
            self.memory.rest = Some((t.people + 2, t.bots + 2, self.deaths.len() as u64 + 1));
        }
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
pub fn check(data: &[u8], known: &Known) -> Checked {
    let mut out = Checked {
        good: true,
        ..Default::default()
    };
    let text = String::from_utf8_lossy(data);
    let parts = text.split_once('\n').and_then(|(place, rest)| {
        let place: usize = place.strip_prefix("place\t")?.parse().ok()?;
        let at = rest.find("\nend\n")? + 5;
        let view = View::read(&rest[..at])?;
        Some((place, view, Chain::read(&rest[at..])?.0))
    });
    let Some((place, view, c)) = parts else {
        out.bad("What the host sent can't be read.".into());
        return out;
    };
    let name = view.arenas.get(place).map_or("this arena", |a| a);
    judge_chain(name, &c, &mut out);
    let holds = |at: (u32, Hash)| c.hash_at(at.0) == Some(at.1);
    let before = known.before.as_ref().filter(|b| b.chain == c.id);
    if c.id != known.chain || !holds(known.now) || before.is_some_and(|b| !holds(b.at)) {
        out.bad("It isn't the record your computer remembers.".into());
    } else if c.flaws.is_empty() {
        out.lines
            .push("It holds everything your computer remembers of it.".into());
    }
    let me = c.number_of(&known.label);
    if let (Some(me), Some(b)) = (me, before) {
        if c.while_away(me, b.at.0, known.came, b.rest) {
            out.bad("It says you did something there while you were away.".into());
        }
    }
    let same = c.souls.iter().filter(|s| s.name == known.name).count();
    if same > 1 {
        out.lines.push(format!(
            "{same} different players were called {}: only one of them is you.",
            known.name
        ));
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
        // (From before there were signatures: nobody confirmed that.)
        out.marks.entry(h.number).or_default();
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
            rest: Some((1, 2, 3)),
            faults: vec![(5, "a\tb".into())],
        };
        m.save(&p).unwrap();
        let back = Memory::load(&p).unwrap();
        assert_eq!((back.chain, back.at, back.rest), (m.chain, m.at, m.rest));
        assert_eq!(back.faults, [(5, "a b".into())]);
        let _ = std::fs::remove_dir_all(d);
    }

    /// A beacon that says whatever the test wants, to Ann (0), who is in with
    /// Bob (1); Dave (2) is the host.
    struct Liar {
        w: Witness,
        chain: Chain,
        now: u32,
        dir: PathBuf,
    }

    fn flying() -> net::msg::Flying {
        net::msg::Flying {
            ship: 0,
            freq: 0,
            spectating: false,
            entries: 0,
        }
    }

    impl Liar {
        fn new(name: &str, before: impl FnOnce(&mut Memory)) -> Liar {
            let dir = crate::lan::testzone::folder(name);
            let key = Key::load_or_make(&dir).unwrap();
            let mut chain = Chain::new([5; 32]);
            let keys = [key.for_chain(&[5; 32]).id(), [2; 32], [3; 32]];
            for (i, name) in ["Ann", "Bob", "Dave"].iter().enumerate() {
                let mut label = [i as u8; 32];
                if i == 0 {
                    label = server::chain::label(&[5; 32], &key.id());
                }
                chain.add(&Block {
                    persons: vec![PersonLine {
                        number: i as u32,
                        label,
                        key: Some(keys[i]),
                        name: (*name).into(),
                    }],
                    ..Default::default()
                });
            }
            let mut m = Memory {
                chain: [5; 32],
                at: (1, chain.hash_at(1).unwrap()),
                ..Default::default()
            };
            before(&mut m);
            m.save(&dir.join("seen")).unwrap();
            let me = Welcome {
                id: 0,
                name: "Ann".into(),
                zone: "z".into(),
                zone_name: "Z".into(),
                arena: 0,
                flying: flying(),
                host: false,
            };
            let net = net::memory::Net::new(1, 0, 0, 0);
            let w = Witness::new(key, &net.connect(), dir.join("seen"), &me, 0);
            let mut l = Liar {
                w,
                chain,
                now: 0,
                dir,
            };
            for (id, name) in [(1, "Bob"), (2, "Dave")] {
                l.say(ToClient::Entered {
                    id,
                    name: name.into(),
                    flying: flying(),
                    already: true,
                    bot: false,
                });
            }
            l
        }

        fn say(&mut self, m: ToClient) -> Vec<ToServer> {
            self.now += 100;
            self.w.hear(&m, self.now)
        }

        fn begin(&mut self) -> Vec<ToServer> {
            let (entries, head) = self.chain.head();
            let persons = self.chain.souls.iter().enumerate().map(|(i, s)| {
                PersonLine {
                    number: i as u32,
                    label: s.label,
                    key: s.key,
                    name: s.name.clone(),
                }
                .write()
            });
            let m = ToClient::Book {
                id: self.chain.id,
                entries,
                head,
                persons: persons.collect(),
            };
            self.say(m)
        }

        fn since(&mut self, n: u32) {
            let all = self.chain.digests_after(n).to_vec();
            self.say(ToClient::Since { last: true, all });
        }

        /// The honest page, changed by the test: whether she signed it.
        fn page(&mut self, f: impl FnOnce(&mut Page)) -> bool {
            let mut p = Page {
                seconds: 60,
                here: vec![(0, false), (1, false), (2, true)],
                ..Default::default()
            };
            f(&mut p);
            let data = self.chain.add(&Block {
                page: Some(p),
                ..Default::default()
            });
            let data = data.into_bytes();
            let answers = self.say(ToClient::Entry { last: true, data });
            let signed = |a: &ToServer| matches!(a, ToServer::Signed { .. });
            answers.iter().any(signed)
        }

        fn faults(&self) -> usize {
            self.w.memory.faults.len()
        }
    }

    impl Drop for Liar {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn lies_about_who_and_what_arent_signed() {
        let mut l = Liar::new("liar", |_| {});
        l.begin();
        l.since(1);
        assert!(l.page(|_| {}));
        assert_eq!(l.faults(), 0);
        let did = |n: Number, v: u64| {
            let mut r = Record::default();
            r.stats.add(n, v);
            r
        };
        type Lie = Box<dyn FnOnce(&mut Page)>;
        let score = |points| Score {
            points,
            ..Default::default()
        };
        let lies: Vec<(&str, Lie)> = vec![
            (
                "Bob left out",
                Box::new(|p| p.here = vec![(0, false), (2, true)]),
            ),
            ("one too many", Box::new(|p| p.others = 1)),
            ("she is the host", Box::new(|p| p.here[0].1 = true)),
            ("two hosts", Box::new(|p| p.here[1].1 = true)),
            (
                "a score",
                Box::new(move |p| {
                    let _ = p.scores.insert(1, score(999_999));
                }),
            ),
            (
                "her deaths",
                Box::new(move |p| {
                    let _ = p.did.insert(0, did(Number::DeathsBots, 5));
                }),
            ),
            (
                "a day in a minute",
                Box::new(move |p| {
                    let _ = p.did.insert(1, did(Number::Played, 8_640_000));
                }),
            ),
            (
                "kills without end",
                Box::new(move |p| {
                    let _ = p.did.insert(1, did(Number::KillsPeople, 1 << 59));
                }),
            ),
        ];
        for (i, (what, lie)) in lies.into_iter().enumerate() {
            assert!(!l.page(lie), "{what}");
            assert_eq!(l.faults(), i + 1, "{what}");
            // The next honest one is signed again, but doesn't stand for it.
            assert!(l.page(|_| {}), "after {what}");
        }
        let last = l.chain.head().0;
        assert_eq!(l.w.pages[&last].1.unwrap().0, last);
    }

    /// She dies in the moment before she hears of the record.
    #[test]
    fn a_death_before_the_record_is_known_counts() {
        let mut l = Liar::new("early", |_| {});
        let death = net::msg::Death {
            time: 0,
            killer: 0,
            x: 0,
            y: 0,
            vx: 0,
            vy: 0,
            bounty: 0,
        };
        l.w.sent(&ToServer::Died(death));
        l.begin();
        l.since(1);
        let mut r = Record::default();
        r.stats.add(Number::DeathsOwn, 1);
        let once = r.clone();
        assert!(l.page(move |p| {
            p.did.insert(0, once);
        }));
        assert!(
            !l.page(move |p| {
                p.did.insert(0, r);
            }),
            "but only once"
        );
    }

    #[test]
    fn the_host_must_show_that_it_goes_on() {
        // He says nothing.
        let mut l = Liar::new("silent", |_| {});
        l.begin();
        l.w.tick(l.now + PATIENCE - 1);
        assert_eq!(l.faults(), 0);
        let kept = Memory::load(&l.dir.join("seen")).unwrap();
        assert_eq!(kept.at.0, 1, "what she knew isn't lost before that");
        l.w.tick(l.now + PATIENCE);
        assert_eq!(l.faults(), 1);
        // He shows something else.
        let mut l = Liar::new("other", |m| m.at.1 = [9; 32]);
        l.begin();
        l.since(1);
        assert_eq!(l.faults(), 1);
        // She did something while she was away.
        let mut l = Liar::new("away", |m| m.rest = Some((0, 0, 0)));
        let mut r = Record::default();
        r.stats.add(Number::DeathsBots, 500);
        let p = Page {
            did: [(0, r)].into(),
            ..Default::default()
        };
        let mut text = l.chain.first_line();
        let mut c = Chain::new([5; 32]);
        for s in l.chain.souls.clone().iter().enumerate() {
            text += &c.add(&Block {
                persons: vec![PersonLine {
                    number: s.0 as u32,
                    label: s.1.label,
                    key: s.1.key,
                    name: s.1.name.clone(),
                }],
                ..Default::default()
            });
        }
        let page = Block {
            page: Some(p),
            ..Default::default()
        };
        text += &c.add(&page);
        l.chain = c;
        l.begin();
        l.since(1);
        assert_eq!(l.faults(), 0);
        let data = format!("place\t0\nzone\tz\nseason\t0\narena\ta\nend\n{text}");
        let c = check(data.as_bytes(), &l.w.known());
        assert!(
            !c.good && c.flaws[0].contains("while you were away"),
            "{:?}",
            c.lines
        );
    }
}
