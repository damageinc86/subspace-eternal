//! The network this directory belongs to ([`crate::network`]), and who leads it.
//!
//! Nobody votes. Each directory says once in a while that it is there, and each works
//! out for itself who gives out names now: whoever leads, or, if nobody has heard of
//! that one for 15 minutes, the first one behind it that is there. That one only stands
//! in: when the leader is back, it goes on as if nothing had been. Only if nobody heard
//! of it for a week, the one that stands in leads from then on, and it goes to the end.
//! That nobody did can be looked up ([`super::watch`]): so all agree without asking.

use super::{Desk, Visitor};
use crate::far::Body;
use crate::network::{self, Beside, Network, What, Wish, WAIT};
use crate::people::People;
use crate::say::Card;
use net::directory::Health;
use net::msg::{R, W};
use net::player::Id;
use net::veil::{self, Lock};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const FILE: &str = "network.bin";
const SEEN: &str = "seen.bin";
/// A wish to stand in the line is said again after so long, and passed on no
/// sooner.
const AGAIN: u64 = 60;
/// Both had the same so lately (it is looked at every two minutes).
const SAME: u64 = 300;
/// Things of others remembered.
const MOST: usize = 200;
/// Longer than between two signs of life of who leads.
pub const SLACK: u64 = 90;
const NOBODY: Id = [0; 32];
/// Whoever is away for so long is out of the line.
const AWAY: u64 = 30 * 24 * 3600;
/// We look every second. If it was so much longer, this computer slept.
const ASLEEP: u64 = 15;
/// A name that was promised is kept for him so long.
const PROMISED: u64 = 600;

pub const OTHER: &str =
    "That directory belongs to another network than this one. Only one that is \
                         alone in its network can be pointed to another one.";
/// It called and is in another network: it knows ours now, and calls again.
const MOVING: &str = "That directory is in another network.";
pub const NOBODY_LEADS: &str =
    "New names have to wait a few minutes: the directory that gives them \
                                out is gone, and the next one stands in for it soon. Pilots that exist \
                                aren't affected.";

/// Not long after it was started.
pub const LOOKS_AROUND: &str = "This directory was just started and looks for the others first. \
                                New names have to wait a few minutes. Pilots that exist aren't \
                                affected.";

/// What an owner may do with a test network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// This directory leads from now on.
    Lead,
    /// The next one leads from now on.
    Next,
    /// Seconds until the next one stands in for who leads.
    Wait(u32),
    /// Seconds until it leads for good.
    Stay(u32),
    /// It does as if it had no power, for so many seconds.
    Dead(u32),
    /// It loses all it has, as if its disk had died.
    Lose,
    /// This pilot gives up his name.
    Release(Id),
}

impl Order {
    pub(crate) fn write(&self, w: W) -> W {
        match self {
            Order::Lead => w.u8(0),
            Order::Wait(s) => w.u8(1).u32(*s),
            Order::Stay(s) => w.u8(2).u32(*s),
            Order::Dead(s) => w.u8(3).u32(*s),
            Order::Lose => w.u8(4),
            Order::Next => w.u8(5),
            Order::Release(k) => w.u8(6).raw(k),
        }
    }

    pub(crate) fn read(r: &mut R) -> Option<Order> {
        Some(match r.u8()? {
            0 => Order::Lead,
            1 => Order::Wait(r.u32()?),
            2 => Order::Stay(r.u32()?),
            3 => Order::Dead(r.u32()?),
            4 => Order::Lose,
            5 => Order::Next,
            6 => Order::Release(r.take()?),
            _ => return None,
        })
    }
}

/// It plays dead for an hour at most.
const LONGEST_DEAD: u32 = 3600;

#[derive(Clone, Copy)]
struct Pulse {
    at: u64,
    acts: Id,
}

