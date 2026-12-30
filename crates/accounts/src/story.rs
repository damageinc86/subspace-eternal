//! A pilot's story: everything he did, each step signed by himself and
//! naming the one before. Any directory may add to it and hand it on; nobody
//! has to be believed (`docs/superpowers/specs/2026-12-27-equal-directories-design.md`).
//!
//! Whether a step is right depends on the steps before it alone, never on a
//! clock: so everybody who has the same steps comes to the same end. Clocks
//! only say from when on a request made without the password may count
//! ([`Deed::Count`]), and which of two ends isn't changed any more.

use crate::book::{
    good_name, By, Deed, Hash, Signed, LONGEST_NAME, MAX_ENTRY, MOST_DEVICES, MOST_MAILS, WAIT,
};
use crate::desk::effort_for;
use crate::lock::worked;
use crate::squads::{self, Membership, SquadDeed};
use net::cert::sha256;
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, Proof};
use std::cmp::Reverse;

/// Steps without the password in a row: whoever has a stolen computer can't
/// fill the story up.
pub const THAT_NUMBER: &str = "Another pilot has that number here.";
pub const MOST_WEAK: usize = 20;
/// And about squads, between two with the password.
const MOST_SQUADS: usize = 200;
/// Steps of one pilot.
pub const MOST_STEPS: usize = 2000;
/// Names one pilot had.
const MOST_NAMES: usize = 10;

const REFUSED: &str = "The signatures of that change aren't right.";
const MEANWHILE: &str = "Something changed meanwhile. Try again.";
const COMPUTER: &str = "That computer belonged to this pilot before: he needs a new key.";
pub const TOO_EARLY: &str = "That request hasn't waited 7 days yet.";

/// One thing he did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub signed: Signed,
    /// The computer it was made on, for what the password signs. (All the
    /// signatures are for it too: it can't be taken away.)
    pub hand: Option<(Id, Proof)>,
}

fn words(mark: &Id, s: &Signed, hand: Option<&Id>) -> Vec<u8> {
    let mut w = Signed::words(mark, &s.pilot, &s.after, &s.deed);
    if let Some(h) = hand {
        w.extend_from_slice(b"\0on this computer\0");
        w.extend_from_slice(h);
    }
    w
}

impl Step {
    /// `keys`: in the order the deed asks for. `hand`: this computer's.
    pub fn new(
        mark: &Id,
        pilot: Id,
        after: Hash,
        deed: Deed,
        keys: &[&Key],
        hand: Option<&Key>,
    ) -> Step {
        let mut signed = Signed {
            pilot,
            after,
            deed,
            sigs: Vec::new(),
        };
        let w = words(mark, &signed, hand.map(Key::id).as_ref());
        signed.sigs = keys.iter().map(|k| k.sign_words(&w)).collect();
        Step {
            signed,
            hand: hand.map(|h| (h.id(), h.sign_words(&w))),
        }
    }

    /// Of a book from before.
    pub fn old(signed: Signed) -> Step {
        Step { signed, hand: None }
    }

    /// What a directory signs to say that his code by email was right.
    pub fn vouch(&self, mark: &Id, by: &Key) -> Proof {
        let hand = self.hand.as_ref().map(|h| &h.0);
        by.sign_words(&words(mark, &self.signed, hand))
    }

    /// What the next step names. (Of a step from before it is what it always
    /// was.)
    pub fn link(&self) -> Hash {
        match &self.hand {
            None => self.signed.link(),
            Some((k, p)) => sha256(&self.signed.write(W(Vec::new())).raw(k).raw(p).0),
        }
    }

    pub fn write(&self, w: W) -> W {
        let w = self.signed.write(w);
        match &self.hand {
            None => w.u8(0),
            Some((k, p)) => w.u8(1).raw(k).raw(p),
        }
    }

    pub fn read(r: &mut R) -> Option<Step> {
        Some(Step {
            signed: Signed::read(r)?,
            hand: match r.flag()? {
                false => None,
                true => Some((r.take()?, r.take()?)),
            },
        })
    }

