//! A zone's scoreboard, kept between games (owner, 2026-12-24): who comes
//! back finds his points, wins and losses as he left them, until the host
//! resets the zone's scores. As ASSS's `persist` keeps the "reset"
//! interval, for each arena.

use crate::chain::{label, Block, Carry, Chain, Deed, End, Hash, Page, PersonLine, Returned, Sig};
use crate::records::{
    hex, id, plain, read_matches, read_record, Head, Mark, Match, Number, Pilot, Record, Stats,
    View, MOST_MATCHES, MOST_PILOTS,
};
use net::msg::{Offer, Score};
use net::player::{Id, Key, Note, Proof};
use net::veil::{self, Lock};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const FIRST_LINE: &str = "subspace-eternal scores 4";
/// Version 3 and before held the totals themselves; now they are added up
/// from the arenas' chains.
const FIRST_LINE_3: &str = "subspace-eternal scores 3";
/// Version 2 had no points in the records, and no `reset`.
const FIRST_LINE_2: &str = "subspace-eternal scores 2";
/// Version 1 had the scoreboard only.
const FIRST_LINE_1: &str = "subspace-eternal scores 1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Arena {
    /// Its hidden number; empty for one that has none.
    number: String,
    name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Person {
    name: String,
    /// Seconds since 1970.
    seen: u64,
    /// By arena.
    scores: BTreeMap<usize, Score>,
    /// The records likewise: since the last reset, and of all time.
    season: BTreeMap<usize, Record<Id>>,
    all: BTreeMap<usize, Record<Id>>,
    /// For `?stats`: as `season`, but his own `?scorereset` clears it too.
    reset: BTreeMap<usize, Stats>,
}

impl Person {
    pub fn arenas(&self) -> impl Iterator<Item = usize> + '_ {
        let some = self.all.iter().filter(|a| !a.1.stats.is_empty());
        some.map(|a| *a.0)
    }

    pub fn seen(&self) -> u64 {
        self.seen
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Inner {
    zone: String,
    /// Counts the resets.
    season: u32,
    /// Arenas only join; one that left the zone may come back.
    arenas: Vec<Arena>,
    /// (Shared, so that a copy of all costs next to nothing: whoever shows or saves
    /// them works on that, and no arena waits.)
    people: BTreeMap<Id, Arc<Person>>,
    /// Number of the last match.
    matches: u32,
}

/// A book, open in this game; no other one on this computer can have it.
#[derive(Debug)]
pub struct Book {
    path: PathBuf,
    inner: Mutex<(Inner, bool)>,
    /// Matches from before there were chains.
    old: Vec<Match>,
    /// By arena. (Taken before `inner` where both are needed.)
    chains: Mutex<Vec<Option<Shelf>>>,
    /// The chains as they are surely on the disk: file, entries.
    synced: Mutex<Vec<(PathBuf, u32)>>,
    saving: Mutex<()>,
    offers: Mutex<Vec<Offered>>,
    /// Offers the host was told of; and what came of those he wanted.
    told: Mutex<Vec<(usize, Offer)>>,
    came: Mutex<Vec<String>>,
    /// Records whose details went when it was opened.
    pub shrunk: Vec<String>,
    /// What was wrong when it was opened, for the session log.
    pub flaws: Vec<String>,
    _lock: File,
}

/// A copy of an arena's record somebody inside has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub place: usize,
    pub from: String,
    pub offer: Offer,
    /// The host said yes.
    pub wanted: bool,
}

/// By player and arena: kills on people and bots that are confirmed.
type Sure = BTreeMap<Id, BTreeMap<usize, (u64, u64)>>;

/// An arena's chain and its file.
#[derive(Debug)]
struct Shelf {
    chain: Chain,
    path: PathBuf,
    /// Entries as they are told to players, the newest last.
    recent: VecDeque<String>,
    /// Entries that aren't in the file yet.
    unsaved: String,
    /// Open once something was written.
    file: Option<veil::Growing>,
    /// An entry made no sense and was left out: a mistake in the game.
    failed: bool,
    /// The beacon signs with this how far the chain goes.
    key: Option<Key>,
    /// People's labels in this chain, as far as they were needed.
    labels: HashMap<Id, Id>,
}

/// Entries kept in memory for those present.
const RECENT: usize = 200;

/// What goes into a page ([`crate::chain::Page`]), with people's own keys.
#[derive(Clone, Debug, Default)]
pub struct PageIn {
    pub season: u32,
    pub seconds: u32,
    pub more: bool,
    pub here: Vec<(Id, bool)>,
    pub others: u32,
    pub did: BTreeMap<Id, Record<Id>>,
    /// `Some(None)`: it isn't kept.
    pub end: Option<Option<Match>>,
    pub begin: Option<(String, u64)>,
    pub deeds: Vec<Deed<Id>>,
}

impl Shelf {
    fn begin(path: PathBuf, id: Hash, first: &Block) -> Shelf {
        let chain = Chain::new(id);
        let mut s = Shelf {
            unsaved: chain.first_line(),
            file: None,
            chain,
            path,
            recent: VecDeque::new(),
            failed: false,
            key: None,
            labels: HashMap::new(),
        };
        s.add(first);
        s
    }

    /// The key beside the chain's file, made if there is none; the chain
    /// says which it is.
    fn take_key(&mut self) {
        // (Without one the record is kept all the same.)
        self.key = Key::at(&self.path.with_extension("key")).ok();
        let Some(id) = self.key.as_ref().map(Key::id) else {
            return;
        };
        if self.chain.keys.last().map(|k| k.0) != Some(id) {
            self.add(&Block {
                by: Some(id),
                ..Default::default()
            });
        }
    }

    /// The labels of all these are at hand now ([`Shelf::number`]).
    fn learn<'a>(&mut self, who: impl Iterator<Item = &'a Id>) {
        let id = self.chain.id;
        for k in who {
            if !self.labels.contains_key(k) {
                self.labels.insert(*k, label(&id, k));
            }
        }
    }

    /// His number in the chain.
    fn number(&self, k: &Id) -> Option<u32> {
        let l = self.labels.get(k).copied();
        let l = l.unwrap_or_else(|| label(&self.chain.id, k));
        self.chain.number_of(&l)
    }

    /// One more entry, written down at once: a player who was told of it
    /// must find it again next time.
    fn add(&mut self, b: &Block) {
        // (What can't be read again would look like somebody's mischief.)
        if Block::read(&b.write()).is_none() {
            self.failed = true;
            return;
        }
        // (The totals of the pages before an entry that stays, or they could
        // never go.)
        if b.stays() && b.sum.is_none() {
            self.sum();
        }
        let text = self.chain.add(b);
        self.unsaved += &text;
        self.recent.push_back(text);
        if self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        // (If it fails, the next save tries again and tells.)
        let _ = self.save();
    }

    /// What the pages since the last totals come to. False: there are none.
    fn sum(&mut self) -> bool {
        let sum = self.chain.sum_up();
        if let Some(b) = &sum {
            self.add(b);
        }
        sum.is_some()
    }

    /// The pages totals stand for go from the file (owner, 2026-12-25).
    /// What it was and what it is, in bytes.
    fn shrink(&mut self) -> std::io::Result<Option<(usize, usize)>> {
        let text = veil::read_text(&self.path, Lock::default())?;
        let Some(short) = Chain::shrink(&text, None) else {
            return Ok(None);
        };
        // (Windows gives a file a new content only when nobody has it open.)
        self.file = None;
        write_whole(&self.path, &short)?;
        if let Some((c, _)) = Chain::read(&short) {
            self.chain = c;
        }
        Ok(Some((text.len(), short.len())))
    }

    fn save(&mut self) -> std::io::Result<()> {
        if self.unsaved.is_empty() {
            return Ok(());
        }
        if self.file.is_none() {
            self.file = Some(veil::Growing::reopen(&self.path, Lock::default())?);
        }
        if let Some(f) = &mut self.file {
            f.add(self.unsaved.as_bytes(), false)?;
        }
        self.unsaved.clear();
        Ok(())
    }
}

/// A file changes all at once, or not at all.
pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    veil::write_growing(path, Lock::default(), text.as_bytes())
}

/// The file of an arena's chain.
fn chain_path(book: &Path, place: usize) -> PathBuf {
    book.with_extension(format!("{place}.chain"))
}

/// A beacon's signature under a copy, as it is sent.
pub fn write_word(key: &Id, sig: &Proof) -> String {
    format!("{}\t{}\n", hex(key), hex(sig))
}

pub fn read_word(line: &str) -> Option<(Id, Proof)> {
    let (key, sig) = line.split_once('\t')?;
    if sig.len() != 128 || !sig.is_ascii() {
        return None;
    }
    let sig = [id(&sig[..64])?, id(&sig[64..])?].concat();
    Some((id(key)?, sig.try_into().ok()?))
}

/// A copy a player gave back, until the zone is deployed again.
fn returned_path(book: &Path, place: usize) -> PathBuf {
    book.with_extension(format!("{place}.returned"))
}

/// Such a copy takes the chain's place; what was there is kept beside it.
/// `None`: there is none. `Some(false)`: more was played here since, and the
/// record stays as it is. (Cut off anywhere, the next time goes on from
/// there.)
fn put_back(book: &Path, place: usize) -> std::io::Result<Option<bool>> {
    let (from, at) = (returned_path(book, place), chain_path(book, place));
    if !from.exists() {
        return Ok(None);
    }
    let found = read_chain(&from).filter(|c| c.0.flaws.is_empty());
    let was = read_chain(&at).map(|c| c.0);
    let ready = found.as_ref().is_some_and(|(c, ..)| {
        let last = c.returned.last();
        c.just_returned && last.is_some_and(|r| r.at + 1 >= c.head().0)
    });
    let better = |c: &Chain| was.as_ref().is_none_or(|w| w.wins_by(c));
    let Some((mut copy, whole, _)) = found.filter(|c| ready || better(&c.0)) else {
        std::fs::rename(&from, from.with_extension(format!("not-used-{}", now())))?;
        return Ok(Some(false));
    };
    if !ready {
        // First the copy says all there is to say; then the files change.
        let was = was.unwrap_or_default();
        let at = copy.head().0 + 1;
        let sum = copy.sum_up().map(|b| copy.add(&b)).unwrap_or_default();
        let mut returned = vec![Returned {
            id: was.id,
            entries: was.head().0,
            time: now(),
            at,
            // (Higher than any before it, also one nobody knows of now.)
            era: (was.era.max(copy.era) + 1).max(u32::try_from(now()).unwrap_or(0)),
        }];
        // (Whoever knows only the ones before it learns of those too.)
        let other = |r: &&Returned| r.id != copy.id && !copy.returned.contains(r);
        returned.extend(was.returned.iter().filter(other).map(|r| Returned {
            at: 0,
            era: 0,
            ..*r
        }));
        // The one that counts stands last.
        returned.reverse();
        let text = sum
            + &copy.add(&Block {
                returned,
                ..Default::default()
            });
        let mut all = veil::salvage(Lock::default(), &std::fs::read(&from)?).0;
        all.truncate(whole);
        all.extend(text.as_bytes());
        veil::write_growing(&from, Lock::default(), &all)?;
    }
    if at.exists() {
        std::fs::rename(&at, at.with_extension(format!("before-{}", now())))?;
    }
    std::fs::rename(&from, &at)?;
    Ok(Some(true))
}

