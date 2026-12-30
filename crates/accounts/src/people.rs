//! All pilots one directory, zone or game knows: their stories
//! ([`crate::story`]), what their passwords are proven with, and who has
//! which name here.

use crate::book::{Deed, MAX_ENTRY, MOST_DEVICES};
use crate::desk::effort_for;
use crate::lock::worked;
use crate::say::Secret;
use crate::story::{Asked, Face, Step, Story, Told, Took};
use crate::talk::BoxKey;
use net::cert::sha256;
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, Proof};
use net::veil::{Growing, Lock};
use std::collections::HashMap;
use std::path::Path;

/// Longest upload and locked key (both far shorter).
const MOST_SECRET: usize = 1024;

/// What a password is proven with, in the hand of the master key it opens:
/// so nobody can put another in its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    pub master: Id,
    pub secret: Secret,
    sig: Proof,
}

fn sealed_words(pilot: &Id, s: &Secret) -> Vec<u8> {
    let w = W(b"subspace-eternal: my password is proven with this\0".to_vec());
    let w = w.raw(pilot).bytes(&s.upload).bytes(&s.locked);
    w.u8(u8::from(s.coded)).0
}

impl Sealed {
    /// Where none is needed.
    pub(crate) fn nothing() -> Sealed {
        Sealed {
            master: [0; 32],
            secret: Secret {
                upload: Vec::new(),
                locked: Vec::new(),
                coded: false,
            },
            sig: [0; 64],
        }
    }

    /// That there is one, but not what is in it.
    pub fn husk(&self) -> Sealed {
        Sealed {
            master: self.master,
            secret: Secret {
                upload: Vec::new(),
                locked: Vec::new(),
                coded: self.secret.coded,
            },
            sig: [0; 64],
        }
    }

    pub fn new(pilot: &Id, master: &Key, secret: Secret) -> Sealed {
        Sealed {
            master: master.id(),
            sig: master.sign_words(&sealed_words(pilot, &secret)),
            secret,
        }
    }

    pub fn is_real(&self, pilot: &Id) -> bool {
        signed_words(&self.master, &sealed_words(pilot, &self.secret), &self.sig)
    }

    pub fn write(&self, w: W) -> W {
        let w = w.raw(&self.master).bytes(&self.secret.upload);
        (w.bytes(&self.secret.locked).u8(u8::from(self.secret.coded))).raw(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<Sealed> {
        Some(Sealed {
            master: r.take()?,
            secret: Secret {
                upload: r.bytes(MOST_SECRET)?,
                locked: r.bytes(MOST_SECRET)?,
                coded: r.flag()?,
            },
            sig: r.take()?,
        })
    }

    /// Nobody signed it: from before.
    pub fn bare(master: Id, secret: Secret) -> Sealed {
        Sealed {
            master,
            secret,
            sig: [0; 64],
        }
    }

    fn hash(&self) -> [u8; 32] {
        sha256(&self.write(W(Vec::new())).0)
    }
}

/// How long somebody played in the zones of one directory, in its hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Played {
    pub by: Id,
    pub seconds: u64,
    /// Since when he was known there.
    pub first: u64,
    /// When it was said, by that directory's clock.
    pub at: u64,
    sig: Proof,
}

fn played_words(pilot: &Id, seconds: u64, first: u64, at: u64) -> Vec<u8> {
    let w = W(b"subspace-eternal: so long he played here\0".to_vec());
    w.raw(pilot).u64(seconds).u64(first).u64(at).0
}

impl Played {
    pub fn new(by: &Key, pilot: &Id, seconds: u64, first: u64, at: u64) -> Played {
        Played {
            by: by.id(),
            seconds,
            first,
            at,
            sig: by.sign_words(&played_words(pilot, seconds, first, at)),
        }
    }

    fn is_real(&self, pilot: &Id) -> bool {
        signed_words(
            &self.by,
            &played_words(pilot, self.seconds, self.first, self.at),
            &self.sig,
        )
    }

