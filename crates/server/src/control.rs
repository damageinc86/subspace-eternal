//! The zone's side of its owner's controls ([`net::control`]): one [`Desk`]
//! for the zone, at the door, and a [`Wire`] from it to each arena.

use crate::bans::Bans;
use accounts::pilot::unix;
use net::cert::sha256;
use net::control::{log_messages, ArenaNow, Order, Part, PilotsNow, Told, What, Wish, MOST_BEACON};
use net::directory::State;
use net::link::{Link, LinkEvent};
use net::player::{proven_owner, Id, Proof};
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Lines of the log an owner who has just come is shown.
const LATEST: usize = 200;
/// Owners at the controls at once.
const SEATS: usize = 8;
/// Bytes waiting for one of them before he is told nothing new.
const QUEUE: usize = 1 << 20;

/// Why a zone ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum End {
    #[default]
    ShutDown,
    /// It is to start again at once.
    Restart,
    /// Its owner wants it back home.
    GoHome,
}

/// Ends a zone, and says why.
#[derive(Debug, Default)]
pub struct Stop {
    now: AtomicBool,
    why: AtomicU8,
}

impl Stop {
    pub fn set(&self, why: End) {
        // (The first who says it counts.)
        if !self.now.load(Relaxed) {
            self.why.store(why as u8, Relaxed);
            self.now.store(true, std::sync::atomic::Ordering::Release);
        }
    }

    pub fn is_set(&self) -> bool {
        self.now.load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn why(&self) -> End {
        match self.why.load(Relaxed) {
            1 => End::Restart,
            2 => End::GoHome,
            _ => End::ShutDown,
        }
    }
}

/// What an owner far away can do to the zone's folder on its server. At
/// home his program does that itself.
pub trait Grounds: Send {
    fn beacon(&self) -> Arc<Vec<u8>>;
    fn settings(&self) -> Vec<u8>;
    /// Lines `key = value`, for the next start.
    fn change(&mut self, lines: &str) -> Result<(), String>;
    /// Another beacon of this zone, for the next start.
    fn take_beacon(&mut self, data: Vec<u8>) -> Result<(), String>;
}

/// Between two looks whether the settings changed.
const LOOK: u32 = 50;

/// Told of all owners when that changes.
pub type Changed = Box<dyn Fn(&[Id]) + Send + Sync>;

/// Whose key gives him an owner's rights in the game, and what to do when
/// that changes (it is kept for the next start).
#[derive(Default)]
pub struct Owners {
    keys: Mutex<BTreeSet<Id>>,
    changed: Option<Changed>,
}

/// (Keys are nobody's business.)
impl std::fmt::Debug for Owners {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Owners(..)")
    }
}

impl Owners {
    pub fn new(keys: &[Id], changed: Changed) -> Owners {
        Owners {
            keys: Mutex::new(keys.iter().copied().collect()),
            changed: Some(changed),
        }
    }

    pub fn has(&self, key: &Id) -> bool {
        let keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        *key != net::player::NOBODY && keys.contains(key)
    }

    pub fn set(&self, key: &Id, is: bool) {
        let mut keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        let new = if is {
            keys.insert(*key)
        } else {
            keys.remove(key)
        };
        if let Some(f) = self.changed.as_ref().filter(|_| new) {
            f(&keys.iter().copied().collect::<Vec<_>>());
        }
    }
}

/// An order on its way to an arena: from which seat, and what.
pub type Given = (u32, Order);

/// An arena as it last said it is, for all desks.
#[derive(Debug, Default)]
pub struct Shown {
    pub now: ArenaNow,
    /// Of each seat, the newest order for bots that was carried out.
    pub done: Vec<(u32, u32)>,
    /// Counts changes.
    pub version: u32,
    /// Why orders of a seat weren't carried out.
    pub no: Vec<(u32, String)>,
}

/// An arena's end of the wire.
pub struct Wire {
    pub orders: Receiver<Given>,
    pub shown: Arc<Mutex<Shown>>,
}

/// The desk's end.
pub struct Line {
    pub orders: Sender<Given>,
    pub shown: Arc<Mutex<Shown>>,
}