pub struct Cluster {
    file: PathBuf,
    pub now: Option<Network>,
    /// There were pilots here before there were networks.
    old: bool,
    begin: bool,
    /// Since when we listen (0: from now on).
    pub(super) start: u64,
    /// When we looked last.
    ticked: u64,
    asked: u64,
    /// Whose wish was passed on, and when.
    wishes: HashMap<Id, u64>,
    /// To be passed on, and by which line each came.
    todo: Vec<(Wish, u64)>,
    pulses: HashMap<Id, Pulse>,
    beaten: u64,
    /// When each was there last.
    seen: HashMap<Id, u64>,
    saved: u64,
    /// Who gave out names a moment ago.
    acted: Option<Id>,
    /// When we had the same pilots as another directory for the last time.
    evened: u64,
    /// So many seconds we listened while who leads was gone.
    pub(super) listened: u64,
    /// Until then it does as if it were off.
    pub(super) dead: u64,
    /// All is to be lost.
    pub(super) lose: bool,
    /// Lines of ours that went on in another way.
    parted: Vec<Network>,
    orders: Vec<Order>,
    /// Not to be followed ([`super::watch`]).
    bad: HashSet<Id>,
    /// New names we promised, to whom, and when.
    promised: HashMap<String, (Id, u64)>,
}

/// For its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// "3FA9-12C4"
    pub short: String,
    pub test: bool,
    /// In their order.
    pub line: Vec<InLine>,
    pub health: Health,
    /// Seconds until the next one stands in when the leader is gone, and until it leads
    /// for good.
    pub wait: u32,
    pub stay: u32,
    /// If the leader is gone.
    pub gone: Option<Gone>,
    /// It plays dead, for so many seconds more.
    pub dead: Option<u64>,
    /// Names their first pilots gave up.
    pub released: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gone {
    /// Who stands in for it, and whether that is this directory; or in how many seconds
    /// somebody will.
    pub by: Result<(String, bool), u64>,
    /// So long it keeps its place.
    pub keeps: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InLine {
    pub name: String,
    /// This very directory.
    pub here: bool,
    pub there: bool,
    /// Nobody follows it: it said two different things, or left something out.
    pub bad: Option<Bad>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    TwoFaced,
    Ignores,
}

impl Bad {
    pub fn text(self) -> &'static str {
        match self {
            Bad::TwoFaced => "dropped: it said two different things",
            Bad::Ignores => "not followed: it leaves things out",
        }
    }
}

/// How often each says that it is there, by how long is waited.
fn beat(wait: u32) -> u64 {
    u64::from(wait / 5).clamp(10, 60)
}

fn read_seen(dir: &Path) -> HashMap<Id, u64> {
    let b = veil::read(&dir.join(SEEN), Lock::default()).unwrap_or_default();
    let all = R(&b).list(|r| Some((r.take()?, r.u64()?)));
    all.unwrap_or_default().into_iter().collect()
}

impl Shown {
    /// Who leads, for its owner; and what happens now, if that one is gone.
    pub fn who_leads(&self) -> (String, Option<String>) {
        let Some(first) = self.line.first() else {
            return ("nobody".into(), None);
        };
        let name = match first.here {
            true => "this one".into(),
            false => format!("\"{}\"", first.name),
        };
        let Some(g) = &self.gone else {
            return (name, None);
        };
        let keeps = match g.keeps {
            0..60 => "less than a minute".into(),
            t => how_long(t),
        };
        let t = match &g.by {
            Ok((_, true)) => "This one stands in for it".into(),
            Ok((by, _)) => format!("\"{by}\" stands in for it"),
            Err(0..60) => "The next one stands in for it in a moment".into(),
            Err(t) => format!("The next one stands in for it in {}", how_long(*t)),
        };
        let more = format!("{t}. {name} keeps its place for {keeps}.");
        (format!("{name} is gone"), Some(more))
    }
}

