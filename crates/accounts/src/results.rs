//! Records of all zones (owner, 2026-12-26 and 27; step 4c): what each zone
//! says its pilots did, at every directory. Nothing here is a directory's
//! word:
//!
//! - A **standing** is what a pilot did in one arena so far, in the zone's
//!   hand; the newest counts. A zone can't tell of a pilot who never was
//!   there: his own computer says so first ([`Been`]).
//! - A **game** is a match's final table, in the zone's hand. The computer of
//!   every pilot who was in it says by itself whether that is what it saw
//!   ([`Vote`]). Without anybody's vote it isn't kept.
//!
//! Zones are never added up into one number: an owner may write what he
//! likes about his own.

use crate::people::People;
use net::cert::{fingerprint_of, sha256, signed_by, Fingerprint, Identity};
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, Proof};
use net::veil::{Growing, Lock};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// Arenas of one pilot, in all zones; and zones he was in.
const MOST_STANDINGS: usize = 64;
const MOST_BEEN: usize = 100;
/// Longest list of numbers ("kills=5 deaths=3"), and name.
pub const MOST_NUMBERS: usize = 9000;
const MOST_NAME: usize = 64;
/// In one game, bots too.
pub const MOST_ENTRANTS: usize = 256;
/// Numbers of one of them.
pub const MOST_HIS: usize = 2000;
/// Newest games kept of each zone; and of all zones, in bytes.
pub const MOST_GAMES: usize = 1000;
const MOST_BYTES: usize = 64 << 20;
/// The file is written anew once so much was added.
const MOST_ADDED: usize = 8 << 20;
/// One thing on its way.
const MOST_ITEM: usize = 512 << 10;
/// By a clock that goes wrong.
const DAY: u64 = 24 * 3600;
/// Games told of one pilot.
pub const TOLD: usize = 100;

const JUNK: &str = "That isn't a result.";

/// Both sides of a line of text.
fn plain(t: String) -> String {
    net::directory::plain(&t, MOST_NAME)
}

/// "I was in this zone": by a pilot's computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Been {
    pub pilot: Id,
    pub zone: Fingerprint,
    pub time: u64,
    device: Id,
    sig: Proof,
}

impl Been {
    fn words(pilot: &Id, zone: &Fingerprint, time: u64) -> Vec<u8> {
        let w = W(b"subspace-eternal: this pilot was in this zone\0".to_vec());
        w.raw(pilot).raw(zone).u64(time).0
    }

    pub fn new(pilot: Id, zone: Fingerprint, device: &Key, time: u64) -> Been {
        Been {
            pilot,
            zone,
            time,
            device: device.id(),
            sig: device.sign_words(&Been::words(&pilot, &zone, time)),
        }
    }

    pub fn write(&self, w: W) -> W {
        let w = w.raw(&self.pilot).raw(&self.zone).u64(self.time);
        w.raw(&self.device).raw(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<Been> {
        Some(Been {
            pilot: r.take()?,
            zone: r.take()?,
            time: r.u64()?,
            device: r.take()?,
            sig: r.take()?,
        })
    }

    fn is_real(&self, p: &People) -> bool {
        let w = Been::words(&self.pilot, &self.zone, self.time);
        p.had(&self.pilot, &self.device) && signed_words(&self.device, &w, &self.sig)
    }
}

/// What one pilot did in one arena.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub pilot: Id,
    /// The arena's record ([`crate::results`] knows it by nothing else), and
    /// names as they are now.
    pub arena: Id,
    pub zone_name: String,
    pub arena_name: String,
    /// Seconds since 1970.
    pub time: u64,
    pub points: i64,
    /// Since the owner cleared scores last, and of all time.
    pub season: String,
    pub all: String,
}

/// That, or a game, in the zone's hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed<T> {
    pub it: T,
    cert: Vec<u8>,
    sig: Vec<u8>,
}

pub trait Thing: Sized {
    const HEAD: &'static [u8];
    fn write(&self, w: W) -> W;
    fn read(r: &mut R) -> Option<Self>;
}

impl<T: Thing> Signed<T> {
    fn words(it: &T) -> Vec<u8> {
        it.write(W(T::HEAD.to_vec())).0
    }

    pub fn new(it: T, zone: &Identity) -> Result<Signed<T>, String> {
        let sig = zone.sign(&Signed::words(&it))?;
        Ok(Signed {
            it,
            cert: zone.cert().to_vec(),
            sig,
        })
    }