/// Both ends for one arena.
pub fn wire() -> (Line, Wire) {
    let (orders, given) = std::sync::mpsc::channel();
    let shown = Arc::<Mutex<Shown>>::default();
    (
        Line {
            orders,
            shown: shown.clone(),
        },
        Wire {
            orders: given,
            shown,
        },
    )
}

struct Seat {
    number: u32,
    link: Box<dyn Link>,
    /// The version of each arena he saw.
    saw: Vec<Option<u32>>,
    /// And of the listing.
    saw_listing: Option<u32>,
    saw_pilots: Option<u32>,
    saw_bans: Option<u32>,
    saw_files: Option<Files>,
    /// The settings as they were when he began to fetch them.
    settings: Vec<u8>,
    /// A new beacon he sends.
    coming: Vec<u8>,
}

/// The hashes of the beacon and the settings.
type Files = ([u8; 32], [u8; 32]);

pub struct Desk {
    /// The only key that is let in.
    owner: Id,
    name: String,
    version: String,
    arenas: Vec<(String, Line)>,
    seats: Vec<Seat>,
    count: u32,
    latest: VecDeque<String>,
    /// How it stands with the directories, by a number for each change.
    listing: (u32, Vec<(String, State)>),
    /// What owners want of that, not taken yet, and who.
    pub wanted: Vec<(u32, Wish)>,
    /// The pilots it knows, by a number for each change.
    pilots: (u32, PilotsNow),
    /// Whom he keeps out.
    pub bans: Arc<Bans>,
    /// Set to end the zone.
    stop: Arc<Stop>,
    /// Of a zone on a server.
    grounds: Option<Box<dyn Grounds>>,
    files: Option<Files>,
    ticks: u32,
}

impl Desk {
    pub fn new(
        owner: Id,
        name: &str,
        version: &str,
        arenas: Vec<(String, Line)>,
        stop: Arc<Stop>,
        grounds: Option<Box<dyn Grounds>>,
    ) -> Desk {
        Desk {
            owner,
            name: name.to_owned(),
            version: version.to_owned(),
            arenas,
            seats: Vec::new(),
            count: 0,
            latest: VecDeque::new(),
            listing: (0, Vec::new()),
            wanted: Vec::new(),
            pilots: Default::default(),
            bans: Default::default(),
            stop,
            grounds,
            files: None,
            ticks: 0,
        }
    }