    pub fn write(&self, w: W) -> W {
        (w.raw(&self.by).u64(self.seconds))
            .u64(self.first)
            .u64(self.at)
            .raw(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<Played> {
        Some(Played {
            by: r.take()?,
            seconds: r.u64()?,
            first: r.u64()?,
            at: r.u64()?,
            sig: r.take()?,
        })
    }
}

/// Directories one pilot's time played is kept of; and of all pilots.
const MOST_PLAYED: usize = 32;
const MOST_TIMES: usize = 500;

const NO_WORK: &str = "The work for that pilot's name wasn't done.";

fn begins_with_work(t: &Told) -> bool {
    t.steps.first().is_some_and(|s| match &s.signed.deed {
        Deed::Register { name, .. } => worked(&effort_for(&t.mark, &s.signed.pilot, name), t.work),
        _ => false,
    })
}

/// Whether somebody really has this name ([`People::proof_of_name`]).
pub fn has_name(proof: &[u8], name: &str, now: u64) -> bool {
    let mut r = R(proof);
    let Some(t) = Told::read(&mut r).filter(|t| r.0.is_empty() && begins_with_work(t)) else {
        return false;
    };
    let Ok((s, _)) = t.story(now) else {
        return false;
    };
    let f = s.face();
    low(&f.name) == low(name) || f.before.iter().any(|n| low(n) == low(name))
}

/// Everything about one pilot that directories hand each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parcel {
    pub told: Told,
    pub sealed: Vec<Sealed>,
    /// What letters to his computers are locked with.
    pub boxes: Vec<BoxKey>,
    pub played: Vec<Played>,
}

/// Sealed things of one pilot at most: one for each password that counts or
/// is asked for.
const MOST_SEALED: usize = 24;

impl Parcel {
    pub fn write(&self) -> Vec<u8> {
        let w = W(Vec::new()).list(&self.sealed, |w, s| s.write(w));
        let w = w.list(&self.boxes, |w, b| b.write(w));
        let w = w.list(&self.played, |w, p| p.write(w));
        self.told.write(w).0
    }

    pub fn read(b: &[u8]) -> Option<Parcel> {
        let mut r = R(b);
        let sealed = r.list(Sealed::read).filter(|s| s.len() <= MOST_SEALED)?;
        let boxes = r.list(BoxKey::read).filter(|b| b.len() <= MOST_DEVICES)?;
        let played = r.list(Played::read).filter(|p| p.len() <= MOST_PLAYED)?;
        let told = Told::read(&mut r)?;
        r.0.is_empty().then_some(Parcel {
            told,
            sealed,
            boxes,
            played,
        })
    }

    /// Only his story.
    pub fn only(told: Told) -> Parcel {
        Parcel {
            told,
            sealed: Vec::new(),
            boxes: Vec::new(),
            played: Vec::new(),
        }
    }

    pub fn id(&self) -> Option<Id> {
        self.told.steps.first().map(|s| s.signed.pilot)
    }
}

#[derive(Clone, Debug)]
struct One {
    story: Story,
    sealed: Vec<Sealed>,
    boxes: Vec<BoxKey>,
    played: Vec<Played>,
}

impl One {
    /// Whether this password matters: it counts, or may one day.
    fn matters(f: &Face, master: &Id) -> bool {
        let asks = |o: &Asked| match &o.deed {
            Deed::Ask { master: m, .. } => m == master,
            _ => false,
        };
        f.master == *master || f.open.iter().any(asks)
    }

    /// The same wherever the same is known of him. `sealed`: with what his
    /// passwords are proven with, which only directories tell each other.
    fn print(&self, sealed: bool) -> [u8; 16] {
        let f = self.story.face();
        let mut all = f.last.to_vec();
        all.push(u8::from(self.story.has_work()));
        let some = self.sealed.iter().filter(|_| sealed);
        let mut s: Vec<_> = some.map(Sealed::hash).collect();
        s.sort();
        all.extend(s.concat());
        let mut b: Vec<_> = self
            .boxes
            .iter()
            .map(|b| b.write(W(Vec::new())).0)
            .collect();
        b.sort();
        all.extend(b.concat());
        // (Not the time played: of that each keeps what it can.)
        let h = sha256(&[&f.id[..], &all].concat());
        h[..16].try_into().expect("16 of 32")
    }
}

/// How long ago stories may have been known, by somebody whose word counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// What he says of times is nothing to us: all is seen now.
    None,
    /// His word counts for pilots we never heard of, and for what happened
    /// between these two moments, when we were switched off.
    Good { from: u64, to: u64 },
}

/// What came of a parcel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// Something of him is new here: others may want it.
    pub news: bool,
    pub took: Took,
}

/// 256 heaps, by the first byte of the pilots' ids.
pub type Sums = Vec<[u8; 16]>;