    pub fn zone(&self) -> Fingerprint {
        fingerprint_of(&self.cert)
    }

    pub fn is_real(&self) -> bool {
        signed_by(&self.cert, &Signed::words(&self.it), &self.sig)
    }

    pub fn write(&self, w: W) -> W {
        self.it.write(w).bytes(&self.cert).bytes(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<Signed<T>> {
        Some(Signed {
            it: T::read(r)?,
            cert: r.bytes(2048)?,
            sig: r.bytes(256)?,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        self.write(W(Vec::new())).0
    }

    pub fn decode(b: &[u8]) -> Option<Signed<T>> {
        let mut r = R(b);
        Signed::read(&mut r).filter(|_| r.0.is_empty())
    }
}

impl Thing for Sheet {
    const HEAD: &'static [u8] = b"subspace-eternal: so much this pilot did here\0";

    fn write(&self, w: W) -> W {
        let w = w.raw(&self.pilot).raw(&self.arena).text(&self.zone_name);
        let w = w.text(&self.arena_name).u64(self.time);
        w.u64(self.points as u64).text(&self.season).text(&self.all)
    }

    fn read(r: &mut R) -> Option<Sheet> {
        Some(Sheet {
            pilot: r.take()?,
            arena: r.take()?,
            zone_name: r.text(MOST_NAME)?,
            arena_name: r.text(MOST_NAME)?,
            time: r.u64()?,
            points: r.u64()? as i64,
            season: r.text(MOST_NUMBERS)?,
            all: r.text(MOST_NUMBERS)?,
        })
    }
}

/// Somebody in a game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entrant {
    /// Nobody's: a bot, or somebody without an account.
    pub pilot: Option<Id>,
    pub bot: bool,
    pub name: String,
    pub team: u16,
    pub numbers: String,
}

/// A match that is over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Game {
    pub arena: Id,
    /// Its number in the zone's record.
    pub number: u32,
    pub zone_name: String,
    pub arena_name: String,
    /// "Base Duel", "Freq 0 won 5 - 3".
    pub kind: String,
    pub result: String,
    pub start: u64,
    pub seconds: u32,
    pub entrants: Vec<Entrant>,
}

impl Thing for Game {
    const HEAD: &'static [u8] = b"subspace-eternal: this match was played here\0";

    fn write(&self, w: W) -> W {
        let w = w.raw(&self.arena).u32(self.number).text(&self.zone_name);
        let w = w.text(&self.arena_name).text(&self.kind).text(&self.result);
        let w = w.u64(self.start).u32(self.seconds);
        w.list(&self.entrants, |w, e| {
            let w = w.u8(u8::from(e.bot) | u8::from(e.pilot.is_some()) << 1);
            let w = e.pilot.iter().fold(w, |w, p| w.raw(p));
            w.text(&e.name).u16(e.team).text(&e.numbers)
        })
    }

    fn read(r: &mut R) -> Option<Game> {
        Some(Game {
            arena: r.take()?,
            number: r.u32()?,
            zone_name: r.text(MOST_NAME)?,
            arena_name: r.text(MOST_NAME)?,
            kind: r.text(MOST_NAME)?,
            result: r.text(120)?,
            start: r.u64()?,
            seconds: r.u32()?,
            entrants: (r.list(|r| {
                let what = r.u8().filter(|w| *w < 4)?;
                Some(Entrant {
                    pilot: match what & 2 {
                        0 => None,
                        _ => Some(r.take()?),
                    },
                    bot: what & 1 != 0,
                    name: r.text(MOST_NAME)?,
                    team: r.u16()?,
                    numbers: r.text(MOST_HIS)?,
                })
            }))
            .filter(|e| e.len() <= MOST_ENTRANTS)?,
        })
    }
}

impl Signed<Game> {
    /// Which one it is, whatever is said of it.
    pub fn key(&self) -> Id {
        let w = W(self.zone().to_vec()).raw(&self.it.arena);
        sha256(&w.u32(self.it.number).0)
    }

    /// What votes are about.
    pub fn hash(&self) -> Id {
        sha256(&Signed::words(&self.it))
    }

    pub fn has(&self, pilot: &Id) -> bool {
        self.it.entrants.iter().any(|e| e.pilot == Some(*pilot))
    }

    /// Pilots in it.
    pub fn pilots(&self) -> HashSet<Id> {
        self.it.entrants.iter().filter_map(|e| e.pilot).collect()
    }
}

/// Whether that is what his game saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vote {
    pub pilot: Id,
    pub yes: bool,
    device: Id,
    sig: Proof,
}

impl Vote {
    fn words(game: &Id, zone: &Fingerprint, pilot: &Id, yes: bool) -> Vec<u8> {
        let w = W(b"subspace-eternal: my game saw this match\0".to_vec());
        let w = w.raw(game).raw(zone).raw(pilot);
        w.u8(u8::from(yes)).0
    }

