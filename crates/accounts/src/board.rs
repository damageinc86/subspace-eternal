//! The database's side of the standing lines: who is online and where,
//! letters that wait, channels, time played. No sockets here
//! ([`crate::desk`] has them).

use crate::people::People;
use crate::say::{proven_computer, PAGE};
use crate::talk::{channel_name, BoxKey, Down, Fate, LetterId, Session, Up};
use net::cert::{fingerprint_of, signed_by, Fingerprint};
use net::msg::{R, W};
use net::player::Id;
use net::veil::{self, Lock};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Letters of one writer that wait for one reader's computer, and all.
const FROM_ONE: usize = 100;
const IN_ALL: usize = 500;
/// For all his computers. (A list in a file holds 2,000.)
const IN_FILE: usize = 1900;
/// So long they wait.
const KEPT: u64 = 365 * DAY;
const DAY: u64 = 24 * 3600;
/// Zones remembered in which a pilot was, by his own word.
const ZONES: usize = 50;
/// Times in zones kept apart, to count what overlaps once.
const SPANS: usize = 1900;
/// Letters of one writer it remembers to have arrived.
const ARRIVED: usize = 1000;
/// After a crash somebody was seen last at most so long too early.
const SEEN: u64 = 600;
/// People kept in memory.
const IN_MEMORY: usize = 3000;
/// Stays told in one message.
pub const SESSIONS: usize = 200;
/// A stay nobody can have been counted for before.
const LEAST: u64 = 5;
/// A zone holds no more.
const IN_ZONE: usize = 1000;

/// A line, by the number its visitor has.
pub type LineId = u64;

/// What the board needs to know of pilots.
pub struct Books<'a> {
    pub people: &'a People,
}

impl Books<'_> {
    /// A name for people, and his computers.
    fn pilot(&self, id: &Id, now: u64) -> Option<(String, Vec<Id>)> {
        let f = self.people.view(id, now)?;
        Some((self.people.shown(id)?, f.devices))
    }

    /// Since when he is known here.
    fn since(&self, id: &Id) -> Option<u64> {
        self.people.story(id)?.seen().first().copied()
    }
}

struct Waiting {
    device: Id,
    from: Id,
    id: LetterId,
    time: u64,
    sealed: Vec<u8>,
}

/// What is kept of a pilot here.
#[derive(Default)]
struct Person {
    keys: Vec<BoxKey>,
    waiting: Vec<Waiting>,
    /// Online last, and in which zone.
    seen: u64,
    place: String,
    zones: Vec<Fingerprint>,
    /// Seconds in zones, before the times below.
    folded: u64,
    spans: Vec<(u64, u64)>,
    /// Told by zones he didn't name (yet).
    maybe: Vec<(Fingerprint, u64, u64)>,
    /// Letters of his that arrived.
    arrived: Vec<LetterId>,
    changed: bool,
}

impl Person {
    fn bytes(&self) -> Vec<u8> {
        let w = W::new(1).list(&self.keys, |w, k| w.raw(&k.device).raw(&k.key).raw(&k.sig));
        let w = w.list(&self.waiting, |w, l| {
            let w = w.raw(&l.device).raw(&l.from).raw(&l.id);
            w.u64(l.time).bytes(&l.sealed)
        });
        let w = w.u64(self.seen).text(&self.place);
        let w = w.list(&self.zones, |w, z| w.raw(z)).u64(self.folded);
        let w = w.list(&self.spans, |w, s| w.u64(s.0).u64(s.1));
        let w = w.list(&self.maybe, |w, m| w.raw(&m.0).u64(m.1).u64(m.2));
        w.list(&self.arrived, |w, l| w.raw(l)).0
    }

    fn read(b: &[u8]) -> Option<Person> {
        let mut r = R(b);
        if r.u8()? != 1 {
            return None;
        }
        Some(Person {
            keys: r.list(|r| {
                Some(BoxKey {
                    device: r.take()?,
                    key: r.take()?,
                    sig: r.take()?,
                })
            })?,
            waiting: r.list(|r| {
                Some(Waiting {
                    device: r.take()?,
                    from: r.take()?,
                    id: r.take()?,
                    time: r.u64()?,
                    sealed: r.bytes(2048)?,
                })
            })?,
            seen: r.u64()?,
            place: r.text(64)?,
            zones: r.list(|r| r.take())?,
            folded: r.u64()?,
            spans: r.list(|r| Some((r.u64()?, r.u64()?)))?,
            maybe: r.list(|r| Some((r.take()?, r.u64()?, r.u64()?)))?,
            arrived: r.list(|r| r.take())?,
            changed: false,
        })
    }

    /// He was in a zone from `a` to `b`. What overlaps counts once.
    fn played(&mut self, a: u64, b: u64) {
        let floor = self.spans.first().map_or(0, |s| s.0);
        // (Older than what was folded: it may be in there.)
        let a = if self.folded > 0 { a.max(floor) } else { a };
        if a >= b {
            return;
        }
        self.spans.push((a, b));
        self.spans.sort_unstable();
        let mut out: Vec<(u64, u64)> = Vec::new();
        for s in std::mem::take(&mut self.spans) {
            match out.last_mut() {
                Some(l) if s.0 <= l.1 => l.1 = l.1.max(s.1),
                _ => out.push(s),
            }
        }
        while out.len() > SPANS {
            let s = out.remove(0);
            self.folded += s.1 - s.0;
        }
        self.spans = out;
        self.changed = true;
    }