#[derive(Debug)]
pub struct People {
    all: HashMap<Id, One>,
    /// Who has or had a name, in the order it was first known here.
    names: HashMap<String, Vec<Id>>,
    /// Every computer that is or was somebody's.
    computers: HashMap<Id, Vec<Id>>,
    /// With and without what passwords are proven with ([`One::print`]).
    sums: Sums,
    bare: Sums,
    pub squads: crate::squads::Squads,
    file: Option<Growing>,
    /// It couldn't be written: nothing is taken any more.
    pub broken: Option<String>,
    /// This computer's clock is wrong, or another's: no request counts.
    pub doubt: bool,
    /// Directories whose word on time played goes before strangers', and how
    /// far. (Of so many only the time of [`MOST_PLAYED`] is kept.)
    pub near: HashMap<Id, u8>,
    /// The group whose names go before others' here: of our directory now.
    /// (One that was replaced has no say; owner, 2026-12-28.)
    pub home: Option<Id>,
    /// Of several with one name, whose it is, as the directory that leads said.
    first: HashMap<String, Id>,
    /// They keep nobody from their name (an owner said so, in a test network).
    pub released: Vec<Id>,
    /// Groups of which somebody is here.
    marks: std::collections::HashSet<Id>,
}

const BEGIN: u8 = 1;
const STEP: u8 = 2;
const CUT: u8 = 3;
const WORK: u8 = 4;
const SEALED: u8 = 5;
const BOX: u8 = 6;
const PLAYED: u8 = 7;

/// Writes the file anew without what passwords are proven with.
fn strip(path: &Path) -> std::io::Result<()> {
    let (file, found) =
        Growing::open(path, Lock::default(), Some(&path.with_extension("damaged")))?;
    drop(file);
    let tmp = path.with_extension("new");
    let _ = std::fs::remove_file(&tmp);
    let (mut new, _) = Growing::open(&tmp, Lock::default(), None)?;
    for piece in &found.pieces {
        let mut r = R(piece);
        let mut out = Vec::new();
        while let Some(one) = (!r.0.is_empty())
            .then(|| r.bytes(usize::from(u16::MAX)))
            .flatten()
        {
            if one.first() != Some(&SEALED) {
                record(&mut out, W(one));
            }
        }
        if !out.is_empty() {
            new.add(&out, false)?;
        }
    }
    drop(new);
    std::fs::File::options()
        .write(true)
        .open(&tmp)?
        .sync_all()?;
    std::fs::rename(&tmp, path)?;
    // (What was put aside as damaged may hold them too.)
    let _ = std::fs::remove_file(path.with_extension("damaged"));
    Ok(())
}

/// Several of these are one piece in the file: all of them are on the disk,
/// or none.
fn record(out: &mut Vec<u8>, w: W) {
    let all = W(std::mem::take(out)).bytes(&w.0);
    *out = all.0;
}

fn low(name: &str) -> String {
    name.to_ascii_lowercase()
}

impl Default for People {
    fn default() -> Self {
        People::new()
    }
}

impl People {
    /// Only in memory.
    pub fn new() -> People {
        People {
            all: HashMap::new(),
            names: HashMap::new(),
            computers: HashMap::new(),
            sums: vec![[0; 16]; 256],
            bare: vec![[0; 16]; 256],
            squads: Default::default(),
            file: None,
            broken: None,
            doubt: false,
            near: HashMap::new(),
            home: None,
            first: HashMap::new(),
            released: Vec::new(),
            marks: Default::default(),
        }
    }