    pub fn new(g: &Signed<Game>, pilot: Id, yes: bool, device: &Key) -> Vote {
        let w = Vote::words(&g.hash(), &g.zone(), &pilot, yes);
        Vote {
            pilot,
            yes,
            device: device.id(),
            sig: device.sign_words(&w),
        }
    }

    pub fn write(&self, w: W) -> W {
        let w = w.raw(&self.pilot).u8(u8::from(self.yes));
        w.raw(&self.device).raw(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<Vote> {
        Some(Vote {
            pilot: r.take()?,
            yes: r.flag()?,
            device: r.take()?,
            sig: r.take()?,
        })
    }

    fn is_real(&self, (hash, zone): (&Id, &Fingerprint), p: &People) -> bool {
        let w = Vote::words(hash, zone, &self.pilot, self.yes);
        p.had(&self.pilot, &self.device) && signed_words(&self.device, &w, &self.sig)
    }
}

/// A game with its votes: so it travels, and is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Played {
    pub game: Signed<Game>,
    pub votes: Vec<Vote>,
}

impl Played {
    pub fn write(&self, w: W) -> W {
        self.game.write(w).list(&self.votes, |w, v| v.write(w))
    }

    pub fn read(r: &mut R) -> Option<Played> {
        Some(Played {
            game: Signed::read(r)?,
            votes: r.list(Vote::read).filter(|v| v.len() <= MOST_ENTRANTS)?,
        })
    }

    /// Yes, no, and pilots who were in it.
    pub fn sure(&self) -> (u16, u16, u16) {
        let yes = self.votes.iter().filter(|v| v.yes).count() as u16;
        let all = self.game.pilots().len() as u16;
        (yes, self.votes.len() as u16 - yes, all)
    }
}

/// All zones say of one pilot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct His {
    pub been: Vec<Been>,
    pub sheets: Vec<Signed<Sheet>>,
}

/// Anything kept: under a pilot's id, or a game's key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    His(Id, His),
    Game(Played),
}

impl Item {
    pub fn write(&self) -> Vec<u8> {
        match self {
            Item::His(id, h) => {
                let w = W(vec![1]).raw(id).list(&h.been, |w, b| b.write(w));
                w.list(&h.sheets, |w, s| s.write(w)).0
            }
            Item::Game(g) => g.write(W(vec![2])).0,
        }
    }

    pub fn read(b: &[u8]) -> Option<Item> {
        let mut r = R(b);
        let i = match r.u8()? {
            1 => {
                let id = r.take()?;
                let been = r.list(Been::read).filter(|b| b.len() <= MOST_BEEN)?;
                let sheets = r.list(Signed::read);
                let sheets = sheets.filter(|s| s.len() <= MOST_STANDINGS)?;
                Item::His(id, His { been, sheets })
            }
            2 => Item::Game(Played::read(&mut r)?),
            _ => return None,
        };
        r.0.is_empty().then_some(i)
    }

    fn key(&self) -> Id {
        match self {
            Item::His(id, _) => *id,
            Item::Game(g) => g.game.key(),
        }
    }

    /// The same wherever the same is known.
    fn print(&self) -> [u8; 16] {
        let h = sha256(&self.write());
        h[..16].try_into().expect("16 of 32")
    }
}

pub type Sums = Vec<[u8; 16]>;

/// All of them, in memory and in one file.
pub struct Results {
    his: HashMap<Id, His>,
    games: HashMap<Id, Played>,
    prints: HashMap<Id, [u8; 16]>,
    sums: Sums,
    /// Games of a zone, and of a pilot, by when they were.
    zones: HashMap<Fingerprint, BTreeSet<(u64, Id)>>,
    of: HashMap<Id, BTreeSet<(u64, Id)>>,
    bytes: usize,
    path: Option<PathBuf>,
    file: Option<Growing>,
    /// Bytes added to it since it was written anew, and how long it was then.
    added: (usize, usize),
    /// Changed, not in the file yet.
    unsaved: HashSet<Id>,
    pub broken: Option<String>,
}