    /// Somebody says he is the owner. `Err`: he isn't let in, and why.
    pub fn sit_down(
        &mut self,
        mut link: Box<dyn Link>,
        key: &Id,
        proof: &Proof,
    ) -> Result<(), &'static str> {
        let connection = link.connection().unwrap_or_default();
        let why = if *key != self.owner || !proven_owner(key, &connection, proof) {
            "This program isn't the owner of that zone."
        } else if self.seats.len() >= SEATS {
            "Too many are at the zone's controls already."
        } else {
            let hello = Told::Zone {
                name: self.name.clone(),
                version: self.version.clone(),
                arenas: self.arenas.iter().map(|a| a.0.clone()).collect(),
            };
            link.send(true, hello.encode());
            for m in log_messages(self.latest.make_contiguous()) {
                link.send(true, m);
            }
            self.count += 1;
            self.seats.push(Seat {
                number: self.count,
                link,
                saw: vec![None; self.arenas.len()],
                saw_listing: None,
                saw_pilots: None,
                saw_bans: None,
                saw_files: None,
                settings: Vec::new(),
                coming: Vec::new(),
            });
            return Ok(());
        };
        link.close(why);
        Err(why)
    }

    /// So it stands with the directories.
    pub fn listing(&mut self, now: Vec<(String, State)>) {
        if self.listing.1 != now {
            self.listing = (self.listing.0 + 1, now);
        }
    }

    pub fn pilots(&mut self, now: PilotsNow) {
        if self.pilots.1 != now {
            self.pilots = (self.pilots.0 + 1, now);
        }
    }

    /// His order couldn't be carried out.
    pub fn no(&mut self, seat: u32, why: String) {
        if let Some(s) = self.seats.iter_mut().find(|s| s.number == seat) {
            s.link.send(true, Told::No(why).encode());
        }
    }

    /// New lines of the zone's log.
    pub fn log(&mut self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        self.latest.extend(lines.iter().cloned());
        let old = self.latest.len().saturating_sub(LATEST);
        self.latest.drain(..old);
        let all = log_messages(lines);
        for s in self.seats.iter_mut().filter(|s| s.link.queued() < QUEUE) {
            for m in &all {
                s.link.send(true, m.clone());
            }
        }
    }

    /// Hear the owners and tell them what is new; what they ordered comes
    /// back, for the log.
    pub fn tick(&mut self) -> Vec<String> {
        let mut said = Vec::new();
        let (arenas, stop, wanted) = (&self.arenas, &self.stop, &mut self.wanted);
        let grounds = &mut self.grounds;
        if let Some(g) = grounds.as_ref().filter(|_| self.ticks.is_multiple_of(LOOK)) {
            let beacon = self.files.map_or_else(|| sha256(&g.beacon()), |f| f.0);
            self.files = Some((beacon, sha256(&g.settings())));
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.seats.retain_mut(|s| {
            // (No more in one tick than anybody could mean.)
            for _ in 0..50 {
                let m = match s.link.poll() {
                    None => return true,
                    Some(LinkEvent::Closed(_)) => {
                        said.push("an owner left the controls".into());
                        return false;
                    }
                    Some(LinkEvent::Message(m)) => m,
                };
                let Some(o) = Order::decode(&m) else {
                    s.link.close("That didn't look like an order.");
                    said.push("an owner's order made no sense".into());
                    return false;
                };
                let quiet = match &o {
                    Order::Part(p) => p.at > 0,
                    Order::Fetch { at, .. } => *at > 0,
                    _ => false,
                };
                let line = match &o {
                    Order::Bots { arena, bots, .. } => {
                        format!("order: {} bots for arena {arena}", bots.bots.len())
                    }
                    Order::Rule { arena, rule } => {
                        format!(
                            "order: rule for arena {arena}: {}",
                            rule.replace('\n', "; ")
                        )
                    }
                    // (An address may be somebody's home.)
                    Order::Listing(Wish::Address(_)) => "order: another address for players".into(),
                    Order::Listing(Wish::NewDatabase) => "order: another pilot database".into(),
                    Order::Listing(Wish::Guests(_)) => "order: about pilots".into(),
                    Order::Listing(_) => "order: other directories".into(),
                    Order::Settings(_) => "order: other settings".into(),
                    o => format!("order: {o:?}"),
                };
                if !quiet {
                    said.push(line);
                }
                if let Order::Listing(w) = o {
                    wanted.push((s.number, w));
                    continue;
                }
                let o = match far(s, grounds, stop, o) {
                    Ok(None) => continue,
                    Ok(Some(o)) => o,
                    Err(why) => {
                        said.push(format!("order refused: {why}"));
                        s.link.send(true, Told::No(why).encode());
                        continue;
                    }
                };
                if let Order::Ban { .. } | Order::Lift(_) = &o {
                    if let Err(why) = banned(&self.bans, &o) {
                        said.push(format!("order refused: {why}"));
                        s.link.send(true, Told::No(why).encode());
                    }
                    continue;
                }
                match o.arena() {
                    Some(a) => {
                        let sent = (arenas.get(a as usize))
                            .is_some_and(|(_, l)| l.orders.send((s.number, o)).is_ok());
                        if !sent {
                            let no = Told::No("That arena doesn't run.".into());
                            s.link.send(true, no.encode());
                        }
                    }
                    None if o == Order::ShutDown => stop.set(End::ShutDown),
                    None => {
                        for (_, l) in arenas {
                            let _ = l.orders.send((s.number, o.clone()));
                        }
                    }
                }
            }
            true
        });
        let looks = self.ticks % LOOK == 1 || self.seats.iter().any(|s| s.saw_bans.is_none());
        let bans = looks.then(|| self.bans.shown(unix()));
        for s in &mut self.seats {
            if let Some((n, all, gone)) = &bans {
                if s.saw_bans != Some(*n) && s.link.queued() < QUEUE {
                    s.saw_bans = Some(*n);
                    s.link
                        .send(true, Told::Bans(all.clone(), gone.clone()).encode());
                }
            }
            if s.saw_pilots != Some(self.pilots.0) && s.link.queued() < QUEUE {
                s.saw_pilots = Some(self.pilots.0);
                s.link
                    .send(true, Told::Pilots(self.pilots.1.clone()).encode());
            }
            if s.saw_files != self.files && s.link.queued() < QUEUE {
                s.saw_files = self.files;
                if let Some((beacon, settings)) = self.files {
                    s.link.send(true, Told::Files { beacon, settings }.encode());
                }
            }
            if s.saw_listing != Some(self.listing.0) && s.link.queued() < QUEUE {
                s.saw_listing = Some(self.listing.0);
                s.link
                    .send(true, Told::Listing(self.listing.1.clone()).encode());
            }
        }
        for (i, (_, l)) in self.arenas.iter().enumerate() {
            let Ok(mut shown) = l.shown.lock() else {
                continue;
            };
            for (who, why) in std::mem::take(&mut shown.no) {
                if let Some(s) = self.seats.iter_mut().find(|s| s.number == who) {
                    s.link.send(true, Told::No(why).encode());
                }
            }
            for s in &mut self.seats {
                // (Version 0: it hasn't said anything yet.)
                let news = shown.version > 0 && s.saw[i] != Some(shown.version);
                if news && s.link.queued() < QUEUE {
                    s.saw[i] = Some(shown.version);
                    let done = shown.done.iter().find(|d| d.0 == s.number);
                    let now = ArenaNow {
                        arena: i as u16,
                        order: done.map_or(0, |d| d.1),
                        ..shown.now.clone()
                    };
                    s.link.send(true, Told::Arena(now).encode());
                }
            }
        }
        said
    }

    pub fn shut_down(&mut self, why: &str) {
        for s in &mut self.seats {
            s.link.close(why);
        }
        self.seats.clear();
    }
}