fn read_chain(path: &Path) -> Option<(Chain, usize, usize)> {
    let b = veil::salvage(Lock::default(), &std::fs::read(path).ok()?).0;
    let text = String::from_utf8_lossy(&b);
    let (c, whole) = Chain::read(&text)?;
    // (With junk in it the lengths don't compare: nothing is cut off then.)
    let sound = matches!(text, std::borrow::Cow::Borrowed(_));
    Some((c, if sound { whole } else { b.len() }, b.len()))
}

/// What a list of books shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub zone: String,
    pub players: usize,
    /// With a record.
    pub pilots: usize,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Inner {
    fn write(&self) -> String {
        let mut t = format!("{FIRST_LINE}\nzone\t{}\n", plain(&self.zone));
        t += &format!("season\t{}\nmatches\t{}\n", self.season, self.matches);
        // (For lists of zones, without adding up the chains.)
        let some = |f: fn(&&Arc<Person>) -> bool| self.people.values().filter(f).count();
        t += &format!(
            "count\t{}\t{}\n",
            some(|p| !p.scores.is_empty()),
            some(|p| !p.all.is_empty())
        );
        for a in &self.arenas {
            t += &format!("arena\t{}\t{}\n", plain(&a.number), plain(&a.name));
        }
        for (key, p) in &self.people {
            t += &format!("player\t{}\t{}\t{}\n", hex(key), p.seen, plain(&p.name));
        }
        // Shows that it is whole.
        t + "end\n"
    }

    /// `None`: not a whole, sound book.
    fn read(text: &str) -> Option<Inner> {
        let mut lines = text.lines();
        let first = lines.next()?;
        if ![FIRST_LINE, FIRST_LINE_3, FIRST_LINE_2, FIRST_LINE_1].contains(&first) {
            return None;
        }
        let mut b = Inner::default();
        let mut last = None;
        for l in lines {
            let f: Vec<&str> = l.split('\t').collect();
            match f[..] {
                ["count", ..] => {}
                ["zone", name] => b.zone = name.to_owned(),
                ["season", n] => b.season = n.parse().ok()?,
                ["matches", n] => b.matches = n.parse().ok()?,
                ["stats" | "beat", ..] => {
                    let p = b.him(&last?)?;
                    if read_record(&f, &mut p.season, &mut p.all, id)? >= b.arenas.len() {
                        return None;
                    }
                }
                ["reset", arena, stats] => {
                    let arena: usize = arena.parse().ok()?;
                    if arena >= b.arenas.len() {
                        return None;
                    }
                    let p = b.him(&last?)?;
                    p.reset.insert(arena, Stats::read(stats)?);
                }
                ["arena", number, name] => b.arenas.push(Arena {
                    number: number.to_owned(),
                    name: name.to_owned(),
                }),
                ["player", key, seen, name] => {
                    let key = id(key)?;
                    let p = Person {
                        name: name.to_owned(),
                        seen: seen.parse().ok()?,
                        ..Default::default()
                    };
                    b.people.insert(key, Arc::new(p));
                    last = Some(key);
                }
                ["score", arena, points, kill_points, wins, losses] => {
                    let arena: usize = arena.parse().ok()?;
                    if arena >= b.arenas.len() {
                        return None;
                    }
                    let s = Score {
                        points: points.parse().ok()?,
                        kill_points: kill_points.parse().ok()?,
                        wins: wins.parse().ok()?,
                        losses: losses.parse().ok()?,
                    };
                    b.him(&last?)?.scores.insert(arena, s);
                }
                ["end"] => {
                    if [FIRST_LINE_2, FIRST_LINE_1].contains(&first) {
                        b.everybody().for_each(Person::catch_up);
                    }
                    return Some(b);
                }
                _ => return None,
            }
        }
        None
    }
}

impl Person {
    /// From an older version: his points were on the scoreboard only.
    fn catch_up(&mut self) {
        for (arena, r) in &self.season {
            self.reset.insert(*arena, r.stats.clone());
        }
        for (arena, s) in &self.scores {
            let mut points = Stats::default();
            for (which, n) in [
                (Number::KillPoints, s.kill_points),
                (Number::FlagPoints, s.points.saturating_sub(s.kill_points)),
            ] {
                points.add(which, n.max(0) as u64);
            }
            if !points.is_empty() {
                self.reset.entry(*arena).or_default().merge(&points);
                self.all.entry(*arena).or_default().stats.merge(&points);
                self.season.entry(*arena).or_default().stats.merge(&points);
            }
        }
    }
}

/// The file of a book's matches.
fn matches_path(path: &Path) -> PathBuf {
    path.with_extension("matches")
}

/// The matches in the file, the last `most`.
fn load_matches(path: &Path, most: usize) -> Vec<Match> {
    let text = veil::read(&matches_path(path), Lock::default()).unwrap_or_default();
    let mut all = read_matches(&String::from_utf8_lossy(&text));
    all.drain(..all.len().saturating_sub(most));
    // (Nobody signed anything then, whatever the file says now.)
    for m in &mut all {
        m.head.mark = Mark::Nobody;
        m.signers.clear();
    }
    all
}

impl Inner {
    /// What the arena's chain adds up to is what counts, whatever else the
    /// book says.
    fn take(&mut self, place: usize, c: &Chain) {
        for p in self.everybody() {
            p.scores.remove(&place);
            p.season.remove(&place);
            p.all.remove(&place);
            p.reset.remove(&place);
        }
        let known: BTreeMap<Id, Id> = (self.people.keys())
            .map(|k| (label(&c.id, k), *k))
            .collect();
        // One the book has lost goes by his label until he comes again.
        let ids: Vec<Id> = (c.souls.iter())
            .map(|s| known.get(&s.label).copied().unwrap_or(s.label))
            .collect();
        let real = |r: &Record<u32>| Record {
            stats: r.stats.clone(),
            beaten: (r.beaten.iter())
                .filter_map(|(n, k)| Some((*ids.get(*n as usize)?, *k)))
                .collect(),
        };
        for (s, who) in c.souls.iter().zip(&ids) {
            let p = self.him_or_new(who);
            if p.name.is_empty() || s.seen > p.seen {
                p.name.clone_from(&s.name);
            }
            p.seen = p.seen.max(s.seen);
            for (from, to) in [(&s.season, &mut p.season), (&s.all, &mut p.all)] {
                if !from.is_empty() {
                    to.insert(place, real(from));
                }
            }
            if !s.reset.is_empty() {
                p.reset.insert(place, s.reset.clone());
            }
            if let Some(score) = s.score.filter(|s| *s != Score::default()) {
                p.scores.insert(place, score);
            }
        }
        self.season = self.season.max(c.season);
        let last = c.matches.last().map_or(0, |m| m.game.head.number);
        self.matches = self.matches.max(last);
    }

    /// Somebody the book had lost is there again.
    fn found(&mut self, lost: &Id, who: &Id) {
        let Some(old) = self.people.remove(lost) else {
            return;
        };
        for p in self.everybody() {
            for r in p.season.values_mut().chain(p.all.values_mut()) {
                if let Some(n) = r.beaten.remove(lost) {
                    r.beaten.insert(*who, n);
                }
            }
        }
        let old = Arc::unwrap_or_clone(old);
        let p = self.him_or_new(who);
        p.seen = p.seen.max(old.seen);
        // (Each arena has a label of its own: nothing is there twice.)
        p.scores.extend(old.scores);
        p.season.extend(old.season);
        p.all.extend(old.all);
        p.reset.extend(old.reset);
    }

    /// Each one's kills somebody besides the host confirmed, by arena.
    fn sure<'a>(&self, chains: impl Iterator<Item = Option<&'a Chain>>) -> Sure {
        let mut out = Sure::new();
        for (place, c) in chains.enumerate() {
            let Some(c) = c else { continue };
            let sure = c.sure();
            let by: BTreeMap<Id, (u64, u64)> = c.souls.iter().map(|s| s.label).zip(sure).collect();
            for who in self.people.keys() {
                let found = by.get(&label(&c.id, who)).or_else(|| by.get(who));
                if let Some(s) = found.filter(|s| **s != (0, 0)) {
                    out.entry(*who).or_default().insert(place, *s);
                }
            }
        }
        out
    }

    fn him(&mut self, who: &Id) -> Option<&mut Person> {
        self.people.get_mut(who).map(Arc::make_mut)
    }

    fn him_or_new(&mut self, who: &Id) -> &mut Person {
        Arc::make_mut(self.people.entry(*who).or_default())
    }

    fn everybody(&mut self) -> impl Iterator<Item = &mut Person> {
        self.people.values_mut().map(Arc::make_mut)
    }

    fn view(&self, matches: &[Head], sure: &Sure) -> View {
        let name = |k: &Id| (self.people.get(k)).map_or("somebody".into(), |p| p.name.clone());
        let named = |all: &BTreeMap<usize, Record<Id>>| {
            (all.iter())
                .map(|(arena, r)| {
                    let mut n = Record::<String> {
                        stats: r.stats.clone(),
                        ..Default::default()
                    };
                    for (k, times) in &r.beaten {
                        *n.beaten.entry(name(k)).or_default() += times;
                    }
                    (*arena, n)
                })
                .collect()
        };
        let mut people: Vec<(&Id, &Arc<Person>)> = (self.people.iter())
            .filter(|p| !p.1.all.is_empty())
            .collect();
        people.sort_by_key(|(_, p)| (std::cmp::Reverse(p.seen), &p.name));
        View {
            zone: self.zone.clone(),
            season: self.season,
            arenas: self.arenas.iter().map(|a| a.name.clone()).collect(),
            pilots: (people.into_iter().take(MOST_PILOTS))
                .map(|(k, p)| Pilot {
                    sure: sure.get(k).cloned().unwrap_or_default(),
                    name: p.name.clone(),
                    seen: p.seen,
                    season: named(&p.season),
                    all: named(&p.all),
                })
                .collect(),
            matches: matches.iter().rev().cloned().collect(),
        }
    }
}

/// What the book in `path` shows, without opening it.
pub fn view(path: &Path) -> Option<View> {
    let (b, chains) = look(path)?;
    let old = load_matches(path, MOST_MATCHES);
    let sure = b.sure(chains.iter().map(Option::as_ref));
    Some(b.view(&heads(&old, chains.iter().flatten()), &sure))
}