impl Default for Results {
    fn default() -> Self {
        Results {
            his: HashMap::new(),
            games: HashMap::new(),
            prints: HashMap::new(),
            sums: vec![[0; 16]; 256],
            zones: HashMap::new(),
            of: HashMap::new(),
            bytes: 0,
            path: None,
            file: None,
            added: (0, 0),
            unsaved: HashSet::new(),
            broken: None,
        }
    }
}

impl Results {
    /// Those in this file; it is made when there is something to keep. Also
    /// what was wrong with it.
    pub fn open(path: &Path) -> (Results, Option<String>) {
        let mut all = Results {
            path: Some(path.to_owned()),
            ..Default::default()
        };
        if !path.exists() {
            return (all, None);
        }
        let aside = path.with_extension("damaged");
        let (file, found) = match Growing::open(path, Lock::default(), Some(&aside)) {
            Ok(f) => f,
            Err(e) => {
                let why = format!("ERROR {} can't be read ({e})", path.display());
                all.broken = Some(why.clone());
                return (all, Some(why));
            }
        };
        let mut lines = 0;
        for piece in &found.pieces {
            let mut r = R(piece);
            while let Some(n) = r.u32() {
                let Some((one, rest)) = r.0.split_at_checked(n as usize) else {
                    break;
                };
                r.0 = rest;
                lines += 1;
                if let Some(i) = Item::read(one) {
                    all.put(i);
                }
            }
        }
        all.trim();
        all.unsaved.clear();
        all.file = Some(file);
        // (What was written over is most of it by now.)
        if lines > 100 && lines > 3 * all.prints.len() {
            if let Err(e) = all.rewrite(path) {
                all.broken = Some(e);
            }
        }
        let wrong = found.damaged.then(|| {
            format!(
                "ERROR some results in {} can't be read. Other directories bring them back; the \
                 file as it was is kept as {}",
                path.display(),
                aside.display()
            )
        });
        (all, wrong)
    }

    /// Without what was written over since.
    fn rewrite(&mut self, path: &Path) -> Result<(), String> {
        let b = self.pack(&mut self.prints.keys());
        self.file = None;
        let done = net::veil::write_growing(path, Lock::default(), &b);
        // (Also if it couldn't be: the old one is there still.)
        let f = Growing::reopen(path, Lock::default());
        self.file = Some(f.map_err(|e| e.to_string())?);
        done.map_err(|e| e.to_string())?;
        self.added = (0, b.len());
        self.unsaved.clear();
        Ok(())
    }

    fn pack(&self, keys: &mut dyn Iterator<Item = &Id>) -> Vec<u8> {
        let mut out = Vec::new();
        for k in keys {
            let Some(b) = self.item(k).map(|i| i.write()) else {
                continue;
            };
            out.extend((b.len() as u32).to_le_bytes());
            out.extend(b);
        }
        out
    }

