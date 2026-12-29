//! Whoever leads is watched by all others.
//!
//! Every minute it signs a short sum of all pilots it has, and in each it names the
//! one before ([`Sum`]). If it tells one directory this and another that, the two
//! papers side by side prove it, whoever shows them: nobody has to be believed. That
//! directory is dropped, by each program for itself. And if something the others have
//! doesn't get into its sums, though it is there, it counts as gone.
//!
//! These papers also show that who leads was there. Its own word doesn't count for
//! that: another directory has to say that it heard it then ([`Body::Heard`]). One does,
//! several times in the week after which it would lose its place.

use super::{Desk, Visitor};
use crate::book::Hash;
use crate::far::{Body, Far};
use crate::say::{Say, Tell};
use net::msg::{R, W};
use net::player::Id;
use net::veil::{self, Lock};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

const PROOFS: &str = "proofs.bin";
const SIGNED: &str = "signed.txt";
const LIFE: &str = "life.bin";
/// So often in the time after which who leads would lose its place somebody says that it
/// was there; and what is kept of that, of each.
const OFTEN: u64 = 8;
const LIVES: usize = 16;
/// Clocks that differ by more than this are wrong.
const CLOCKS: u64 = 3600;
/// Sums kept of each, and directories they are kept of.
const KEPT: usize = 30;
const MOST: usize = 50;
/// Seconds between two sums.
const EVERY: u64 = 60;
/// So long something may be missing in the leader's sums.
const IGNORED: u64 = 600;
/// A test network with a shorter waiting time isn't quicker than this.
const SOONEST: u64 = 180;
/// Who ignored something isn't followed for so long; and nobody else is blamed for
/// it meanwhile.
const BLAMED: u64 = 24 * 3600;

pub const TWO_FACED: &str = "It said two different things at the same moment, with its own \
                             signature under both. The network doesn't take it any more.";

/// What who leads says of its pilots, once a minute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sum {
    pub network: Id,
    /// Since 1970.
    pub minute: u64,
    /// The minute of its sum before this one, and what that was. (0: it was just
    /// started.)
    pub before: (u64, Hash),
    /// Short sums of its 256 heaps of pilots.
    pub heaps: Vec<[u8; 8]>,
}

impl Sum {
    pub fn write(&self, w: W) -> W {
        let w = w.raw(&self.network).u64(self.minute).u64(self.before.0);
        w.raw(&self.before.1).list(&self.heaps, |w, h| w.raw(h))
    }

    pub fn read(r: &mut R) -> Option<Sum> {
        Some(Sum {
            network: r.take()?,
            minute: r.u64()?,
            before: (r.u64()?, r.take()?),
            heaps: r.list(|r| r.take()).filter(|h| h.len() == 256)?,
        })
    }

    fn hash(&self) -> Hash {
        net::cert::sha256(&self.write(W(Vec::new())).0)
    }

    /// Both can't be true.
    fn contradicts(&self, o: &Sum) -> bool {
        let breaks = |a: &Sum, b: &Sum| b.before.0 == a.minute && b.before.1 != a.hash();
        self.network == o.network
            && (self.minute == o.minute && self != o || breaks(self, o) || breaks(o, self))
    }
}

/// Whom these two papers convict, if they do.
pub fn proves(a: &[u8], b: &[u8]) -> Option<Id> {
    let (a, b) = (Far::decode(a)?, Far::decode(b)?);
    let (Body::Sum(x), Body::Sum(y)) = (a.body()?, b.body()?) else {
        return None;
    };
    (a.origin == b.origin && x.contradicts(&y)).then_some(a.origin)
}

fn often(long: u64) -> u64 {
    (long / OFTEN).max(EVERY / 2)
}

/// Who says there whom it heard, and when that was. (Not that it was there itself.)
fn was_heard(f: &Far) -> Option<(Id, Id, u64)> {
    let Body::Heard(p) = f.body()? else {
        return None;
    };
    let p = Far::decode(&p)?;
    let Body::Sum(s) = p.body()? else { return None };
    (p.origin != f.origin).then_some((f.origin, p.origin, s.minute * EVERY))
}

type Papers = (Vec<u8>, Vec<u8>);