/// The book in `path` and its chains, without opening it.
fn look(path: &Path) -> Option<(Inner, Vec<Option<Chain>>)> {
    let mut b = Inner::read(&veil::read_text(path, Lock::default()).ok()?)?;
    let chains: Vec<Option<Chain>> = (0..b.arenas.len())
        .map(|i| read_chain(&chain_path(path, i)).map(|c| c.0))
        .collect();
    for (i, c) in chains.iter().enumerate() {
        if let Some(c) = c {
            b.take(i, c);
        }
    }
    Some((b, chains))
}

/// All matches, the oldest first, and how sure they are.
fn heads<'a>(old: &[Match], chains: impl Iterator<Item = &'a Chain>) -> Vec<Head> {
    let mut all: Vec<Head> = old.iter().map(|m| m.head.clone()).collect();
    for c in chains {
        let newest = c.matches.len().saturating_sub(MOST_MATCHES);
        all.extend(c.matches[newest..].iter().map(|m| Head {
            mark: c.mark(m),
            ..m.game.head.clone()
        }));
    }
    all.sort_by_key(|h| h.number);
    all.drain(..all.len().saturating_sub(MOST_MATCHES));
    all
}

/// Match `number` as it is shown.
fn shown(c: &Chain, number: u32) -> Option<Match> {
    let m = c.a_match(number)?;
    let mut out = m.game.clone();
    out.head.mark = c.mark(m);
    let (did, not) = c.signers(m);
    let all = did.iter().map(|n| (n, true));
    out.story = c.story(m);
    out.signers = (all.chain(not.iter().map(|n| (n, false))))
        .map(|(n, did)| ((*n).to_owned(), did))
        .collect();
    Some(out)
}

/// Where chains are shown together, the matches of each are numbered from
/// this on, times its place in the list: they may have the same numbers.
pub const NEXT: u32 = 10_000_000;

/// What these chains show, without a book: somebody's copies. Everybody goes
/// by his name, as nothing else is known of him.
pub fn view_chains(zone: &str, all: &[Chain]) -> View {
    let mut out = View {
        zone: zone.to_owned(),
        ..Default::default()
    };
    let mut pilots: BTreeMap<String, Pilot> = BTreeMap::new();
    for (i, c) in all.iter().enumerate() {
        let (number, name) = c.arena.clone();
        let older = all[..i].iter().filter(|k| k.arena == c.arena).count();
        let mut b = Inner {
            arenas: vec![Arena { number, name }],
            ..Default::default()
        };
        b.take(0, c);
        let sure = b.sure([Some(c)].into_iter());
        let v = b.view(&heads(&[], [c].into_iter()), &sure);
        let name = v.arenas.into_iter().next().unwrap_or_default();
        out.arenas.push(match older {
            0 => name,
            n => format!("{name} (before, {n})"),
        });
        out.season = out.season.max(v.season);
        let mut twice: BTreeMap<String, u32> = BTreeMap::new();
        for p in v.pilots {
            let n = twice.entry(p.name.clone()).or_default();
            *n += 1;
            let name = match *n {
                1 => p.name.clone(),
                n => format!("{} ({n})", p.name),
            };
            let all = pilots.entry(name.clone()).or_default();
            all.name = name;
            all.seen = all.seen.max(p.seen);
            all.season.extend(p.season.into_values().map(|r| (i, r)));
            all.all.extend(p.all.into_values().map(|r| (i, r)));
            all.sure.extend(p.sure.into_values().map(|s| (i, s)));
        }
        out.matches.extend(v.matches.into_iter().map(|h| Head {
            arena: i,
            number: h.number.saturating_add(NEXT.saturating_mul(i as u32)),
            ..h
        }));
    }
    out.pilots = pilots.into_values().collect();
    out.pilots.sort_by_key(|p| std::cmp::Reverse(p.seen));
    out.matches.sort_by_key(|h| std::cmp::Reverse(h.start));
    out
}

pub fn match_of_chains(all: &[Chain], number: u32) -> Option<Match> {
    shown(all.get((number / NEXT) as usize)?, number % NEXT)
}

/// Every arena's chain of the book in `path`, each with its arena's name,
/// checked signature for signature.
pub fn check(path: &Path) -> Vec<(String, Option<Chain>)> {
    let b = veil::read_text(path, Lock::default()).ok();
    let names = b.and_then(|t| Inner::read(&t)).unwrap_or_default().arenas;
    (names.into_iter().enumerate())
        .map(|(i, a)| (a.name, read_chain(&chain_path(path, i)).map(|c| c.0)))
        .collect()
}

/// One of its matches.
pub fn a_match(path: &Path, number: u32) -> Option<Match> {
    let found = look(path)?
        .1
        .iter()
        .flatten()
        .find_map(|c| shown(c, number));
    if found.is_some() {
        return found;
    }
    let all = load_matches(path, usize::MAX);
    all.into_iter().rev().find(|m| m.head.number == number)
}

/// The book in `path`, without opening it.
pub fn about(path: &Path) -> Option<About> {
    let text = veil::read_text(path, Lock::default()).ok()?;
    let line = |what: &str| {
        let l = text.lines().take(10).find_map(|l| l.strip_prefix(what))?;
        l.strip_prefix('\t')
    };
    if let (Some(zone), Some((a, b))) =
        (line("zone"), line("count").and_then(|l| l.split_once('\t')))
    {
        return Some(About {
            zone: zone.to_owned(),
            players: a.parse().ok()?,
            pilots: b.parse().ok()?,
        });
    }
    let (b, _) = look(path)?;
    let with_score = b.people.values().filter(|p| !p.scores.is_empty()).count();
    let pilots = b.people.values().filter(|p| !p.all.is_empty()).count();
    Some(About {
        zone: b.zone,
        players: with_score,
        pilots,
    })
}