    /// Everything new goes on the disk. (Once in a while: it can be told
    /// again.)
    pub fn save(&mut self) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        if self.unsaved.is_empty() || self.broken.is_some() {
            return Ok(());
        }
        let b = self.pack(&mut self.unsaved.iter());
        self.added.0 += b.len();
        if self.added.0 > MOST_ADDED.max(3 * self.added.1) {
            return self.rewrite(&path);
        }
        let say = |e: std::io::Error| format!("{} can't be written ({e})", path.display());
        if self.file.is_none() {
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d).map_err(say)?;
            }
            self.file = Some(Growing::open(&path, Lock::default(), None).map_err(say)?.0);
        }
        if let Some(f) = self.file.as_mut().filter(|_| !b.is_empty()) {
            f.add(&b, true).map_err(say)?;
        }
        self.unsaved.clear();
        Ok(())
    }

    pub fn item(&self, key: &Id) -> Option<Item> {
        match self.games.get(key) {
            Some(g) => Some(Item::Game(g.clone())),
            None => self.his.get(key).map(|h| Item::His(*key, h.clone())),
        }
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty() && self.his.is_empty()
    }

    pub fn game(&self, key: &Id) -> Option<&Played> {
        self.games.get(key)
    }

    pub fn his(&self, pilot: &Id) -> Option<&His> {
        self.his.get(pilot)
    }

    /// The newest first.
    pub fn games_of(&self, pilot: &Id) -> impl Iterator<Item = &Played> {
        let all = self.of.get(pilot).into_iter().flatten().rev();
        all.filter_map(|g| self.games.get(&g.1))
    }

    fn xor(&mut self, key: &Id, print: [u8; 16]) {
        let s = &mut self.sums[usize::from(key[0])];
        s.iter_mut().zip(print).for_each(|(a, b)| *a ^= b);
    }

    fn out(&mut self, key: &Id) {
        if let Some(p) = self.prints.remove(key) {
            self.xor(key, p);
        }
        if let Some(g) = self.games.remove(key) {
            self.bytes -= g.write(W(Vec::new())).0.len();
            let at = (g.game.it.start, *key);
            let zone = g.game.zone();
            if let Some(z) = self.zones.get_mut(&zone) {
                z.remove(&at);
                if z.is_empty() {
                    self.zones.remove(&zone);
                }
            }
            for p in g.game.pilots() {
                if let Some(o) = self.of.get_mut(&p) {
                    o.remove(&at);
                    if o.is_empty() {
                        self.of.remove(&p);
                    }
                }
            }
        }
    }

    /// In the place of what was there.
    fn put(&mut self, i: Item) {
        let (key, print) = (i.key(), i.print());
        self.out(&key);
        self.prints.insert(key, print);
        self.xor(&key, print);
        self.unsaved.insert(key);
        match i {
            Item::His(id, h) => drop(self.his.insert(id, h)),
            Item::Game(g) => {
                self.bytes += g.write(W(Vec::new())).0.len();
                let at = (g.game.it.start, key);
                self.zones.entry(g.game.zone()).or_default().insert(at);
                for p in g.game.pilots() {
                    self.of.entry(p).or_default().insert(at);
                }
                self.games.insert(key, g);
            }
        }
    }

    /// Each zone's oldest games go.
    fn trim(&mut self) {
        let mut gone = Vec::new();
        for z in self.zones.values() {
            let n = z.len().saturating_sub(MOST_GAMES);
            gone.extend(z.iter().take(n).map(|g| g.1));
        }
        gone.iter().for_each(|k| self.out(k));
    }

    /// `Ok(true)`: that is news.
    pub fn been(&mut self, b: Been, p: &People, now: u64) -> Result<bool, String> {
        if b.time > now + DAY || !b.is_real(p) {
            return Err(JUNK.into());
        }
        let mut h = self.his.get(&b.pilot).cloned().unwrap_or_default();
        if !h.take_been(b.clone()) {
            return Ok(false);
        }
        self.put(Item::His(b.pilot, h));
        Ok(true)
    }

    pub fn sheet(&mut self, s: Signed<Sheet>, now: u64) -> Result<bool, String> {
        let pilot = s.it.pilot;
        let mut h = self.his.get(&pilot).cloned().unwrap_or_default();
        let news = h.take_sheet(s, now)?;
        if news {
            self.put(Item::His(pilot, h));
        }
        Ok(news)
    }

    /// A game with votes, or more votes for one we know.
    pub fn played(&mut self, new: Played, p: &People, now: u64) -> Result<bool, String> {
        let (key, zone, start) = (new.game.key(), new.game.zone(), new.game.it.start);
        let known = self.games.get(&key);
        let same = known.is_some_and(|k| k.game == new.game);
        if start > now + DAY || !same && !new.game.is_real() {
            return Err(JUNK.into());
        }
        let hash = new.game.hash();
        let mut g = match known {
            Some(k) if k.game.hash() == hash => k.clone(),
            // (A zone that says two things of one match: everywhere the same
            // one of them counts.)
            Some(k) if k.game.hash() < hash => return Ok(false),
            _ => Played {
                game: new.game,
                votes: Vec::new(),
            },
        };
        let had = g.votes.len();
        for v in new.votes {
            let old = g.votes.iter().position(|o| o.pilot == v.pilot);
            // (Of two votes of one pilot, too.)
            let better = old.is_none_or(|i| v.sig < g.votes[i].sig);
            if !better || !g.game.has(&v.pilot) || !v.is_real((&hash, &zone), p) {
                continue;
            }
            if let Some(i) = old {
                g.votes.remove(i);
            }
            g.votes.push(v);
        }
        g.votes.sort_by_key(|v| v.pilot);
        if g.votes.is_empty() {
            return Err("Nobody who was in that match says so.".into());
        }
        if self.games.get(&key).is_some_and(|k| *k == g) {
            return Ok(false);
        }
        if had == 0 {
            let full = |z: &BTreeSet<(u64, Id)>| {
                z.len() >= MOST_GAMES && z.first().is_some_and(|f| *f > (start, key))
            };
            if self.zones.get(&zone).is_some_and(full) || self.bytes > MOST_BYTES {
                return Ok(false);
            }
        }
        self.put(Item::Game(g));
        self.trim();
        Ok(true)
    }

    /// From another directory: nothing in it is believed.
    pub fn take(&mut self, i: Item, p: &People, now: u64) -> Result<bool, String> {
        match i {
            Item::Game(g) => self.played(g, p, now),
            Item::His(id, new) => {
                let mut h = self.his.get(&id).cloned().unwrap_or_default();
                let before = h.clone();
                for b in new.been.into_iter().filter(|b| b.pilot == id) {
                    let known = h.been.iter().any(|x| x == &b);
                    if !known && b.time <= now + DAY && b.is_real(p) {
                        h.take_been(b);
                    }
                }
                for s in new.sheets.into_iter().filter(|s| s.it.pilot == id) {
                    let _ = h.take_sheet(s, now);
                }
                let news = h != before;
                if news {
                    self.put(Item::His(id, h));
                }
                Ok(news)
            }
        }
    }
}

