//! Which pilots the door opens for: those with a ticket of the zone's pilot
//! database ([`accounts::ticket`]), and while that one is away those who were
//! here lately (owner, 2026-12-31).
//!
//! The database the zone met first is remembered. Another one isn't taken
//! unless the zone's owner says so, nor one that wants no tickets.

use accounts::book::Hash;
use accounts::ticket::{Bad, Ticket};
use net::cert::Fingerprint;
use net::msg::{R, W};
use net::player::Id;
use net::veil::{self, Lock};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, Weak};
use std::time::Instant;

const FILE: &str = "gate.bin";
/// Who came in with a ticket may come in without one for so long, while the
/// database is away.
pub const REMEMBERS: u64 = 30 * 24 * 3600;
/// Pilots at their computers kept at most: the newest.
const KNOWN: usize = 20_000;

/// What a pilot without a good ticket reads.
const STALE: &str = "Your ticket for this zone is no longer good. Join again.";
const OTHER: &str = "Your game's ticket isn't for this zone. Join again.";
const NONE: &str = "Your game got no ticket from the pilot database. Try again in a moment.";
const AWAY: &str = "The pilot database can't be reached, and you haven't been in this zone on \
                    this computer in the last 30 days. Try again later.";
/// And what the zone's owner reads.
pub const ANOTHER: &str = "This is another pilot database than before. If you don't know why, ask \
                           its owner.";

/// Now: by this computer's clock, which somebody may set, and by seconds since
/// the program began, which nobody can.
#[derive(Clone, Copy)]
pub struct Time {
    pub clock: u64,
    pub up: u64,
}

impl Time {
    pub fn now() -> Time {
        static BEGAN: OnceLock<Instant> = OnceLock::new();
        Time {
            clock: accounts::pilot::unix(),
            up: BEGAN.get_or_init(Instant::now).elapsed().as_secs(),
        }
    }
}

pub const NO_TICKETS: &str =
    "This directory has pilots of its own and gives no tickets. The zone stays \
                              with its pilot database.";

/// A pilot at the door, who proved that he sits at `device`.
pub struct Knock<'a> {
    pub pilot: Id,
    pub device: Id,
    /// The last step of his story, as the zone knows it.
    pub last: Hash,
    pub ticket: Option<&'a [u8]>,
    /// Zeros: it has no number.
    pub connection: [u8; 32],
    /// Gone when the connection is.
    pub life: Weak<()>,
    /// The zone's line to the database stands.
    pub there: bool,
}

/// The database we met.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Met {
    key: Id,
    tickets: Id,
    /// Its clock less ours, in seconds.
    ahead: i64,
}

pub struct Gate {
    dir: PathBuf,
    /// Who we are ([`crate::pilots::Clerk::new`] says it).
    pub zone: Fingerprint,
    asks: bool,
    met: Option<Met>,
    /// The database's time when it told us last, and ours then (`Time::up`).
    told: Option<(u64, u64)>,
    /// (pilot, device): when he came in with a ticket last, by the
    /// database's clock.
    entered: HashMap<(Id, Id), u64>,
    /// Tickets that were used, until they are over.
    used: HashMap<[u8; 16], u64>,
    /// Who came in on which connection, while it lasts.
    inside: HashMap<[u8; 32], (Id, Id, Weak<()>)>,
    changed: bool,
    /// The file couldn't be read.
    pub wrong: Option<String>,
}

/// The newest half stays, if there are too many.
fn thin<K: Copy + Eq + std::hash::Hash, V>(
    all: &mut HashMap<K, V>,
    most: usize,
    age: fn(&V) -> u64,
) {
    if all.len() <= most {
        return;
    }
    let mut ages: Vec<u64> = all.values().map(age).collect();
    let n = ages.len() - most / 2;
    let (_, edge, _) = ages.select_nth_unstable(n);
    let edge = *edge;
    all.retain(|_, v| age(v) >= edge);
}