    /// A copy as zones keep one: nobody's password can be tried on it (owner,
    /// 2026-12-28). What builds before left in it goes, once.
    pub fn open_copy(path: &Path) -> Result<(People, Option<String>), String> {
        let done = path.with_extension("bare");
        if !done.exists() {
            if path.exists() {
                strip(path).map_err(|e| format!("{} can't be written ({e})", path.display()))?;
            }
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&done, b"");
        }
        People::open(path)
    }

    /// Those in this file, or a new one. Also what was wrong with it: what
    /// can't be read other directories bring back.
    pub fn open(path: &Path) -> Result<(People, Option<String>), String> {
        let fail = |e: std::io::Error| format!("{} can't be opened ({e})", path.display());
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(fail)?;
        }
        let aside = path.with_extension("damaged");
        let (file, found) = Growing::open(path, Lock::default(), Some(&aside)).map_err(fail)?;
        let mut p = People::new();
        let mut odd = 0;
        for piece in &found.pieces {
            let mut r = R(piece);
            let mut whom = Vec::new();
            while !r.0.is_empty() {
                let one = r.bytes(usize::from(u16::MAX));
                let Some(id) = one.and_then(|one| p.replay(&one)) else {
                    odd += 1;
                    break;
                };
                if !whom.contains(&id) {
                    whom.push(id);
                }
            }
            // (Not after each step: what a piece holds happened at once.)
            for id in whom {
                p.claim(&id);
            }
        }
        p.file = Some(file);
        let wrong = (found.damaged || odd > 0).then(|| {
            format!(
                "ERROR some pilots in {} can't be read. Another directory brings them back; the \
                 file as it was is kept as {}",
                path.display(),
                aside.display()
            )
        });
        Ok((p, wrong))
    }

    fn replay(&mut self, b: &[u8]) -> Option<Id> {
        let mut r = R(b);
        let kind = r.u8()?;
        let id = match kind {
            BEGIN => {
                let (mark, work) = (r.take()?, r.u64()?);
                let (step, seen) = (Step::read(&mut r)?, r.u64()?);
                let (s, _) = Story::new(mark, work, &[step], Some(&[seen]), u64::MAX).ok()?;
                let id = s.id();
                if self.all.contains_key(&id) {
                    return None;
                }
                let one = One {
                    story: s,
                    sealed: Vec::new(),
                    boxes: Vec::new(),
                    played: Vec::new(),
                };
                self.marks.insert(one.story.mark);
                self.all.insert(id, one);
                self.sum(&id);
                id
            }
            _ => {
                let id = r.take()?;
                self.sum(&id);
                let one = self.all.get_mut(&id)?;
                let ok = match kind {
                    STEP => {
                        let (step, seen) = (Step::read(&mut r)?, r.u64()?);
                        one.story.again(&step, seen)
                    }
                    CUT => one.story.cut(r.u32()? as usize),
                    WORK => one.story.show_work(r.u64()?),
                    SEALED => {
                        let s = Sealed::read(&mut r)?;
                        one.sealed.retain(|x| x.master != s.master);
                        one.sealed.push(s);
                        true
                    }
                    BOX => {
                        let b = BoxKey::read(&mut r)?;
                        one.boxes.retain(|x| x.device != b.device);
                        one.boxes.push(b);
                        true
                    }
                    PLAYED => {
                        let (p, gone): (Played, Id) = (Played::read(&mut r)?, r.take()?);
                        one.played.retain(|x| x.by != p.by && x.by != gone);
                        one.played.push(p);
                        true
                    }
                    _ => false,
                };
                if ok {
                    let f = one.story.face().clone();
                    one.sealed.retain(|s| One::matters(&f, &s.master));
                    one.boxes.retain(|b| f.devices.contains(&b.device));
                }
                self.sum(&id);
                if !ok {
                    return None;
                }
                id
            }
        };
        Some(id)
    }

    /// Into the sum of his heap, or out of it again. (Without the work he is
    /// only ours.)
    fn sum(&mut self, id: &Id) {
        if let Some(o) = self.all.get(id).filter(|o| o.story.has_work()) {
            for (p, sums) in [
                (o.print(true), &mut self.sums),
                (o.print(false), &mut self.bare),
            ] {
                let s = &mut sums[usize::from(id[0])];
                s.iter_mut().zip(p).for_each(|(a, b)| *a ^= b);
            }
        }
    }

    /// The names he has and had are spoken for; others (of an end that didn't
    /// count) aren't any more.
    fn claim(&mut self, id: &Id) {
        let Some(o) = self.all.get(id) else { return };
        let f = o.story.face();
        let mut his: Vec<String> = f.before.iter().map(|n| low(n)).collect();
        his.push(low(&f.name));
        for d in f.ever() {
            let all = self.computers.entry(*d).or_default();
            if !all.contains(id) {
                all.push(*id);
            }
        }
        if o.story.lost_names() {
            self.names.retain(|n, all| {
                if !his.contains(n) {
                    all.retain(|x| x != id);
                }
                !all.is_empty()
            });
        }
        for n in his {
            let all = self.names.entry(n).or_default();
            if !all.contains(id) {
                all.push(*id);
            }
        }
        if let Some(o) = self.all.get_mut(id) {
            o.story.names_told();
        }
        let all = &self.all;
        (self.squads).follow(id, |i| all.get(i).map(|o| &o.story));
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn story(&self, id: &Id) -> Option<&Story> {
        self.all.get(id).map(|o| &o.story)
    }

    /// How he is now.
    pub fn view(&self, id: &Id, now: u64) -> Option<Face> {
        self.story(id).map(|s| match self.doubt {
            true => s.face().clone(),
            false => s.view(now),
        })
    }

    /// Whether this is, or once was, a computer of his.
    pub fn had(&self, pilot: &Id, device: &Id) -> bool {
        let all = self.computers.get(device);
        all.is_some_and(|a| a.contains(pilot))
    }

    /// Whose computer this is now; else whose it was, or may be soon.
    pub fn whose(&self, device: &Id, now: u64) -> Option<(Id, bool)> {
        let all = self.computers.get(device)?;
        let is = |id: &&Id| {
            let f = self.view(id, now);
            f.is_some_and(|f| f.devices.contains(device))
        };
        let id = all.iter().find(is).map(|id| (*id, true));
        id.or(all.first().map(|id| (*id, false)))
    }

    /// Everybody of that name, who has it here first; also by "Dave~2".
    pub fn all_named(&self, name: &str) -> Vec<Id> {
        let one = |n: &str| self.called(n).copied().collect::<Vec<_>>();
        let all = one(name);
        if !all.is_empty() {
            return all;
        }
        if let Some((n, i)) = name.rsplit_once('~') {
            let i = i.parse::<usize>().ok().filter(|i| *i > 1);
            if let Some(id) = i.and_then(|i| one(n).get(i - 1).copied()) {
                return vec![id];
            }
        }
        self.names.get(&low(name)).cloned().unwrap_or_default()
    }

    pub fn sealed(&self, id: &Id) -> &[Sealed] {
        self.all.get(id).map_or(&[], |o| &o.sealed)
    }

    /// This one is called so, of several (while this program runs).
    pub fn prefer(&mut self, name: &str, id: &Id) {
        if self.first.len() < 10_000 {
            self.first.insert(low(name), *id);
        }
    }

    /// Whether anybody here was made in this group.
    pub fn has_of(&self, mark: &Id) -> bool {
        self.marks.contains(mark)
    }

    /// Those who are called so now: of our own group first, then in the order
    /// they were known here.
    fn called(&self, name: &str) -> impl Iterator<Item = &Id> {
        let name = low(name);
        let all = self.names.get(&name).into_iter().flatten();
        let now = |id: &&Id| {
            let o = self.all.get(*id);
            o.is_some_and(|o| low(&o.story.face().name) == name)
        };
        let mut all: Vec<&Id> = all.filter(now).collect();
        if all.len() > 1 {
            // (The order stays among equals.)
            let first = self.first.get(&name);
            all.sort_by_key(|id| {
                let ours = self.home == self.all.get(*id).map(|o| o.story.mark);
                (self.released.contains(id), first != Some(*id), !ours)
            });
        }
        all.into_iter()
    }

    /// What letters to him are locked with.
    pub fn boxes(&self, id: &Id) -> &[BoxKey] {
        self.all.get(id).map_or(&[], |o| &o.boxes)
    }

    /// Time played at each directory.
    pub fn played(&self, id: &Id) -> &[Played] {
        self.all.get(id).map_or(&[], |o| &o.played)
    }

    /// Whose name it is here: his who had it first. If nobody is called so
    /// any more, his who was: it isn't free.
    pub fn named(&self, name: &str) -> Option<Id> {
        self.all_named(name).first().copied()
    }

    /// How he is called here: somebody else with his name may have been known
    /// first.
    pub fn shown(&self, id: &Id) -> Option<String> {
        let f = self.all.get(id)?.story.face();
        let n = self.place(id)?;
        Some(match n {
            0 => f.name.clone(),
            n => format!("{}~{}", f.name, n + 1),
        })
    }

    /// He should take another name.
    pub fn clashes(&self, id: &Id) -> bool {
        self.place(id).is_some_and(|n| n > 0)
    }

    fn place(&self, id: &Id) -> Option<usize> {
        let f = self.all.get(id)?.story.face();
        self.called(&f.name).position(|x| x == id)
    }

    fn nearness(&self, by: &Id, mark: &Id) -> u8 {
        let near = self.near.get(by).copied().unwrap_or(0);
        near.max(if by == mark { 3 } else { 0 })
    }

    /// Whether it is taken; then, whose word made room (or nobody's).
    fn merge(&self, all: &mut Vec<Played>, x: &Played, (id, mark): (&Id, &Id)) -> Option<Id> {
        let more = |y: &Played| {
            (x.seconds, std::cmp::Reverse(x.first)) > (y.seconds, std::cmp::Reverse(y.first))
        };
        let mut gone = [0; 32];
        let i = all.iter().position(|y| y.by == x.by);
        if i.is_some_and(|i| !more(&all[i])) {
            return None;
        }
        let room = i.or_else(|| {
            let least = (0..all.len()).min_by_key(|i| self.nearness(&all[*i].by, mark))?;
            let farther = self.nearness(&all[least].by, mark) < self.nearness(&x.by, mark);
            (all.len() >= MOST_PLAYED && farther).then_some(least)
        });
        if room.is_none() && all.len() >= MOST_PLAYED || !x.is_real(id) {
            return None;
        }
        match room {
            Some(i) => {
                gone = all[i].by;
                all[i] = x.clone();
            }
            None => all.push(x.clone()),
        }
        Some(gone)
    }

    /// Up to when we have what each directory said of time played.
    pub fn times(&self) -> Vec<(Id, u64)> {
        let mut all: HashMap<Id, u64> = HashMap::new();
        for p in self.all.values().flat_map(|o| &o.played) {
            let t = all.entry(p.by).or_default();
            *t = p.at.max(*t);
        }
        let mut all: Vec<_> = all.into_iter().collect();
        // (Ours and our friends' first, if there are too many.)
        all.sort_by_key(|t| (std::cmp::Reverse(self.near.get(&t.0).copied()), t.0));
        all.truncate(MOST_TIMES);
        all
    }

    /// What is newer than that, the oldest first.
    pub fn played_since(&self, theirs: &[(Id, u64)]) -> Vec<(Id, Played)> {
        let theirs: HashMap<Id, u64> = theirs.iter().copied().collect();
        let mut all = Vec::new();
        for (id, o) in self.all.iter().filter(|o| o.1.story.has_work()) {
            for p in &o.played {
                if theirs.get(&p.by).is_none_or(|t| p.at > *t) {
                    all.push((*id, p.clone()));
                }
            }
        }
        all.sort_by_key(|p| p.1.at);
        all
    }

    /// Time played, as another tells it. Whether any of it is news.
    pub fn take_played(&mut self, all: Vec<(Id, Played)>, now: u64) -> Result<bool, String> {
        let mut out = Vec::new();
        for (id, p) in all {
            // (A clock far ahead would hide all that comes later.)
            let Some(o) = self.all.get(&id).filter(|_| p.at <= now + 2 * 86_400) else {
                continue;
            };
            let mut his = o.played.clone();
            if let Some(gone) = self.merge(&mut his, &p, (&id, &o.story.mark)) {
                record(&mut out, p.write(W(vec![PLAYED]).raw(&id)).raw(&gone));
                self.all.get_mut(&id).expect("just seen").played = his;
            }
        }
        self.save(&out).map(|()| !out.is_empty())
    }

    /// Steps that show, with the work, that somebody has this name.
    pub fn proof_of_name(&self, id: &Id, name: &str) -> Vec<u8> {
        let Some(s) = self.story(id).filter(|s| s.has_work()) else {
            return Vec::new();
        };
        let told = |steps: &[Step]| Told {
            mark: s.mark,
            work: s.work,
            steps: steps.to_vec(),
            seen: None,
        };
        let is = |s: &Step| {
            matches!(&s.signed.deed,
                Deed::Register { name: n, .. } | Deed::Rename { name: n, .. } if low(n) == low(name))
        };
        let n = s.steps().iter().position(is).map_or(0, |i| i + 1);
        told(&s.steps()[..n]).write(W(Vec::new())).0
    }

    /// Names that begin so, in their order.
    pub fn names_like(&self, start: &str, most: usize) -> Vec<Id> {
        let start = low(start);
        let mut all: Vec<_> = (self.names.iter())
            .filter(|n| n.0.starts_with(&start))
            .collect();
        all.sort();
        // (Two may have one name, where groups joined.)
        let mut out: Vec<Id> = Vec::new();
        for id in all.into_iter().flat_map(|n| n.1) {
            if out.len() < most && !out.contains(id) {
                out.push(*id);
            }
        }
        out
    }

    pub fn ids(&self) -> impl Iterator<Item = &Id> {
        self.all.keys()
    }

    /// `sealed`: as between directories, else as with a copy.
    pub fn sums(&self, sealed: bool) -> &Sums {
        match sealed {
            true => &self.sums,
            false => &self.bare,
        }
    }

    /// Of all in this heap that others take: who, and what is known of them.
    pub fn heap(&self, n: u8, sealed: bool) -> Vec<(Id, [u8; 16])> {
        let of = (self.all.iter()).filter(|o| o.0[0] == n && o.1.story.has_work());
        of.map(|(id, o)| (*id, o.print(sealed))).collect()
    }

    pub fn print(&self, id: &Id, sealed: bool) -> Option<[u8; 16]> {
        self.all.get(id).map(|o| o.print(sealed))
    }

    /// All of him, also without the work.
    pub fn whole(&self, id: &Id) -> Option<Parcel> {
        let o = self.all.get(id)?;
        Some(Parcel {
            told: o.story.told(),
            sealed: o.sealed.clone(),
            boxes: o.boxes.clone(),
            played: o.played.clone(),
        })
    }

    /// To hand on; `None`: nobody would take him yet, or he isn't here.
    pub fn parcel(&self, id: &Id) -> Option<Parcel> {
        let o = self.all.get(id).filter(|o| o.story.has_work())?;
        Some(Parcel {
            told: o.story.told(),
            sealed: o.sealed.clone(),
            boxes: o.boxes.clone(),
            played: o.played.clone(),
        })
    }

    fn save(&mut self, b: &[u8]) -> Result<(), String> {
        if b.is_empty() {
            return Ok(());
        }
        let Some(f) = &mut self.file else {
            return Ok(());
        };
        f.add(b, true).map_err(|e| {
            let why = format!("The pilots can't be saved ({e}).");
            self.broken = Some(why.clone());
            why
        })
    }

    /// A step of his own, made here. A new pilot begins with one
    /// (`mark` and `work` are for him).
    pub fn add(&mut self, mark: Id, work: u64, step: &Step, now: u64) -> Result<(), String> {
        let id = step.signed.pilot;
        let steps = match self.all.get(&id) {
            None => vec![step.clone()],
            Some(o) => {
                let mut s = o.story.clone();
                s.add(step, now)?;
                s.steps().to_vec()
            }
        };
        let told = Told {
            mark: self.story(&id).map_or(mark, |s| s.mark),
            work,
            steps,
            seen: None,
        };
        // (His own directory knows whether the work was asked for.)
        let c = self.put(&Parcel::only(told), Word::None, now, true)?;
        match c.took.why {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }

    /// What this password is proven with.
    pub fn seal(&mut self, id: &Id, s: Sealed, now: u64) -> Result<bool, String> {
        let Some(o) = self.all.get(id) else {
            return Ok(false);
        };
        let p = Parcel {
            sealed: vec![s],
            ..Parcel::only(o.story.told())
        };
        self.put(&p, Word::None, now, true).map(|c| c.news)
    }

    /// What another directory has of a pilot.
    pub fn take(&mut self, p: &Parcel, word: Word, now: u64) -> Result<Change, String> {
        self.put(p, word, now, false)
    }

    /// The same from our own folder: also those without the work.
    pub fn bring(&mut self, p: &Parcel, word: Word, now: u64) -> Result<Change, String> {
        self.put(p, word, now, true)
    }

    /// Those of older builds without the work: no other directory takes them.
    pub fn without_work(&self) -> Vec<Id> {
        let of = self.all.iter().filter(|o| !o.1.story.has_work());
        of.map(|o| *o.0).collect()
    }

    /// The work for his first name, done for him. Whether it is news.
    pub fn show_work(&mut self, id: &Id, work: u64, now: u64) -> Result<bool, String> {
        let Some(s) = self.story(id) else {
            return Ok(false);
        };
        let mut told = s.told();
        told.work = work;
        let p = Parcel::only(told);
        self.put(&p, Word::None, now, true).map(|c| c.news)
    }

    /// Something beside his story. Whether it is news.
    pub fn beside(
        &mut self,
        id: &Id,
        boxes: Vec<BoxKey>,
        played: Vec<Played>,
        now: u64,
    ) -> Result<bool, String> {
        let Some(s) = self.story(id) else {
            return Ok(false);
        };
        let p = Parcel {
            boxes,
            played,
            ..Parcel::only(s.told())
        };
        self.put(&p, Word::None, now, true).map(|c| c.news)
    }

    /// `home`: also a new pilot without the work for his name.
    fn put(&mut self, p: &Parcel, word: Word, now: u64, home: bool) -> Result<Change, String> {
        if let Some(why) = &self.broken {
            return Err(why.clone());
        }
        let id = p.id().ok_or("There is no such pilot.")?;
        let t = &p.told;
        let old = self.all.get(&id);
        // (Before anything is counted: this costs next to nothing.)
        let mut out = Vec::new();
        let (story, took) = match old {
            None => {
                // (Next to nothing to look at; the signatures cost more.)
                if !home && !begins_with_work(t) {
                    return Err(NO_WORK.into());
                }
                let seen = t.seen.as_deref().filter(|_| word != Word::None);
                let (s, took) = Story::new(t.mark, t.work, &t.steps, seen, now)?;
                if !home && !s.has_work() {
                    return Err(NO_WORK.into());
                }
                let one =
                    (s.steps()[0].write(W(vec![BEGIN]).raw(&t.mark).u64(s.work))).u64(s.seen()[0]);
                record(&mut out, one);
                s.record_from(1, &mut out);
                (s, took)
            }
            Some(o) if o.story.mark != t.mark => {
                return Err(crate::story::THAT_NUMBER.into());
            }
            Some(o) => {
                let mut s = o.story.clone();
                s.frozen = self.doubt;
                let seen: Option<Vec<u64>> = match (word, &t.seen) {
                    (Word::Good { from, to }, Some(seen)) => {
                        let off = |t: &u64| (from..=to).contains(t);
                        Some(seen.iter().map(|t| if off(t) { *t } else { now }).collect())
                    }
                    _ => None,
                };
                let was = s.steps().len();
                let took = s.take(&t.steps, seen.as_deref(), now);
                s.frozen = false;
                if took.news > 0 {
                    let from = was - took.lost.len();
                    if from < was {
                        record(&mut out, W(vec![CUT]).raw(&id).u32(from as u32));
                    }
                    s.record_from(from, &mut out);
                }
                if s.show_work(t.work) {
                    record(&mut out, W(vec![WORK]).raw(&id).u64(t.work));
                }
                (s, took)
            }
        };
        let was = old.map(|o| o.sealed.clone()).unwrap_or_default();
        let mut sealed = was.clone();
        for x in &p.sealed {
            if !One::matters(story.face(), &x.master) || !x.secret.coded {
                continue;
            }
            let i = sealed.iter().position(|s| s.master == x.master);
            // (Of two in the same hand, the same one everywhere.)
            let better = i.is_none_or(|i| x.hash() < sealed[i].hash());
            if !better || !x.is_real(&id) {
                continue;
            }
            match i {
                Some(i) => sealed[i] = x.clone(),
                None => sealed.push(x.clone()),
            }
            record(&mut out, x.write(W(vec![SEALED]).raw(&id)));
        }
        sealed.retain(|s| One::matters(story.face(), &s.master));
        let mut boxes = old.map(|o| o.boxes.clone()).unwrap_or_default();
        for b in &p.boxes {
            let i = boxes.iter().position(|x| x.device == b.device);
            let better = i.is_none_or(|i| (b.made, b.key) > (boxes[i].made, boxes[i].key));
            let his = story.face().devices.contains(&b.device);
            if !better || !his || !b.is_real(&story.mark, &id) {
                continue;
            }
            match i {
                Some(i) => boxes[i] = b.clone(),
                None => boxes.push(b.clone()),
            }
            record(&mut out, b.write(W(vec![BOX]).raw(&id)));
        }
        boxes.retain(|b| story.face().devices.contains(&b.device));
        let mut played = old.map(|o| o.played.clone()).unwrap_or_default();
        for x in &p.played {
            if let Some(gone) = self.merge(&mut played, x, (&id, &story.mark)) {
                record(&mut out, x.write(W(vec![PLAYED]).raw(&id)).raw(&gone));
            }
        }
        let change = Change {
            news: !out.is_empty(),
            took,
        };
        if change.news {
            self.save(&out)?;
            self.sum(&id);
            let one = One {
                story,
                sealed,
                boxes,
                played,
            };
            self.marks.insert(one.story.mark);
            self.all.insert(id, one);
            self.sum(&id);
            self.claim(&id);
        }
        Ok(change)
    }
}

/// So long a record with a step may be.
const _: () = assert!(MAX_ENTRY + 200 < u16::MAX as usize);

impl Story {
    /// Its steps from there on, for the file.
    fn record_from(&self, from: usize, out: &mut Vec<u8>) {
        for (s, seen) in self.steps().iter().zip(self.seen()).skip(from) {
            record(out, s.write(W(vec![STEP]).raw(&self.id())).u64(*seen));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