    fn by(&self, mark: &Id, keys: &[Id]) -> bool {
        let w = words(mark, &self.signed, self.hand.as_ref().map(|h| &h.0));
        let sigs = &self.signed.sigs;
        sigs.len() == keys.len() && (keys.iter().zip(sigs)).all(|(k, s)| signed_words(k, &w, s))
    }
}

/// A request without the password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// [`Step::link`] of it.
    pub ask: Hash,
    /// Which step it is.
    pub at: usize,
    pub deed: Deed,
}

/// How a pilot is after some steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub id: Id,
    pub name: String,
    /// Those he had: they stay his.
    pub before: Vec<String>,
    pub master: Id,
    pub devices: Vec<Id>,
    /// Every computer he ever had, or asked from.
    ever: Vec<Id>,
    /// Who may say that he asked by email.
    pub vouch: Vec<Id>,
    pub words: Option<Id>,
    pub open: Vec<Asked>,
    /// [`Step::link`] of the last one, and how many there are.
    pub last: Hash,
    pub steps: usize,
    weak: usize,
    squads: usize,
    /// The squad he says he is in.
    pub squad: Option<Membership>,
}

/// Which of two steps after the same one goes before the other: the greater
/// one. It depends on nothing but them and what was before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    /// 3 the recovery words, 2 the password, 1 neither.
    standing: u8,
    /// The computer that is on his list longest.
    place: Reverse<usize>,
    link: Reverse<Hash>,
}

/// A step that is right.
struct Next {
    face: Face,
    rank: Rank,
    /// The steps with requests that count by this one.
    counts: Vec<usize>,
}

impl Face {
    fn new_computer(&self, d: &Id) -> Result<(), String> {
        if self.ever.contains(d) {
            return Err(COMPUTER.into());
        }
        Ok(())
    }

    /// One of his now, or one that never was.
    fn own_or_new(&self, d: &Id) -> Result<(), String> {
        if self.devices.contains(d) {
            return Ok(());
        }
        self.new_computer(d)
    }

    /// Every computer he ever had, or asked from.
    pub fn ever(&self) -> &[Id] {
        &self.ever
    }

    pub fn root(&self) -> &str {
        self.before.first().unwrap_or(&self.name)
    }

    /// The request counts.
    fn count(&mut self, ask: &Hash) -> Option<usize> {
        let i = self.open.iter().position(|o| o.ask == *ask)?;
        let o = self.open.remove(i);
        match o.deed {
            Deed::Ask { master, device, .. } => {
                self.master = master;
                self.devices = vec![device];
                self.open.clear();
            }
            Deed::Words(k) => self.words = Some(k),
            _ => {}
        }
        Some(o.at)
    }
}

/// Such an ending tells two with one name apart, here or there: whoever had
/// it for a name could pass for another.
pub fn not_numbered(name: &str) -> Result<(), &'static str> {
    let end = name.rsplit_once('~').map(|n| n.1);
    let is = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    match end.is_some_and(is) {
        true => Err("A name can't end with ~ and a number."),
        false => Ok(()),
    }
}

fn first(mark: &Id, s: &Step) -> Result<Next, String> {
    let Deed::Register {
        name,
        master,
        recovery,
    } = &s.signed.deed
    else {
        return Err("There is no such pilot.".into());
    };
    good_name(name)?;
    not_numbered(name)?;
    let id = s.signed.pilot;
    if s.signed.after != [0; 32] || s.hand.is_some() || !s.by(mark, &[*master, id]) {
        return Err(REFUSED.into());
    }
    let link = s.link();
    Ok(Next {
        face: Face {
            id,
            name: name.clone(),
            before: Vec::new(),
            master: *master,
            devices: vec![id],
            ever: vec![id],
            // (Then only the directory that made the mark could say it.)
            vouch: if *recovery { vec![*mark] } else { Vec::new() },
            words: None,
            open: Vec::new(),
            last: link,
            steps: 1,
            weak: 0,
            squads: 0,
            squad: None,
        },
        rank: Rank {
            standing: 2,
            place: Reverse(0),
            link: Reverse(link),
        },
        counts: Vec::new(),
    })
}