pub struct Watch {
    dir: PathBuf,
    /// The newest of each, as it came.
    sums: HashMap<Id, VecDeque<(Sum, Vec<u8>)>>,
    /// Who said two things, and what shows it.
    proofs: HashMap<Id, Papers>,
    /// Who left something out, and when that was noticed.
    ignores: HashMap<Id, u64>,
    /// When each that led was heard, by somebody else, and what shows it.
    lives: HashMap<Id, Vec<(u64, Vec<u8>)>>,
    /// Heaps in which the leader (whose?) had the same as we; and since when it
    /// lacks something that came after that (0: nothing).
    of: Id,
    equal: Vec<bool>,
    lacks: Vec<u64>,
    /// Since when it doesn't answer about names.
    mute: Option<u64>,
    /// Our own last one, and the last minute we ever signed.
    last: (u64, Hash),
    signed: u64,
    /// For tests: it doesn't take anything in any more.
    #[cfg(test)]
    pub(super) deaf: bool,
}

impl Watch {
    pub fn open(dir: &Path) -> Watch {
        let b = veil::read(&dir.join(PROOFS), Lock::default()).unwrap_or_default();
        let all = R(&b).list(|r| Some((r.bytes(10_000)?, r.bytes(10_000)?)));
        let all = all.unwrap_or_default().into_iter();
        let signed = veil::read_text(&dir.join(SIGNED), Lock::default()).unwrap_or_default();
        let b = veil::read(&dir.join(LIFE), Lock::default()).unwrap_or_default();
        let mut lives: HashMap<Id, Vec<_>> = HashMap::new();
        for p in R(&b).list(|r| r.bytes(10_000)).unwrap_or_default() {
            if let Some((_, who, at)) = Far::decode(&p).and_then(|f| was_heard(&f)) {
                lives.entry(who).or_default().push((at, p));
            }
        }
        Watch {
            lives,
            dir: dir.to_owned(),
            sums: HashMap::new(),
            proofs: all.filter_map(|p| Some((proves(&p.0, &p.1)?, p))).collect(),
            ignores: HashMap::new(),
            of: [0; 32],
            equal: vec![false; 256],
            lacks: vec![0; 256],
            mute: None,
            last: (0, [0; 32]),
            signed: signed.trim().parse().unwrap_or(0),
            #[cfg(test)]
            deaf: false,
        }
    }

    /// With another key.
    pub(super) fn begin_anew(&mut self) {
        self.last = (0, [0; 32]);
        self.sums.clear();
        self.ignores.clear();
    }

    /// Somebody heard this one then, or not so long before, or after it.
    pub fn was_there(&self, k: &Id, then: u64, long: u64) -> bool {
        let mut all = self.lives.get(k).into_iter().flatten();
        all.any(|l| l.0 + long > then)
    }

    /// The last time somebody did (0: never).
    pub fn lived(&self, k: &Id) -> u64 {
        let all = self.lives.get(k).into_iter().flatten();
        all.map(|l| l.0).max().unwrap_or(0)
    }

    /// `false`: that is known, near enough.
    fn add_life(&mut self, who: Id, at: u64, paper: Vec<u8>, long: u64) -> bool {
        if self.lives.len() >= MOST && !self.lives.contains_key(&who) {
            return false;
        }
        let all = self.lives.entry(who).or_default();
        let near = |l: &(u64, Vec<u8>)| l.0.abs_diff(at) < often(long);
        let oldest = all.iter().map(|l| l.0).min().unwrap_or(0);
        if all.iter().any(near) || all.len() >= LIVES && at < oldest {
            return false;
        }
        all.push((at, paper));
        all.sort_by_key(|l| l.0);
        if all.len() > LIVES {
            all.remove(0);
        }
        let all: Vec<&Vec<u8>> = self.lives.values().flatten().map(|l| &l.1).collect();
        let w = W(Vec::new()).list(&all, |w, p| w.bytes(p));
        let _ = veil::write(&self.dir.join(LIFE), Lock::default(), &w.0);
        true
    }

    pub fn is_dropped(&self, k: &Id) -> bool {
        self.proofs.contains_key(k)
    }

    /// It isn't followed, whatever it says.
    pub fn is_bad(&self, k: &Id, now: u64) -> bool {
        let lately = |t: &u64| now < *t + BLAMED;
        self.is_dropped(k) || self.ignores.get(k).is_some_and(lately)
    }

    fn save(&self) {
        let all: Vec<&Papers> = self.proofs.values().collect();
        let w = W(Vec::new()).list(&all, |w, p| w.bytes(&p.0).bytes(&p.1));
        let _ = veil::write(&self.dir.join(PROOFS), Lock::default(), &w.0);
    }