impl Gate {
    pub fn open(dir: &Path) -> Gate {
        let mut g = Gate {
            dir: dir.to_owned(),
            zone: [0; 32],
            asks: false,
            met: None,
            told: None,
            entered: HashMap::new(),
            used: HashMap::new(),
            inside: HashMap::new(),
            changed: false,
            wrong: None,
        };
        let wrong = match veil::read(&dir.join(FILE), Lock::default()) {
            Ok(b) if g.read(&b).is_some() => return g,
            Ok(_) => "it is damaged".to_owned(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return g,
            Err(e) => e.to_string(),
        };
        // (Rather nobody than everybody, until we meet the database.)
        (g.asks, g.met) = (true, None);
        g.entered.clear();
        g.used.clear();
        g.wrong = Some(format!("{FILE} can't be read: {wrong}"));
        g
    }

    fn read(&mut self, b: &[u8]) -> Option<()> {
        let mut r = R(b);
        if r.u8()? != 1 {
            return None;
        }
        self.asks = r.flag()?;
        let met = r.flag()?;
        let m = Met {
            key: r.take()?,
            tickets: r.take()?,
            ahead: r.u64()? as i64,
        };
        self.met = met.then_some(m);
        // (More than a message's list may hold.)
        for _ in 0..r.u32()? {
            self.entered.insert((r.take()?, r.take()?), r.u64()?);
        }
        for _ in 0..r.u32()? {
            self.used.insert(r.take()?, r.u64()?);
        }
        r.0.is_empty().then_some(())
    }

    /// Where, and what, if something is new.
    pub fn to_save(&mut self) -> Option<(PathBuf, Vec<u8>)> {
        if !self.changed {
            return None;
        }
        let none = Met {
            key: [0; 32],
            tickets: [0; 32],
            ahead: 0,
        };
        let m = self.met.unwrap_or(none);
        let mut w = W::new(1)
            .u8(u8::from(self.asks))
            .u8(u8::from(self.met.is_some()))
            .raw(&m.key)
            .raw(&m.tickets)
            .u64(m.ahead as u64);
        w = w.u32(self.entered.len() as u32);
        for ((p, d), t) in &self.entered {
            w = w.raw(p).raw(d).u64(*t);
        }
        w = w.u32(self.used.len() as u32);
        for (n, t) in &self.used {
            w = w.raw(n).u64(*t);
        }
        self.changed = false;
        Some((self.dir.join(FILE), w.0))
    }

    /// The next time, then.
    pub fn not_saved(&mut self) {
        self.changed = true;
    }

    #[cfg(test)]
    fn save(&mut self) -> Result<(), String> {
        let Some((at, b)) = self.to_save() else {
            return Ok(());
        };
        veil::write(&at, Lock::default(), &b)
    }

    /// Pilots need a ticket here.
    pub fn asks(&self) -> bool {
        self.asks
    }

    /// Whose tickets are good here, if pilots need one. (Zeros: of one we have
    /// yet to meet.)
    pub fn database(&self) -> Option<Id> {
        self.asks.then(|| self.met.map_or([0; 32], |m| m.key))
    }

    /// It knows which database is the zone's.
    pub fn has_met(&self) -> bool {
        self.met.is_some()
    }

    /// The database's time.
    pub(crate) fn its_time(&self, now: Time) -> u64 {
        match self.told {
            Some((its, up)) => its.saturating_add(now.up.saturating_sub(up)),
            // (Not since this start: by the clock, then.)
            None => now
                .clock
                .saturating_add_signed(self.met.map_or(0, |m| m.ahead)),
        }
    }

    /// A database says who it is (and proved it), and which key checks its
    /// tickets, if it gives any. `Err`: it isn't the one we know.
    pub fn met(
        &mut self,
        key: &Id,
        tickets: Option<&Id>,
        its_now: u64,
        now: impl Into<Time>,
    ) -> Result<(), String> {
        let now = now.into();
        if let Some(m) = &self.met {
            if m.key != *key && tickets.is_some() {
                return Err(ANOTHER.into());
            }
        }
        // (Once it asks for tickets nothing makes it stop, nor the owner's word
        // for another database.)
        if self.asks && tickets.is_none() {
            return Err(NO_TICKETS.into());
        }
        let asks = tickets.is_some();
        let met = tickets.map(|t| Met {
            key: *key,
            tickets: *t,
            ahead: its_now.wrapping_sub(now.clock) as i64,
        });
        // (A second more or less is nothing to write down.)
        let same = |a: &Met, b: &Met| {
            (a.key, a.tickets) == (b.key, b.tickets) && a.ahead.abs_diff(b.ahead) <= 2
        };
        let old = self.met.as_ref().zip(met.as_ref());
        if self.asks != asks || !old.is_some_and(|(a, b)| same(a, b)) && asks {
            self.changed = true;
        }
        (self.asks, self.met) = (asks, met);
        self.told = Some((its_now, now.up));
        Ok(())
    }

    /// The owner's word: whichever we meet next, if it gives tickets, is the zone's database.
    pub fn take_new_one(&mut self) {
        (self.met, self.told) = (None, None);
        self.entered.clear();
        self.used.clear();
        self.changed = true;
    }

    /// `Err`: what he reads.
    pub fn lets_in(&mut self, k: &Knock, now: impl Into<Time>) -> Result<(), &'static str> {
        if !self.asks {
            return Ok(());
        }
        // (From one arena to another, perhaps hours later.)
        let in_already = self.inside.get(&k.connection);
        if in_already.is_some_and(|(p, d, _)| (*p, *d) == (k.pilot, k.device)) {
            return Ok(());
        }
        let now = self.its_time(now.into());
        let why = match k.ticket.map(|t| self.look_at(k, t, now)) {
            Some(Ok(t)) => {
                let line = (&k.connection, &k.life);
                self.remember(&k.pilot, &k.device, now, line, t.number, t.until);
                return Ok(());
            }
            Some(Err(why)) => why,
            None if k.there => NONE,
            None => AWAY,
        };
        let was = self.entered.get(&(k.pilot, k.device));
        let lately = was.is_some_and(|t| now < t.saturating_add(REMEMBERS));
        if k.there || !lately {
            return Err(why);
        }
        self.comes_in(k.pilot, k.device, (&k.connection, &k.life));
        Ok(())
    }