/// The next step, if it is right.
fn next(mark: &Id, was: Option<&Face>, s: &Step) -> Result<Next, String> {
    let Some(was) = was else {
        return first(mark, s);
    };
    if s.signed.pilot != was.id {
        return Err(REFUSED.into());
    }
    if s.signed.after != was.last {
        return Err(MEANWHILE.into());
    }
    let right = step(mark, was.clone(), s);
    if right.is_ok() {
        return right;
    }
    // Perhaps a request counts by it: it is signed by what that brought.
    for o in &was.open {
        let mut f = was.clone();
        let at = f.count(&o.ask);
        if let Ok(mut n) = step(mark, f, s) {
            n.counts.extend(at);
            return Ok(n);
        }
    }
    right
}

fn step(mark: &Id, mut f: Face, s: &Step) -> Result<Next, String> {
    let deed = &s.signed.deed;
    if f.steps >= MOST_STEPS {
        return Err("Too much was changed on this pilot.".into());
    }
    let by = |keys: &[Id]| match s.by(mark, keys) {
        true => Ok(()),
        false => Err(REFUSED.to_owned()),
    };
    let place = match &s.hand {
        None => usize::MAX,
        Some((k, p)) => {
            let place = f.devices.iter().position(|d| d == k).ok_or(REFUSED)?;
            if !signed_words(k, &words(mark, &s.signed, Some(k)), p) {
                return Err(REFUSED.into());
            }
            place
        }
    };
    let (link, at) = (s.link(), f.steps);
    let asked = |deed: &Deed| Asked {
        ask: link,
        at,
        deed: deed.clone(),
    };
    let (mut standing, mut place) = (2, place);
    let mut counts = Vec::new();
    match deed {
        Deed::Register { .. } | Deed::Keep { .. } | Deed::Take { .. } => return Err(REFUSED.into()),
        Deed::Device(d) => {
            f.new_computer(d)?;
            by(&[f.master, *d])?;
            if f.devices.len() >= MOST_DEVICES {
                return Err(format!(
                    "A pilot has {MOST_DEVICES} computers at most. Remove one first."
                ));
            }
            f.devices.push(*d);
            f.ever.push(*d);
        }
        Deed::Renew { master, keep } => {
            by(&[f.master, *master])?;
            if keep.iter().any(|d| !f.devices.contains(d)) {
                return Err(REFUSED.into());
            }
            f.master = *master;
            f.devices.retain(|d| keep.contains(d));
            f.open.clear();
        }
        Deed::Recovery(on) => {
            by(&[f.master])?;
            f.vouch = if *on { vec![*mark] } else { Vec::new() };
        }
        Deed::Vouch(all) => {
            by(&[f.master])?;
            if all.len() == 2 && all[0] == all[1] {
                return Err(REFUSED.into());
            }
            f.vouch.clone_from(all);
        }
        Deed::Ask {
            by: how,
            master,
            device,
        } => {
            f.own_or_new(device)?;
            let mut keys = vec![*device, *master];
            match how {
                By::Device => {
                    let own = f.devices.iter().position(|d| d == device);
                    place = own.ok_or(REFUSED)?;
                }
                By::Email if f.vouch.is_empty() => {
                    return Err("This pilot didn't allow recovery by email.".into());
                }
                By::Email => keys.extend(&f.vouch),
            }
            by(&keys)?;
            standing = 1;
            // A newer one from the same place takes the older one's.
            f.open.retain(
                |o| !matches!(&o.deed, Deed::Ask { by, device: d, .. } if by == how && d == device),
            );
            let mail = |o: &&Asked| matches!(o.deed, Deed::Ask { by: By::Email, .. });
            if *how == By::Email && f.open.iter().filter(mail).count() >= MOST_MAILS {
                return Err("Too many requests are open for this pilot.".into());
            }
            if !f.ever.contains(device) {
                f.ever.push(*device);
            }
            f.open.push(asked(deed));
        }
        Deed::Words(k) => match f.words {
            Some(old) => {
                by(&[old, *k])?;
                standing = 3;
                f.words = Some(*k);
            }
            None => {
                by(&[f.master, *k])?;
                f.open.retain(|o| !matches!(o.deed, Deed::Words(_)));
                f.open.push(asked(deed));
            }
        },
        Deed::Stop(ask) => {
            if f.words.is_some_and(|w| s.by(mark, &[w])) {
                standing = 3;
            } else {
                by(&[f.master])?;
            }
            let i = f.open.iter().position(|o| o.ask == *ask);
            f.open
                .remove(i.ok_or("There is no such request any more.")?);
        }
        Deed::ByWords { master, device } => {
            f.own_or_new(device)?;
            let words = f.words.ok_or("This pilot has no recovery words.")?;
            by(&[words, *master, *device])?;
            standing = 3;
            f.master = *master;
            f.devices = vec![*device];
            if !f.ever.contains(device) {
                f.ever.push(*device);
            }
            f.open.clear();
        }
        Deed::Count(ask) => {
            let o = f.open.iter().find(|o| o.ask == *ask);
            let o = o.ok_or("There is no such request any more.")?;
            let mut may = match o.deed {
                Deed::Ask { device, .. } => vec![device],
                _ => f.devices.clone(),
            };
            if let Some((k, _)) = &s.hand {
                may.retain(|d| d == k);
            }
            if !may.iter().any(|d| s.by(mark, &[*d])) {
                return Err(REFUSED.into());
            }
            standing = 1;
            counts.extend(f.count(ask));
        }
        Deed::Rename { name, work } => {
            by(&[f.master])?;
            good_name(name)?;
            not_numbered(name)?;
            if !worked(&effort_for(mark, &f.id, name), *work) {
                return Err("The work for that name wasn't done.".into());
            }
            if f.before.len() + 1 >= MOST_NAMES || name.len() > LONGEST_NAME {
                return Err("This pilot had too many names already.".into());
            }
            f.before.push(std::mem::replace(&mut f.name, name.clone()));
        }
        Deed::Squad(d) => {
            if s.hand.is_none() {
                return Err(REFUSED.into());
            }
            standing = 1;
            let gate = match d {
                SquadDeed::Join { gate, .. } => Some(*gate),
                _ => None,
            };
            by(gate.as_slice())?;
            let into = |squad| Membership {
                squad,
                step: link,
                gate,
            };
            match d {
                SquadDeed::Create { name, .. } => {
                    squads::good_name(name)?;
                    f.squad = Some(into(link));
                }
                SquadDeed::Join { squad, .. } => f.squad = Some(into(*squad)),
                SquadDeed::Leave => f.squad = None,
                _ => {}
            }
        }
        // (Whether the second one is right only he knows who has that end.)
        Deed::Unite(_) => {
            let w = words(mark, &s.signed, s.hand.as_ref().map(|h| &h.0));
            let [mine, _] = &s.signed.sigs[..] else {
                return Err(REFUSED.into());
            };
            if !signed_words(&f.master, &w, mine) {
                return Err(REFUSED.into());
            }
        }
    }
    // (What counts must always fit: each needs a request before it.)
    if standing > 1 {
        (f.weak, f.squads) = (0, 0);
    } else if let Deed::Squad(_) = deed {
        f.squads += 1;
        if f.squads > MOST_SQUADS {
            return Err(
                "Too much was changed about squads without the password. Change your password, and \
                 it goes on."
                    .into(),
            );
        }
    } else if !matches!(deed, Deed::Count(_)) {
        f.weak += 1;
        if f.weak > MOST_WEAK {
            return Err("Too many requests were made without the password.".into());
        }
    }
    (f.last, f.steps) = (link, at + 1);
    Ok(Next {
        face: f,
        rank: Rank {
            standing,
            place: Reverse(place),
            link: Reverse(link),
        },
        counts,
    })
}