impl His {
    fn take_been(&mut self, b: Been) -> bool {
        // (The first time he said so counts, everywhere.)
        let first = |x: &Been| (x.time, x.sig) <= (b.time, b.sig);
        if self.been.iter().any(|x| x.zone == b.zone && first(x)) {
            return false;
        }
        let full = self.been.len() >= MOST_BEEN && self.been.iter().all(|x| x.zone != b.zone);
        if full {
            return false;
        }
        self.been.retain(|x| x.zone != b.zone);
        self.been.push(b);
        self.been.sort_by_key(|b| b.zone);
        true
    }

    fn take_sheet(&mut self, s: Signed<Sheet>, now: u64) -> Result<bool, String> {
        let zone = s.zone();
        if self.been.iter().all(|b| b.zone != zone) {
            return Err("He never said that he was in that zone.".into());
        }
        let place = |x: &Signed<Sheet>| (x.zone(), x.it.arena);
        let at = self.sheets.iter().position(|x| place(x) == place(&s));
        let newer = |i: usize| {
            let old = &self.sheets[i];
            (s.it.time, &s.sig) > (old.it.time, &old.sig)
        };
        if s.it.time > now + DAY || at.is_some_and(|i| !newer(i)) {
            return Ok(false);
        }
        if at.is_none() && self.sheets.len() >= MOST_STANDINGS {
            return Ok(false);
        }
        if !s.is_real() {
            return Err(JUNK.into());
        }
        match at {
            Some(i) => self.sheets[i] = s,
            None => self.sheets.push(s),
        }
        self.sheets.sort_by_cached_key(place);
        Ok(true)
    }
}

// Between directories.

/// Compared so often; and after something moved.
const COMPARE: u64 = 180;
const SOON: u64 = 10;
/// Asked for at once.
const AT_ONCE: usize = 16;
const LINES: usize = 1000;
const PIECE: usize = 32 << 10;
/// What brought nothing isn't asked for again so long.
const BARREN: u64 = 3600;
const MOST_WAIT: usize = 500_000;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Say {
    Sums(Sums),
    Heap {
        heap: u8,
        last: bool,
        all: Vec<(Id, [u8; 16])>,
    },
    Want(Vec<Id>),
    /// A piece of one [`Item`]; nothing at all: it isn't here.
    Part {
        key: Id,
        last: bool,
        data: Vec<u8>,
    },
}

impl Say {
    fn encode(&self) -> Vec<u8> {
        match self {
            Say::Sums(all) => W(vec![1]).list(all, |w, s| w.raw(s)).0,
            Say::Heap { heap, last, all } => {
                let w = W(vec![2, *heap]).u8(u8::from(*last));
                w.list(all, |w, (id, p)| w.raw(id).raw(p)).0
            }
            Say::Want(all) => W(vec![3]).list(all, |w, id| w.raw(id)).0,
            Say::Part { key, last, data } => {
                (W(vec![4]).raw(key).u8(u8::from(*last))).bytes(data).0
            }
        }
    }