    /// The ticket, if it is good for this pilot at this computer: whether it was used,
    /// and how far his story goes, isn't looked at.
    pub fn reads(
        &self,
        t: Option<&[u8]>,
        (pilot, device): (&Id, &Id),
        there: bool,
        now: impl Into<Time>,
    ) -> Result<Ticket, &'static str> {
        let t = t.ok_or(if there { NONE } else { AWAY })?;
        self.good(t, (pilot, device), self.its_time(now.into()))
    }

    fn good(
        &self,
        t: &[u8],
        (pilot, device): (&Id, &Id),
        now: u64,
    ) -> Result<Ticket, &'static str> {
        let m = self.met.as_ref().ok_or(OTHER)?;
        let t = Ticket::check(t, &m.tickets, &self.zone, device, now);
        let t = t.map_err(|e| if e == Bad::Over { STALE } else { OTHER })?;
        if t.pilot != *pilot || t.database != m.key {
            return Err(OTHER);
        }
        Ok(t)
    }

    fn look_at(&self, k: &Knock, t: &[u8], now: u64) -> Result<Ticket, &'static str> {
        let t = self.good(t, (&k.pilot, &k.device), now)?;
        if t.last != k.last || self.used.contains_key(&t.number) {
            return Err(STALE);
        }
        Ok(t)
    }

    /// He came in with this ticket.
    fn remember(
        &mut self,
        pilot: &Id,
        device: &Id,
        now: u64,
        line: (&[u8; 32], &Weak<()>),
        number: [u8; 16],
        until: u64,
    ) {
        self.used.retain(|_, t| now < *t);
        self.used.insert(number, until);
        self.entered.insert((*pilot, *device), now);
        thin(&mut self.entered, KNOWN, |t| *t);
        self.comes_in(*pilot, *device, line);
        self.changed = true;
    }

    fn comes_in(&mut self, pilot: Id, device: Id, (connection, life): (&[u8; 32], &Weak<()>)) {
        if *connection == [0; 32] {
            return;
        }
        // (Whose connection is gone needs nothing any more.)
        self.inside.retain(|_, v| v.2.strong_count() > 0);
        let him = (pilot, device, life.clone());
        self.inside.insert(*connection, him);
    }
}