/// A pilot's story as one directory, zone or game knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Story {
    /// The group of directories it began in: part of all he signs.
    pub mark: Id,
    /// The number that shows the work for his name; 0: not done yet.
    pub work: u64,
    steps: Vec<Step>,
    /// When each of them was first known here.
    seen: Vec<u64>,
    face: Face,
    /// An end with another name in it gave way.
    lost_names: bool,
    /// The clock can't be trusted: no request counts for now.
    pub(crate) frozen: bool,
}

/// What came of steps from elsewhere.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Took {
    /// So many are new here.
    pub news: usize,
    /// Those of ours that gave way.
    pub lost: Vec<Step>,
    /// The rest waits: a request in it isn't 7 days old here. From when on it
    /// is.
    pub waits: Option<u64>,
    /// Why the rest isn't right, or not taken.
    pub why: Option<String>,
}

impl Story {
    /// `told`: when each step was first known, by somebody whose word counts
    /// here; without it, now.
    pub fn new(
        mark: Id,
        work: u64,
        steps: &[Step],
        told: Option<&[u64]>,
        now: u64,
    ) -> Result<(Story, Took), String> {
        let one = steps.first().ok_or("There is no such pilot.")?;
        let n = first(&mark, one)?;
        let mut s = Story {
            mark,
            work: 0,
            steps: vec![one.clone()],
            seen: vec![told.and_then(|t| t.first()).map_or(now, |t| now.min(*t))],
            face: n.face,
            lost_names: false,
            frozen: false,
        };
        s.show_work(work);
        let mut t = s.go_on(&steps[1..], told.and_then(|t| t.get(1..)), now);
        t.news += 1;
        Ok((s, t))
    }