    fn decode(b: &[u8]) -> Option<Say> {
        let mut r = R(b);
        let s = match r.u8()? {
            1 => Say::Sums(r.list(|r| r.take()).filter(|s| s.len() == 256)?),
            2 => Say::Heap {
                heap: r.u8()?,
                last: r.flag()?,
                all: r.list(|r| Some((r.take()?, r.take()?)))?,
            },
            3 => Say::Want(r.list(|r| r.take()).filter(|w| w.len() <= AT_ONCE)?),
            4 => Say::Part {
                key: r.take()?,
                last: r.flag()?,
                data: r.bytes(PIECE)?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(s)
    }
}

/// How two directories come to the same results: as with pilots
/// ([`crate::swap`]).
#[derive(Default)]
pub struct Exchange {
    compared: Option<u64>,
    moved: bool,
    heaps: VecDeque<u8>,
    out: VecDeque<Vec<u8>>,
    due: VecDeque<Id>,
    rest: Option<(Id, Vec<u8>)>,
    wants: VecDeque<(Id, [u8; 16])>,
    waits: HashSet<Id>,
    asked: HashMap<Id, [u8; 16]>,
    part: Option<(Id, Vec<u8>)>,
    barren: HashMap<(Id, [u8; 16]), u64>,
    /// Lately of no use, and since when it is counted.
    waste: (u64, u32),
}

impl Exchange {
    pub fn tell(&mut self, key: &Id) {
        if !self.due.contains(key) && self.due.len() < MOST_WAIT {
            self.due.push_back(*key);
        }
    }

    /// The next message; to be asked while the line has room.
    pub fn next(&mut self, all: &Results, now: u64) -> Option<Vec<u8>> {
        let idle = self.wants.is_empty() && self.asked.is_empty() && self.due.is_empty();
        let wait = if self.moved && idle { SOON } else { COMPARE };
        if self.compared.is_none_or(|t| now >= t + wait || now < t) {
            (self.compared, self.moved) = (Some(now), false);
            self.barren.retain(|_, until| now < *until);
            // (What never came is asked for again.)
            self.asked.clear();
            return Some(Say::Sums(all.sums.clone()).encode());
        }
        if let Some(m) = self.out.pop_front() {
            return Some(m);
        }
        if self.asked.len() < AT_ONCE / 2 {
            let mut keys = Vec::new();
            while self.asked.len() < AT_ONCE {
                let Some((key, print)) = self.wants.pop_front() else {
                    break;
                };
                self.waits.remove(&key);
                if all.prints.get(&key) != Some(&print) && self.asked.insert(key, print).is_none() {
                    keys.push(key);
                }
            }
            if !keys.is_empty() {
                return Some(Say::Want(keys).encode());
            }
        }
        if self.rest.is_none() {
            if let Some(key) = self.due.pop_front() {
                let b = all.item(&key).map_or(Vec::new(), |i| i.write());
                self.rest = Some((key, b));
            }
        }
        if let Some((key, mut b)) = self.rest.take() {
            let more = b.split_off(b.len().min(PIECE));
            let last = more.is_empty();
            if !last {
                self.rest = Some((key, more));
            }
            return Some(Say::Part { key, last, data: b }.encode());
        }
        let heap = self.heaps.pop_front()?;
        let mut his: Vec<_> = (all.prints.iter())
            .filter(|p| p.0[0] == heap)
            .map(|p| (*p.0, *p.1))
            .collect();
        his.sort_unstable();
        let n = his.chunks(LINES).count().max(1);
        for i in 0..n {
            let all = his.chunks(LINES).nth(i).unwrap_or_default().to_vec();
            let last = i + 1 == n;
            self.out.push_back(Say::Heap { heap, last, all }.encode());
        }
        self.out.pop_front()
    }

    /// What is new here. `Err`: that is no directory.
    pub fn hear(
        &mut self,
        m: &[u8],
        all: &mut Results,
        p: &People,
        now: u64,
    ) -> Result<Option<Id>, String> {
        match Say::decode(m).ok_or(JUNK)? {
            Say::Sums(theirs) => {
                for n in 0..=255u8 {
                    let i = usize::from(n);
                    if all.sums[i] != theirs[i] && !self.heaps.contains(&n) {
                        self.heaps.push_back(n);
                    }
                }
            }
            Say::Heap { heap, all: his, .. } => {
                for (key, print) in his {
                    let known = all.prints.get(&key) == Some(&print) || self.waits.contains(&key);
                    let barren = self.barren.get(&(key, print)).is_some_and(|t| now < *t);
                    if key[0] == heap && !known && !barren && self.wants.len() < MOST_WAIT {
                        self.wants.push_back((key, print));
                        self.waits.insert(key);
                    }
                }
            }
            Say::Want(keys) => keys.iter().for_each(|k| self.tell(k)),
            Say::Part { key, last, data } => {
                let (whom, b) = self.part.get_or_insert((key, Vec::new()));
                if *whom != key || b.len() + data.len() > MOST_ITEM {
                    return Err(JUNK.into());
                }
                b.extend(data);
                if !last {
                    return Ok(None);
                }
                let b = self.part.take().map(|p| p.1).unwrap_or_default();
                let print = self.asked.remove(&key);
                self.moved = true;
                if b.is_empty() {
                    return Ok(None);
                }
                let i = Item::read(&b).filter(|i| i.key() == key).ok_or(JUNK)?;
                // (Who sends much that is of no use is heard less.)
                if now >= self.waste.0 + 60 || now < self.waste.0 {
                    self.waste = (now, 0);
                }
                if self.waste.1 > 500 {
                    return Ok(None);
                }
                let news = all.take(i, p, now).unwrap_or(false);
                if !news {
                    self.waste.1 += 1;
                    if let Some(print) = print.filter(|_| self.barren.len() < MOST_WAIT) {
                        self.barren.insert((key, print), now + BARREN);
                    }
                }
                return Ok(news.then_some(key));
            }
        }
        Ok(None)
    }
}

// For whoever asks.

/// A game in a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub key: Id,
    pub zone_name: String,
    pub arena_name: String,
    pub kind: String,
    pub result: String,
    pub start: u64,
    pub seconds: u32,
    /// Yes, no, and pilots who were in it.
    pub sure: (u16, u16, u16),
}

/// What all zones say of one pilot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub name: String,
    pub sheets: Vec<(Fingerprint, Sheet)>,
    /// The newest first.
    pub games: Vec<Head>,
}