/// A clock nobody sets.
#[cfg(test)]
impl From<u64> for Time {
    fn from(t: u64) -> Time {
        Time { clock: t, up: t }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounts::ticket::{public_of, LASTS};

    const SEED: [u8; 32] = [7; 32];
    const DB: Id = [1; 32];
    const ZONE: Fingerprint = [3; 32];
    const DAVE: Id = [2; 32];
    const PC: Id = [4; 32];
    const LAST: Hash = [6; 32];
    const DAY: u64 = 24 * 3600;
    const NOW: u64 = 1_800_000_000;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sse-gate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn gate(name: &str) -> Gate {
        let mut g = Gate::open(&dir(name));
        g.zone = ZONE;
        g.met(&DB, Some(&public_of(&SEED)), NOW, NOW).unwrap();
        g
    }

    fn ticket(n: u8, from: u64) -> Ticket {
        Ticket {
            database: DB,
            pilot: DAVE,
            zone: ZONE,
            device: PC,
            from,
            until: from + LASTS,
            number: [n; 16],
            name: "Dave".into(),
            squad: String::new(),
            last: LAST,
        }
    }

    fn signed(t: &Ticket) -> Vec<u8> {
        t.sign(&SEED).unwrap()
    }

    /// A connection that stands until the tests are over.
    fn stands() -> Weak<()> {
        static LIFE: OnceLock<std::sync::Arc<()>> = OnceLock::new();
        std::sync::Arc::downgrade(LIFE.get_or_init(Default::default))
    }

    /// Dave at his PC.
    fn dave<'a>(ticket: Option<&'a [u8]>, connection: u8, there: bool) -> Knock<'a> {
        Knock {
            pilot: DAVE,
            device: PC,
            last: LAST,
            ticket,
            connection: [connection; 32],
            life: stands(),
            there,
        }
    }

    #[test]
    fn without_a_database_with_tickets_nobody_needs_one() {
        let mut g = Gate::open(&dir("none"));
        assert!(!g.asks());
        assert_eq!(g.lets_in(&dave(None, 1, true), NOW), Ok(()));
        g.met(&DB, None, NOW, NOW).unwrap();
        assert!(!g.asks());
        assert_eq!(g.lets_in(&dave(None, 1, true), NOW), Ok(()));
    }

    #[test]
    fn a_ticket_opens_once() {
        let mut g = gate("once");
        let t = signed(&ticket(1, NOW));
        assert_eq!(g.lets_in(&dave(Some(&t), 1, true), NOW + 5), Ok(()));
        assert_eq!(g.lets_in(&dave(Some(&t), 2, true), NOW + 6), Err(STALE));
        let t = signed(&ticket(2, NOW));
        assert_eq!(g.lets_in(&dave(Some(&t), 2, true), NOW + 6), Ok(()));
    }

    #[test]
    fn a_used_one_is_known_until_it_is_over_also_after_a_restart() {
        let d = dir("used");
        let mut g = Gate::open(&d);
        g.zone = ZONE;
        g.met(&DB, Some(&public_of(&SEED)), NOW, NOW).unwrap();
        let t = signed(&ticket(1, NOW));
        assert_eq!(g.lets_in(&dave(Some(&t), 1, true), NOW), Ok(()));
        g.save().unwrap();
        let mut g = Gate::open(&d);
        g.zone = ZONE;
        assert_eq!(g.lets_in(&dave(Some(&t), 2, true), NOW + 9), Err(STALE));
    }

    #[test]
    fn a_bad_ticket_opens_nothing() {
        let mut g = gate("bad");
        let old = signed(&ticket(1, NOW - LASTS));
        assert_eq!(g.lets_in(&dave(Some(&old), 1, true), NOW), Err(STALE));
        let behind = signed(&Ticket {
            last: [9; 32],
            ..ticket(2, NOW)
        });
        assert_eq!(g.lets_in(&dave(Some(&behind), 1, true), NOW), Err(STALE));
        let elsewhere = signed(&Ticket {
            zone: [8; 32],
            ..ticket(3, NOW)
        });
        assert_eq!(g.lets_in(&dave(Some(&elsewhere), 1, true), NOW), Err(OTHER));
        let another = signed(&Ticket {
            pilot: [8; 32],
            ..ticket(4, NOW)
        });
        assert_eq!(g.lets_in(&dave(Some(&another), 1, true), NOW), Err(OTHER));
        let forged = ticket(5, NOW).sign(&[8; 32]).unwrap();
        assert_eq!(g.lets_in(&dave(Some(&forged), 1, true), NOW), Err(OTHER));
        assert_eq!(g.lets_in(&dave(None, 1, true), NOW), Err(NONE));
    }

    /// Somebody who was here has a bad ticket: not worse than none.
    #[test]
    fn a_bad_ticket_counts_as_none_while_the_database_is_away() {
        let mut g = gate("bad-away");
        let t = signed(&ticket(1, NOW));
        g.lets_in(&dave(Some(&t), 1, true), NOW).unwrap();
        let later = NOW + 3600;
        assert_eq!(g.lets_in(&dave(Some(&t), 2, false), later), Ok(()));
        assert_eq!(g.lets_in(&dave(Some(&t), 3, true), later), Err(STALE));
    }

    #[test]
    fn to_another_arena_hours_later() {
        let mut g = gate("arena");
        let t = signed(&ticket(1, NOW));
        g.lets_in(&dave(Some(&t), 1, true), NOW).unwrap();
        let later = NOW + 5 * 3600;
        assert_eq!(g.lets_in(&dave(Some(&t), 1, true), later), Ok(()));
        assert_eq!(g.lets_in(&dave(None, 1, false), later), Ok(()));
        // Only he, and only at that computer.
        let mut other = dave(None, 1, true);
        other.pilot = [8; 32];
        assert_eq!(g.lets_in(&other, later), Err(NONE));
        let mut other = dave(None, 1, true);
        other.device = [8; 32];
        assert_eq!(g.lets_in(&other, later), Err(NONE));
        // A connection without a number is nobody's.
        let mut nowhere = dave(Some(&t), 0, true);
        nowhere.connection = [0; 32];
        assert_eq!(g.lets_in(&nowhere, NOW), Err(STALE));
    }

    #[test]
    fn a_wrong_clock_does_no_harm() {
        let d = dir("clock");
        let mut g = Gate::open(&d);
        g.zone = ZONE;
        let (ours, theirs) = (NOW, NOW + 31 * DAY);
        g.met(&DB, Some(&public_of(&SEED)), theirs, ours).unwrap();
        let t = signed(&ticket(1, theirs + 10));
        assert_eq!(g.lets_in(&dave(Some(&t), 1, true), ours + 11), Ok(()));
        g.save().unwrap();
        let mut g = Gate::open(&d);
        g.zone = ZONE;
        let t = signed(&ticket(2, theirs + 100));
        assert_eq!(g.lets_in(&dave(Some(&t), 2, true), ours + 101), Ok(()));
        // And ours ahead of it.
        let mut g = Gate::open(&dir("clock-2"));
        g.zone = ZONE;
        g.met(&DB, Some(&public_of(&SEED)), NOW, NOW + DAY).unwrap();
        let t = signed(&ticket(1, NOW));
        assert_eq!(g.lets_in(&dave(Some(&t), 1, true), NOW + DAY), Ok(()));
    }

    /// Somebody sets this computer's clock while the line stands.
    #[test]
    fn our_clock_is_set() {
        for step in [-(DAY as i64), -3600, -120, 120, 3600, DAY as i64] {
            let mut g = gate("set");
            let t = signed(&ticket(1, NOW + 100));
            let now = Time {
                clock: (NOW + 101).saturating_add_signed(step),
                up: NOW + 101,
            };
            let k = dave(Some(&t), 1, true);
            assert_eq!(g.lets_in(&k, now), Ok(()), "{step}");
        }
    }

    /// Who stays is known however many come and go.
    #[test]
    fn who_stays_goes_to_another_arena() {
        let mut g = gate("stays");
        let t = signed(&ticket(1, NOW));
        g.lets_in(&dave(Some(&t), 1, true), NOW).unwrap();
        for i in 0..3000u32 {
            let (mut id, mut number) = ([9; 32], [9; 16]);
            id[..4].copy_from_slice(&i.to_be_bytes());
            number[..4].copy_from_slice(&i.to_be_bytes());
            let life = std::sync::Arc::new(());
            let line = (&id, &std::sync::Arc::downgrade(&life));
            g.remember(&id, &PC, NOW, line, number, NOW + 9);
        }
        assert_eq!(g.lets_in(&dave(None, 1, true), NOW + 9999), Ok(()));
        assert!(g.inside.len() < 10, "{}", g.inside.len());
    }

    #[test]
    fn the_owners_word_never_turns_tickets_off() {
        let mut g = gate("never-off");
        let old = [9; 32];
        // (That isn't "another database": nothing to take.)
        assert_eq!(g.met(&old, None, NOW, NOW), Err(NO_TICKETS.to_owned()));
        g.take_new_one();
        assert_eq!(g.met(&old, None, NOW, NOW), Err(NO_TICKETS.to_owned()));
        assert!(g.asks());
        g.met(&old, Some(&public_of(&SEED)), NOW, NOW).unwrap();
        assert_eq!(g.database(), Some(old));
    }

    #[test]
    fn thirty_days() {
        let mut g = gate("days");
        let t = signed(&ticket(1, NOW));
        g.lets_in(&dave(Some(&t), 1, true), NOW).unwrap();
        let away = |c| dave(None, c, false);
        assert_eq!(g.lets_in(&away(2), NOW + 31 * DAY), Err(AWAY));
        assert_eq!(g.lets_in(&away(2), NOW + 29 * DAY), Ok(()));
        // (Coming in without a ticket makes it no longer.)
        assert_eq!(g.lets_in(&away(3), NOW + 31 * DAY), Err(AWAY));
        let mut lap = away(4);
        lap.device = [8; 32];
        assert_eq!(g.lets_in(&lap, NOW + DAY), Err(AWAY));
        // The database is there: he needs one.
        assert_eq!(g.lets_in(&dave(None, 5, true), NOW + DAY), Err(NONE));
    }

    #[test]
    fn another_database_is_not_taken_by_itself() {
        let d = dir("other");
        let mut g = Gate::open(&d);
        g.zone = ZONE;
        g.met(&DB, Some(&public_of(&SEED)), NOW, NOW).unwrap();
        let t = signed(&ticket(1, NOW));
        g.lets_in(&dave(Some(&t), 1, true), NOW).unwrap();
        g.save().unwrap();
        let mut g = Gate::open(&d);
        g.zone = ZONE;
        let (key, seed) = ([9; 32], [8; 32]);
        let no = g.met(&key, Some(&public_of(&seed)), NOW, NOW);
        assert_eq!(no, Err(ANOTHER.to_owned()));
        let theirs = Ticket {
            database: key,
            ..ticket(2, NOW)
        };
        let theirs = theirs.sign(&seed).unwrap();
        assert_eq!(g.lets_in(&dave(Some(&theirs), 2, true), NOW), Err(OTHER));
        let ours = signed(&ticket(3, NOW));
        assert_eq!(g.lets_in(&dave(Some(&ours), 2, true), NOW), Ok(()));
        // The owner's word. Until it was met nobody gets in, nor by having
        // been here.
        g.take_new_one();
        assert!(g.asks());
        assert_eq!(g.lets_in(&dave(Some(&ours), 3, true), NOW), Err(OTHER));
        assert_eq!(g.lets_in(&dave(None, 3, false), NOW), Err(AWAY));
        g.met(&key, Some(&public_of(&seed)), NOW, NOW).unwrap();
        assert_eq!(g.lets_in(&dave(Some(&theirs), 3, true), NOW), Ok(()));
    }

    #[test]
    fn it_can_not_be_talked_out_of_tickets() {
        let mut g = gate("talked");
        assert!(g.met(&DB, None, NOW, NOW).is_err());
        assert!(g.met(&[9; 32], None, NOW, NOW).is_err());
        assert!(g.asks());
        assert_eq!(g.lets_in(&dave(None, 1, true), NOW), Err(NONE));
    }

    #[test]
    fn the_same_database_may_have_a_new_key_for_tickets() {
        let mut g = gate("new-key");
        let seed = [8; 32];
        g.met(&DB, Some(&public_of(&seed)), NOW, NOW).unwrap();
        let t = ticket(1, NOW).sign(&seed).unwrap();
        assert_eq!(g.lets_in(&dave(Some(&t), 1, true), NOW), Ok(()));
    }

    #[test]
    fn a_damaged_file_opens_nothing() {
        let d = dir("damaged");
        let mut g = Gate::open(&d);
        g.met(&DB, Some(&public_of(&SEED)), NOW, NOW).unwrap();
        g.save().unwrap();
        std::fs::write(d.join(FILE), b"rubbish").unwrap();
        let g = Gate::open(&d);
        assert!(g.asks(), "{:?}", g.wrong);
        assert!(g.wrong.is_some());
    }

    #[test]
    fn thousands_are_known_after_a_restart() {
        let d = dir("thousands");
        let mut g = Gate::open(&d);
        g.met(&DB, Some(&public_of(&SEED)), NOW, NOW).unwrap();
        for i in 0..3000u32 {
            let (mut id, mut number) = ([0; 32], [0; 16]);
            id[..4].copy_from_slice(&i.to_be_bytes());
            number[..4].copy_from_slice(&i.to_be_bytes());
            g.remember(&id, &PC, NOW, (&id, &stands()), number, NOW + 9);
        }
        g.save().unwrap();
        let g = Gate::open(&d);
        assert_eq!((g.entered.len(), g.used.len()), (3000, 3000));
    }

    #[test]
    fn many_come_and_it_stays_small() {
        let mut g = gate("many");
        for i in 0..KNOWN as u32 + 50 {
            let mut id = [0; 32];
            id[..4].copy_from_slice(&i.to_be_bytes());
            let mut number = [0; 16];
            number[..4].copy_from_slice(&i.to_be_bytes());
            g.remember(&id, &PC, u64::from(i), (&id, &Weak::new()), number, NOW + 9);
        }
        assert!(g.entered.len() <= KNOWN && g.inside.len() <= 1);
        // The oldest went.
        assert!(!g.entered.contains_key(&([0; 32], PC)));
    }
}