    /// Seconds in zones, with the time he is in one now.
    fn total(&self, now: Option<(u64, u64)>) -> u64 {
        let mut p = Person {
            folded: self.folded,
            spans: self.spans.clone(),
            ..Default::default()
        };
        if let Some((a, b)) = now {
            p.played(a, b);
        }
        p.folded + p.spans.iter().map(|s| s.1 - s.0).sum::<u64>()
    }
}

struct Game {
    /// Whose whereabouts he is told.
    watching: Vec<Id>,
    pilot: Id,
    name: String,
    device: Id,
    at: Option<Fingerprint>,
    channels: Vec<String>,
}

struct Zone {
    print: Fingerprint,
    cert: Vec<u8>,
    name: String,
    /// Who is in it, since when.
    here: HashMap<Id, u64>,
}

enum Line {
    Game(Game),
    Zone(Zone),
}

pub struct Board {
    dir: PathBuf,
    people: HashMap<Id, Person>,
    lines: HashMap<LineId, Line>,
    /// Lines of a pilot's games.
    games: HashMap<Id, Vec<LineId>>,
    zones: HashMap<Fingerprint, LineId>,
    channels: HashMap<String, BTreeSet<LineId>>,
    watchers: HashMap<Id, HashSet<LineId>>,
    /// Where each was when his watchers were told last.
    told: HashMap<Id, Option<String>>,
    /// Whose place may have changed; whose channels.
    moved: HashSet<Id>,
    stirred: HashSet<String>,
    out: Vec<(LineId, Down)>,
    rates: HashMap<(Id, u8), (u64, u32)>,
    /// Sessions of each zone up to this number are counted.
    counted: HashMap<Fingerprint, u64>,
    saved: u64,
    /// Whose files are written next, one at a time.
    unsaved: Vec<Id>,
    /// Files written since last time, for the database's spares.
    pub written: Vec<String>,
    pub log: Vec<String>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

const SLOWLY: &str = "Not so fast. Wait a moment.";
/// To a line that isn't a game's or a zone's yet.
const FIRST: &str = "That didn't look like this game.";

fn zone_words(connection: &[u8; 32]) -> Vec<u8> {
    let head = b"subspace-eternal: this zone reports to the database\0";
    [&head[..], connection].concat()
}

/// A zone's first message on its line.
pub fn zone_line(
    id: &net::cert::Identity,
    connection: &[u8; 32],
    name: &str,
) -> Result<Up, String> {
    Ok(Up::Zone {
        cert: id.cert().to_vec(),
        sig: id.sign(&zone_words(connection))?,
        name: name.to_owned(),
    })
}

/// Which zone says this, if it does.
pub fn zone_of_line(up: &Up, connection: &[u8; 32]) -> Option<Fingerprint> {
    match up {
        Up::Zone { cert, sig, .. } if signed_by(cert, &zone_words(connection), sig) => {
            Some(fingerprint_of(cert))
        }
        _ => None,
    }
}

/// A person's file for whoever copies the pilots: without the letters that
/// wait, which would tell who writes to whom. (Whoever wrote them sends them
/// again.)
pub fn without_letters(b: &[u8]) -> Option<Vec<u8>> {
    let mut p = Person::read(b)?;
    p.waiting.clear();
    p.arrived.clear();
    // (How long he played, not when.)
    p.folded = p.total(None);
    p.spans.clear();
    p.maybe.clear();
    Some(p.bytes())
}

/// Such a file over our own, whole one: the letters we keep stay.
pub fn with_our_letters(theirs: &[u8], ours: &[u8]) -> Option<Vec<u8>> {
    let (mut p, o) = (Person::read(theirs)?, Person::read(ours)?);
    (p.waiting, p.arrived) = (o.waiting, o.arrived);
    Some(p.bytes())
}

/// "12:34:56", hours first, as `?usage` had it.
fn clock(secs: u64) -> String {
    let m = secs / 60;
    format!("{:5}:{:02}:{:02}", m / 60, m % 60, secs % 60)
}

/// "2026-12-26"
pub fn date(unix: u64) -> String {
    let z = unix / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    format!("{y}-{m:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}

/// How long ago, in isometry's words.
fn ago(secs: u64) -> String {
    let many = |n: u64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let (h, m) = (secs / 3600, secs / 60 % 60);
    match h {
        48.. => format!("{} ago", many(h / 24, "day")),
        1.. => format!("{}, {} ago", many(h, "hour"), many(m, "minute")),
        _ => format!("{} ago", many(m, "minute")),
    }
}

impl Board {
    pub fn open(dir: &Path) -> Board {
        let mut b = Board {
            dir: dir.join("talk"),
            people: HashMap::new(),
            lines: HashMap::new(),
            games: HashMap::new(),
            zones: HashMap::new(),
            channels: HashMap::new(),
            watchers: HashMap::new(),
            told: HashMap::new(),
            moved: HashSet::new(),
            stirred: HashSet::new(),
            out: Vec::new(),
            rates: HashMap::new(),
            counted: HashMap::new(),
            saved: 0,
            unsaved: Vec::new(),
            written: Vec::new(),
            log: Vec::new(),
        };
        let bytes = veil::read(&b.dir.join("zones.bin"), Lock::default()).unwrap_or_default();
        let mut r = R(&bytes);
        while let (Some(z), Some(n)) = (r.take(), r.u64()) {
            b.counted.insert(z, n);
        }
        b
    }

    fn file(&self, id: &Id) -> PathBuf {
        self.dir.join(hex(id))
    }

    /// `Err`: his file is there, but can't be read.
    fn person(&mut self, id: &Id) -> Result<&mut Person, String> {
        if !self.people.contains_key(id) {
            if self.people.len() >= IN_MEMORY {
                let games = &self.games;
                self.people
                    .retain(|i, p| p.changed || games.contains_key(i));
            }
            let p = match veil::read(&self.file(id), Lock::default()) {
                Ok(b) => Person::read(&b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Person::default()),
                Err(_) => None,
            };
            let Some(p) = p else {
                let line = format!("ERROR the file talk/{} can't be read", hex(id));
                if !self.log.contains(&line) {
                    self.log.push(line);
                }
                return Err("The database can't read that pilot's file just now.".into());
            };
            self.people.insert(*id, p);
        }
        Ok(self.people.get_mut(id).expect("just put in"))
    }

    fn save(&mut self, id: &Id) -> Result<(), String> {
        let at = self.file(id);
        let p = self.person(id)?;
        veil::write(&at, Lock::default(), &p.bytes())?;
        p.changed = false;
        self.written.push(format!("talk/{}", hex(id)));
        Ok(())
    }

    /// (One bad file must not keep others from theirs.)
    fn save_or_say(&mut self, id: &Id) -> bool {
        let done = self.save(id);
        if let Err(e) = &done {
            let line = format!("ERROR {e}");
            if self.log.last() != Some(&line) {
                self.log.push(line);
            }
        }
        done.is_ok()
    }

    /// Everything that isn't on the disk yet.
    pub fn save_all(&mut self) {
        let all: Vec<Id> = (self.people.iter())
            .filter(|p| p.1.changed)
            .map(|p| *p.0)
            .collect();
        for id in all {
            self.save_or_say(&id);
        }
        if let Err(e) = self.save_counted() {
            self.log.push(format!("ERROR {e}"));
        }
    }

    fn save_counted(&mut self) -> Result<(), String> {
        if self.counted.is_empty() {
            return Ok(());
        }
        let all = self.counted.iter();
        let w = all.fold(W(Vec::new()), |w, (z, n)| w.raw(z).u64(*n));
        veil::write(&self.dir.join("zones.bin"), Lock::default(), &w.0)?;
        self.written.push("talk/zones.bin".into());
        Ok(())
    }

    /// Too often within 10 seconds?
    fn over(&mut self, who: Id, what: u8, most: u32, now: u64) -> bool {
        if self.rates.len() > 20_000 {
            self.rates.retain(|_, r| now < r.0 + 10);
        }
        let r = self.rates.entry((who, what)).or_insert((now, 0));
        if now >= r.0 + 10 {
            *r = (now, 0);
        }
        r.1 += 1;
        r.1 > most
    }

    /// To every game.
    pub fn tell_games(&mut self, d: &Down) {
        let all = self.games.values().flatten();
        self.out.extend(all.map(|l| (*l, d.clone())));
    }

    /// Zones on the line now.
    pub fn zones(&self) -> Vec<Id> {
        self.zones.keys().copied().collect()
    }

    pub fn online(&self) -> usize {
        self.games.len()
    }

    fn lines_of(&self, id: &Id) -> Vec<LineId> {
        self.games.get(id).cloned().unwrap_or_default()
    }

    fn send_all(&mut self, to: &Id, but: Option<LineId>, d: &Down) {
        for l in self.lines_of(to) {
            if Some(l) != but {
                self.out.push((l, d.clone()));
            }
        }
    }

    /// The zone he is in, if both say so, and since when.
    fn zone_of(&self, id: &Id) -> Option<(&Zone, u64)> {
        self.games.get(id)?.iter().find_map(|l| {
            let Line::Game(g) = self.lines.get(l)? else {
                return None;
            };
            let Line::Zone(z) = self.lines.get(self.zones.get(&g.at?)?)? else {
                return None;
            };
            z.here.get(id).map(|since| (z, *since))
        })
    }

    /// `None`: not online; empty: in no zone.
    fn place(&self, id: &Id) -> Option<String> {
        self.games.get(id)?;
        Some(self.zone_of(id).map_or(String::new(), |z| z.0.name.clone()))
    }

    /// What there is to send since last time.
    pub fn take(&mut self) -> Vec<(LineId, Down)> {
        std::mem::take(&mut self.out)
    }

    pub fn tick(&mut self, now: u64) {
        for id in std::mem::take(&mut self.moved) {
            let p = self.place(&id);
            if let Some(p) = &p {
                if let Ok(k) = self.person(&id) {
                    if !p.is_empty() {
                        k.place.clone_from(p);
                    }
                    (k.seen, k.changed) = (now, true);
                }
            }
            if self.told.get(&id) == Some(&p) {
                continue;
            }
            let Some(w) = self.watchers.get(&id) else {
                self.told.remove(&id);
                continue;
            };
            for l in w {
                self.out.push((*l, Down::Places(vec![(id, p.clone())])));
            }
            self.told.insert(id, p);
        }
        for c in std::mem::take(&mut self.stirred) {
            for l in self.channels.get(&c).cloned().unwrap_or_default() {
                let d = self.his_channels(l);
                self.out.push((l, d));
            }
        }
        if now >= self.saved + 60 {
            self.saved = now;
            // (Who is online was seen just now.)
            for id in self.games.keys().copied().collect::<Vec<_>>() {
                if let Ok(p) = self.person(&id) {
                    if now >= p.seen + SEEN {
                        (p.seen, p.changed) = (now, true);
                    }
                }
            }
            self.unsaved = (self.people.iter())
                .filter(|p| p.1.changed)
                .map(|p| *p.0)
                .collect();
        }
        // (One at a time: a hard disk is slow, and the list of zones is
        // told in between.)
        while let Some(id) = self.unsaved.pop() {
            if self.people.get(&id).is_some_and(|p| p.changed) {
                self.save_or_say(&id);
                break;
            }
        }
    }

    fn his_channels(&self, l: LineId) -> Down {
        let Some(Line::Game(g)) = self.lines.get(&l) else {
            return Down::Channels(Vec::new());
        };
        let count = |c: &String| {
            let all = self.channels.get(c).into_iter().flatten();
            let who = all.filter_map(|l| match self.lines.get(l) {
                Some(Line::Game(g)) => Some(g.pilot),
                _ => None,
            });
            who.collect::<HashSet<_>>().len().min(9999) as u16
        };
        Down::Channels(g.channels.iter().map(|c| (c.clone(), count(c))).collect())
    }

    fn leave_channels(&mut self, l: LineId) {
        let Some(Line::Game(g)) = self.lines.get_mut(&l) else {
            return;
        };
        for c in std::mem::take(&mut g.channels) {
            if let Some(all) = self.channels.get_mut(&c) {
                all.remove(&l);
                if all.is_empty() {
                    self.channels.remove(&c);
                }
            }
            self.stirred.insert(c);
        }
    }

    /// He watches nobody any more.
    fn look_away(&mut self, l: LineId) {
        let Some(Line::Game(g)) = self.lines.get_mut(&l) else {
            return;
        };
        for i in std::mem::take(&mut g.watching) {
            if let Some(w) = self.watchers.get_mut(&i) {
                w.remove(&l);
                if w.is_empty() {
                    self.watchers.remove(&i);
                    self.told.remove(&i);
                }
            }
        }
    }

    pub fn gone(&mut self, l: LineId, now: u64) {
        self.leave_channels(l);
        self.look_away(l);
        match self.lines.remove(&l) {
            Some(Line::Game(g)) => {
                if let Some(all) = self.games.get_mut(&g.pilot) {
                    all.retain(|x| *x != l);
                    if all.is_empty() {
                        self.games.remove(&g.pilot);
                    }
                }
                if let Ok(p) = self.person(&g.pilot) {
                    (p.seen, p.changed) = (now, true);
                }
                self.moved.insert(g.pilot);
            }
            Some(Line::Zone(z)) => {
                if self.zones.get(&z.print) == Some(&l) {
                    self.zones.remove(&z.print);
                }
                self.moved.extend(z.here.into_keys());
            }
            None => {}
        }
    }

    /// `Err`: his line ends, and why.
    pub fn hear(
        &mut self,
        l: LineId,
        up: Up,
        connection: &[u8; 32],
        b: &Books,
        now: u64,
    ) -> Result<(), String> {
        match (self.lines.get(&l), up) {
            (None, Up::Me { key, proof, been }) => {
                let not = "This computer isn't on that pilot's list.";
                let his = b.people.whose(&key.device, now).filter(|w| w.1);
                let id = his.ok_or(not)?.0;
                let mark = b.people.story(&id).ok_or(not)?.mark;
                if !proven_computer(&key.device, connection, &proof) || !key.is_real(&mark, &id) {
                    return Err(not.into());
                }
                let (name, devices) = b.pilot(&id, now).ok_or(not)?;
                self.enter(l, id, name, &devices, key, been, now)
            }
            (None, Up::Zone { cert, sig, name }) => {
                if !signed_by(&cert, &zone_words(connection), &sig) {
                    return Err(FIRST.into());
                }
                let print = fingerprint_of(&cert);
                // (It came back before the old line was given up.)
                if let Some(old) = self.zones.insert(print, l) {
                    if let Some(Line::Zone(z)) = self.lines.remove(&old) {
                        self.moved.extend(z.here.into_keys());
                    }
                }
                let name = if name.is_empty() { "?".into() } else { name };
                self.lines.insert(
                    l,
                    Line::Zone(Zone {
                        print,
                        cert,
                        name,
                        here: HashMap::new(),
                    }),
                );
                self.out.push((l, Down::Welcome));
                let n = self.counted.get(&print).copied().unwrap_or(0);
                self.out.push((l, Down::GotSessions(n)));
                Ok(())
            }
            (_, Up::Alive) => Ok(()),
            (Some(Line::Zone(_)), up) => self.zone_says(l, up, b, now),
            (Some(Line::Game(g)), up) => {
                let (me, name, device) = (g.pilot, g.name.clone(), g.device);
                self.game_says(l, (me, &name, device), up, b, now)
            }
            _ => Err(FIRST.into()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn enter(
        &mut self,
        l: LineId,
        id: Id,
        name: String,
        devices: &[Id],
        key: BoxKey,
        been: Vec<Fingerprint>,
        now: u64,
    ) -> Result<(), String> {
        let device = key.device;
        // (The same computer, back before its old line was given up.)
        let old = self
            .lines_of(&id)
            .into_iter()
            .find(|x| matches!(self.lines.get(x), Some(Line::Game(g)) if g.device == device));
        if let Some(old) = old {
            self.gone(old, now);
        }
        let p = self.person(&id)?;
        let before = (p.keys.len(), p.waiting.len());
        p.keys.retain(|k| devices.contains(&k.device));
        let mut news = before.0 != p.keys.len();
        if !p.keys.contains(&key) {
            // (Letters locked for the key before can't be opened any more.)
            p.waiting.retain(|w| w.device != device);
            p.keys.retain(|k| k.device != device);
            p.keys.push(key);
            news = true;
        }
        p.waiting
            .retain(|w| devices.contains(&w.device) && now < w.time + KEPT);
        news |= before.1 != p.waiting.len();
        (p.seen, p.changed) = (now, true);
        for z in been.into_iter().take(ZONES) {
            news |= p.knows(z);
        }
        let mail: Vec<Down> = (p.waiting.iter())
            .filter(|w| w.device == device)
            .map(|w| Down::Letter {
                id: w.id,
                sealed: w.sealed.clone(),
            })
            .collect();
        if news {
            self.save(&id)?;
        }
        self.out.push((l, Down::Welcome));
        self.out.extend(mail.into_iter().map(|d| (l, d)));
        self.lines.insert(
            l,
            Line::Game(Game {
                pilot: id,
                name,
                device,
                at: None,
                channels: Vec::new(),
                watching: Vec::new(),
            }),
        );
        self.games.entry(id).or_default().push(l);
        self.moved.insert(id);
        Ok(())
    }

    fn zone_says(&mut self, l: LineId, up: Up, b: &Books, now: u64) -> Result<(), String> {
        let Some(Line::Zone(z)) = self.lines.get_mut(&l) else {
            return Err(FIRST.into());
        };
        match up {
            Up::People { all, here, gone } => {
                if all {
                    z.here.retain(|i, _| {
                        here.contains(i) || {
                            self.moved.insert(*i);
                            false
                        }
                    });
                }
                for i in gone {
                    z.here.remove(&i);
                    self.moved.insert(i);
                }
                for i in here {
                    if z.here.len() < IN_ZONE {
                        z.here.entry(i).or_insert(now);
                        self.moved.insert(i);
                    }
                }
                Ok(())
            }
            Up::Sessions(all) => {
                let (print, cert) = (z.print, z.cert.clone());
                if all.len() > SESSIONS || self.over(print, 8, 30, now) {
                    return Err("Too many reports at once.".into());
                }
                let mut whose = HashSet::new();
                let mut last = self.counted.get(&print).copied().unwrap_or(0);
                for s in all {
                    if s.number > last {
                        if !s.is_from(&cert) {
                            return Err(FIRST.into());
                        }
                        // (Nobody played before he had his pilot.)
                        let since = b.since(&s.pilot);
                        if let Some(since) = since {
                            if self.session(&print, &s, since, now) {
                                whose.insert(s.pilot);
                            }
                        }
                        last = s.number;
                    }
                }
                // (Said to be here only once it is on the disk.)
                let none = whose.is_empty();
                for id in whose {
                    if !self.save_or_say(&id) {
                        // (It tells them again with its next line.)
                        return Ok(());
                    }
                }
                // (A zone nobody was in isn't worth remembering.)
                if none && !self.counted.contains_key(&print) {
                    self.out.push((l, Down::GotSessions(last)));
                    return Ok(());
                }
                if self.counted.insert(print, last) != Some(last) {
                    self.save_counted()?;
                }
                self.out.push((l, Down::GotSessions(last)));
                Ok(())
            }
            _ => Err(FIRST.into()),
        }
    }

    /// Whether something of it is kept.
    fn session(&mut self, zone: &Fingerprint, s: &Session, since: u64, now: u64) -> bool {
        // (No time in the future, and none longer than a week.)
        let to = s.to.min(now);
        let from = s.from.max(to.saturating_sub(7 * DAY)).max(since);
        if from.saturating_add(LEAST) > to {
            return false;
        }
        let Ok(p) = self.person(&s.pilot) else {
            return false;
        };
        if p.zones.contains(zone) {
            p.played(from, to);
            return true;
        }
        // A zone alone can't add to anybody's time.
        let of_it = p.maybe.iter().filter(|m| m.0 == *zone).count();
        let known = p.maybe.contains(&(*zone, from, to));
        let keep = !known && of_it < 8 && p.maybe.len() < 80;
        if keep {
            p.maybe.push((*zone, from, to));
            p.changed = true;
        }
        keep
    }

    fn game_says(
        &mut self,
        l: LineId,
        (me, name, device): (Id, &str, Id),
        up: Up,
        b: &Books,
        now: u64,
    ) -> Result<(), String> {
        let say = |s: &mut Board, t: String| s.out.push((l, Down::Say(vec![t])));
        match up {
            Up::At(z) => {
                if self.over(me, 7, 40, now) {
                    return Err("You go in and out too fast.".into());
                }
                if let Some(Line::Game(g)) = self.lines.get_mut(&l) {
                    g.at = z;
                }
                if let Some(z) = z {
                    if self.person(&me)?.knows(z) {
                        self.save(&me)?;
                    }
                }
                self.moved.insert(me);
            }
            Up::Look { name, id } => {
                if self.over(me, 0, 60, now) {
                    return Ok(());
                }
                let id = if name.is_empty() {
                    Some(id)
                } else {
                    b.people.named(name.trim())
                };
                let d = id.and_then(|id| self.pilot(&name, &id, b, now));
                self.out.push((l, d.unwrap_or(Down::NoPilot(name))));
            }
            Up::Letter { id, to, copies } => {
                let fate = if self.over(me, 1, 15, now) {
                    Fate::Later(String::new())
                } else {
                    self.letter((me, device), id, to, copies, b, now)
                        .unwrap_or_else(Fate::No)
                };
                self.out.push((l, Down::Fate { id, fate }));
            }
            Up::Got(all) => {
                let p = self.person(&me)?;
                let mut from = Vec::new();
                p.waiting.retain(|w| {
                    let got = w.device == device && all.contains(&w.id);
                    if got {
                        from.push((w.from, w.id));
                    }
                    !got
                });
                if !from.is_empty() {
                    self.save(&me)?;
                }
                for (writer, id) in from.into_iter().filter(|f| f.0 != me) {
                    let Ok(w) = self.person(&writer) else {
                        continue;
                    };
                    if w.arrived.contains(&id) {
                        continue;
                    }
                    w.arrived.push(id);
                    if w.arrived.len() > ARRIVED {
                        w.arrived.remove(0);
                    }
                    // (Lost in a crash: the writer's game asks and sends it
                    // again, and the reader's knows it.)
                    w.changed = true;
                    let d = Down::Fate {
                        id,
                        fate: Fate::Arrived,
                    };
                    self.send_all(&writer, None, &d);
                }
            }
            Up::Fates(all) => {
                if self.over(me, 5, 20, now) {
                    return Ok(());
                }
                for (id, to) in all {
                    let fate = if self.person(&me)?.arrived.contains(&id) {
                        Fate::Arrived
                    } else {
                        let Ok(to) = self.person(&to) else {
                            continue;
                        };
                        let mut all = to.waiting.iter();
                        if all.any(|w| w.id == id && w.from == me) {
                            Fate::Waits
                        } else {
                            Fate::Again
                        }
                    };
                    self.out.push((l, Down::Fate { id, fate }));
                }
            }
            Up::Read { with, until } => {
                self.send_all(&me, Some(l), &Down::Read { with, until });
            }
            Up::Channels(all) => {
                if self.over(me, 2, 20, now) {
                    say(self, SLOWLY.into());
                    return Ok(());
                }
                self.leave_channels(l);
                let mut mine: Vec<String> = Vec::new();
                for c in all.iter().filter_map(|c| channel_name(c)) {
                    if !mine.contains(&c) {
                        self.channels.entry(c.clone()).or_default().insert(l);
                        self.stirred.insert(c.clone());
                        mine.push(c);
                    }
                }
                if let Some(Line::Game(g)) = self.lines.get_mut(&l) {
                    g.channels = mine;
                }
                let d = self.his_channels(l);
                self.out.push((l, d));
            }
            Up::Members => {
                if self.over(me, 4, 20, now) {
                    say(self, SLOWLY.into());
                    return Ok(());
                }
                let Some(Line::Game(g)) = self.lines.get(&l) else {
                    return Ok(());
                };
                let mut out = Vec::new();
                for c in &g.channels {
                    let all = self.channels.get(c).into_iter().flatten();
                    let names: BTreeSet<&str> = all
                        .filter_map(|l| match self.lines.get(l) {
                            Some(Line::Game(g)) => Some(&g.name[..]),
                            _ => None,
                        })
                        .collect();
                    // (As the original's billing server told it.)
                    let mut t = format!("{c}: ");
                    for n in names {
                        if t.len() + n.len() + 1 > 240 {
                            out.push(std::mem::replace(&mut t, format!("{c}: ")));
                        }
                        if !t.ends_with(' ') {
                            t.push(',');
                        }
                        t += n;
                    }
                    out.push(t);
                    if out.len() > 40 {
                        break;
                    }
                }
                self.out.push((l, Down::Say(out)));
            }
            Up::Speak { channel, text } => {
                if self.over(me, 3, 15, now) {
                    say(self, SLOWLY.into());
                    return Ok(());
                }
                let c = channel_name(&channel).unwrap_or_default();
                let all = self.channels.get(&c).cloned().unwrap_or_default();
                if !all.contains(&l) || text.is_empty() {
                    return Ok(());
                }
                let d = Down::Heard {
                    channel: c,
                    from: name.to_owned(),
                    text,
                };
                self.out
                    .extend(all.into_iter().filter(|x| *x != l).map(|x| (x, d.clone())));
            }
            Up::Find(who) => {
                let t = if self.over(me, 4, 20, now) {
                    SLOWLY.into()
                } else {
                    self.find(who.trim(), b, now)
                };
                say(self, t);
            }
            Up::Usage(who) => {
                let all = if self.over(me, 4, 20, now) {
                    vec![SLOWLY.into()]
                } else {
                    self.usage(me, who.trim(), b, now)?
                };
                self.out.push((l, Down::Say(all)));
            }
            Up::Watch(all) => {
                if self.over(me, 6, 20, now) {
                    return Ok(());
                }
                self.look_away(l);
                let mut places = Vec::new();
                for i in all.into_iter().filter(|i| b.people.story(i).is_some()) {
                    self.watchers.entry(i).or_default().insert(l);
                    let p = self.place(&i);
                    // (Others who watch him are told with the next tick.)
                    self.told.entry(i).or_insert_with(|| p.clone());
                    places.push((i, p));
                }
                if let Some(Line::Game(g)) = self.lines.get_mut(&l) {
                    g.watching = places.iter().map(|p| p.0).collect();
                }
                self.out.push((l, Down::Places(places)));
            }
            _ => return Err(FIRST.into()),
        }
        Ok(())
    }

    fn pilot(&mut self, asked: &str, id: &Id, b: &Books, now: u64) -> Option<Down> {
        let (_, devices) = b.pilot(id, now)?;
        let told = b.people.story(id)?.told().write(W(Vec::new())).0;
        let mut keys = self.person(id).ok()?.keys.clone();
        keys.retain(|k| devices.contains(&k.device));
        (told.len() <= PAGE).then(|| Down::Pilot {
            name: asked.to_owned(),
            id: *id,
            shown: b.people.shown(id).unwrap_or_default(),
            told,
            keys,
        })
    }

    fn letter(
        &mut self,
        (me, device): (Id, Id),
        id: LetterId,
        to: Id,
        copies: Vec<crate::talk::Copy>,
        b: &Books,
        now: u64,
    ) -> Result<Fate, String> {
        let (his_name, his_all) = b.pilot(&to, now).ok_or("There is no such pilot.")?;
        let (_, my_all) = b.pilot(&me, now).ok_or(FIRST)?;
        let has = |all: &[BoxKey], devices: &[Id]| -> Vec<Id> {
            let all = all.iter().map(|k| k.device);
            all.filter(|d| devices.contains(d)).collect()
        };
        if self.person(&me)?.arrived.contains(&id) {
            return Ok(Fate::Arrived);
        }
        let his = has(&self.person(&to)?.keys, &his_all);
        if his.is_empty() {
            return Ok(Fate::Later(format!(
                "{} hasn't been online with a version that has chats. It waits here until he was.",
                his_name
            )));
        }
        let own = has(&self.person(&me)?.keys, &my_all);
        let mut need: Vec<(Id, Id)> = his.iter().map(|d| (to, *d)).collect();
        need.extend(own.iter().filter(|d| **d != device).map(|d| (me, *d)));
        need.sort_unstable();
        need.dedup();
        let there = |n: &(Id, Id)| copies.iter().any(|c| (c.pilot, c.device) == *n);
        if !need.iter().all(there) {
            return Ok(Fate::Again);
        }
        // A computer he doesn't use any more fills up: that mustn't keep
        // letters from the others.
        if to != me && his.iter().all(|d| self.is_full(&to, d, &me)) {
            return Ok(Fate::Later(format!(
                "{}'s mailbox is full. It waits here until he was online.",
                his_name
            )));
        }
        let mut out = Vec::new();
        for c in copies {
            if !need.contains(&(c.pilot, c.device)) {
                continue;
            }
            let full = self.is_full(&c.pilot, &c.device, &me);
            let p = self.person(&c.pilot)?;
            // (Sent twice, when the first answer got lost.)
            if p.waiting.iter().any(|w| (w.device, w.id) == (c.device, id)) {
                continue;
            }
            if full || p.waiting.len() >= IN_FILE {
                let of = |w: &Waiting| w.device == c.device && (!full || w.from == me);
                let old = p.waiting.iter().position(of);
                let old = old.or(p.waiting.iter().position(|w| w.device == c.device));
                match old {
                    Some(i) => drop(p.waiting.remove(i)),
                    None => continue,
                }
            }
            p.waiting.push(Waiting {
                device: c.device,
                from: me,
                id,
                time: now,
                sealed: c.sealed.clone(),
            });
            p.changed = true;
            out.push(c);
        }
        for who in [to, me] {
            if self.person(&who)?.changed {
                if let Err(e) = self.save(&who) {
                    // Not kept: then not sent either.
                    for who in [to, me] {
                        self.person(&who)?.waiting.retain(|w| w.id != id);
                    }
                    self.log.push(format!("ERROR {e}"));
                    return Ok(Fate::Later(String::new()));
                }
            }
        }
        for c in out {
            for l in self.lines_of(&c.pilot) {
                if matches!(self.lines.get(&l), Some(Line::Game(g)) if g.device == c.device) {
                    let sealed = c.sealed.clone();
                    self.out.push((l, Down::Letter { id, sealed }));
                }
            }
        }
        Ok(Fate::Waits)
    }

    fn is_full(&mut self, who: &Id, device: &Id, writer: &Id) -> bool {
        let Ok(p) = self.person(who) else {
            return true;
        };
        let all = p.waiting.iter().filter(|w| w.device == *device);
        all.clone().count() >= IN_ALL || all.filter(|w| w.from == *writer).count() >= FROM_ONE
    }

    /// ASSS `playercmd.c` (who is online: exact first, else the match
    /// nearest the name's start) and isometry's `ProcessFind`.
    fn find(&mut self, who: &str, b: &Books, now: u64) -> String {
        let low = who.to_ascii_lowercase();
        if low.is_empty() {
            return "Type ?find and a name, or a part of one.".into();
        }
        let mut best: Option<(usize, &str, Id)> = None;
        for id in self.games.keys() {
            let Some(Line::Game(g)) = self.games[id].first().and_then(|l| self.lines.get(l)) else {
                continue;
            };
            let n = g.name.to_ascii_lowercase();
            let Some(at) = n.find(&low) else { continue };
            // (Of two alike the first by name, so that it is always the same.)
            let score = if n == low { 0 } else { at + 1 };
            if best.is_none_or(|b| (score, &g.name[..]) < (b.0, b.1)) {
                best = Some((score, &g.name, *id));
            }
        }
        let known = b.people.named(who);
        // (Somebody offline by that very name comes before a part of another.)
        if let Some((score, name, id)) = best {
            if score == 0 || known.is_none() {
                return match self.place(&id).filter(|p| !p.is_empty()) {
                    Some(z) => format!("{name} is in {z}."),
                    None => format!("{name} is online, but in no zone."),
                };
            }
        }
        let known = known.and_then(|id| Some((id, b.pilot(&id, now)?.0)));
        let Some((id, name)) = known else {
            return format!("There is no pilot called {who}.");
        };
        match self.person(&id) {
            Err(e) => e,
            Ok(k) if k.seen == 0 => format!("{} is not online.", name),
            Ok(k) => {
                let place = if k.place.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", k.place)
                };
                let since = ago(now.saturating_sub(k.seen));
                format!("{} is not online, last seen {since}{place}.", name)
            }
        }
    }

    /// ASSS `billing_ssc.c`.
    fn usage(&mut self, me: Id, who: &str, b: &Books, now: u64) -> Result<Vec<String>, String> {
        let id = if who.is_empty() {
            Some(me)
        } else {
            b.people.named(who)
        };
        let known = id.and_then(|id| Some((id, b.pilot(&id, now)?.0)));
        let Some((id, name)) = known else {
            return Ok(vec![format!("There is no pilot called {who}.")]);
        };
        let session = self.zone_of(&id).map(|z| (z.1, now));
        let first = b.since(&id).unwrap_or(0);
        let total = match self.person(&id) {
            Ok(k) => k.total(session),
            Err(e) => return Ok(vec![e]),
        };
        let mut out = Vec::new();
        if id != me {
            out.push(format!("usage: {}:", name));
        }
        out.push(format!(
            "session: {}",
            clock(session.map_or(0, |s| s.1.saturating_sub(s.0)))
        ));
        out.push(format!("total:   {}", clock(total)));
        out.push(format!("first played: {}", date(first)));
        Ok(out)
    }
}

impl Person {
    /// He says himself that he is or was in this zone.
    /// Whether that is news.
    fn knows(&mut self, z: Fingerprint) -> bool {
        if self.zones.last() == Some(&z) {
            return false;
        }
        let new = !self.zones.contains(&z);
        self.zones.retain(|x| *x != z);
        self.zones.push(z);
        if self.zones.len() > ZONES {
            self.zones.remove(0);
        }
        self.changed = true;
        let (now, later) = std::mem::take(&mut self.maybe)
            .into_iter()
            .partition(|m| m.0 == z);
        self.maybe = later;
        let now: Vec<(Fingerprint, u64, u64)> = now;
        for (_, a, b) in now {
            self.played(a, b);
        }
        new
    }
}

#[cfg(test)]
mod tests;
