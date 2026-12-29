//! The network this directory belongs to ([`crate::network`]).

use super::{Desk, Visitor};
use crate::network::{Member, Network, Wish};
use crate::people::People;
use crate::say::Card;
use net::directory::Health;
use net::player::Id;
use net::veil::{self, Lock};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const FILE: &str = "network.bin";
/// A wish to stand in the line is said again after so long, and passed on no
/// sooner.
const AGAIN: u64 = 60;
/// Whoever was heard of within this time is there (each says something every two
/// minutes).
const THERE: u64 = 360;
/// Both had the same so lately (it is looked at every two minutes).
const SAME: u64 = 300;
/// Wishes remembered.
const WISHES: usize = 200;

pub const OTHER: &str =
    "That directory belongs to another network than this one. Only one that is \
                         alone in its network can be pointed to another one.";

/// It called and is in another network: it knows ours now, and calls again.
const MOVING: &str = "That directory is in another network.";

pub struct Cluster {
    file: PathBuf,
    pub now: Option<Network>,
    /// There were pilots here before there were networks.
    old: bool,
    begin: bool,
    asked: u64,
    /// Whose wish was passed on, and when.
    wishes: HashMap<Id, u64>,
    /// To be passed on, and by which line each came.
    todo: Vec<(Wish, u64)>,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InLine {
    pub name: String,
    /// This very directory.
    pub here: bool,
    pub there: bool,
}

impl Cluster {
    pub fn open(dir: &Path, people: &People) -> Result<Cluster, String> {
        let file = dir.join(FILE);
        let now = match veil::read(&file, Lock::default()) {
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
            asked: 0,
            wishes: HashMap::new(),
            todo: Vec::new(),
        })
    }

    fn set(&mut self, n: Network) -> Result<(), String> {
        veil::write(&self.file, Lock::default(), &n.write())?;
        (self.now, self.asked) = (Some(n), 0);
        Ok(())
    }
}

impl Desk {
    /// A network of its own, for trying things out, unless it is in one.
    pub fn begin_test(&mut self) {
        self.cluster.begin = true;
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
                let mut n = n.clone();
                if n.take(theirs) {
                    self.cluster.set(n)?;
                }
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
            self.cluster.set(theirs)?;
        }
        Ok(())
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
            if let Err(e) = c.set(n) {
                self.log.push(format!("ERROR {e}"));
            }
        }
        (c.begin, c.old) = (false, c.old && c.now.is_none());
        let Some(mut n) = c.now.clone() else { return };
        let (me, name) = (self.key.id(), self.links.name().to_owned());
        let leads = n.leader() == me;
        let mut news = false;
        let called = net::directory::plain(&name, net::directory::MAX_NAME);
        if n.is_called(&me) != Some(called) {
            if leads {
                news = n.add(&self.key, &me, &name, now);
            } else if now >= c.asked + AGAIN || now < c.asked {
                c.asked = now;
                c.todo.push((Wish::new(&self.key, n.id(), &name, now), 0));
            }
        }
        let mut on = Vec::new();
        for (w, from) in std::mem::take(&mut c.todo) {
            if w.network != n.id() || n.is_called(&w.key).as_ref() == Some(&w.name) {
                continue;
            }
            if leads {
                news |= n.add(&self.key, &w.key, &w.name, now);
                continue;
            }
            let old = c
                .wishes
                .get(&w.key)
                .is_none_or(|t| now >= t + AGAIN / 2 || now < *t);
            if old {
                if c.wishes.len() >= WISHES {
                    c.wishes.clear();
                }
                c.wishes.insert(w.key, now);
                on.push((w, from));
            }
        }
        if news {
            if let Err(e) = c.set(n.clone()) {
                self.log.push(format!("ERROR {e}"));
            }
        }
        let b = n.write();
        for v in &mut self.visitors {
            let (Some(_), Some(m)) = (&v.peer, &mut v.mate) else {
                continue;
            };
            for (w, _) in on.iter().filter(|w| w.1 != v.number) {
                m.wish(w);
            }
            // (Who has it already says so when they meet.)
            let is = (n.id(), n.length());
            if v.network != Some(is) {
                v.network = Some(is);
                m.network(&b);
            }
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
        for b in all {
            let (Some(theirs), Some(n)) = (Network::read(&b), &self.cluster.now) else {
                continue;
            };
            let mut n = n.clone();
            if n.id() != theirs.id() {
                // (Each went its own way since they met.)
                v.link.close(OTHER);
                v.heard = 0;
            } else if n.take(theirs) {
                v.network = Some((n.id(), n.length()));
                if let Err(e) = self.cluster.set(n) {
                    self.log.push(format!("ERROR {e}"));
                }
            }
        }
        let room = WISHES.saturating_sub(self.cluster.todo.len());
        let real = wishes.iter().filter_map(|b| Wish::read(b)).take(room);
        self.cluster.todo.extend(real.map(|w| (w, v.number)));
    }

    /// Is this one there now? And does it have the same as we?
    fn is_there(&self, m: &Member, now: u64) -> (bool, bool) {
        let peer = |v: &&Visitor| v.peer.as_ref().is_some_and(|p| p.is(&m.key));
        let line = self
            .visitors
            .iter()
            .find(peer)
            .and_then(|v| v.mate.as_ref());
        match line {
            Some(l) => (true, l.same.is_some_and(|t| now < t + SAME)),
            None => (
                self.far.heard(&m.key).is_some_and(|t| now < t + THERE),
                true,
            ),
        }
    }

    pub fn network(&self, now: u64) -> Option<Shown> {
        let n = self.cluster.now.as_ref()?;
        let me = self.key.id();
        let mut same = true;
        let line: Vec<InLine> = (n.members().into_iter())
            .map(|m| {
                let here = m.key == me;
                let (there, equal) = if here {
                    (true, true)
                } else {
                    self.is_there(&m, now)
                };
                same &= !there || equal;
                InLine {
                    name: m.name,
                    here,
                    there,
                }
            })
            .collect();
        let health = Health {
            network: n.id(),
            test: n.is_test(),
            all: line.len() as u8,
            there: line.iter().filter(|m| m.there).count() as u8,
            same,
        };
        Some(Shown {
            short: n.short(),
            test: n.is_test(),
            line,
            health,
        })
    }
}