    /// Of somebody in the line: what it contradicts, if it does.
    fn hear(&mut self, by: Id, sum: &Sum, paper: &[u8]) -> Option<Vec<u8>> {
        if self.sums.len() >= MOST && !self.sums.contains_key(&by) {
            self.sums.clear();
        }
        let had = self.sums.entry(by).or_default();
        if had.iter().any(|h| h.0 == *sum) {
            return None;
        }
        let other = had.iter().find(|h| h.0.contradicts(sum));
        let other = other.map(|h| h.1.clone());
        if had.len() >= KEPT {
            had.pop_front();
        }
        had.push_back((sum.clone(), paper.to_vec()));
        other
    }

    /// Something new of a pilot in this heap is here.
    fn changed(&mut self, heap: u8, now: u64) {
        let i = usize::from(heap);
        if self.equal[i] && self.lacks[i] == 0 {
            self.lacks[i] = now;
        }
    }

    /// The leader's newest sum beside our own: since when does it lack something?
    fn compare(&mut self, by: Id, sum: &Sum, ours: &[[u8; 8]]) -> Option<u64> {
        if self.of != by {
            self.of = by;
            self.equal.fill(false);
            self.lacks.fill(0);
        }
        for (i, h) in sum.heaps.iter().enumerate() {
            if *h == ours[i] {
                (self.equal[i], self.lacks[i]) = (true, 0);
            } else if self.lacks[i] == 0 {
                // (It has something we lack.)
                self.equal[i] = false;
            }
        }
        self.lacks.iter().copied().filter(|t| *t > 0).min()
    }
}

impl Desk {
    fn heaps(&self) -> Vec<[u8; 8]> {
        let short = |s: &[u8; 16]| s[..8].try_into().expect("8 of 16");
        self.people.sums(true).iter().map(short).collect()
    }

    /// Our own sum, if we lead. (Each minute once, whatever happens: also after a
    /// restart, or with a clock that was put back.)
    pub(super) fn see_to_sums(&mut self, now: u64) {
        let minute = now / EVERY;
        let me = self.key.id();
        let leads = self.cluster.now.as_ref().filter(|n| n.leader() == me);
        let Some(network) = leads.map(|n| n.id()) else {
            return;
        };
        if minute <= self.watch.signed || now < self.cluster.start + EVERY {
            return;
        }
        let at = self.watch.dir.join(SIGNED);
        if veil::write(&at, Lock::default(), minute.to_string().as_bytes()).is_err() {
            return;
        }
        let sum = Sum {
            network,
            minute,
            before: self.watch.last,
            heaps: self.heaps(),
        };
        (self.watch.last, self.watch.signed) = ((minute, sum.hash()), minute);
        self.board.to_far.push((None, Body::Sum(Box::new(sum))));
    }

    pub(super) fn is_new_here(&mut self, id: &Id, now: u64) {
        self.watch.changed(id[0], now);
    }

    /// Whatever number it has: a second one with the same number is what is looked
    /// for. `false`: it isn't of who leads.
    pub(super) fn hear_sum(&mut self, f: &Far, sum: &Sum, now: u64) {
        let n = self.cluster.now.as_ref();
        let Some(n) = n.filter(|n| n.id() == sum.network && n.is_called(&f.origin).is_some())
        else {
            return;
        };
        let leads = n.leader() == f.origin;
        let paper = f.encode();
        let newest = (self.watch.sums.get(&f.origin))
            .is_none_or(|h| h.iter().all(|h| h.0.minute < sum.minute));
        if let Some(other) = self.watch.hear(f.origin, sum, &paper) {
            self.convict((other, paper));
            return;
        }
        if !leads || !newest {
            return;
        }
        // One of us writes down once in a while that it was there.
        let (at, long) = (sum.minute * EVERY, u64::from(n.stay()));
        let me = self.key.id();
        if n.is_called(&me).is_some() && at.abs_diff(now) < CLOCKS {
            let near = |l: &(u64, Vec<u8>)| l.0.abs_diff(at) < often(long);
            let known = self.watch.lives.get(&f.origin);
            if !known.is_some_and(|l| l.iter().any(near)) {
                let said = Far::new(&self.key, None, 0, &Body::Heard(paper));
                self.hear_life(&said);
                self.passing.push((said, 0));
            }
        }
        if self.watch.is_bad(&f.origin, now) {
            return;
        }
        let ours = self.heaps();
        let lacks = self.watch.compare(f.origin, sum, &ours);
        let most = u64::from(self.wait_here()).clamp(SOONEST, IGNORED);
        if lacks.is_some_and(|t| now >= t + most) {
            self.blame(f.origin, "leaves out what others brought", now);
        }
    }

