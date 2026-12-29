//! The network this directory belongs to ([`crate::network`]), and who leads it.
//!
//! Nobody votes. Each directory says once in a while that it is there and whom it
//! follows ([`Body::Pulse`]), and each decides for itself: it follows somebody new
//! only if it doesn't hear the old leader any more either, or if that one follows,
//! too. Who led and was alone or off meanwhile gives way. If two lead, because the
//! network was cut in two, the one that stood before the other stays.

use super::{Desk, Visitor};
use crate::far::Body;
use crate::network::{Beside, Network, What, Wish, WAIT};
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
/// Clocks may differ so much here.
const SLACK: u64 = 120;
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
                                out is gone, and the next one takes over soon. Pilots that exist \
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
    /// Seconds until the next one takes over.
    Wait(u32),
}

#[derive(Clone, Copy)]
struct Pulse {
    at: u64,
    follows: Id,
    /// Since when it says that it leads itself.
    insists: u64,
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
    /// When any other directory was there last; and the times that none was.
    touched: u64,
    lone: Vec<(u64, u64)>,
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
    /// Seconds until the next one leads when the leader is gone; and how many of
    /// them are left now, if it is.
    pub wait: u32,
    pub left: Option<u64>,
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
    /// Who leads, for its owner; and whether that is as it should be.
    pub fn who_leads(&self) -> (String, bool) {
        let Some(left) = self.left else {
            return match self.line.first() {
                Some(m) if m.here => ("this one".into(), true),
                Some(m) => (format!("\"{}\"", m.name), true),
                None => ("nobody".into(), false),
            };
        };
        let after = match left {
            0..60 => "in a moment".into(),
            60..120 => "in 1 minute".into(),
            s => format!("in {} minutes", s / 60),
        };
        let t = format!("nobody now: the next one there takes over {after}");
        (t, false)
    }
}