    pub fn face(&self) -> &Face {
        &self.face
    }

    pub fn id(&self) -> Id {
        self.face.id
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn seen(&self) -> &[u64] {
        &self.seen
    }

    /// The name he was made with. His passwords are proven under it for ever,
    /// so another name changes nothing about them.
    pub fn root(&self) -> &str {
        self.face.root()
    }

    /// How he is by this computer's clock: requests that waited long enough
    /// count, though nothing says so yet ([`Deed::Count`]).
    pub fn view(&self, now: u64) -> Face {
        let mut f = self.face.clone();
        while let Some(o) = (f.open.iter())
            .filter(|o| self.due(o) <= now)
            .min_by_key(|o| self.due(o))
            .map(|o| o.ask)
        {
            f.count(&o);
        }
        f
    }

    /// What the work is done for: his first name.
    pub fn what_work(&self) -> [u8; 32] {
        effort_for(&self.mark, &self.face.id, self.face.root())
    }

    /// The work for his first name. Whether that is news.
    pub fn show_work(&mut self, work: u64) -> bool {
        let what = self.what_work();
        let news = !self.has_work() && worked(&what, work);
        if news {
            self.work = work;
        }
        news
    }

    /// Without it no other directory takes him.
    pub fn has_work(&self) -> bool {
        worked(&self.what_work(), self.work)
    }

    /// From when on this open request may count here.
    pub fn due(&self, o: &Asked) -> u64 {
        let seen = self.seen.get(o.at).copied().unwrap_or(u64::MAX);
        seen.saturating_add(WAIT)
    }

    fn go_on(&mut self, steps: &[Step], told: Option<&[u64]>, now: u64) -> Took {
        let mut t = Took::default();
        for (i, s) in steps.iter().enumerate() {
            let n = match next(&self.mark, Some(&self.face), s) {
                Ok(n) => n,
                Err(why) => {
                    t.why = Some(why);
                    break;
                }
            };
            let due = n.counts.iter().map(|a| self.seen[*a].saturating_add(WAIT));
            if let Some(due) = due.max().filter(|d| self.frozen || now < *d) {
                t.waits = Some(due);
                break;
            }
            self.face = n.face;
            self.steps.push(s.clone());
            // (Never before the one it follows on.)
            let after = self.seen.last().copied().unwrap_or(0);
            let seen = told
                .and_then(|t| t.get(i))
                .map_or(now, |t| now.min(*t).max(after));
            self.seen.push(seen);
            t.news += 1;
        }
        t
    }

    /// The pilot as he was after the first `n` steps.
    fn at(&self, n: usize) -> Option<Face> {
        let mut f: Option<Face> = None;
        for s in &self.steps[..n] {
            f = Some(next(&self.mark, f.as_ref(), s).ok()?.face);
        }
        f
    }

    /// His own next step, or one of another's story that begins as ours.
    pub fn add(&mut self, s: &Step, now: u64) -> Result<(), String> {
        let t = self.go_on(std::slice::from_ref(s), None, now);
        match t {
            Took { why: Some(why), .. } => Err(why),
            Took { waits: Some(_), .. } => Err(TOO_EARLY.into()),
            _ => Ok(()),
        }
    }

    /// The same pilot's story from elsewhere, into ours. In which order
    /// stories come makes no difference to the end.
    pub fn take(&mut self, theirs: &[Step], told: Option<&[u64]>, now: u64) -> Took {
        let same = |(a, b): &(&Step, &Step)| a == b;
        let k = self.steps.iter().zip(theirs).take_while(same).count();
        let (rest, told) = (&theirs[k..], told.and_then(|t| t.get(k..)));
        if rest.is_empty() {
            return Took::default();
        }
        let no = |why: &str| Took {
            why: Some(why.into()),
            ..Took::default()
        };
        if k == 0 {
            // (Two beginnings with the same key: he did that himself.)
            return no(THAT_NUMBER);
        }
        if k == self.steps.len() {
            return self.go_on(rest, told, now);
        }
        // Two ends. How it was where they part:
        let Some(face) = self.at(k) else {
            return no(REFUSED);
        };
        let (ours, new) = match (
            next(&self.mark, Some(&face), &self.steps[k]),
            next(&self.mark, Some(&face), &rest[0]),
        ) {
            (Ok(a), Ok(b)) => (a.rank, b.rank),
            (_, Err(why)) => return no(&why),
            (Err(why), _) => return no(&why),
        };
        let firm = now >= self.seen[k].saturating_add(WAIT);
        let mut s = Story {
            steps: self.steps[..k].to_vec(),
            seen: self.seen[..k].to_vec(),
            face,
            ..self.clone()
        };
        let t = s.go_on(rest, told, now);
        if t.news == 0 {
            return t;
        }
        // (What he settled himself stays settled, whoever brings the other
        // end again.)
        let (yes, not) = (s.unites(k, &self.face), self.unites(k, &s.face));
        if not && !yes || !yes && (firm || new < ours) {
            return no("Another change was here first.");
        }
        let lost = self.steps[k..].to_vec();
        s.lost_names |= self.face.before.len() > s.face.before.len()
            || !self.face.before.iter().all(|n| s.face.before.contains(n))
            || self.face.name != s.face.name;
        *self = s;
        Took { lost, ..t }
    }

    /// How much the steps from `k` on count at most.
    fn standing(&self, k: usize) -> u8 {
        let mut f = self.at(k);
        let mut most = 0;
        for s in &self.steps[k..] {
            let Ok(n) = next(&self.mark, f.as_ref(), s) else {
                break;
            };
            most = most.max(n.rank.standing);
            f = Some(n.face);
        }
        most
    }

    /// Our own directory stays with another end, which is there longer than
    /// 7 days (it says): then that is how it is, unless ours is as old. What
    /// was done here with the password isn't given up for less.
    pub fn follow(&mut self, told: &Told, now: u64) -> bool {
        let same = |(a, b): &(&Step, &Step)| a == b;
        let all = self.steps.iter().zip(&told.steps);
        let k = all.take_while(same).count();
        let firm = self
            .seen
            .get(k)
            .is_some_and(|t| now >= t.saturating_add(WAIT));
        if k == 0 || k == self.steps.len() || k == told.steps.len() || firm {
            return false;
        }
        let Ok((s, _)) = told.story(now) else {
            return false;
        };
        let old = |t: &u64| now >= t.saturating_add(WAIT);
        if s.steps.len() <= k
            || !told.seen.as_ref().and_then(|t| t.get(k)).is_some_and(old)
            || s.standing(k) < self.standing(k)
        {
            return false;
        }
        let work = self.work;
        *self = s;
        self.show_work(work);
        true
    }

    /// He says himself, with both passwords, that this goes before the end
    /// `other`.
    fn unites(&self, from: usize, other: &Face) -> bool {
        self.steps[from..].iter().any(|s| {
            let w = words(&self.mark, &s.signed, s.hand.as_ref().map(|h| &h.0));
            matches!(&s.signed.deed, Deed::Unite(end) if *end == other.last)
                && (s.signed.sigs.get(1)).is_some_and(|p| signed_words(&other.master, &w, p))
        })
    }

    /// From our own file: it was looked at when it was written.
    pub(crate) fn again(&mut self, s: &Step, seen: u64) -> bool {
        let Ok(n) = next(&self.mark, Some(&self.face), s) else {
            return false;
        };
        self.face = n.face;
        self.steps.push(s.clone());
        self.seen.push(seen);
        true
    }

    /// Only the first `n` steps stay.
    pub(crate) fn cut(&mut self, n: usize) -> bool {
        let Some(face) = (1..=self.steps.len())
            .contains(&n)
            .then(|| self.at(n))
            .flatten()
        else {
            return false;
        };
        self.steps.truncate(n);
        self.seen.truncate(n);
        self.lost_names |= self.face.before != face.before;
        self.face = face;
        true
    }

    pub(crate) fn lost_names(&self) -> bool {
        self.lost_names
    }

    pub(crate) fn names_told(&mut self) {
        self.lost_names = false;
    }

    pub fn told(&self) -> Told {
        Told {
            mark: self.mark,
            work: self.work,
            steps: self.steps.clone(),
            seen: Some(self.seen.clone()),
        }
    }
}

/// A story as it was written, before anything in it was looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub mark: Id,
    pub work: u64,
    pub steps: Vec<Step>,
    pub seen: Option<Vec<u64>>,
}

