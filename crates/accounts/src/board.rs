//! The database's side of the standing lines: who is online and where,
//! letters that wait, channels, time played. No sockets here
//! ([`crate::desk`] has them).

use crate::book::Hash;
use crate::far::{self, Body, Tag};
use crate::people::People;
use crate::say::{proven_computer, PAGE};
use crate::talk::{
    got_words, read_words, BoxKey, Down, Fate, LetterId, Session, There, Up, MOST_MATES,
};
use net::cert::{fingerprint_of, signed_by, Fingerprint};
use net::msg::{R, W};
use net::player::{signed_words, Id, Proof};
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
    /// This directory.
    pub key: Id,
    /// The login of whoever speaks.
    pub seat: Option<Hash>,
}

impl Books<'_> {
    /// A name for people, and his computers.
    fn pilot(&self, id: &Id) -> Option<(String, Vec<Id>)> {
        let f = self.people.view(id)?;
        Some((self.people.shown(id)?, f.devices))
    }

    /// Since when he is known here.
    pub fn since(&self, id: &Id) -> Option<u64> {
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
        let w = W::new(2);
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
        match r.u8()? {
            // (What letters were locked with: kept elsewhere now.)
            1 => drop(r.list(|r| r.take::<128>())?),
            2 => {}
            _ => return None,
        }
        Some(Person {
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
    /// Which of his logins: two games may have the same hand.
    seat: Option<Hash>,
    there: There,
    at: Option<Fingerprint>,
    /// As his game says them ([`far::tag`]).
    channels: Vec<Tag>,
    /// The mark of his squad ([`squad_tag`]), and its name.
    squad: Option<(Tag, String)>,
}

struct Zone {
    print: Fingerprint,
    cert: Vec<u8>,
    name: String,
    /// Who is in it, since when.
    here: HashMap<Id, u64>,
}

/// Somebody's game at another directory.
struct Away {
    /// That directory, and when his computer said so.
    by: Id,
    time: u64,
    at: Option<Fingerprint>,
    tags: Vec<Tag>,
    until: u64,
}

/// A zone that reports to another directory.
struct FarZone {
    by: Id,
    name: String,
    here: HashMap<Id, u64>,
    until: u64,
}

/// What another directory said counts so long; and all of ours is said
/// again so often.
const LASTS: u64 = 300;
const AGAIN: u64 = 120;
/// So old (or new, by another clock) may be what his computer said itself.
const OLD: u64 = 2 * DAY;
/// Of all others together.
const MOST_FAR: usize = 50_000;

enum Line {
    Game(Box<Game>),
    Zone(Zone),
}

pub struct Board {
    dir: PathBuf,
    people: HashMap<Id, Person>,
    lines: HashMap<LineId, Line>,
    /// Lines of a pilot's games.
    games: HashMap<Id, Vec<LineId>>,
    zones: HashMap<Fingerprint, LineId>,
    /// By [`far::place`], and [`squad_tag`].
    channels: HashMap<Tag, BTreeSet<LineId>>,
    watchers: HashMap<Id, HashSet<LineId>>,
    /// Where each was when his watchers were told last.
    told: HashMap<Id, Option<String>>,
    /// Whose place may have changed; whose channels.
    moved: HashSet<Id>,
    stirred: HashSet<Tag>,
    out: Vec<(LineId, Down)>,
    rates: HashMap<(Id, u8), (u64, u32)>,
    /// Sessions of each zone up to this number are counted.
    counted: HashMap<Fingerprint, u64>,
    saved: u64,
    /// Whose files are written next, one at a time.
    unsaved: Vec<Id>,
    /// Who is on the line at other directories: pilot, computer.
    far: HashMap<Id, HashMap<Id, Away>>,
    far_zones: HashMap<Fingerprint, FarZone>,
    /// Letters another directory gave us for somebody here, and which.
    lent: HashMap<LetterId, Id>,
    /// For other directories: one, or all.
    pub to_far: Vec<(Option<Id>, Body)>,
    /// All of ours was told to them last.
    announced: u64,
    /// What letters are locked with, as games just told it; and time played.
    pub boxes: Vec<(Id, BoxKey)>,
    pub played: Vec<Id>,
    pub log: Vec<String>,
}

/// Who of a squad is online is counted like a channel's people, but nobody can join
/// this one ([`far::place`]).
fn squad_tag(id: &crate::book::Hash) -> Tag {
    far::tag(&format!("#{}", hex(id)))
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
            far: HashMap::new(),
            far_zones: HashMap::new(),
            lent: HashMap::new(),
            to_far: Vec::new(),
            announced: 0,
            boxes: Vec::new(),
            played: Vec::new(),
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

    /// Zones have to know whose name it is.
    pub fn tell_released(&mut self, all: &[Id]) {
        for l in self.zones.values() {
            self.out.push((*l, Down::Released(all.to_vec())));
        }
    }

    /// Whether this pilot ever came here himself (or somebody wrote to him).
    pub fn was_here(&self, id: &Id) -> bool {
        self.people.contains_key(id) || self.file(id).exists()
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
        Ok(())
    }

    /// Too often within 10 seconds?
    pub(crate) fn over(&mut self, who: Id, what: u8, most: u32, now: u64) -> bool {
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

    /// Who that is: a pilot's game, or a zone (`true`).
    pub(crate) fn who(&self, l: LineId) -> Option<(Id, bool)> {
        Some(match self.lines.get(&l)? {
            Line::Game(g) => (g.pilot, false),
            Line::Zone(z) => (z.print, true),
        })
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

    /// The zone he is in, if he and the zone say so, and since when.
    fn zone_of(&self, id: &Id) -> Option<(&str, u64)> {
        let ours = self.games.get(id).into_iter().flatten();
        let ours = ours.filter_map(|l| match self.lines.get(l)? {
            Line::Game(g) => g.at,
            Line::Zone(_) => None,
        });
        let far = self.far.get(id).into_iter().flatten();
        let mut all = ours.chain(far.filter_map(|f| f.1.at));
        all.find_map(|at| {
            let near = self.zones.get(&at).and_then(|l| self.lines.get(l));
            let (name, here) = match near {
                Some(Line::Zone(z)) => (&z.name, &z.here),
                _ => self.far_zones.get(&at).map(|z| (&z.name, &z.here))?,
            };
            here.get(id).map(|since| (&name[..], *since))
        })
    }

    /// `None`: not online; empty: in no zone.
    fn place(&self, id: &Id) -> Option<String> {
        if !self.games.contains_key(id) && !self.far.contains_key(id) {
            return None;
        }
        Some(self.zone_of(id).map_or(String::new(), |z| z.0.to_owned()))
    }

    /// What there is to send since last time.
    pub fn take(&mut self) -> Vec<(LineId, Down)> {
        std::mem::take(&mut self.out)
    }

    pub fn tick(&mut self, now: u64) {
        if now >= self.announced + AGAIN || now < self.announced {
            self.announce(now);
        }
        self.forget_far(now);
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
                let squad = match self.lines.get(&l) {
                    Some(Line::Game(g)) => g.squad.as_ref().is_some_and(|s| s.0 == c),
                    _ => false,
                };
                let d = if squad {
                    self.his_squad(l)
                } else {
                    self.his_channels(l)
                };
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
        let all = g.channels.iter();
        Down::Channels(all.map(|c| (*c, self.count(&far::place(c)))).collect())
    }

    /// How many are in a channel.
    fn count(&self, tag: &Tag) -> u16 {
        let all = self.channels.get(tag).into_iter().flatten();
        let who = all.filter_map(|l| match self.lines.get(l) {
            Some(Line::Game(g)) => Some(g.pilot),
            _ => None,
        });
        let mut who = who.collect::<HashSet<_>>();
        let away = self.far.iter();
        let there = away.filter(|f| f.1.values().any(|a| a.tags.contains(tag)));
        who.extend(there.map(|f| *f.0));
        who.len().min(9999) as u16
    }

    fn his_squad(&self, l: LineId) -> Down {
        Down::MySquad(match self.lines.get(&l) {
            Some(Line::Game(g)) => {
                (g.squad.as_ref()).map(|(c, name)| (name.clone(), self.count(c)))
            }
            _ => None,
        })
    }

    /// Whoever came into a squad, or left it, now hears its lines, or no
    /// longer. (Once in a while: squads change with the pilots' stories.)
    pub fn see_to_squads(&mut self, b: &Books) {
        let all: Vec<LineId> = self.games.values().flatten().copied().collect();
        for l in all {
            self.see_to_squad(l, b);
        }
    }

    fn see_to_squad(&mut self, l: LineId, b: &Books) {
        let Some(Line::Game(g)) = self.lines.get_mut(&l) else {
            return;
        };
        let s = b.people.squad_of(&g.pilot);
        let now = s.map(|s| (squad_tag(&s.id), b.people.squads.shown(s)));
        if g.squad == now {
            return;
        }
        let was = std::mem::replace(&mut g.squad, now.clone());
        if let Some((c, _)) = was {
            self.quit(l, c);
        }
        if let Some((c, _)) = now {
            self.channels.entry(c).or_default().insert(l);
            self.stirred.insert(c);
        }
        let d = self.his_squad(l);
        self.out.push((l, d));
        self.say_on(l);
    }

    fn quit(&mut self, l: LineId, c: Tag) {
        if let Some(all) = self.channels.get_mut(&c) {
            all.remove(&l);
            if all.is_empty() {
                self.channels.remove(&c);
            }
        }
        self.stirred.insert(c);
    }

    fn leave_channels(&mut self, l: LineId) {
        let Some(Line::Game(g)) = self.lines.get_mut(&l) else {
            return;
        };
        for c in std::mem::take(&mut g.channels) {
            self.quit(l, far::place(&c));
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
        if let Some(Line::Game(g)) = self.lines.get_mut(&l) {
            if let Some((c, _)) = g.squad.take() {
                self.quit(l, c);
            }
        }
        self.look_away(l);
        match self.lines.remove(&l) {
            Some(Line::Game(g)) => {
                let (pilot, device) = (g.pilot, g.device);
                self.to_far.push((None, Body::Off { pilot, device }));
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
                    self.to_far.push((
                        None,
                        Body::Zone {
                            print: z.print,
                            name: z.name,
                            all: true,
                            here: Vec::new(),
                            gone: Vec::new(),
                        },
                    ));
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
            (
                None,
                Up::Me {
                    key,
                    proof,
                    there,
                    been,
                },
            ) => {
                let not = "This computer isn't on that pilot's list.";
                let his = b.people.whose(&key.device).filter(|w| w.1);
                let id = his.ok_or(not)?.0;
                let mark = b.people.story(&id).ok_or(not)?.mark;
                if !proven_computer(&key.device, connection, &proof)
                    || !key.is_real(&mark, &id)
                    || there.device != key.device
                    || !there.is_real(&b.key, &id)
                {
                    return Err(not.into());
                }
                let (name, devices) = b.pilot(&id).ok_or(not)?;
                self.enter(l, id, name, &devices, (key, *there), been, b, now)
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
                if !b.people.released.is_empty() {
                    self.out
                        .push((l, Down::Released(b.people.released.clone())));
                }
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
        (key, there): (BoxKey, There),
        been: Vec<Fingerprint>,
        b: &Books,
        now: u64,
    ) -> Result<(), String> {
        let device = key.device;
        // (The same computer, back before its old line was given up.)
        let old = self
            .lines_of(&id)
            .into_iter()
            .find(|x| matches!(self.lines.get(x), Some(Line::Game(g)) if g.device == device && g.seat == b.seat));
        if let Some(old) = old {
            self.gone(old, now);
        }
        // (Not `person`: `boxes` is written to meanwhile.)
        self.person(&id)?;
        let p = self.people.get_mut(&id).ok_or(FIRST)?;
        let before = p.waiting.len();
        let known = b.people.boxes(&id).iter().find(|k| k.device == device);
        if known.is_some_and(|k| k.key != key.key) {
            // (Letters locked for the key before can't be opened any more.)
            p.waiting.retain(|w| w.device != device);
        }
        if known != Some(&key) {
            self.boxes.push((id, key));
        }
        p.waiting
            .retain(|w| devices.contains(&w.device) && now < w.time + KEPT);
        let mut news = before != p.waiting.len();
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
            Line::Game(Box::new(Game {
                pilot: id,
                name,
                device,
                seat: b.seat,
                there,
                at: None,
                channels: Vec::new(),
                squad: None,
                watching: Vec::new(),
            })),
        );
        self.games.entry(id).or_default().push(l);
        self.moved.insert(id);
        self.say_on(l);
        self.see_to_squad(l, b);
        Ok(())
    }

    fn zone_says(&mut self, l: LineId, up: Up, b: &Books, now: u64) -> Result<(), String> {
        let Some(Line::Zone(z)) = self.lines.get_mut(&l) else {
            return Err(FIRST.into());
        };
        match up {
            Up::People { all, here, gone } => {
                self.to_far.push((
                    None,
                    Body::Zone {
                        print: z.print,
                        name: z.name.clone(),
                        all,
                        here: here.iter().take(far::AT_ONCE).copied().collect(),
                        gone: gone.iter().take(far::AT_ONCE).copied().collect(),
                    },
                ));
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
                self.played.extend(whose.iter());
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
                self.say_on(l);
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
                let d = id.and_then(|id| self.pilot(&name, &id, b));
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
            Up::There(t) => {
                if t.device != device || !t.is_real(&b.key, &me) {
                    return Err(FIRST.into());
                }
                if let Some(Line::Game(g)) = self.lines.get_mut(&l) {
                    g.there = t;
                }
                self.say_on(l);
            }
            Up::Got { all, sig } => {
                self.got(me, device, &all)?;
                // (Some were another directory's to keep.)
                let to: HashSet<Id> = all.iter().filter_map(|i| self.lent.remove(i)).collect();
                for by in to {
                    let got = Body::Got {
                        pilot: me,
                        device,
                        all: all.clone(),
                        sig,
                    };
                    self.to_far.push((Some(by), got));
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
            Up::Read { with, until, sig } => {
                self.send_all(&me, Some(l), &Down::Read { with, until });
                let there = self.far.get(&me).into_iter().flatten();
                let there: HashSet<Id> = there.map(|f| f.1.by).collect();
                let read = |by| {
                    let b = Body::Read {
                        pilot: me,
                        device,
                        with,
                        until,
                        sig,
                    };
                    (Some(by), b)
                };
                self.to_far.extend(there.into_iter().map(read));
            }
            Up::Channels(all) => {
                if self.over(me, 2, 20, now) {
                    say(self, SLOWLY.into());
                    return Ok(());
                }
                self.leave_channels(l);
                let mut mine: Vec<Tag> = Vec::new();
                for c in all {
                    if !mine.contains(&c) {
                        let at = far::place(&c);
                        self.channels.entry(at).or_default().insert(l);
                        self.stirred.insert(at);
                        mine.push(c);
                    }
                }
                if let Some(Line::Game(g)) = self.lines.get_mut(&l) {
                    g.channels = mine;
                }
                let d = self.his_channels(l);
                self.out.push((l, d));
                self.say_on(l);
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
                    let tag = far::place(c);
                    let all = self.channels.get(&tag).into_iter().flatten();
                    let mut names: BTreeSet<String> = all
                        .filter_map(|l| match self.lines.get(l) {
                            Some(Line::Game(g)) => Some(g.name.clone()),
                            _ => None,
                        })
                        .collect();
                    let there = self.far.iter();
                    let there = there.filter(|f| f.1.values().any(|a| a.tags.contains(&tag)));
                    names.extend(there.filter_map(|f| b.people.shown(f.0)));
                    // (In one message: so many at most.)
                    out.push((*c, names.into_iter().take(500).collect()));
                }
                self.out.push((l, Down::Members(out)));
            }
            Up::Speak { channel, sealed } => {
                if self.over(me, 3, 15, now) {
                    say(self, SLOWLY.into());
                    return Ok(());
                }
                let here = self.channels.get(&far::place(&channel));
                let all = here.cloned().unwrap_or_default();
                if !all.contains(&l) {
                    return Ok(());
                }
                let d = Down::Heard {
                    channel,
                    from: name.to_owned(),
                    sealed: sealed.clone(),
                };
                let others = all.into_iter().filter(|x| *x != l);
                self.out.extend(others.map(|x| (x, d.clone())));
                let (tag, by) = (channel, me);
                self.to_far.push((None, Body::Speak { tag, by, sealed }));
            }
            // (Of any squad, as in the original: one may talk to it.)
            Up::Mates(asked) => {
                if self.over(me, 7, 15, now) {
                    say(self, SLOWLY.into());
                    return Ok(());
                }
                let (s, not) = match asked.trim() {
                    "" => (b.people.squad_of(&me), "You are not on a squad."),
                    n => (b.people.squads.named(n), "This squad does not exist."),
                };
                let d = match s {
                    Some(s) => {
                        let stamped = |id: &Id| Some((*id, self.stamp(id, b)?));
                        let on = |m: &&Id| self.games.contains_key(*m) || self.far.contains_key(*m);
                        let online = s.members.keys().filter(on).filter_map(stamped);
                        Down::Mates {
                            asked,
                            squad: s.id,
                            owners: s.owners.iter().filter_map(stamped).collect(),
                            online: online.take(MOST_MATES).collect(),
                        }
                    }
                    None => Down::NoSquad {
                        asked,
                        why: not.into(),
                    },
                };
                self.out.push((l, d));
            }
            Up::Stories(all) => {
                if all.len() > 2 * MOST_MATES || self.over(me, 8, 30, now) {
                    return Ok(());
                }
                for id in all {
                    if let Some(d) = self.pilot("", &id, b) {
                        self.out.push((l, d));
                    }
                }
            }
            Up::Squad { squad, sealed } => {
                if self.over(me, 3, 15, now) {
                    say(self, SLOWLY.into());
                    return Ok(());
                }
                self.tell_squad(&squad, Some(l), me, &sealed);
                let by = me;
                self.to_far.push((None, Body::Squad { squad, by, sealed }));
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

    fn pilot(&mut self, asked: &str, id: &Id, b: &Books) -> Option<Down> {
        let (_, devices) = b.pilot(id)?;
        let told = b.people.story(id)?.told().write(W(Vec::new())).0;
        let mut keys = b.people.boxes(id).to_vec();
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
        let (his_name, his_all) = b.pilot(&to).ok_or("There is no such pilot.")?;
        let (_, my_all) = b.pilot(&me).ok_or(FIRST)?;
        let has = |id: &Id, devices: &[Id]| -> Vec<Id> {
            let all = b.people.boxes(id).iter().map(|k| k.device);
            all.filter(|d| devices.contains(d)).collect()
        };
        if self.person(&me)?.arrived.contains(&id) {
            return Ok(Fate::Arrived);
        }
        let his = has(&to, &his_all);
        if his.is_empty() {
            return Ok(Fate::Later(format!(
                "{} hasn't been online with a version that has chats. It waits here until he was.",
                his_name
            )));
        }
        let own = has(&me, &my_all);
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
            self.lend(c.pilot, c.device, id, &c.sealed);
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
        let mut best: Option<(usize, String, Id)> = None;
        for id in self.games.keys().chain(self.far.keys()) {
            let Some(name) = b.people.shown(id) else {
                continue;
            };
            let n = name.to_ascii_lowercase();
            let Some(at) = n.find(&low) else { continue };
            // (Of two alike the first by name, so that it is always the same.)
            let score = if n == low { 0 } else { at + 1 };
            if best.as_ref().is_none_or(|b| (score, &name) < (b.0, &b.1)) {
                best = Some((score, name, *id));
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
        let known = known.and_then(|id| Some((id, b.pilot(&id)?.0)));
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
        let known = id.and_then(|id| Some((id, b.pilot(&id)?.0)));
        let Some((id, name)) = known else {
            return Ok(vec![format!("There is no pilot called {who}.")]);
        };
        let session = self.zone_of(&id).map(|z| (z.1, now));
        let there = b.people.played(&id).iter().map(|p| p.first);
        let first = there.chain(b.since(&id)).min().unwrap_or(0);
        let total = match self.person(&id) {
            Ok(k) => {
                // (Nobody plays more than all day, whatever a directory says.)
                let own = b.people.played(&id).iter().find(|p| p.by == b.key);
                let ours = k.total(session).max(own.map_or(0, |p| p.seconds));
                let there = b.people.played(&id).iter().filter(|p| p.by != b.key);
                let all = there.fold(ours, |a, p| a.saturating_add(p.seconds));
                all.min(now.saturating_sub(first)).max(ours)
            }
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

/// Other directories.
impl Board {
    /// These letters are on this computer of his: whoever wrote them hears
    /// of it.
    fn got(&mut self, me: Id, device: Id, all: &[LetterId]) -> Result<(), String> {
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
            // (Lost in a crash: the writer's game asks and sends it again,
            // and the reader's knows it.)
            w.changed = true;
            let fate = Fate::Arrived;
            self.send_all(&writer, None, &Down::Fate { id, fate });
        }
        Ok(())
    }

    fn on(&self, l: LineId) -> Option<Body> {
        let Some(Line::Game(g)) = self.lines.get(&l) else {
            return None;
        };
        Some(Body::On {
            pilot: g.pilot,
            there: g.there.clone(),
            at: g.at,
            tags: (g.channels.iter().map(far::place))
                .chain(g.squad.iter().map(|s| s.0))
                .collect(),
        })
    }

    fn say_on(&mut self, l: LineId) {
        let on = self.on(l);
        self.to_far.extend(on.map(|b| (None, b)));
    }

    /// Everybody here, for a directory that is new, and for all once in a
    /// while.
    pub fn announce(&mut self, now: u64) {
        self.announced = now;
        let all = self.lines.keys().filter_map(|l| self.on(*l));
        let mut out: Vec<Body> = all.collect();
        for l in self.lines.values() {
            let Line::Zone(z) = l else { continue };
            let here: Vec<Id> = z.here.keys().copied().collect();
            let parts = here.chunks(far::AT_ONCE).count().max(1);
            for i in 0..parts {
                out.push(Body::Zone {
                    print: z.print,
                    name: z.name.clone(),
                    all: i == 0,
                    here: here
                        .chunks(far::AT_ONCE)
                        .nth(i)
                        .unwrap_or_default()
                        .to_vec(),
                    gone: Vec::new(),
                });
            }
        }
        self.to_far.extend(out.into_iter().map(|b| (None, b)));
    }

    /// His computer is at another directory: it gets the letter there.
    fn lend(&mut self, pilot: Id, device: Id, id: LetterId, sealed: &[u8]) {
        let there = self.far.get(&pilot).and_then(|f| f.get(&device));
        if let Some(a) = there {
            let letter = Body::Letter {
                pilot,
                device,
                id,
                sealed: sealed.to_vec(),
            };
            self.to_far.push((Some(a.by), letter));
        }
    }

    fn forget_far(&mut self, now: u64) {
        let mut gone = Vec::new();
        self.far.retain(|id, all| {
            let n = all.len();
            all.retain(|_, a| now < a.until);
            if all.len() < n {
                gone.push(*id);
            }
            !all.is_empty()
        });
        self.far_zones.retain(|_, z| {
            let stays = now < z.until;
            if !stays {
                gone.extend(z.here.keys());
            }
            stays
        });
        self.moved.extend(gone);
    }

    /// This directory can't be reached any more.
    pub fn lost_far(&mut self, by: &Id) {
        for a in self.far.values_mut().flat_map(HashMap::values_mut) {
            if a.by == *by {
                a.until = 0;
            }
        }
        for z in self.far_zones.values_mut().filter(|z| z.by == *by) {
            z.until = 0;
        }
    }

    /// What the directory `by` says.
    pub fn hear_far(&mut self, by: Id, body: Body, b: &Books, now: u64) {
        match body {
            // (Of the network: [`crate::desk`].)
            Body::Sum(_) | Body::Proof(..) => {}
            Body::Heard(_) | Body::Order(_) => {}
            Body::Pulse { .. } | Body::MayName { .. } | Body::Named { .. } | Body::First { .. } => {
            }
            Body::On {
                pilot,
                there,
                at,
                tags,
            } => {
                let (device, time) = (there.device, there.time);
                let his = b.pilot(&pilot).is_some_and(|p| p.1.contains(&device));
                // (He went on since, and a directory says he is still there?)
                let newer = |a: &Away| a.by != by && now < a.until && a.time > time;
                let gone = (self.far.get(&pilot).and_then(|f| f.get(&device))).is_some_and(newer)
                    || (self.games.get(&pilot).into_iter().flatten()).any(|l| {
                        let g = self.lines.get(l);
                        matches!(g, Some(Line::Game(g)) if g.device == device && g.there.time > time)
                    });
                let old = time.saturating_add(OLD) < now || time > now.saturating_add(OLD);
                if !his || gone || old || !there.is_real(&by, &pilot) {
                    return;
                }
                if self.far.len() >= MOST_FAR && !self.far.contains_key(&pilot) {
                    return;
                }
                let all = self.far.entry(pilot).or_default();
                let new = Away {
                    by,
                    time,
                    at,
                    tags,
                    until: now + LASTS,
                };
                let tags = new.tags.clone();
                let was = all.insert(device, new);
                let changed: Vec<Tag> = match &was {
                    Some(w) => {
                        let one = |a: &[Tag], b: &[Tag]| -> Vec<Tag> {
                            a.iter().filter(|t| !b.contains(t)).copied().collect()
                        };
                        [one(&tags, &w.tags), one(&w.tags, &tags)].concat()
                    }
                    None => tags,
                };
                self.stir(&changed);
                if was.as_ref().is_none_or(|w| w.at != at) {
                    self.moved.insert(pilot);
                }
                // He was there, he says himself.
                if let (Some(z), Ok(p)) = (at, self.person(&pilot)) {
                    if p.knows(z) {
                        self.played.push(pilot);
                        self.save_or_say(&pilot);
                    }
                }
                // What waits here for that computer.
                if was.is_none_or(|w| w.by != by) {
                    let Ok(p) = self.person(&pilot) else { return };
                    let mail = p.waiting.iter().filter(|w| w.device == device);
                    let mail: Vec<_> = mail.map(|w| (w.id, w.sealed.clone())).collect();
                    for (id, sealed) in mail {
                        self.lend(pilot, device, id, &sealed);
                    }
                }
            }
            Body::Off { pilot, device } => {
                let Some(all) = self.far.get_mut(&pilot) else {
                    return;
                };
                if all.get(&device).is_none_or(|a| a.by != by) {
                    return;
                }
                let was = all.remove(&device);
                if all.is_empty() {
                    self.far.remove(&pilot);
                }
                self.stir(&was.map(|w| w.tags).unwrap_or_default());
                if let Ok(p) = self.person(&pilot) {
                    (p.seen, p.changed) = (now, true);
                }
                self.moved.insert(pilot);
            }
            Body::Zone {
                print,
                name,
                all,
                here,
                gone,
            } => {
                // (One that reports to us we know better.)
                if self.zones.contains_key(&print)
                    || self.far_zones.len() >= 5000 && !self.far_zones.contains_key(&print)
                {
                    return;
                }
                let z = self.far_zones.entry(print).or_insert(FarZone {
                    by,
                    name: String::new(),
                    here: HashMap::new(),
                    until: 0,
                });
                (z.by, z.name, z.until) = (by, name, now + LASTS);
                if all {
                    let moved = &mut self.moved;
                    z.here.retain(|i, _| {
                        here.contains(i) || {
                            moved.insert(*i);
                            false
                        }
                    });
                }
                for i in gone {
                    z.here.remove(&i);
                    self.moved.insert(i);
                }
                for i in here {
                    if z.here.len() < IN_ZONE && !z.here.contains_key(&i) {
                        z.here.insert(i, now);
                        self.moved.insert(i);
                    }
                }
            }
            Body::Speak { tag, by, sealed } => {
                let from = b.people.shown(&by).unwrap_or_default();
                let all = self.channels.get(&far::place(&tag));
                for l in all.into_iter().flatten() {
                    let d = Down::Heard {
                        channel: tag,
                        from: from.clone(),
                        sealed: sealed.clone(),
                    };
                    self.out.push((*l, d));
                }
            }
            Body::Squad { squad, by, sealed } => self.tell_squad(&squad, None, by, &sealed),
            Body::Letter {
                pilot,
                device,
                id,
                sealed,
            } => {
                for l in self.lines_of(&pilot) {
                    let is = |g: &Line| matches!(g, Line::Game(g) if g.device == device);
                    if self.lines.get(&l).is_some_and(is) {
                        if self.lent.len() > MOST_FAR {
                            self.lent.clear();
                        }
                        self.lent.insert(id, by);
                        let sealed = sealed.clone();
                        self.out.push((l, Down::Letter { id, sealed }));
                    }
                }
            }
            Body::Got {
                pilot,
                device,
                all,
                sig,
            } => {
                if self.says(b, (&pilot, &device), &got_words(&pilot, &all), &sig) {
                    if let Err(e) = self.got(pilot, device, &all) {
                        self.log.push(format!("ERROR {e}"));
                    }
                }
            }
            Body::Read {
                pilot,
                device,
                with,
                until,
                sig,
            } => {
                let w = read_words(&pilot, &with, until);
                if self.says(b, (&pilot, &device), &w, &sig) {
                    self.send_all(&pilot, None, &Down::Read { with, until });
                }
            }
        }
    }

    /// Whether a computer of this pilot said that itself.
    fn says(&self, b: &Books, (pilot, device): (&Id, &Id), words: &[u8], sig: &Proof) -> bool {
        let his = b.pilot(pilot).is_some_and(|p| p.1.contains(device));
        his && signed_words(device, words, sig)
    }

    fn tell_squad(&mut self, squad: &crate::book::Hash, but: Option<LineId>, by: Id, b: &[u8]) {
        let all = self.channels.get(&squad_tag(squad));
        for l in all.into_iter().flatten().filter(|l| Some(**l) != but) {
            let Some(Line::Game(g)) = self.lines.get(l) else {
                continue;
            };
            let Some((_, name)) = &g.squad else { continue };
            let d = Down::Squad {
                squad: *squad,
                name: name.clone(),
                by,
                sealed: b.to_vec(),
            };
            self.out.push((*l, d));
        }
    }

    /// So a game knows whether it has the newest of him.
    fn stamp(&self, id: &Id, b: &Books) -> Option<[u8; 8]> {
        let (_, devices) = b.pilot(id)?;
        let last = b.people.story(id)?.face().last;
        let mut keys = b.people.boxes(id).to_vec();
        keys.retain(|k| devices.contains(&k.device));
        Some(crate::talk::stamp(&last, &keys))
    }

    /// Channels with other people in them than before.
    fn stir(&mut self, tags: &[Tag]) {
        let all = tags.iter().filter(|c| self.channels.contains_key(*c));
        self.stirred.extend(all.copied().collect::<Vec<_>>());
    }

    /// Seconds he played in zones that report here.
    pub fn total(&mut self, id: &Id) -> Option<u64> {
        self.person(id).ok().map(|p| p.total(None))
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
