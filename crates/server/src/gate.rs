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

const FILE: &str = "gate.bin";
/// Who came in with a ticket may come in without one for so long, while the
/// database is away.
pub const REMEMBERS: u64 = 30 * 24 * 3600;
/// Pilots at their computers, and connections, kept at most: the newest.
const KNOWN: usize = 20_000;
const INSIDE: usize = 2000;

/// What a pilot without a good ticket reads.
const STALE: &str = "Your ticket for this zone is no longer good. Join again.";
const OTHER: &str = "Your game's ticket isn't for this zone. Join again.";
const NONE: &str = "Your game got no ticket from the pilot database. Try again in a moment.";
const AWAY: &str = "The pilot database can't be reached, and you haven't been in this zone on \
                    this computer in the last 30 days. Try again later.";
/// And what the zone's owner reads.
pub const ANOTHER: &str = "This is another pilot database than before. If you don't know why, ask \
                           its owner.";

/// A pilot at the door, who proved that he sits at `device`.
pub struct Knock<'a> {
    pub pilot: Id,
    pub device: Id,
    /// The last step of his story, as the zone knows it.
    pub last: Hash,
    pub ticket: Option<&'a [u8]>,
    /// Zeros: it has no number.
    pub connection: [u8; 32],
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
    /// (pilot, device): when he came in with a ticket last, by the
    /// database's clock.
    entered: HashMap<(Id, Id), u64>,
    /// Tickets that were used, until they are over.
    used: HashMap<[u8; 16], u64>,
    /// Who came in on which connection, and the how manieth he was.
    inside: HashMap<[u8; 32], (Id, Id, u64)>,
    came: u64,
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
            entered: HashMap::new(),
            used: HashMap::new(),
            inside: HashMap::new(),
            came: 0,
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

    /// (Only if something is new.)
    pub fn save(&mut self) -> Result<(), String> {
        if !self.changed {
            return Ok(());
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
        veil::write(&self.dir.join(FILE), Lock::default(), &w.0)?;
        self.changed = false;
        Ok(())
    }

    /// Pilots need a ticket here.
    pub fn asks(&self) -> bool {
        self.asks
    }

    /// It knows which database is the zone's.
    pub fn has_met(&self) -> bool {
        self.met.is_some()
    }

    /// The database's time.
    fn its_time(&self, now: u64) -> u64 {
        now.saturating_add_signed(self.met.map_or(0, |m| m.ahead))
    }

    /// A database says who it is (and proved it), and which key checks its
    /// tickets, if it gives any. `Err`: it isn't the one we know.
    pub fn met(
        &mut self,
        key: &Id,
        tickets: Option<&Id>,
        its_now: u64,
        now: u64,
    ) -> Result<(), String> {
        if let Some(m) = &self.met {
            if m.key != *key || tickets.is_none() {
                return Err(ANOTHER.into());
            }
        }
        let asks = tickets.is_some();
        let met = tickets.map(|t| Met {
            key: *key,
            tickets: *t,
            ahead: its_now.wrapping_sub(now) as i64,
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
        Ok(())
    }

    /// The owner's word: whichever we meet next is the zone's database.
    pub fn take_new_one(&mut self) {
        self.met = None;
        self.entered.clear();
        self.used.clear();
        self.changed = true;
    }

    /// `Err`: what he reads.
    pub fn lets_in(&mut self, k: &Knock, now: u64) -> Result<(), &'static str> {
        if !self.asks {
            return Ok(());
        }
        // (From one arena to another, perhaps hours later.)
        let in_already = self.inside.get(&k.connection);
        if in_already.is_some_and(|(p, d, _)| (*p, *d) == (k.pilot, k.device)) {
            return Ok(());
        }
        let now = self.its_time(now);
        let why = match k.ticket.map(|t| self.look_at(k, t, now)) {
            Some(Ok(t)) => {
                self.remember(&k.pilot, &k.device, now, &k.connection, t.number, t.until);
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
        self.comes_in(k.pilot, k.device, &k.connection);
        Ok(())
    }

    fn look_at(&self, k: &Knock, t: &[u8], now: u64) -> Result<Ticket, &'static str> {
        let m = self.met.as_ref().ok_or(OTHER)?;
        let t = Ticket::check(t, &m.tickets, &self.zone, &k.device, now);
        let t = t.map_err(|e| if e == Bad::Over { STALE } else { OTHER })?;
        if t.pilot != k.pilot || t.database != m.key {
            return Err(OTHER);
        }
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
        connection: &[u8; 32],
        number: [u8; 16],
        until: u64,
    ) {
        self.used.retain(|_, t| now < *t);
        self.used.insert(number, until);
        self.entered.insert((*pilot, *device), now);
        thin(&mut self.entered, KNOWN, |t| *t);
        self.comes_in(*pilot, *device, connection);
        self.changed = true;
    }

    fn comes_in(&mut self, pilot: Id, device: Id, connection: &[u8; 32]) {
        if *connection == [0; 32] {
            return;
        }
        self.came += 1;
        self.inside.insert(*connection, (pilot, device, self.came));
        thin(&mut self.inside, INSIDE, |v| v.2);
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

    /// Dave at his PC.
    fn dave<'a>(ticket: Option<&'a [u8]>, connection: u8, there: bool) -> Knock<'a> {
        Knock {
            pilot: DAVE,
            device: PC,
            last: LAST,
            ticket,
            connection: [connection; 32],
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
        assert_eq!(g.met(&DB, None, NOW, NOW), Err(ANOTHER.to_owned()));
        assert_eq!(g.met(&[9; 32], None, NOW, NOW), Err(ANOTHER.to_owned()));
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
            g.remember(&id, &PC, NOW, &id, number, NOW + 9);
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
            g.remember(&id, &PC, u64::from(i), &id, number, NOW + 9);
        }
        assert!(g.entered.len() <= KNOWN && g.inside.len() <= INSIDE);
        // The oldest went.
        assert!(!g.entered.contains_key(&([0; 32], PC)));
    }
}