impl Told {
    pub fn write(&self, w: W) -> W {
        let w = w.raw(&self.mark).u64(self.work);
        let w = w.u8(u8::from(self.seen.is_some()));
        let mut w = w.u32(self.steps.len() as u32);
        for (i, s) in self.steps.iter().enumerate() {
            w = s.write(w);
            if let Some(t) = &self.seen {
                w = w.u64(t.get(i).copied().unwrap_or(0));
            }
        }
        w
    }

    pub fn read(r: &mut R) -> Option<Told> {
        let (mark, work, times) = (r.take()?, r.u64()?, r.flag()?);
        let n = r.u32()? as usize;
        if n > MOST_STEPS {
            return None;
        }
        let (mut steps, mut seen) = (Vec::new(), Vec::new());
        for _ in 0..n {
            let left = r.0.len();
            steps.push(Step::read(r)?);
            if left - r.0.len() > MAX_ENTRY {
                return None;
            }
            if times {
                seen.push(r.u64()?);
            }
        }
        Some(Told {
            mark,
            work,
            steps,
            seen: times.then_some(seen),
        })
    }

    pub fn story(&self, now: u64) -> Result<(Story, Took), String> {
        Story::new(self.mark, self.work, &self.steps, self.seen.as_deref(), now)
    }
}

#[cfg(test)]
mod tests;