impl Cluster {
    /// `last`: when this directory was on last, before now.
    pub fn open(dir: &Path, people: &People, last: u64, start: u64) -> Result<Cluster, String> {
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
            touched: last,
            lone: vec![(last, start)],
            parted: Vec::new(),
            orders: Vec::new(),
            bad: HashSet::new(),
            promised: HashMap::new(),
        })
    }

    fn set(&mut self, n: Network) -> Result<(), String> {
        veil::write(&self.file, Lock::default(), &n.write())?;
        // (Whoever follows is to know at once.)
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
        if now > self.touched + 3 * beat(self.wait()) {
            if self.lone.len() >= 50 {
                self.lone.remove(0);
            }
            self.lone.push((self.touched, now));
        }
        self.touched = now;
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

    /// Does this one say that it leads itself, now?
    fn insists(&self, k: &Id, now: u64) -> Option<u64> {
        let p = self.pulses.get(k).filter(|p| p.follows == *k)?;
        if self.bad.contains(k) {
            return None;
        }
        (now < p.at + 3 * beat(self.wait())).then(|| now.saturating_sub(p.insists))
    }

    /// Another line of our network: is it the one that counts?
    fn is_better(&self, theirs: &Network, me: &Id, now: u64) -> bool {
        let Some(ours) = &self.now else { return true };
        let p = match ours.beside(theirs) {
            Beside::Old => return false,
            Beside::New => return true,
            Beside::Parted(p) => p,
        };
        if self.bad.contains(&p.theirs) {
            return false;
        }
        // (Test networks: what an owner said last.)
        if ours.willed() != theirs.willed() {
            return theirs.willed() > ours.willed();
        }
        let beat = beat(ours.wait());
        if p.ours == *me {
            // We were off, or all alone, when it took over; or it stood before us.
            let slack = SLACK.min(u64::from(ours.wait()) / 2);
            let lone = |(from, to): &(u64, u64)| {
                from.saturating_sub(slack) <= p.since && p.since <= to + slack
            };
            if !p.theirs_is_older {
                // Or nobody follows us any more, whatever they have against us.
                let left = self.is_left_by_all(me, now);
                let stays = self.insists(&p.theirs, now).is_some_and(|t| t >= 3 * beat);
                return self.lone.iter().any(lone) || left && stays;
            }
            // It stood before us. (Not at once: it may be just back, and about to
            // give way itself.)
            return self.insists(&p.theirs, now).is_some_and(|t| t >= 2 * beat);
        }
        if p.theirs == *me {
            // (We gave way already.)
            return false;
        }
        let follows = self.pulses.get(&p.ours).map(|x| x.follows);
        if follows == Some(p.theirs) {
            return true;
        }
        if p.theirs_is_older {
            // It is back, and had time to give way.
            return self.insists(&p.theirs, now).is_some_and(|t| t >= 3 * beat);
        }
        // Ours is gone, or follows somebody else, too; and that one leads right now.
        let follows = follows.is_some_and(|f| f != p.ours);
        let gone = self.silent(&p.ours, now) >= 3 * beat;
        let seconded = self.is_seconded(ours, &p.theirs, me, now);
        (follows || gone || seconded) && self.insists(&p.theirs, now).is_some()
    }

    /// Whom each follows, of those that are there.
    fn follows(&self, k: &Id, now: u64) -> Option<Id> {
        let p = self.pulses.get(k)?;
        (now < p.at + 3 * beat(self.wait())).then_some(p.follows)
    }

    fn is_left_by_all(&self, me: &Id, now: u64) -> bool {
        let n = self.now.iter().flat_map(|n| n.members());
        let mut all = n
            .filter(|m| m.key != *me)
            .map(|m| self.follows(&m.key, now));
        let mut all = all.by_ref().flatten().peekable();
        all.peek().is_some() && all.all(|f| f != *me)
    }

    /// Both that stand next behind our leader follow that one. (If we are one of
    /// them, it is ours to say.)
    fn is_seconded(&self, ours: &Network, by: &Id, me: &Id, now: u64) -> bool {
        let next = ours.members().iter().skip(1).take(2);
        let next: Vec<Id> = next.map(|m| m.key).collect();
        next.len() == 2
            && !next.contains(me)
            && next.iter().all(|k| self.follows(k, now) == Some(*by))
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
    pub(super) fn meet_network(
        &mut self,
        card: &Card,
        chosen: bool,
        now: u64,
    ) -> Result<(), String> {
        let Some(b) = &card.network else {
            // (It takes ours, or both wait for one.)
            return Ok(());
        };
        let theirs = Network::read(b).ok_or("That directory's network isn't real.")?;
        let ours = self.key.id();
        let takes = match &mut self.cluster.now {
            None => true,
            Some(n) if n.id() == theirs.id() => {
                self.compare(theirs, now);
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
    fn compare(&mut self, theirs: Network, now: u64) {
        let me = self.key.id();
        let c = &mut self.cluster;
        let was = c.now.as_ref().map(Network::leader);
        let leader = theirs.leader();
        c.parted.retain(|n| n.leader() != leader);
        if c.is_better(&theirs, &me, now) {
            if was != Some(leader) {
                let name = theirs.is_called(&leader).unwrap_or("?").to_owned();
                self.log.push(match was == Some(me) {
                    true => {
                        format!("\"{name}\" leads now: this one was away, and stands behind it")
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
            self.compare(n, now);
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
        let c = &mut self.cluster;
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

    /// Is the leader gone, and are we the next? Or did an owner say something?
    fn see_to_leading(&mut self, now: u64) {
        let me = self.key.id();
        for o in std::mem::take(&mut self.cluster.orders) {
            let Some(mut n) = self.cluster.now.clone().filter(Network::is_test) else {
                self.log
                    .push("ERROR that can only be done in a test network".into());
                continue;
            };
            let (what, said) = match o {
                Order::Lead if n.leader() == me => continue,
                Order::Lead => (What::Leads(me, true), "this directory leads now".into()),
                Order::Wait(s) => (
                    What::Wait(s),
                    format!("the next one takes over after {s} s"),
                ),
            };
            // (After whatever an owner said before, by a clock that was ahead.)
            let at = now.max(n.willed().saturating_add(1));
            if n.write_down(&self.key, what, at) {
                self.log.push(format!("{said}, as its owner wants"));
                self.keep(n);
            } else {
                self.log.push(
                    "ERROR only the directory that leads can do that (or this one has no place \
                     in the line yet)"
                        .into(),
                );
            }
        }
        let c = &self.cluster;
        let Some(n) = &c.now else { return };
        let (leader, wait) = (n.leader(), u64::from(n.wait()));
        if leader == me || c.silent(&leader, now) < wait {
            return;
        }
        // The first one behind it that is there.
        let next = n.members()[1..].iter();
        let mut next = next.filter(|m| m.key == me || c.is_there(&m.key, now));
        if next.next().is_none_or(|m| m.key != me) {
            return;
        }
        let mut n = n.clone();
        if n.write_down(&self.key, What::Leads(me, false), now) {
            self.log
                .push("the directory that led is gone: this one leads now".into());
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
            for m in n.members().to_vec() {
                // (Not heard of since we listen: then it isn't there.)
                let last = *c.seen.entry(m.key).or_insert(c.start.saturating_sub(1));
                let out = self.watch.is_dropped(&m.key) || now >= last.saturating_add(AWAY);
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
        self.board.to_far.push((None, Body::Pulse { follows }));
        c.promised.retain(|_, p| now < p.1 + PROMISED);
    }

    /// What another directory says about the network. `false`: it is about something
    /// else.
    pub(super) fn hear_leading(&mut self, by: Id, b: &Body, now: u64) -> bool {
        let me = self.key.id();
        let c = &mut self.cluster;
        match b {
            Body::Pulse { follows } => {
                if c.pulses.len() >= MOST && !c.pulses.contains_key(&by) {
                    c.pulses.clear();
                }
                let lately = now.saturating_sub(3 * beat(c.wait()));
                let was = c.pulses.get(&by);
                let was = was.filter(|p| p.at > lately && p.follows == *follows);
                let insists = was.map_or(now, |p| p.insists);
                let p = Pulse {
                    at: now,
                    follows: *follows,
                    insists,
                };
                c.pulses.insert(by, p);
                c.heard_of(by, now);
            }
            Body::MayName {
                number,
                pilot,
                name,
            } => {
                let member = |n: &Network| n.leader() == me && n.is_called(&by).is_some();
                if c.now.as_ref().is_some_and(member) {
                    let yes = self.may_name(pilot, name, now);
                    let number = *number;
                    let b = Body::Named { number, yes };
                    self.board.to_far.push((Some(by), b));
                }
            }
            Body::Named { number, yes } => {
                let leads = c.now.as_ref().is_some_and(|n| n.leader() == by);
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
                if c.now.as_ref().is_some_and(|n| n.leader() == by) {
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
        let c = &self.cluster;
        let leader = c.now.as_ref().map(Network::leader);
        // It led when it was switched off. Perhaps somebody else does now: names given
        // here and there would clash.
        let others = c.now.as_ref().map_or(0, |n| n.members().len()) > 1;
        let just = now.saturating_sub(c.start) < u64::from(c.wait());
        if others && just && c.touched < c.start {
            return Err(LOOKS_AROUND);
        }
        match leader.filter(|l| *l != self.key.id()) {
            None => Ok(None),
            // (Just started, or the line is down for a moment: it may come.)
            Some(l) if c.silent(&l, now) < 3 * beat(c.wait()) => Ok(Some(l)),
            Some(_) => Err(NOBODY_LEADS),
        }
    }

    /// Two pilots have one name (the network was cut in two): who leads says whose it
    /// is here.
    pub(super) fn say_who_is_first(&mut self, id: &Id) {
        let leads = |n: &Network| n.leader() == self.key.id();
        if !self.cluster.now.as_ref().is_some_and(leads) {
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
    pub(super) fn hear_network(&mut self, v: &mut Visitor, now: u64) {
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
                self.compare(theirs, now);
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
        let leads = line.first().is_some_and(|m| m.there);
        let health = Health {
            network: n.id(),
            test: n.is_test(),
            all: line.len() as u8,
            there: line.iter().filter(|m| m.there).count() as u8,
            same,
            leads,
        };
        let left = u64::from(n.wait()).saturating_sub(c.silent(&n.leader(), now));
        Some(Shown {
            short: n.short(),
            test: n.is_test(),
            line,
            health,
            wait: n.wait(),
            left: (!leads).then_some(left),
        })
    }
}