/// "3 days"
pub fn how_long(s: u64) -> String {
    let (n, what) = match s {
        0..7200 => (s / 60, "minute"),
        7200..172_800 => (s / 3600, "hour"),
        _ => (s / 86_400, "day"),
    };
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl Cluster {
    pub fn open(dir: &Path, people: &People, start: u64) -> Result<Cluster, String> {
        let file = dir.join(FILE);
        let now = match veil::read(&file, Lock::default()) {
            Ok(b) if Network::is_old(&b) => None,
            Ok(b) => Some(
                Network::read(&b)
                    .ok_or_else(|| format!("The file {FILE} in {} is damaged.", dir.display()))?,
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", file.display())),
        };
        Ok(Cluster {
            file,
            old: now.is_none() && !people.is_empty(),
            now,
            begin: false,
            start,
            ticked: 0,
            asked: 0,
            wishes: HashMap::new(),
            todo: Vec::new(),
            pulses: HashMap::new(),
            beaten: 0,
            seen: read_seen(dir),
            saved: start,
            acted: None,
            evened: 0,
            listened: 0,
            dead: 0,
            lose: false,
            parted: Vec::new(),
            orders: Vec::new(),
            bad: HashSet::new(),
            promised: HashMap::new(),
        })
    }

    fn set(&mut self, n: Network) -> Result<(), String> {
        veil::write(&self.file, Lock::default(), &n.write())?;
        // (Whoever follows is to know at once.)
        if self.now.as_ref().map(Network::leader) != Some(n.leader()) {
            self.listened = 0;
        }
        (self.now, self.asked, self.beaten) = (Some(n), 0, 0);
        Ok(())
    }

    fn wait(&self) -> u32 {
        self.now.as_ref().map_or(WAIT, Network::wait)
    }

    /// Heard of, a moment ago.
    fn is_there(&self, k: &Id, now: u64) -> bool {
        let t = self.seen.get(k).filter(|t| **t >= self.start);
        let t = t.filter(|_| !self.bad.contains(k));
        t.is_some_and(|t| now < t + 3 * beat(self.wait()))
    }

    fn heard_of(&mut self, k: Id, now: u64) {
        if self.seen.len() < MOST || self.seen.contains_key(&k) {
            self.seen.insert(k, now);
        }
    }

    /// So long nobody heard of it, as far as we can say.
    fn silent(&self, k: &Id, now: u64) -> u64 {
        if self.bad.contains(k) {
            return u64::MAX;
        }
        let t = self.seen.get(k).copied().unwrap_or(0).max(self.start);
        match self.start {
            0 => 0,
            _ => now.saturating_sub(t),
        }
    }

    /// Whom each takes for who gives out names, of those that are there.
    fn say_of(&self, k: &Id, now: u64) -> Option<Id> {
        let p = self.pulses.get(k)?;
        (now < p.at + 3 * beat(self.wait())).then_some(p.acts)
    }

    /// Who gives out names now: whoever leads, or the first one behind it that is there.
    fn acting(&self, me: &Id, now: u64) -> Option<Id> {
        let n = self.now.as_ref()?;
        let leader = n.leader();
        if leader == *me {
            // (Just back, or it left something out: the others still ask another one.)
            let others = n.members().iter().filter(|m| m.key != *me);
            let mut say = others.filter_map(|m| self.say_of(&m.key, now));
            let first = say.next();
            let one = first.filter(|f| f != me && *f != NOBODY && say.all(|s| s == *f));
            return Some(one.unwrap_or(leader));
        }
        // (Just started, or the line is down for a moment: it may come.)
        let silent = self.silent(&leader, now);
        if silent < 3 * beat(n.wait()) {
            return Some(leader);
        }
        if silent < u64::from(n.wait()) {
            return None;
        }
        let mut next = n.members()[1..].iter().map(|m| m.key);
        next.find(|k| k == me || self.is_there(k, now))
    }

    /// When who leads was there for the last time, as far as anybody can say.
    fn lived(&self, watch: &super::watch::Watch) -> u64 {
        let Some(n) = &self.now else { return 0 };
        let leader = n.leader();
        let seen = self.seen.get(&leader).copied().unwrap_or(0);
        seen.max(watch.lived(&leader)).max(n.led_since())
    }

    /// Another line of our network: is it the one that counts? All directories come to
    /// the same answer, whoever tells them.
    fn is_better(&self, theirs: &Network, watch: &super::watch::Watch) -> bool {
        let Some(ours) = &self.now else { return true };
        let p = match ours.beside(theirs) {
            Beside::Old => return false,
            Beside::New => return true,
            Beside::Parted(p) => p,
        };
        if watch.is_dropped(&p.theirs) || watch.is_dropped(&p.ours) {
            return !watch.is_dropped(&p.theirs);
        }
        // (Test networks: what an owner said last.)
        if ours.willed() != theirs.willed() {
            return theirs.willed() > ours.willed();
        }
        // One may only take over if nobody heard of the other for so long. (Both did, in
        // two halves of the network: the one that stood before the other stays.)
        let took = |n: &Network| {
            let mut all = n.taken_from(p.at).into_iter();
            let right = all
                .all(|(k, at, long)| watch.is_dropped(&k) || !watch.was_there(&k, at, long.into()));
            (right, n.taken_from(p.at).is_empty())
        };
        match (took(ours), took(theirs)) {
            ((true, true), (true, false)) => true,
            ((true, false), (true, true)) => false,
            ((a, _), (b, _)) if a != b => b,
            _ => p.theirs_is_older,
        }
    }
}

impl Desk {
    /// A network of its own, for trying things out, unless it is in one.
    pub fn begin_test(&mut self) {
        self.cluster.begin = true;
    }

    pub fn order(&mut self, o: Order) {
        self.cluster.orders.push(o);
    }

    /// Another directory says which network it is in. `chosen`: our owner pointed
    /// to it. `Err`: no line with it.
    pub(super) fn meet_network(&mut self, card: &Card, chosen: bool) -> Result<(), String> {
        let Some(b) = &card.network else {
            // (It takes ours, or both wait for one.)
            return Ok(());
        };
        let theirs = Network::read(b).ok_or("That directory's network isn't real.")?;
        let ours = self.key.id();
        let takes = match &mut self.cluster.now {
            None => true,
            Some(n) if n.id() == theirs.id() => {
                self.compare(theirs);
                return Ok(());
            }
            // Alone in a network of its own a directory gives that up for the one
            // its owner points to. (If both do it, the older one stays.)
            Some(n) => {
                let alone = |n: &Network, k: &Id| n.members().iter().all(|m| m.key == *k);
                // (It has our card: if its owner pointed it here, it comes.)
                let comes = card.chosen && alone(&theirs, &card.key);
                if comes && (!chosen || n.age() < theirs.age()) {
                    return Err(MOVING.into());
                }
                if !alone(n, &ours) || !chosen {
                    return Err(OTHER.into());
                }
                true
            }
        };
        if takes {
            self.log.push(format!(
                "this directory is in the network {} now",
                theirs.short()
            ));
            self.cluster.parted.clear();
            self.cluster.set(theirs)?;
        }
        Ok(())
    }

    fn keep(&mut self, n: Network) {
        if let Err(e) = self.cluster.set(n) {
            self.log.push(format!("ERROR {e}"));
        }
    }

    /// The same network as another directory has it: ours from now on, if it is the
    /// one that counts; else it is remembered while the two are apart.
    fn compare(&mut self, theirs: Network) {
        let me = self.key.id();
        let c = &mut self.cluster;
        let was = c.now.as_ref().map(Network::leader);
        let leader = theirs.leader();
        c.parted.retain(|n| n.leader() != leader);
        if c.is_better(&theirs, &self.watch) {
            if was != Some(leader) {
                let name = theirs.is_called(&leader).unwrap_or("?").to_owned();
                self.log.push(match was == Some(me) {
                    true => {
                        format!("\"{name}\" leads now: nobody heard this one for too long, it stands behind")
                    }
                    false => format!("\"{name}\" leads now"),
                });
            }
            self.keep(theirs);
            return;
        }
        let apart = c.now.as_ref();
        if apart.is_some_and(|n| matches!(n.beside(&theirs), Beside::Parted(_))) {
            if c.parted.len() >= 4 {
                c.parted.remove(0);
            }
            c.parted.push(theirs);
        }
    }

    pub(super) fn see_to_network(&mut self, now: u64) {
        let alone = self.links.has_no_typed();
        let c = &mut self.cluster;
        if c.now.is_none() && (c.begin || c.old && alone) {
            let n = Network::begin(&self.key, true, self.links.name(), now);
            self.log.push(format!(
                "a test network of its own begins here: {}",
                n.short()
            ));
            self.keep(n);
        }
        let c = &mut self.cluster;
        (c.begin, c.old) = (false, c.old && c.now.is_none());
        // (Asleep, or a clock that was put right: nothing was heard meanwhile, and
        // that says nothing about the others. We listen anew.)
        let c = &mut self.cluster;
        let missed = c.ticked > 0 && !(c.ticked..=c.ticked + ASLEEP).contains(&now);
        if c.start == 0 || missed {
            c.start = now;
        }
        c.ticked = now;
        let all = self.cluster.now.iter().flat_map(|n| n.members());
        let all = all.map(|m| m.key).filter(|k| self.watch.is_bad(k, now));
        self.cluster.bad = all.collect();
        self.see_who_is_there(now);
        for n in std::mem::take(&mut self.cluster.parted) {
            self.compare(n);
        }
        self.see_to_leading(now);
        self.see_to_line(now);
        self.beat(now);
    }

    fn see_who_is_there(&mut self, now: u64) {
        // (Just met. From then on it is there as long as it says so: a line may look
        // whole though nothing comes any more.)
        let new = self.visitors.iter().filter(|v| v.network.is_none());
        let new: Vec<Id> = new.filter_map(|v| v.peer.as_ref()?.key()).collect();
        for k in new {
            self.cluster.heard_of(k, now);
        }
        let peers = self.visitors.iter().filter(|v| v.peer.is_some());
        let even = peers.filter_map(|v| v.mate.as_ref()?.there).max();
        let c = &mut self.cluster;
        c.evened = c.evened.max(even.unwrap_or(0));
        if now >= c.saved + 3600 || now < c.saved {
            c.saved = now;
            let n = c.now.as_ref();
            let here = |k: &Id| n.is_some_and(|n| n.is_called(k).is_some());
            c.seen.retain(|k, _| here(k));
            let all: Vec<_> = c.seen.iter().collect();
            let w = W(Vec::new()).list(&all, |w, (k, t)| w.raw(*k).u64(**t));
            let _ = veil::write(&self.dir.join(SEEN), Lock::default(), &w.0);
        }
    }

    /// (Of an owner, in a test network.)
    fn obey(&mut self, o: Order, now: u64) {
        let me = self.key.id();
        let Some(mut n) = self.cluster.now.clone().filter(Network::is_test) else {
            self.log
                .push("ERROR that can only be done in a test network".into());
            return;
        };
        let leads = n.leader() == me;
        let (what, said) = match o {
            Order::Lead if leads => return,
            Order::Lead => (What::Leads(me, true), "this directory leads now".into()),
            // (All else is about whoever leads.)
            _ if !leads => {
                self.log
                    .push("an order goes to the directory that leads".into());
                self.board.to_far.push((Some(n.leader()), Body::Order(o)));
                return;
            }
            // (It has to say so itself.)
            Order::Next => {
                let mut all = n.members().iter().skip(1).map(|m| m.key);
                if let Some(k) = all.find(|k| self.cluster.is_there(k, now)) {
                    self.board.to_far.push((Some(k), Body::Order(Order::Lead)));
                }
                return;
            }
            Order::Wait(s) => (
                What::Wait(s),
                format!("the next one stands in after {}", how_long(s.into())),
            ),
            Order::Stay(s) => (
                What::Stay(s),
                format!("the next one leads for good after {}", how_long(s.into())),
            ),
            Order::Release(k) => {
                let name = self.people.story(&k).map(|s| s.face().name.clone());
                let name = name.unwrap_or_default();
                (
                    What::Release(k),
                    format!("the first pilot called \"{name}\" gives up the name"),
                )
            }
            Order::Dead(s) => {
                let s = u64::from(s.min(LONGEST_DEAD));
                self.log
                    .push(format!("it plays dead for {s} seconds, as an owner wants"));
                self.cluster.dead = now + s;
                return;
            }
            Order::Lose => {
                self.log
                    .push("it loses all it has, as an owner wants".into());
                self.cluster.lose = true;
                return;
            }
        };
        // (After whatever an owner said before, by a clock that was ahead.)
        let at = now.max(n.willed().saturating_add(1));
        if n.write_down(&self.key, what, at) {
            self.log.push(format!("{said}, as its owner wants"));
            self.keep(n);
        } else {
            self.log
                .push("ERROR that can't be done (has this one a place in the line yet?)".into());
        }
    }

    /// Of an owner, in a test network: whoever has this name gives it up. The next one of
    /// that name has it then, or whoever takes it.
    pub fn release(&mut self, name: &str) {
        match self.people.named(name.trim()) {
            Some(k) if !self.people.released.contains(&k) => self.order(Order::Release(k)),
            Some(_) => self
                .log
                .push(format!("the name \"{name}\" is free already")),
            None => self
                .log
                .push(format!("ERROR no pilot here is called \"{name}\"")),
        }
    }

    /// An owner wants it to lose everything. (Once.)
    pub fn is_to_lose_all(&mut self) -> bool {
        std::mem::take(&mut self.cluster.lose)
    }

    /// Addresses it could call.
    pub fn others(&self) -> Vec<String> {
        self.links.known(true)
    }

    /// Is the leader gone for good, and are we the next? Or did an owner say something?
    fn see_to_leading(&mut self, now: u64) {
        let me = self.key.id();
        for o in std::mem::take(&mut self.cluster.orders) {
            self.obey(o, now);
        }
        let released = self.cluster.now.as_ref().map_or(&[][..], Network::released);
        if self.people.released != released {
            self.people.released = released.to_vec();
            self.board.tell_released(&self.people.released);
            let gave = &self.people.released;
            self.cluster.promised.retain(|_, p| !gave.contains(&p.0));
        }
        let acts = self.cluster.acting(&me, now);
        let c = &mut self.cluster;
        let Some(n) = &c.now else { return };
        let leader = n.leader();
        if acts != c.acted {
            // (At once: whoever asks has to know.)
            c.beaten = 0;
            let name = |k: &Id| n.is_called(k).unwrap_or("?").to_owned();
            let gone = |k: &Id| *k != leader;
            match (c.acted, acts) {
                (_, Some(k)) if k == me && gone(&k) => self.log.push(format!(
                    "\"{}\" is gone: this one stands in for it",
                    name(&leader)
                )),
                (_, Some(k)) if gone(&k) => self.log.push(format!(
                    "\"{}\" stands in for \"{}\"",
                    name(&k),
                    name(&leader)
                )),
                (Some(was), Some(_)) if gone(&was) => self
                    .log
                    .push(format!("\"{}\" is back and leads", name(&leader))),
                _ => {}
            }
            c.acted = acts;
        }
        if leader == me || c.is_there(&leader, now) {
            c.listened = 0;
        }
        if acts != Some(me) || leader == me {
            return;
        }
        // (Whoever was off itself for a week can't say that nobody heard it.)
        c.listened += 1;
        let stay = u64::from(n.stay());
        let gone = now >= c.lived(&self.watch).saturating_add(stay + SLACK);
        if !self.watch.is_dropped(&leader) && (!gone || c.listened < stay / 28) {
            return;
        }
        let mut n = n.clone();
        if n.write_down(&self.key, What::Leads(me, false), now) {
            self.log.push(format!(
                "\"{}\" is gone for good: this one leads now",
                n.is_called(&leader).unwrap_or("?")
            ));
            self.keep(n);
        }
    }

    /// Who wants to stand in the line, and who has been away for too long.
    fn see_to_line(&mut self, now: u64) {
        let c = &mut self.cluster;
        let Some(mut n) = c.now.clone() else { return };
        let (me, name) = (self.key.id(), self.links.name());
        let name = net::directory::plain(name, net::directory::MAX_NAME);
        let leads = n.leader() == me;
        if n.is_called(&me) != Some(&name[..]) && (now >= c.asked + AGAIN || now < c.asked) {
            c.asked = now;
            c.todo.push((Wish::new(&self.key, n.id(), &name, now), 0));
        }
        let mut news = false;
        let mut on = Vec::new();
        for (w, from) in std::mem::take(&mut c.todo) {
            if self.watch.is_dropped(&w.key)
                || w.network != n.id()
                || n.is_called(&w.key) == Some(&w.name[..])
            {
                continue;
            }
            if leads {
                c.seen.insert(w.key, now);
                news |= n.write_down(&self.key, What::Named(w.key, w.name), now);
                continue;
            }
            let old = c.wishes.get(&w.key);
            if old.is_none_or(|t| now >= t + AGAIN / 2 || now < *t) {
                if c.wishes.len() >= MOST {
                    c.wishes.clear();
                }
                c.wishes.insert(w.key, now);
                on.push((w, from));
            }
        }
        if leads {
            // (With shorter times for a test, this one is shorter, too.)
            let away = AWAY * u64::from(n.stay()) / u64::from(network::STAY);
            let listens = now >= c.start + u64::from(n.wait());
            for m in n.members().to_vec() {
                // (Not heard of since we listen: then it isn't there.)
                let last = *c.seen.entry(m.key).or_insert(c.start.saturating_sub(1));
                let gone = listens && now >= last.saturating_add(away);
                let out = self.watch.is_dropped(&m.key) || gone;
                if m.key != me && out {
                    news |= n.write_down(&self.key, What::Gone(m.key), now);
                }
            }
        }
        if news {
            self.keep(n.clone());
        }
        let (b, is) = (n.write(), (n.id(), n.head()));
        for v in &mut self.visitors {
            let (Some(_), Some(m)) = (&v.peer, &mut v.mate) else {
                continue;
            };
            for (w, _) in on.iter().filter(|w| w.1 != v.number) {
                m.wish(w);
            }
            if v.network != Some(is) {
                v.network = Some(is);
                m.network(&b);
            }
        }
    }

    /// "I am here, and follow that one."
    fn beat(&mut self, now: u64) {
        let c = &mut self.cluster;
        let Some(n) = &c.now else { return };
        if now < c.beaten + beat(n.wait()) && now >= c.beaten {
            return;
        }
        c.beaten = now;
        let follows = n.leader();
        let acts = c.acted.unwrap_or(NOBODY);
        self.board
            .to_far
            .push((None, Body::Pulse { follows, acts }));
        c.promised.retain(|_, p| now < p.1 + PROMISED);
    }

    /// What another directory says about the network. `false`: it is about something
    /// else.
    pub(super) fn hear_leading(&mut self, by: Id, b: &Body, now: u64) -> bool {
        let me = self.key.id();
        let c = &mut self.cluster;
        match b {
            Body::Pulse { acts, .. } => {
                if c.pulses.len() >= MOST && !c.pulses.contains_key(&by) {
                    c.pulses.clear();
                }
                let (at, acts) = (now, *acts);
                c.pulses.insert(by, Pulse { at, acts });
                c.heard_of(by, now);
            }
            Body::Order(o) => {
                // (Who leads may say that we do from now on; all else is told to him.)
                let may = |n: &Network| match o {
                    Order::Lead => n.leader() == by,
                    _ => n.leader() == me && n.is_called(&by).is_some(),
                };
                if c.now.as_ref().is_some_and(may) {
                    c.orders.push(*o);
                }
            }
            Body::MayName {
                number,
                pilot,
                name,
            } => {
                // (Also of one that has no place yet: while who leads is gone, it can't get
                // one.)
                if self.names_come_from(now) == Ok(None) {
                    let yes = self.may_name(pilot, name, now);
                    let number = *number;
                    let b = Body::Named { number, yes };
                    self.board.to_far.push((Some(by), b));
                }
            }
            Body::Named { number, yes } => {
                let leads = c.acting(&me, now) == Some(by);
                let all = self.naming.iter_mut();
                let mut all = all.filter(|n| leads && n.number == *number && n.asks_leader);
                if let Some(n) = all.next() {
                    (n.asks_leader, n.until) = (false, now);
                    n.refused = (!yes).then_some(super::NAME_TAKEN);
                }
                if leads {
                    self.leader_answers(by, true, now);
                }
            }
            Body::First { name, pilot } => {
                if c.acting(&me, now) == Some(by) {
                    self.people.prefer(name, pilot);
                }
            }
            _ => return false,
        }
        true
    }

    /// Is this name free, and is it his from now on? (By who leads.)
    pub(super) fn may_name(&mut self, pilot: &Id, name: &str, now: u64) -> bool {
        let low = super::low(name);
        let other = |p: &(Id, u64)| p.0 != *pilot && now < p.1 + PROMISED;
        if self.cluster.promised.get(&low).is_some_and(other) || self.is_free(name).is_err() {
            return false;
        }
        if self.cluster.promised.len() < 100_000 {
            self.cluster.promised.insert(low, (*pilot, now));
        }
        true
    }

    /// Who gives out names, if that isn't this directory. `Err`: nobody just now.
    pub(super) fn names_come_from(&self, now: u64) -> Result<Option<Id>, &'static str> {
        let (c, me) = (&self.cluster, self.key.id());
        let Some(n) = &c.now else {
            return Ok(None);
        };
        match c.acting(&me, now) {
            // It may have been off, and another one gave out names meanwhile: it has to
            // know those first.
            Some(k) if k == me => {
                let just = now.saturating_sub(c.start) < u64::from(n.wait());
                match n.members().len() > 1 && just && c.evened < c.start {
                    true => Err(LOOKS_AROUND),
                    false => Ok(None),
                }
            }
            Some(k) => Ok(Some(k)),
            None => Err(NOBODY_LEADS),
        }
    }

    /// Two pilots have one name (the network was cut in two): who leads says whose it
    /// is here.
    pub(super) fn say_who_is_first(&mut self, id: &Id) {
        // (Whoever gives them out.)
        let last = self.cluster.ticked;
        if self.names_come_from(last) != Ok(None) || self.cluster.now.is_none() {
            return;
        }
        let Some(name) = self.people.story(id).map(|s| s.face().name.clone()) else {
            return;
        };
        let all = self.people.all_named(&name);
        if let (Some(pilot), true) = (all.first().copied(), all.len() > 1) {
            self.board.to_far.push((None, Body::First { name, pilot }));
        }
    }

    /// From another directory: how the line is there, and who wants to be in it.
    pub(super) fn hear_network(&mut self, v: &mut Visitor) {
        let Some(m) = &mut v.mate else { return };
        let (all, wishes) = (
            std::mem::take(&mut m.networks),
            std::mem::take(&mut m.wishes),
        );
        if v.peer.is_none() {
            return;
        }
        for theirs in all.iter().filter_map(|b| Network::read(b)) {
            let Some(ours) = &self.cluster.now else {
                continue;
            };
            if ours.id() != theirs.id() {
                // (Each went its own way since they met.)
                v.link.close(OTHER);
                v.heard = 0;
            } else {
                self.compare(theirs);
            }
        }
        let room = MOST.saturating_sub(self.cluster.todo.len());
        let real = wishes.iter().filter_map(|b| Wish::read(b)).take(room);
        self.cluster.todo.extend(real.map(|w| (w, v.number)));
    }

    /// Does this one have all pilots we have, and we all of its, as far as we can see?
    fn has_the_same(&self, k: &Id, now: u64) -> bool {
        let peer = |v: &&Visitor| v.peer.as_ref().and_then(|p| p.key()) == Some(*k);
        let line = self
            .visitors
            .iter()
            .find(peer)
            .and_then(|v| v.mate.as_ref());
        line.is_none_or(|l| l.there.is_some_and(|t| now < t + SAME))
    }

    pub fn network(&self, now: u64) -> Option<Shown> {
        let c = &self.cluster;
        let n = c.now.as_ref()?;
        let me = self.key.id();
        let mut same = true;
        let line: Vec<InLine> = (n.members().iter())
            .map(|m| {
                let here = m.key == me;
                let there = here || c.is_there(&m.key, now);
                same &= here || !there || self.has_the_same(&m.key, now);
                InLine {
                    name: m.name.clone(),
                    here,
                    there,
                    bad: match self.watch.is_dropped(&m.key) {
                        true => Some(Bad::TwoFaced),
                        false => self.watch.is_bad(&m.key, now).then_some(Bad::Ignores),
                    },
                }
            })
            .collect();
        let first = line.first().is_some_and(|m| m.there);
        let acts = c.acting(&me, now);
        let health = Health {
            network: n.id(),
            test: n.is_test(),
            all: line.len() as u8,
            there: line.iter().filter(|m| m.there).count() as u8,
            same,
            leads: acts.is_some(),
        };
        let silent = c.silent(&n.leader(), now);
        let gone = (!first).then(|| Gone {
            by: match acts.filter(|k| *k != n.leader()) {
                Some(k) => Ok((n.is_called(&k).unwrap_or("?").to_owned(), k == me)),
                None => Err(u64::from(n.wait()).saturating_sub(silent)),
            },
            keeps: (c.lived(&self.watch) + u64::from(n.stay()) + SLACK).saturating_sub(now),
        });
        Some(Shown {
            short: n.short(),
            test: n.is_test(),
            line,
            health,
            wait: n.wait(),
            stay: n.stay(),
            gone,
            dead: c.dead.checked_sub(now).filter(|t| *t > 0),
            released: (n.released().iter())
                .filter_map(|k| Some(self.people.story(k)?.face().name.clone()))
                .collect(),
        })
    }
}