    /// Somebody heard who led. `false`: nothing new.
    pub(super) fn hear_life(&mut self, f: &Far) -> bool {
        let Some(n) = &self.cluster.now else {
            return false;
        };
        let Some((by, who, at)) = was_heard(f) else {
            return false;
        };
        let (known, long) = (|k: &Id| n.is_called(k).is_some(), u64::from(n.stay()));
        known(&by) && known(&who) && self.watch.add_life(who, at, f.encode(), long)
    }

    fn wait_here(&self) -> u32 {
        self.cluster.now.as_ref().map_or(900, |n| n.wait())
    }

    /// The leader is there, but doesn't do its work.
    fn blame(&mut self, k: Id, why: &str, now: u64) {
        let w = &mut self.watch;
        // (Not one after another: then the fault may be ours.)
        if w.ignores.values().any(|t| now < *t + BLAMED) {
            return;
        }
        w.ignores.insert(k, now);
        w.mute = None;
        let n = self.cluster.now.as_ref();
        let name = n.and_then(|n| n.is_called(&k)).unwrap_or("?");
        self.log.push(format!(
            "\"{name}\" is there, but {why}: it isn't asked for a day"
        ));
    }

    /// It was asked for a name and said nothing, though it is there; or it answered.
    pub(super) fn leader_answers(&mut self, leader: Id, answers: bool, now: u64) {
        if answers {
            self.watch.mute = None;
            return;
        }
        let since = *self.watch.mute.get_or_insert(now);
        let most = u64::from(self.wait_here()).clamp(SOONEST, IGNORED);
        if now >= since + most {
            self.blame(leader, "doesn't answer about new names", now);
        }
    }

    /// Two papers that can't both be true.
    pub(super) fn convict(&mut self, p: Papers) {
        let Some(k) = proves(&p.0, &p.1) else { return };
        let n = self.cluster.now.as_ref();
        let Some(name) = n.and_then(|n| n.is_called(&k)) else {
            return;
        };
        if self.watch.is_dropped(&k) || self.watch.proofs.len() >= MOST {
            return;
        }
        let name = match k == self.key.id() {
            true => "This directory".to_owned(),
            false => format!("The directory \"{name}\""),
        };
        self.log.push(format!(
            "ERROR {name} said two different things with its signature under both: it is dropped"
        ));
        let b = Body::Proof(p.0.clone(), p.1.clone());
        self.watch.proofs.insert(k, p);
        self.watch.save();
        self.board.to_far.push((None, b));
        if k == self.key.id() {
            return;
        }
        for mut v in std::mem::take(&mut self.visitors) {
            if v.peer.as_ref().is_some_and(|p| p.key() == Some(k)) {
                self.show_it_out(&mut v, &k);
                v.link.close(TWO_FACED);
                v.heard = 0;
            }
            self.visitors.push(v);
        }
    }

    /// Its owner is to know why.
    pub(super) fn show_it_out(&self, v: &mut Visitor, k: &Id) {
        let Some(p) = self.watch.proofs.get(k) else {
            return;
        };
        let b = Body::Proof(p.0.clone(), p.1.clone());
        let f = Far::new(&self.key, None, 0, &b).encode();
        let b = crate::swap::Say::Far(f).encode();
        let called = v.peer.as_ref().is_some_and(super::links::Peer::we_called);
        v.link.send(
            true,
            match called {
                true => Say::Swap(b).encode(),
                false => Tell::Swap(b).encode(),
            },
        );
    }

    /// Two that just met show each other what they have: perhaps they were told
    /// different things.
    pub(super) fn show_papers(&self, v: &mut Visitor) {
        let Some(m) = &mut v.mate else { return };
        for s in self.watch.sums.values().flatten() {
            m.far(s.1.clone());
        }
        for l in self.watch.lives.values().flatten() {
            m.far(l.1.clone());
        }
        for p in self.watch.proofs.values() {
            let b = Body::Proof(p.0.clone(), p.1.clone());
            m.far(Far::new(&self.key, None, 0, &b).encode());
        }
    }
}