impl Book {
    /// Open the book in `path`, or begin it. Also what to tell the host.
    pub fn open(path: &Path, zone: &str) -> Result<(Book, Option<String>), String> {
        let fail = |e: std::io::Error| format!("the zone's scores can't be opened ({e})");
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        let lock = File::create(path.with_extension("lock")).map_err(fail)?;
        if lock.try_lock().is_err() {
            return Err("another copy of the game has this zone's scores open".into());
        }
        let mut lost = false;
        let mut inner = match std::fs::read(path) {
            Ok(b) => {
                let b = veil::salvage(Lock::default(), &b).0;
                match Inner::read(&String::from_utf8_lossy(&b)) {
                    Some(book) => {
                        // The totals move into the chains: the old book stays
                        // beside them.
                        let before = path.with_extension("scores-before");
                        if !b.starts_with(FIRST_LINE.as_bytes()) && !before.exists() {
                            std::fs::copy(path, before).map_err(fail)?;
                        }
                        book
                    }
                    None => {
                        // Kept: somebody may want to look at it.
                        let aside = path.with_extension(format!("damaged-{}", now()));
                        std::fs::rename(path, aside).map_err(fail)?;
                        lost = true;
                        Inner::default()
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Inner::default(),
            Err(e) => return Err(fail(e)),
        };
        inner.zone = zone.to_owned();
        let (mut chains, mut flaws, mut altered) = (Vec::new(), Vec::new(), false);
        let (mut back, mut unused) = (false, false);
        let mut returned = Vec::new();
        // (More chains than arenas: the book itself was lost.)
        while chains.len() < inner.arenas.len()
            || chain_path(path, chains.len()).exists()
            || returned_path(path, chains.len()).exists()
        {
            let (i, at) = (chains.len(), chain_path(path, chains.len()));
            match put_back(path, i).map_err(fail)? {
                Some(true) => {
                    back = true;
                    returned.push(i);
                }
                Some(false) => unused = true,
                None => {}
            }
            // Not even its first entry is whole: the computer went off while
            // it was begun, and it is begun again.
            if std::fs::read(&at)
                .is_ok_and(|b| crate::chain::hardly_begun(&veil::salvage(Lock::default(), &b).0))
            {
                std::fs::remove_file(&at).map_err(fail)?;
            }
            let found = read_chain(&at);
            if found.is_none() && at.exists() {
                let aside = at.with_extension(format!("damaged-{}", now()));
                std::fs::rename(&at, aside).map_err(fail)?;
                flaws.push(format!("arena {i}: its record can't be read"));
                altered = true;
            }
            if i == inner.arenas.len() {
                let (number, name) =
                    (found.as_ref()).map_or_else(Default::default, |c| c.0.arena.clone());
                inner.arenas.push(Arena { number, name });
            }
            let Some((chain, whole, all)) = found else {
                chains.push(None);
                continue;
            };
            if whole < all {
                let b = std::fs::read(&at).map_err(fail)?;
                let mut b = veil::salvage(Lock::default(), &b).0;
                b.truncate(whole);
                veil::write_growing(&at, Lock::default(), &b).map_err(fail)?;
            }
            altered |= !chain.flaws.is_empty();
            let name = &inner.arenas[i].name;
            flaws.extend(chain.flaws.iter().map(|f| format!("{name}: {f}")));
            inner.take(i, &chain);
            chains.push(Some(Shelf {
                chain,
                path: at,
                recent: VecDeque::new(),
                labels: HashMap::new(),
                unsaved: String::new(),
                file: None,
                failed: false,
                key: None,
            }));
        }
        // (A copy that was put back may be from before a reset: its season is
        // over then. If it is from a later one, the others only take on the
        // number.)
        for (i, s) in chains.iter_mut().enumerate() {
            let Some(s) = s else { continue };
            if s.chain.season != inner.season {
                let mut b = Block::default();
                if back && !returned.contains(&i) {
                    b.season = Some(inner.season);
                } else {
                    b.reset = Some(inner.season);
                }
                s.add(&b);
                inner.take(i, &s.chain);
            }
        }
        // A match that was on when the computer went off ends here.
        for (i, s) in chains.iter_mut().enumerate() {
            let Some(s) = s.as_mut().filter(|s| s.chain.is_open()) else {
                continue;
            };
            let end = match s.chain.broken_off("") {
                Some(mut m) => {
                    inner.matches += 1;
                    m.head.number = inner.matches;
                    m.head.season = inner.season;
                    m.head.arena = i;
                    m.head.arena_name.clone_from(&inner.arenas[i].name);
                    End::Match(m)
                }
                None => End::Dropped,
            };
            s.add(&Block {
                page: Some(Page {
                    time: now(),
                    season: inner.season,
                    end: Some(end),
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        // The details of the last session go: after a crash they are still
        // there.
        let mut shrunk = Vec::new();
        for (i, s) in chains.iter_mut().enumerate() {
            let Some(s) = s else { continue };
            s.sum();
            s.save().map_err(fail)?;
            match s.shrink() {
                Ok(Some((was, is))) => {
                    shrunk.push(format!("arena {i}: {was} bytes of records are now {is}"));
                }
                Ok(None) => {}
                // (All is there still; the next time will do.)
                Err(e) => shrunk.push(format!("ERROR arena {i}: its record can't shrink: {e}")),
            }
        }
        let old = load_matches(path, MOST_MATCHES);
        let last = old.last().map_or(0, |m| m.head.number);
        inner.matches = inner.matches.max(last);
        let note = if altered {
            Some(
                "Somebody or something changed this zone's records outside the game. What was \
                 changed is marked as altered and doesn't count any more.",
            )
        } else if back {
            Some(
                "The copy of this zone's records is back. What was there instead is kept beside it, \
                 in the folder with the scores.",
            )
        } else if unused {
            Some(
                "A player's copy of the records was here to be put back, but by now yours have more \
                 in them. Yours stay.",
            )
        } else if lost && inner.people.is_empty() {
            Some(
                "The file with this zone's scores was damaged. It was put aside, and everybody \
                 starts at nothing.",
            )
        } else {
            None
        };
        let book = Book {
            path: path.to_owned(),
            old,
            chains: Mutex::new(chains),
            synced: Mutex::default(),
            saving: Mutex::default(),
            offers: Mutex::default(),
            told: Mutex::default(),
            came: Mutex::default(),
            inner: Mutex::new((inner, true)),
            flaws,
            shrunk,
            _lock: lock,
        };
        Ok((book, note.map(str::to_owned)))
    }

    fn chain<T>(&self, place: usize, f: impl FnOnce(&mut Shelf) -> T) -> Option<T> {
        let mut all = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        Some(f(all.get_mut(place)?.as_mut()?))
    }

    fn with<T>(&self, f: impl FnOnce(&mut (Inner, bool)) -> T) -> T {
        f(&mut self.inner.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The zone's arenas now, (number, name): each one's place in the book.
    /// Known by number, else by name: also one built anew keeps its scores.
    pub fn places(&self, arenas: &[(String, String)]) -> Vec<usize> {
        let places = self.find_places(arenas);
        self.begin_chains();
        places
    }

    fn find_places(&self, arenas: &[(String, String)]) -> Vec<usize> {
        self.with(|(b, changed)| {
            *changed = true;
            let mut out: Vec<Option<usize>> = vec![None; arenas.len()];
            for by_number in [true, false] {
                for (i, (number, name)) in arenas.iter().enumerate() {
                    if out[i].is_some() {
                        continue;
                    }
                    let same = |a: &Arena| {
                        if by_number {
                            !number.is_empty() && a.number == *number
                        } else {
                            a.name.eq_ignore_ascii_case(name)
                        }
                    };
                    let found = (0..b.arenas.len())
                        .find(|&at| same(&b.arenas[at]) && !out.contains(&Some(at)));
                    out[i] = found;
                }
            }
            (out.into_iter().zip(arenas))
                .map(|(at, (number, name))| {
                    let a = Arena {
                        number: number.clone(),
                        name: name.clone(),
                    };
                    match at {
                        Some(at) => {
                            b.arenas[at] = a;
                            at
                        }
                        None => {
                            b.arenas.push(a);
                            b.arenas.len() - 1
                        }
                    }
                })
                .collect()
        })
    }

    /// Each arena without a chain gets one, with what the book knew of it
    /// before.
    fn begin_chains(&self) {
        let mut chains = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        self.with(|(b, _)| {
            chains.resize_with(b.arenas.len(), || None);
            for (place, slot) in chains.iter_mut().enumerate().filter(|c| c.1.is_none()) {
                let a = &b.arenas[place];
                let Ok(id) = net::player::random() else {
                    continue;
                };
                // All in one entry: there is either everything or nothing.
                let mut carry = Block {
                    arena: Some((a.number.clone(), a.name.clone())),
                    reset: (b.season != 0).then_some(b.season),
                    ..Default::default()
                };
                let known = |p: &Person| {
                    p.scores.contains_key(&place)
                        || p.season.contains_key(&place)
                        || p.all.contains_key(&place)
                        || p.reset.contains_key(&place)
                };
                let old: Vec<(&Id, &Arc<Person>)> =
                    b.people.iter().filter(|p| known(p.1)).collect();
                let numbers: BTreeMap<&Id, u32> = old.iter().map(|p| p.0).zip(0..).collect();
                let of = |r: Option<&Record<Id>>| -> Record<u32> {
                    r.map_or_else(Default::default, |r| Record {
                        stats: r.stats.clone(),
                        beaten: (r.beaten.iter())
                            .filter_map(|(k, n)| Some((*numbers.get(k)?, *n)))
                            .collect(),
                    })
                };
                for (k, p) in &old {
                    let n = numbers[k];
                    carry.persons.push(PersonLine {
                        number: n,
                        label: label(&id, k),
                        key: None,
                        name: plain(&p.name),
                    });
                    let c = Carry {
                        season: of(p.season.get(&place)),
                        all: of(p.all.get(&place)),
                        reset: p.reset.get(&place).cloned().unwrap_or_default(),
                    };
                    if c != Carry::default() {
                        carry.carry.insert(n, c);
                    }
                    if let Some(s) = p.scores.get(&place) {
                        carry.carry_scores.insert(n, *s);
                    }
                }
                *slot = Some(Shelf::begin(chain_path(&self.path, place), id, &carry));
            }
        });
        for s in chains.iter_mut().flatten().filter(|s| s.key.is_none()) {
            s.take_key();
        }
    }

    /// Somebody is in the arena: his number in its chain. `key`: what he
    /// signs with, once his game said. An entry says who he is each time: so
    /// everybody there knows him.
    pub fn person(&self, place: usize, who: &Id, name: &str, key: Option<Id>) -> Option<u32> {
        let mut chains = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        self.with(|(b, _)| {
            if !b.people.contains_key(who) {
                for s in chains.iter().flatten() {
                    b.found(&label(&s.chain.id, who), who);
                }
            }
        });
        let s = chains.get_mut(place)?.as_mut()?;
        let label = label(&s.chain.id, who);
        let name = plain(name);
        let number = s.chain.number_of(&label);
        let n = number.unwrap_or(s.chain.souls.len() as u32);
        let known = s.chain.souls.get(n as usize);
        if key.is_none() || known.is_none_or(|k| k.key.is_none()) {
            s.add(&Block {
                persons: vec![PersonLine {
                    number: n,
                    label,
                    key: known.and_then(|k| k.key).or(key),
                    name,
                }],
                ..Default::default()
            });
        }
        Some(n)
    }

    /// The key somebody signs with here, as the chain has it.
    pub fn signs_with(&self, place: usize, number: u32) -> Option<Id> {
        self.chain(place, |s| s.chain.souls.get(number as usize)?.key)?
    }

    /// Those with these numbers, as in the chain.
    pub fn persons(&self, place: usize, numbers: &[u32]) -> Vec<PersonLine> {
        let line = |s: &Shelf, n: u32| {
            let p = s.chain.souls.get(n as usize)?;
            Some(PersonLine {
                number: n,
                label: p.label,
                key: p.key,
                name: p.name.clone(),
            })
        };
        self.chain(place, |s| {
            numbers.iter().filter_map(|n| line(s, *n)).collect()
        })
        .unwrap_or_default()
    }

    /// Whether a scoreboard line changed that isn't in the chain.
    pub fn scores_wait(&self, place: usize) -> bool {
        let mut chains = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        let Some(Some(s)) = chains.get_mut(place) else {
            return false;
        };
        let b = self.with(|(b, _)| b.clone());
        s.learn(b.people.keys());
        let c = &s.chain;
        {
            b.season == c.season
                && b.people.iter().any(|(k, p)| {
                    let score = p.scores.get(&place).copied().unwrap_or_default();
                    let n = s.number(k);
                    n.is_some_and(|n| c.souls[n as usize].score.unwrap_or_default() != score)
                })
        }
    }

    /// A page for the arena's chain ([`Book::add`] has counted what is in
    /// it). Its entry's number and fingerprint.
    pub fn page(&self, place: usize, p: PageIn) -> Option<(u32, Hash)> {
        let mut chains = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        let s = chains.get_mut(place)?.as_mut()?;
        self.with(|(b, _)| s.learn(b.people.keys()));
        let c = &s.chain;
        let number = |k: &Id| s.number(k);
        let mut page = Page {
            time: now(),
            seconds: p.seconds,
            season: p.season,
            more: p.more,
            here: (p.here.iter())
                .filter_map(|(k, host)| Some((number(k)?, *host)))
                .collect(),
            others: p.others,
            begin: p.begin,
            deeds: Some(p.deeds.iter().map(|d| d.map(&number)).collect()),
            ..Default::default()
        };
        for (k, r) in &p.did {
            if let Some(n) = number(k).filter(|_| !r.is_empty()) {
                let beaten = r.beaten.iter();
                let r = Record {
                    stats: r.stats.clone(),
                    beaten: beaten.filter_map(|(k, t)| Some((number(k)?, *t))).collect(),
                };
                page.did.insert(n, r);
            }
        }
        self.with(|(b, _)| {
            if p.season == b.season && p.season == c.season {
                for (k, person) in &b.people {
                    let score = person.scores.get(&place).copied().unwrap_or_default();
                    let Some(n) = number(k) else { continue };
                    if c.souls[n as usize].score.unwrap_or_default() != score {
                        page.scores.insert(n, score);
                    }
                }
            }
            page.end = p.end.map(|m| match m {
                None => End::Dropped,
                Some(mut m) => {
                    b.matches += 1;
                    m.head.number = b.matches;
                    m.head.season = p.season;
                    m.head.arena = place;
                    m.head.arena_name = plain(&b.arenas[place].name);
                    for e in &mut m.entrants {
                        e.key = e
                            .key
                            .filter(|k| number(k).is_some())
                            .map(|k| label(&c.id, &k));
                    }
                    End::Match(m)
                }
            });
        });
        s.add(&Block {
            page: Some(page),
            ..Default::default()
        });
        Some(s.chain.head())
    }

    /// Signatures; they were checked.
    pub fn sign(&self, place: usize, sigs: Vec<Sig>) {
        let b = Block {
            sigs,
            ..Default::default()
        };
        self.chain(place, |s| s.add(&b));
    }

    /// The totals since the last ones, for everybody there to sign: which
    /// entry it is. `None`: nothing was done since.
    pub fn sum(&self, place: usize) -> Option<u32> {
        self.chain(place, |s| s.sum().then(|| s.chain.head().0))?
    }

    /// What the beacon signs with in this chain.
    pub fn signs(&self, place: usize) -> Option<Id> {
        self.chain(place, |s| s.key.as_ref().map(Key::id))?
    }

    /// The beacon's word how far the chain surely goes: only what is on the
    /// disk itself, or a power cut would make a liar of an honest host.
    pub fn vouch(&self, place: usize) -> Option<(u32, Proof)> {
        let path = chain_path(&self.path, place);
        let synced = self.synced.lock().unwrap_or_else(|e| e.into_inner());
        let n = synced.iter().find(|s| s.0 == path)?.1;
        drop(synced);
        self.chain(place, |s| {
            let (c, key) = (&s.chain, s.key.as_ref()?);
            Some((n, key.vouch(&c.id, c.era, n, &c.hash_at(n)?)))
        })?
    }

    /// How often a copy was put back in the arena.
    pub fn era(&self, place: usize) -> u32 {
        self.chain(place, |s| s.chain.era).unwrap_or(0)
    }

    /// The copies that were put back in the arena, the last ones.
    pub fn returned(&self, place: usize) -> Vec<Returned> {
        let all = self.chain(place, |s| s.chain.returned.clone());
        let all = all.unwrap_or_default();
        all[all.len().saturating_sub(20)..].to_vec()
    }

    /// Somebody's game has a copy of the arena's record with more in it.
    /// Whether that is news to the host.
    pub fn offered(&self, place: usize, from: &str, o: Offer) -> bool {
        // (One is here already: it waits to be put back.)
        if returned_path(&self.path, place).exists() {
            return false;
        }
        let mut all = self.offers.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|x| (x.place, &x.from[..]) != (place, from));
        if all.len() < 50 {
            all.push(Offered {
                place,
                from: from.into(),
                offer: o.clone(),
                wanted: false,
            });
        }
        drop(all);
        let mut told = self.told.lock().unwrap_or_else(|e| e.into_inner());
        let new = !told.contains(&(place, o.clone())) && told.len() < 50;
        if new {
            told.push((place, o));
        }
        new
    }

    /// He left, or it came to nothing.
    pub fn no_offer(&self, place: usize, from: &str) {
        let mut all = self.offers.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|x| (x.place, &x.from[..]) != (place, from));
    }

    /// The copies offered, by arena.
    pub fn offers(&self) -> Vec<Offered> {
        let mut all = (self.offers.lock().unwrap_or_else(|e| e.into_inner())).clone();
        all.sort_by_key(|o| o.place);
        all
    }

    /// The host wants them back.
    pub fn want_back(&self, place: usize, from: &str) {
        let mut all = self.offers.lock().unwrap_or_else(|e| e.into_inner());
        for o in all.iter_mut() {
            o.wanted |= (o.place, &o.from[..]) == (place, from);
        }
    }

    pub fn is_wanted(&self, place: usize, from: &str) -> bool {
        let all = self.offers.lock().unwrap_or_else(|e| e.into_inner());
        let his = |o: &&Offered| (o.place, &o.from[..]) == (place, from);
        all.iter().find(his).is_some_and(|o| o.wanted)
    }

    /// The copy came: it waits for the next time the zone is deployed. (On a
    /// thread of its own: it can be long.) Its first line is this beacon's own
    /// word that the record went that far. What to tell the host.
    pub fn receive(&self, place: usize, text: &[u8]) -> Result<&'static str, String> {
        let t = std::str::from_utf8(text).map_err(|_| "it can't be read")?;
        let (word, t) = t.split_once('\n').ok_or("it can't be read")?;
        let (c, whole) = Chain::read(t).ok_or("it can't be read")?;
        if let Some(f) = c.flaws.first() {
            return Err(format!("it was changed ({f})"));
        }
        if whole != t.len() || c.souls.is_empty() {
            return Err("it isn't whole".into());
        }
        let (key, sig) = read_word(word).ok_or("it can't be read")?;
        let (entries, head) = c.head();
        let note = Note {
            place: [0; 16],
            chain: c.id,
            key,
            entries,
            head,
            sig,
            era: c.era,
        };
        if !c.keys.iter().any(|k| k.0 == key) || !note.is_real() {
            return Err("no beacon signed it".into());
        }
        let own = self.chain(place, |s| {
            let mut keys = s.chain.keys.iter().map(|k| k.0);
            let ours = keys.any(|k| k == key) || s.key.as_ref().map(Key::id) == Some(key);
            (s.chain.id == c.id, ours, s.chain.wins_by(&c))
        });
        let (same, ours, better) = own.unwrap_or((false, false, true));
        if same && !ours {
            return Err("your beacon didn't sign it".into());
        }
        if !better {
            return Err("your own records have more in them".into());
        }
        let to = returned_path(&self.path, place);
        let new = to.with_extension("coming");
        veil::write_growing(&new, Lock::default(), t.as_bytes())
            .and_then(|()| std::fs::rename(&new, to))
            .map_err(|e| format!("it can't be saved ({e})"))?;
        let mut all = self.offers.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|o| o.place != place);
        drop(all);
        Ok(if ours {
            "It carries your own beacon's signature: it is real."
        } else {
            "Your computer no longer has the key it was signed with, so only the player it came \
             from can vouch for it."
        })
    }

    /// Whether a copy waits for the next time the zone is deployed.
    pub fn waits(&self) -> bool {
        let n = self.with(|(b, _)| b.arenas.len());
        (0..n).any(|i| returned_path(&self.path, i).exists())
    }

    /// For the host, wherever he is.
    pub fn tell(&self, what: String) {
        self.came
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(what);
    }

    pub fn take_told(&self) -> Vec<String> {
        std::mem::take(&mut *self.came.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Whether a signature is his whose it says it is.
    pub fn is_signed(&self, place: usize, s: &Sig) -> bool {
        let good = |shelf: &mut Shelf| {
            let c = &shelf.chain;
            let key = c.souls.get(s.who as usize)?.key?;
            let hash = c.hash_at(s.page)?;
            Some(net::player::signed(&key, &c.id, &hash, s.from, &s.sig))
        };
        self.chain(place, good).flatten().unwrap_or(false)
    }

    /// The chain's id, how many entries it has, and the last fingerprint.
    pub fn head(&self, place: usize) -> Option<(Hash, u32, Hash)> {
        self.chain(place, |s| {
            let (n, hash) = s.chain.head();
            (s.chain.id, n, hash)
        })
    }

    /// The entries after number `n`, as far as they are new, and how many
    /// there are now.
    pub fn entries_after(&self, place: usize, n: u32) -> (Vec<String>, u32) {
        self.chain(place, |s| {
            let last = s.chain.head().0;
            let new = (last.saturating_sub(n) as usize).min(s.recent.len());
            let all = s.recent.iter().skip(s.recent.len() - new);
            (all.cloned().collect(), last)
        })
        .unwrap_or_default()
    }

    /// To show that the chain goes on from entry `n`, up to `to`.
    pub fn proof_after(&self, place: usize, n: u32, to: u32) -> Vec<u8> {
        self.chain(place, |s| s.chain.proof_after(n, to))
            .unwrap_or_default()
    }

    pub fn season(&self) -> u32 {
        self.with(|(b, _)| b.season)
    }

    pub fn score(&self, who: &Id, arena: usize) -> Option<Score> {
        self.with(|(b, _)| b.people.get(who)?.scores.get(&arena).copied())
    }

    /// His score now. One from before a reset (`season`) counts no more.
    pub fn put(&self, season: u32, who: &Id, name: &str, arena: usize, score: Score) {
        self.with(|(b, changed)| {
            if season != b.season || arena >= b.arenas.len() {
                return;
            }
            let p = b.him_or_new(who);
            if p.name == name && p.scores.get(&arena).copied().unwrap_or_default() == score {
                return;
            }
            p.name = name.to_owned();
            p.seen = now();
            if score == Score::default() {
                p.scores.remove(&arena);
            } else {
                p.scores.insert(arena, score);
            }
            *changed = true;
        });
    }

    /// What somebody did since the last time. From before a reset it counts
    /// for all time only.
    pub fn add(&self, season: u32, who: &Id, name: &str, arena: usize, new: &Record<Id>) {
        self.with(|(b, changed)| {
            if new.is_empty() || arena >= b.arenas.len() {
                return;
            }
            let now_season = season == b.season;
            let p = b.him_or_new(who);
            p.name = name.to_owned();
            p.seen = now();
            p.all.entry(arena).or_default().merge(new);
            if now_season {
                p.season.entry(arena).or_default().merge(new);
                p.reset.entry(arena).or_default().merge(&new.stats);
            }
            *changed = true;
        });
    }

    pub(crate) fn each<T>(&self, f: impl Fn(&Id, &Person) -> Vec<T>) -> Vec<T> {
        self.with(|(b, _)| b.people.iter().flat_map(|(i, p)| f(i, p)).collect())
    }

    /// (Without the arena's id and the zone's name.)
    pub(crate) fn sheet_of(&self, who: &Id, arena: usize) -> Option<accounts::results::Sheet> {
        self.with(|(b, _)| {
            let p = b.people.get(who)?;
            let of = |all: &BTreeMap<usize, Record<Id>>| {
                all.get(&arena).map_or(String::new(), |r| r.stats.write())
            };
            Some(accounts::results::Sheet {
                pilot: *who,
                arena: [0; 32],
                zone_name: String::new(),
                arena_name: net::directory::plain(&b.arenas.get(arena)?.name, 32),
                time: p.seen,
                points: p.scores.get(&arena).map_or(0, |s| s.points),
                season: of(&p.season),
                all: of(&p.all),
            })
        })
    }

    pub fn arenas(&self) -> usize {
        self.with(|(b, _)| b.arenas.len())
    }

    /// The match that ended last in this arena: as the chain has it, and the
    /// chain's id.
    pub fn last_match(&self, place: usize) -> Option<(Hash, Head)> {
        let all = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        let c = &all.get(place)?.as_ref()?.chain;
        Some((c.id, c.matches.last()?.game.head.clone()))
    }

    /// For `?stats`.
    pub fn stats(&self, who: &Id, arena: usize, forever: bool) -> Stats {
        self.with(|(b, _)| {
            let p = b.people.get(who)?;
            match forever {
                true => p.all.get(&arena).map(|r| r.stats.clone()),
                false => p.reset.get(&arena).cloned(),
            }
        })
        .unwrap_or_default()
    }

    /// What he did in all arenas of the zone.
    pub fn all_stats(&self, who: &Id) -> Stats {
        self.with(|(b, _)| {
            let mut all = Stats::default();
            for r in b.people.get(who)?.all.values() {
                all.merge(&r.stats);
            }
            Some(all)
        })
        .unwrap_or_default()
    }

    /// His own `?scorereset`: as in ASSS, `?stats` begins anew. His records
    /// stay, those only the host resets.
    pub fn reset_own(&self, who: &Id, arena: usize) {
        self.with(|(b, changed)| {
            if let Some(p) = b.him(who) {
                *changed |= p.reset.remove(&arena).is_some();
                p.scores.remove(&arena);
            }
        });
        self.chain(arena, |s| {
            if let Some(n) = s.chain.number_of(&label(&s.chain.id, who)) {
                s.add(&Block {
                    cleared: Some(n),
                    ..Default::default()
                });
            }
        });
    }

    pub fn view(&self) -> View {
        let (heads, sure, b) = self.look_at(&self.chains.lock().unwrap_or_else(|e| e.into_inner()));
        b.view(&heads, &sure)
    }

    /// What is needed to show them, of one moment. (The rest of the work is done
    /// without holding anybody up.)
    fn look_at(&self, all: &[Option<Shelf>]) -> (Vec<Head>, Sure, Inner) {
        let heads = heads(&self.old, all.iter().flatten().map(|s| &s.chain));
        let b = self.with(|(b, _)| b.clone());
        let sure = b.sure(all.iter().map(|s| s.as_ref().map(|s| &s.chain)));
        (heads, sure, b)
    }

    /// The records as they are shown and, of the same moment, the arena's
    /// whole chain: its file, up to this length.
    pub fn snapshot(&self, place: usize) -> Option<(View, PathBuf, u64)> {
        let mut all = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        let s = all.get_mut(place)?.as_mut()?;
        s.save().ok()?;
        let len = std::fs::metadata(&s.path).ok()?.len();
        let path = s.path.clone();
        let (heads, sure, b) = self.look_at(&all);
        drop(all);
        Some((b.view(&heads, &sure), path, len))
    }

    pub fn a_match(&self, number: u32) -> Option<Match> {
        let all = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        let mut chains = all.iter().flatten();
        let found = chains.find_map(|s| shown(&s.chain, number));
        found.or_else(|| self.old.iter().find(|m| m.head.number == number).cloned())
    }

    /// Entries that couldn't be written before; and all of them onto the disk
    /// itself, for when the power goes. (That can take a while: not while
    /// an arena waits.)
    fn save_chains(&self) -> std::io::Result<()> {
        let paths = {
            let mut all = self.chains.lock().unwrap_or_else(|e| e.into_inner());
            all.iter_mut().flatten().try_for_each(Shelf::save)?;
            if all
                .iter_mut()
                .flatten()
                .any(|s| std::mem::take(&mut s.failed))
            {
                return Err(std::io::Error::other("an entry made no sense"));
            }
            let grown = all
                .iter()
                .flatten()
                .map(|s| (s.path.clone(), s.chain.head().0));
            grown.collect::<Vec<_>>()
        };
        // (An arena may want to know meanwhile: not locked while the disk
        // works.)
        let synced = |b: &Self| b.synced.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let had = synced(self);
        for p in paths.iter().filter(|p| !had.contains(p)) {
            File::options().append(true).open(&p.0)?.sync_all()?;
        }
        *self.synced.lock().unwrap_or_else(|e| e.into_inner()) = paths;
        Ok(())
    }

    /// The host's reset: everybody's scoreboard line, in every arena.
    pub fn reset(&self) {
        let mut chains = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        let season = self.with(|(b, changed)| {
            b.season = b.season.wrapping_add(1);
            for p in b.everybody() {
                p.scores.clear();
                p.season.clear();
                p.reset.clear();
            }
            *changed = true;
            b.season
        });
        for s in chains.iter_mut().flatten() {
            s.add(&Block {
                reset: Some(season),
                ..Default::default()
            });
        }
    }

    /// Write it down if anything changed: beside the old one first, so that
    /// there is always a whole one.
    pub fn save(&self) -> Result<(), String> {
        // (One at a time: they write the same files.)
        let _one = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        self.save_chains()
            .map_err(|e| format!("the zone's records can't be saved ({e})"))?;
        let b = self.with(|(b, changed)| std::mem::take(changed).then(|| b.clone()));
        let Some(text) = b.map(|b| b.write()) else {
            return Ok(());
        };
        let r = veil::write(&self.path, Lock::default(), text.as_bytes());
        r.map_err(|e| {
            self.with(|(_, changed)| *changed = true);
            format!("the zone's scores can't be saved ({e})")
        })
    }
}

impl Drop for Book {
    fn drop(&mut self) {
        let _ = self.save();
        // (If it fails, the next time it is opened does it.)
        let mut all = self.chains.lock().unwrap_or_else(|e| e.into_inner());
        for s in all.iter_mut().flatten() {
            let _ = s.shrink();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_plain(p: impl AsRef<Path>) -> std::io::Result<String> {
        veil::read_text(p.as_ref(), Lock::default())
    }

    fn at(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sse-book-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("z.scores")
    }

    fn arenas(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|a| (a.0.into(), a.1.into())).collect()
    }

    fn score(points: i64) -> Score {
        Score {
            points,
            kill_points: points / 2,
            wins: 3,
            losses: 1,
        }
    }

    /// What the room does when something was done: into the chain.
    fn page(b: &Book, place: usize, season: u32, did: &[(Id, Record<Id>)]) {
        let mut did: BTreeMap<Id, Record<Id>> = did.iter().cloned().collect();
        for (_, r) in did.clone() {
            for (dead, n) in &r.beaten {
                let dead = did.entry(*dead).or_default();
                dead.stats.add(Number::DeathsPeople, (*n).into());
            }
        }
        for (k, r) in &did {
            b.add(season, k, &name(k), place, r);
        }
        // (Who beat whom, one by one.)
        let mut deeds = Vec::new();
        for (k, r) in &did {
            for (dead, n) in &r.beaten {
                let one = Deed {
                    at: 0,
                    what: crate::chain::What::Kill {
                        dead: crate::chain::Party::Person(*dead),
                        by: crate::chain::Party::Person(*k),
                        weapon: None,
                    },
                };
                deeds.extend(std::iter::repeat_n(one, *n as usize));
            }
        }
        b.page(
            place,
            PageIn {
                season,
                seconds: 30,
                did,
                deeds,
                ..Default::default()
            },
        );
    }

    fn name(k: &Id) -> String {
        ["", "Ann", "Bob"][k[0] as usize].into()
    }

    /// A record from before there were notes and "what happened" goes on:
    /// nothing in it changes, and the beacon signs from now on.
    #[test]
    fn a_record_of_the_version_before_goes_on() {
        let p = at("before");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let mut c = Chain::new([7; 32]);
        let mut text = c.first_line();
        let mut did = Record::default();
        did.stats.add(Number::KillsPeople, 4);
        text += &c.add(&Block {
            arena: Some(("n1".into(), "a".into())),
            persons: vec![PersonLine {
                number: 0,
                label: label(&[7; 32], &[1; 32]),
                key: None,
                name: "Ann".into(),
            }],
            ..Default::default()
        });
        text += &c.add(&Block {
            page: Some(Page {
                seconds: 60,
                here: vec![(0, false)],
                did: [(0, did)].into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        std::fs::write(chain_path(&p, 0), &text).unwrap();
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert_eq!((note, &b.flaws[..]), (None, &[][..]));
        b.places(&arenas(&[("n1", "a")]));
        assert_eq!(b.vouch(0), None, "not before it is on the disk");
        b.save().unwrap();
        let (n, sig) = b.vouch(0).unwrap();
        // (Her own key, once she is there again.)
        b.person(0, &[1; 32], "Ann", None);
        assert_eq!(b.stats(&[1; 32], 0, true).kills().0, 4);
        let key = b.signs(0).unwrap();
        drop(b);
        let now = read_plain(chain_path(&p, 0)).unwrap();
        let was = Chain::read(&text).unwrap().0;
        let c = Chain::read(&now).unwrap().0;
        assert!(c.holds(2, &was.head().1) && !now.contains("\npage\t"));
        assert_eq!((c.flaws.len(), &c.keys[..]), (0, &[(key, 0)][..]));
        let note = Note {
            place: [0; 16],
            chain: c.id,
            key,
            era: 0,
            entries: n,
            head: c.hash_at(n).unwrap(),
            sig,
        };
        assert!(note.is_real());
        // The same key the next time.
        let (b, _) = Book::open(&p, "Night").unwrap();
        b.places(&arenas(&[("n1", "a")]));
        assert_eq!((b.signs(0), b.head(0).unwrap().1), (Some(key), c.head().0));
    }

    fn a_kill() -> Vec<(Id, Record<Id>)> {
        let mut r = Record::default();
        r.stats.add(Number::KillsPeople, 1);
        r.beaten.insert([2; 32], 1);
        vec![([1; 32], r)]
    }

    fn a_night(p: &Path) -> Book {
        let (b, _) = Book::open(p, "Night").unwrap();
        b.places(&arenas(&[("n1", "a")]));
        b.person(0, &[1; 32], "Ann", None);
        b.person(0, &[2; 32], "Bob", None);
        b
    }

    /// As a player's game would have it.
    fn a_copy(b: &Book, p: &Path) -> String {
        b.save().unwrap();
        let text = read_plain(chain_path(p, 0)).unwrap();
        let (n, sig) = b.vouch(0).unwrap();
        assert_eq!(b.head(0).unwrap().1, n);
        write_word(&b.signs(0).unwrap(), &sig) + &text
    }

    fn lose(p: &Path) {
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }

    fn kills(b: &Book) -> u64 {
        b.stats(&[1; 32], 0, true).kills().0
    }

    /// Everything is lost and put back, twice, once cut off in the middle:
    /// whoever knows any of the records learns why his isn't there.
    #[test]
    fn copies_put_back_explain_themselves() {
        let p = at("putback");
        let b = a_night(&p);
        page(&b, 0, 0, &a_kill());
        let short = a_copy(&b, &p);
        page(&b, 0, 0, &a_kill());
        let long = a_copy(&b, &p);
        let (id, end, _) = b.head(0).unwrap();
        drop(b);
        lose(&p);
        let b = a_night(&p);
        b.reset();
        let (new, n, _) = b.head(0).unwrap();
        assert!(b.receive(0, short.as_bytes()).unwrap().contains("vouch"));
        assert_eq!(kills(&b), 0, "nothing changes yet");
        drop(b);
        // (The power goes between the two files.)
        std::fs::copy(chain_path(&p, 0), p.with_extension("aside")).unwrap();
        assert_eq!(put_back(&p, 0).unwrap(), Some(true));
        std::fs::rename(chain_path(&p, 0), returned_path(&p, 0)).unwrap();
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert!(note.unwrap().contains("is back"));
        drop(b);
        let b = a_night(&p);
        assert_eq!((kills(&b), b.head(0).unwrap().0), (1, id));
        let era = b.era(0);
        assert!(era > 0);
        let knows = |b: &Book, id: &Hash, n: u32, era: u32| {
            crate::chain::replaced(&b.returned(0), &b.head(0).unwrap().0, id, n, era).is_some()
        };
        assert!(knows(&b, &new, n, 0));
        assert!(knows(&b, &id, end, 0), "the end the copy didn't have");
        assert!(!knows(&b, &id, 2, 0), "that must still be there");
        assert!(!knows(&b, &id, end, era), "known since: no excuse");
        // A longer one comes later.
        b.receive(0, long.as_bytes()).unwrap();
        drop(b);
        let b = a_night(&p);
        assert!(kills(&b) == 2 && b.era(0) > era);
        assert!(knows(&b, &new, n, 0), "{:?}", b.returned(0));
        drop(b);
        let text = read_plain(chain_path(&p, 0)).unwrap();
        assert_eq!(Chain::read(&text).unwrap().0.flaws, [""; 0]);
        lose(&p);
    }

    /// Lost and put back twice from the same old copy.
    #[test]
    fn a_second_loss_is_explained_too() {
        let p = at("twice");
        let b = a_night(&p);
        page(&b, 0, 0, &a_kill());
        let first = a_copy(&b, &p);
        let id = b.head(0).unwrap().0;
        drop(b);
        let again = || {
            lose(&p);
            a_night(&p).receive(0, first.as_bytes()).unwrap();
            // (The clock has whole seconds.)
            std::thread::sleep(std::time::Duration::from_millis(1100));
            a_night(&p)
        };
        let b = again();
        page(&b, 0, 0, &a_kill());
        page(&b, 0, 0, &a_kill());
        let (n, era) = (b.head(0).unwrap().1, b.era(0));
        drop(b);
        let b = again();
        page(&b, 0, 0, &a_kill());
        let all = b.returned(0);
        assert!(crate::chain::replaced(&all, &id, &id, n, era).is_some());
        drop(b);
        lose(&p);
    }

    #[test]
    fn a_damaged_record_is_repaired_from_a_copy() {
        let p = at("repair");
        let b = a_night(&p);
        for _ in 0..5 {
            page(&b, 0, 0, &a_kill());
        }
        let copy = a_copy(&b, &p);
        drop(b);
        let t = read_plain(chain_path(&p, 0)).unwrap();
        std::fs::write(chain_path(&p, 0), t.replace("kills=1", "kills=9")).unwrap();
        let b = a_night(&p);
        assert!(!b.flaws.is_empty() && kills(&b) == 0);
        assert!(b.receive(0, copy.as_bytes()).unwrap().contains("real"));
        drop(b);
        let b = a_night(&p);
        assert_eq!((kills(&b), b.flaws.len()), (5, 0));
        drop(b);
        lose(&p);
    }

    /// The record of one arena comes back from a later season: the other
    /// arena's scores stay.
    #[test]
    fn putting_back_one_arena_leaves_the_others_alone() {
        let p = at("seasons");
        let two = arenas(&[("n1", "a"), ("n2", "b")]);
        let night = || {
            let (b, _) = Book::open(&p, "Night").unwrap();
            b.places(&two);
            for i in 0..2 {
                b.person(i, &[1; 32], "Ann", None);
                b.person(i, &[2; 32], "Bob", None);
            }
            b
        };
        let b = night();
        b.reset();
        page(&b, 0, 1, &a_kill());
        let copy = a_copy(&b, &p);
        drop(b);
        lose(&p);
        let b = night();
        page(&b, 1, 0, &a_kill());
        b.receive(0, copy.as_bytes()).unwrap();
        drop(b);
        for _ in 0..2 {
            let b = night();
            assert_eq!(b.season(), 1);
            for place in 0..2 {
                assert_eq!(b.stats(&[1; 32], place, false).kills().0, 1, "{place}");
            }
            assert_eq!(b.flaws, [""; 0]);
        }
        lose(&p);
    }

    #[test]
    fn matches_of_two_copies_arent_mixed_up() {
        let mut all = Vec::new();
        for (k, a) in ["a", "b"].iter().enumerate() {
            let p = at(&format!("numbers{k}"));
            let (b, _) = Book::open(&p, "Night").unwrap();
            b.places(&arenas(&[(&format!("n{k}"), a)]));
            b.person(0, &[1; 32], "Ann", None);
            let begin = Some((String::new(), 0));
            b.page(
                0,
                PageIn {
                    begin,
                    ..Default::default()
                },
            );
            let mut m = Match::default();
            m.head.result = format!("in {a}");
            b.page(
                0,
                PageIn {
                    end: Some(Some(m)),
                    ..Default::default()
                },
            );
            drop(b);
            all.push(read_chain(&chain_path(&p, 0)).unwrap().0);
            lose(&p);
        }
        let v = view_chains("z", &all);
        assert_eq!(v.matches.len(), 2);
        for h in &v.matches {
            assert_eq!(
                match_of_chains(&all, h.number).unwrap().head.result,
                h.result
            );
        }
    }

    /// He said yes, and then they played on: nothing of that may be lost.
    #[test]
    fn a_copy_with_less_in_it_is_never_put_back() {
        let p = at("less");
        let b = a_night(&p);
        page(&b, 0, 0, &a_kill());
        let copy = a_copy(&b, &p);
        for _ in 0..3 {
            page(&b, 0, 0, &a_kill());
        }
        let e = b.receive(0, copy.as_bytes()).unwrap_err();
        assert!(e.contains("more in them"), "{e}");
        drop(b);
        lose(&p);
        let b = a_night(&p);
        b.receive(0, copy.as_bytes()).unwrap();
        for _ in 0..5 {
            page(&b, 0, 0, &a_kill());
        }
        drop(b);
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert!(note.unwrap().contains("Yours stay"));
        assert!(!b.waits());
        drop(b);
        assert_eq!(kills(&a_night(&p)), 5);
        // Not a chain at all.
        for bad in ["", "x\ny\n", "\u{fffd}"] {
            assert!(a_night(&p).receive(0, bad.as_bytes()).is_err());
        }
        lose(&p);
    }

    #[test]
    fn a_boast_hides_no_offer_and_a_slow_disk_stops_no_arena() {
        let p = at("boast");
        let b = std::sync::Arc::new(a_night(&p));
        let o = |matches| Offer {
            entries: 9,
            matches,
            time: 5,
            host: "Dave".into(),
        };
        b.offered(0, "Ann", o(3));
        b.offered(0, "Eve", o(u32::MAX));
        assert!(b.offers().iter().any(|o| o.from == "Ann"));
        b.save().unwrap();
        let disk = b.saving.lock().unwrap();
        assert!(b.vouch(0).is_some());
        drop(disk);
        let all: Vec<_> = (0..8)
            .map(|i| {
                let b = b.clone();
                std::thread::spawn(move || {
                    for k in 0..40 {
                        b.put(0, &[1; 32], "Ann", 0, score(i * 100 + k));
                        b.save().unwrap();
                    }
                })
            })
            .collect();
        all.into_iter().for_each(|t| t.join().unwrap());
        drop(b);
        lose(&p);
    }

    /// A friend's copies, looked at without a book.
    #[test]
    fn copies_are_shown_like_a_book() {
        let p = at("shown");
        let b = a_night(&p);
        page(&b, 0, 0, &a_kill());
        drop(b);
        let first = read_chain(&chain_path(&p, 0)).unwrap().0;
        lose(&p);
        let b = a_night(&p);
        page(&b, 0, 0, &a_kill());
        page(&b, 0, 0, &a_kill());
        drop(b);
        let second = read_chain(&chain_path(&p, 0)).unwrap().0;
        let v = view_chains("Night (your copy)", &[second, first]);
        assert_eq!(v.arenas, ["a", "a (before, 1)"]);
        let ann = v.pilots.iter().find(|p| p.name == "Ann").unwrap();
        let n = |a: usize| ann.all[&a].stats.kills().0;
        assert_eq!((v.pilots.len(), n(0), n(1)), (2, 2, 1));
        assert_eq!(ann.all[&0].beaten["Bob"], 2);
        lose(&p);
    }

    #[test]
    fn scores_come_back_until_the_reset() {
        let p = at("back");
        let (ann, bob) = ([1; 32], [2; 32]);
        {
            let (b, note) = Book::open(&p, "Night").unwrap();
            assert_eq!(note, None);
            assert_eq!(b.places(&arenas(&[("n1", "a"), ("", "b")])), [0, 1]);
            for (k, place) in [(ann, 0), (ann, 1), (bob, 0)] {
                b.person(place, &k, &name(&k), None);
            }
            b.put(0, &ann, "Ann\tx", 0, score(100));
            b.put(0, &ann, "Ann", 1, score(7));
            b.put(0, &bob, "Bob", 0, score(-5));
            b.put(9, &bob, "Bob", 0, score(50));
            assert!(b.scores_wait(0));
            page(&b, 0, 0, &[]);
            page(&b, 1, 0, &[]);
            assert!(!b.scores_wait(0));
            assert!(Book::open(&p, "Night").is_err(), "open once only");
        }
        let (b, _) = Book::open(&p, "Night").unwrap();
        assert_eq!(b.score(&ann, 0), Some(score(100)));
        assert_eq!(b.score(&ann, 1), Some(score(7)));
        assert_eq!(b.score(&bob, 0), Some(score(-5)));
        assert_eq!(b.score(&bob, 1), None);
        let shown = About {
            zone: "Night".into(),
            players: 2,
            pilots: 0,
        };
        assert_eq!(about(&p), Some(shown));
        b.reset();
        // An arena that hasn't heard of the reset yet.
        b.put(0, &ann, "Ann", 0, score(100));
        assert_eq!((b.season(), b.score(&ann, 0)), (1, None));
        b.put(1, &ann, "Ann", 0, score(2));
        page(&b, 0, 1, &[]);
        drop(b);
        let (b, _) = Book::open(&p, "Night").unwrap();
        assert_eq!((b.season(), b.score(&ann, 0)), (1, Some(score(2))));
        drop(b);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// The owner: just editing a zone changes nothing for anybody.
    #[test]
    fn an_arena_is_known_by_number_or_name() {
        let p = at("arenas");
        let (b, _) = Book::open(&p, "Night").unwrap();
        let first = arenas(&[("n1", "duel"), ("n2", "turf"), ("", "svs")]);
        assert_eq!(b.places(&first), [0, 1, 2]);
        // Another order, one renamed, one built anew, one numbered now.
        let later = arenas(&[("n9", "svs"), ("n2", "big turf"), ("n7", "duel")]);
        assert_eq!(b.places(&later), [2, 1, 0]);
        // One swapped its name with another: the number counts.
        let swapped = arenas(&[("n7", "big turf"), ("n2", "duel")]);
        assert_eq!(b.places(&swapped), [0, 1]);
        // Gone for a while, back again; and the same pack twice.
        assert_eq!(b.places(&arenas(&[("n5", "new")])), [3]);
        assert_eq!(b.places(&arenas(&[("n9", "svs"), ("n9", "svs")])), [2, 4]);
        drop(b);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_damaged_book_is_put_aside() {
        let p = at("damaged");
        let (b, _) = Book::open(&p, "Night").unwrap();
        b.places(&arenas(&[("", "a")]));
        b.put(0, &[1; 32], "Ann", 0, score(1));
        drop(b);
        let whole = read_plain(&p).unwrap();
        for bad in [&whole[..whole.len() - 5], "", "junk"] {
            assert_eq!(Inner::read(bad), None);
        }
        // The chain holds all there was: nothing is lost with the book.
        let (b, _) = Book::open(&p, "Night").unwrap();
        let (ann, bob) = ([1; 32], [2; 32]);
        for k in [ann, bob] {
            b.person(0, &k, &name(&k), None);
        }
        page(&b, 0, 0, &[(ann, record(3, bob)), (bob, record(1, ann))]);
        let before = b.view();
        drop(b);
        std::fs::write(&p, "junk").unwrap();
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert_eq!(note, None);
        assert_eq!(b.view(), before);
        b.places(&arenas(&[("", "a")]));
        // She is known again when she comes.
        b.person(0, &ann, "Ann", None);
        assert_eq!(b.stats(&ann, 0, true).get(Number::KillsPeople), 3);
        assert_eq!(b.view().pilots.len(), 2);
        drop(b);
        // Both gone: that is told.
        std::fs::write(&p, "junk").unwrap();
        std::fs::write(chain_path(&p, 0), "junk").unwrap();
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert!(note.unwrap().contains("changed"));
        assert_eq!(b.score(&ann, 0), None);
        drop(b);
        let names: Vec<String> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().any(|n| n.contains("damaged")), "{names:?}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    fn record(kills: u64, beaten: Id) -> Record<Id> {
        let mut r = Record::default();
        r.stats.add(Number::KillsPeople, kills);
        r.beaten.insert(beaten, kills as u32);
        r
    }

    #[test]
    fn records_and_matches_are_kept() {
        let over = |b: &Book, m: Match, place, season| {
            let page = |begin, end| PageIn {
                season,
                begin,
                end,
                ..Default::default()
            };
            b.page(place, page(Some((String::new(), 0)), None));
            b.page(place, page(None, Some(Some(m))));
        };
        use crate::records::Entrant;
        let p = at("records");
        let (ann, bob) = ([1; 32], [2; 32]);
        let (b, _) = Book::open(&p, "Night").unwrap();
        b.places(&arenas(&[("n1", "a"), ("", "b")]));
        for place in [0, 1] {
            b.person(place, &ann, "Ann", None);
            b.person(place, &bob, "Bob", None);
        }
        page(&b, 0, 0, &[(ann, record(3, bob))]);
        page(&b, 0, 0, &[(ann, record(2, bob))]);
        page(&b, 1, 0, &[(bob, record(1, ann))]);
        b.reset();
        assert_eq!(b.stats(&ann, 0, false), Stats::default());
        // From before the reset, told a little late.
        page(&b, 0, 0, &[(ann, record(1, bob))]);
        page(&b, 1, 1, &[(ann, record(4, bob))]);
        // Her own ?scorereset clears ?stats, not her record.
        let kills = |b: &Book, forever| b.stats(&ann, 1, forever).get(Number::KillsPeople);
        assert_eq!((kills(&b, false), kills(&b, true)), (4, 4));
        b.reset_own(&ann, 1);
        assert_eq!((kills(&b, false), kills(&b, true)), (0, 4));
        let m = |result: &str| {
            let mut m = Match::default();
            m.head.result = result.into();
            m.entrants.push(Entrant {
                key: None,
                name: "Ann".into(),
                ..Default::default()
            });
            m
        };
        // (An entrant did something, or his match's table is false.)
        over(&b, m("one"), 0, 1);
        b.save().unwrap();
        over(&b, m("two"), 1, 1);
        let shown = b.view();
        let kills = |r: &BTreeMap<usize, Record<String>>, arena| {
            r.get(&arena)
                .map_or(0, |r| r.stats.get(Number::KillsPeople))
        };
        let a = shown.pilots.iter().find(|p| p.name == "Ann").unwrap();
        assert_eq!((kills(&a.all, 0), kills(&a.all, 1)), (6, 4));
        assert_eq!((kills(&a.season, 0), kills(&a.season, 1)), (0, 4));
        assert_eq!(a.all[&0].beaten["Bob"], 6);
        assert!(shown.pilots.iter().any(|p| p.name == "Bob"));
        let heads: Vec<(u32, &str)> = (shown.matches.iter())
            .map(|h| (h.number, &h.result[..]))
            .collect();
        assert_eq!(heads, [(2, "two"), (1, "one")]);
        assert_eq!(b.a_match(1).unwrap().head.arena_name, "a");
        drop(b);
        // Read again, with and without opening it; numbers go on.
        assert_eq!(view(&p), Some(shown.clone()));
        assert_eq!(super::a_match(&p, 2).unwrap().entrants[0].name, "Ann");
        let (b, _) = Book::open(&p, "Night").unwrap();
        assert_eq!(b.view(), shown);
        over(&b, m("three"), 0, 1);
        assert_eq!(b.view().matches[0].number, 3);
        drop(b);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// Yesterday's version of the game had scores only.
    #[test]
    fn a_book_of_version_1_is_read() {
        let old = format!(
            "{FIRST_LINE_1}\nzone\tZ\nseason\t2\narena\t\ta\nplayer\t{}\t5\tAnn\n\
             score\t0\t10\t5\t1\t0\nend\n",
            hex(&[1; 32])
        );
        let p = at("old");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, old).unwrap();
        for _ in 0..2 {
            let (b, note) = Book::open(&p, "Z").unwrap();
            assert_eq!(note, None);
            assert_eq!(b.places(&arenas(&[("", "a")])), [0]);
            assert_eq!(b.score(&[1; 32], 0).unwrap().points, 10);
            let reset = b.stats(&[1; 32], 0, false);
            assert_eq!(reset.lines(), ["  kill points: 5", "  flag points: 5"]);
            assert_eq!(b.season(), 2);
        }
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// A match written into the file from before there were signatures.
    #[test]
    fn old_matches_are_confirmed_by_nobody() {
        let p = at("old-matches");
        let (b, _) = Book::open(&p, "Z").unwrap();
        b.places(&arenas(&[("n", "duel")]));
        drop(b);
        let forged = "match\t7\t1790000000\t300\t0\t0\tduel\tv\tDuel\tFreq 0 won 50 - 0\t2\t\
                      everyone\nwho\t-\tDave\t0\tkills=50\nsigner\tAnn\t1\nend\n";
        std::fs::write(matches_path(&p), forged).unwrap();
        let (b, _) = Book::open(&p, "Z").unwrap();
        let m = b.a_match(7).unwrap();
        assert_eq!((m.head.mark, m.signers.len()), (Mark::Nobody, 0));
        assert_eq!(b.view().matches[0].mark, Mark::Nobody);
        drop(b);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// The power goes while an old book moves into its chains.
    #[test]
    fn an_upgrade_cut_off_loses_nothing() {
        let p = at("upgrade");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let k = [5; 32];
        let old = format!(
            "{FIRST_LINE_3}\nzone\tZ\nseason\t2\nmatches\t3\narena\tn\tduel\nplayer\t{}\t9\tAnn\n\
             score\t0\t100\t50\t3\t1\nstats\t0\tall\tkills=500\nend\n",
            hex(&k)
        );
        let a = arenas(&[("n", "duel")]);
        std::fs::write(&p, &old).unwrap();
        let (b, _) = Book::open(&p, "Z").unwrap();
        b.places(&a);
        drop(b);
        let before = read_plain(p.with_extension("scores-before")).unwrap();
        assert_eq!(before, old, "kept beside it");
        let c = chain_path(&p, 0);
        let whole = std::fs::read(&c).unwrap();
        for cut in [0, 40, 200, whole.len() - 9] {
            // (The new book is only written once the chain is on the disk.)
            std::fs::write(&p, &old).unwrap();
            std::fs::write(&c, &whole[..cut]).unwrap();
            let (b, note) = Book::open(&p, "Z").unwrap();
            b.places(&a);
            assert_eq!(note, None, "{cut}");
            assert_eq!(b.stats(&k, 0, true).get(Number::KillsPeople), 500, "{cut}");
            assert_eq!((b.score(&k, 0).unwrap().points, b.season()), (100, 2));
        }
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// The host at his files: each shows, and counts no more.
    #[test]
    fn what_is_changed_outside_the_game_shows() {
        let p = at("attack");
        let (ann, bob) = ([1; 32], [2; 32]);
        let (b, _) = Book::open(&p, "Night").unwrap();
        b.places(&arenas(&[("n1", "a")]));
        for k in [ann, bob] {
            b.person(0, &k, &name(&k), None);
        }
        for _ in 0..3 {
            page(&b, 0, 0, &[(ann, record(2, bob))]);
        }
        // A match that is on when the computer goes off.
        let begin = PageIn {
            begin: Some(("Visit".into(), 1)),
            ..Default::default()
        };
        b.page(0, begin);
        let mut r = record(1, bob);
        r.stats.add(Number::Played, 500);
        page(&b, 0, 0, &[(ann, r)]);
        let kept = read_plain(chain_path(&p, 0)).unwrap();
        drop(b);
        let kills = |b: &Book| b.stats(&ann, 0, true).get(Number::KillsPeople);
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert_eq!((note, kills(&b)), (None, 7));
        let last = b.view().matches[0].clone();
        assert_eq!((&last.result[..], last.people), ("broken off", 1));
        drop(b);

        // The book itself: it isn't where the numbers are.
        let book = read_plain(&p).unwrap();
        let line = "stats\t0\tall\tkills=99\nend\n";
        std::fs::write(&p, book.replace("end\n", line)).unwrap();
        let (b, _) = Book::open(&p, "Night").unwrap();
        assert_eq!(kills(&b), 7);
        drop(b);
        // A number in the chain.
        std::fs::write(chain_path(&p, 0), kept.replacen("kills=2", "kills=9", 1)).unwrap();
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert!(note.unwrap().contains("altered"));
        assert_eq!(kills(&b), 5);
        assert!(!b.flaws.is_empty());
        drop(b);
        // Checked in the hangar as well.
        let found = check(&p);
        assert!(!found[0].1.as_ref().unwrap().flaws.is_empty());
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// A zone that knows thousands: an arena waits for each of these.
    #[test]
    #[ignore = "a measurement"]
    fn thousands_are_no_trouble() {
        let p = at("thousands");
        let b = Book::open(&p, "Z").unwrap().0;
        let places = b.places(&arenas(&[("0", "a")]));
        let id = |i: u32| {
            let mut k = [3; 32];
            k[..4].copy_from_slice(&i.to_be_bytes());
            k
        };
        for i in 0..3000 {
            let name = format!("P{i}");
            b.person(places[0], &id(i), &name, None);
            b.put(0, &id(i), &name, places[0], score(7));
        }
        for what in ["first", "again", "again"] {
            let t = std::time::Instant::now();
            let waits = b.scores_wait(places[0]);
            let a = t.elapsed();
            b.page(places[0], PageIn::default());
            let c = t.elapsed();
            println!("{what}: scores_wait {a:?} ({waits}), page {:?}", c - a);
        }
    }
}