/// Somebody who isn't in the zone just now is kept out, or let in again.
fn banned(bans: &Bans, o: &Order) -> Result<(), String> {
    match o {
        Order::Ban {
            number,
            minutes,
            reason,
        } => {
            let who = bans.who_left(*number);
            let who = who.ok_or("That one isn't on the list of those who left any more.")?;
            if *minutes == 0 {
                return Err("He has left already.".into());
            }
            bans.add(&who, *minutes, reason, unix()).map(drop)
        }
        Order::Lift(n) => bans.lift(*n).map(drop),
        _ => Ok(()),
    }
}

/// Orders only a zone on a server takes. `Ok(Some)`: it is another one.
fn far(
    s: &mut Seat,
    grounds: &mut Option<Box<dyn Grounds>>,
    stop: &Stop,
    o: Order,
) -> Result<Option<Order>, String> {
    let its = matches!(
        o,
        Order::Settings(_)
            | Order::Restart
            | Order::GoHome
            | Order::Fetch { .. }
            | Order::Part(_)
            | Order::Got
    );
    if !its {
        return Ok(Some(o));
    }
    let Some(g) = grounds else {
        return Err("That is only for a zone on a server.".into());
    };
    match o {
        Order::Settings(lines) => g.change(&lines)?,
        Order::Restart => stop.set(End::Restart),
        Order::GoHome => stop.set(End::GoHome),
        Order::Fetch { what, at } => {
            let part = match what {
                What::Beacon => Part::of(what, &g.beacon(), at),
                What::Settings => {
                    if at == 0 {
                        s.settings = g.settings();
                    }
                    Part::of(what, &s.settings, at)
                }
                What::Everything => return Err("The zone still runs.".into()),
            };
            s.link.send(true, Told::Part(part).encode());
        }
        Order::Part(p) => {
            if p.at == 0 {
                s.coming.clear();
            }
            if p.what != What::Beacon || p.at as usize != s.coming.len() || p.size > MOST_BEACON {
                s.coming = Vec::new();
                return Err("The beacon didn't arrive whole. Try again.".into());
            }
            s.coming.extend(p.data);
            if s.coming.len() == p.size as usize {
                g.take_beacon(std::mem::take(&mut s.coming))?;
                stop.set(End::Restart);
            }
        }
        _ => {}
    }
    Ok(None)
}