impl Head {
    fn of(p: &Played) -> Head {
        let g = &p.game.it;
        Head {
            key: p.game.key(),
            zone_name: g.zone_name.clone(),
            arena_name: g.arena_name.clone(),
            kind: g.kind.clone(),
            result: g.result.clone(),
            start: g.start,
            seconds: g.seconds,
            sure: p.sure(),
        }
    }

    fn write(&self, w: W) -> W {
        let w = w.raw(&self.key).text(&self.zone_name);
        let w = w.text(&self.arena_name).text(&self.kind).text(&self.result);
        let w = w.u64(self.start).u32(self.seconds);
        w.u16(self.sure.0).u16(self.sure.1).u16(self.sure.2)
    }

    fn read(r: &mut R) -> Option<Head> {
        Some(Head {
            key: r.take()?,
            zone_name: plain(r.text(MOST_NAME)?),
            arena_name: plain(r.text(MOST_NAME)?),
            kind: plain(r.text(MOST_NAME)?),
            result: net::directory::plain(&r.text(120)?, 120),
            start: r.u64()?,
            seconds: r.u32()?,
            sure: (r.u16()?, r.u16()?, r.u16()?),
        })
    }
}

impl Told {
    pub fn of(all: &Results, pilot: &Id, name: String) -> Told {
        let sheets = all.his(pilot).into_iter().flat_map(|h| &h.sheets);
        Told {
            name,
            sheets: sheets.map(|s| (s.zone(), s.it.clone())).collect(),
            games: all.games_of(pilot).take(TOLD).map(Head::of).collect(),
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let w = W(Vec::new()).text(&self.name);
        let w = w.list(&self.sheets, |w, (z, s)| s.write(w.raw(z)));
        w.list(&self.games, |w, g| g.write(w)).0
    }

    pub fn read(b: &[u8]) -> Option<Told> {
        let mut r = R(b);
        let t = Told {
            name: plain(r.text(MOST_NAME)?),
            sheets: r.list(|r| {
                let (z, mut s): (_, Sheet) = (r.take()?, Sheet::read(r)?);
                s.zone_name = plain(s.zone_name);
                s.arena_name = plain(s.arena_name);
                Some((z, s))
            })?,
            games: r.list(Head::read)?,
        };
        r.0.is_empty().then_some(t)
    }
}

#[cfg(test)]
pub(crate) mod tests;
