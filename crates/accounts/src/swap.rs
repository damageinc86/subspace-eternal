//! Two directories keep each other up to date with their pilots
//! ([`crate::people`]). Both sides do the same, whoever called. Nothing here
//! knows how the messages travel, and nothing the other says is believed:
//! every story proves itself.

use crate::book::LONGEST_NAME;
use crate::people::{Parcel, People, Played, Sums, Word};
use net::msg::{R, W};
use net::player::{Id, Proof};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// All is compared again this often, in seconds: should ever something not
/// have arrived.
const COMPARE: u64 = 120;
/// After pilots went over the line.
const SOON: u64 = 5;
/// Pilots asked for at once.
const AT_ONCE: usize = 64;
/// Ids in one message, and in one heap.
const LINES: usize = 1000;
const MOST_HEAP: usize = 100_000;
/// One story: a piece of it, and all.
const PIECE: usize = 48 * 1024;
const MOST_PARCEL: usize = 4 * 1024 * 1024;
/// What brought nothing isn't asked for again so long.
const BARREN: u64 = 3600;
/// Pilots to ask for at most; the next comparing brings the rest.
const MOST_WANTS: usize = 200_000;
/// All heaps aren't told anew sooner.
const REST: u64 = 3;
/// So much work for what is of no use, within so many seconds: then no more
/// of it is looked at for a while.
const WASTE: Duration = Duration::from_secs(5);
const SPAN: u64 = 60;
/// Times played in one message.
const PLAYS: usize = 250;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Say {
    /// All my heaps ([`People::sums`]).
    Sums(Sums),
    /// All of one heap, in several messages: `last` is the last.
    Heap {
        heap: u8,
        last: bool,
        all: Vec<(Id, [u8; 16])>,
    },
    Want(Vec<Id>),
    /// A piece of one pilot's [`Parcel`]. Nothing at all: he isn't here.
    Part {
        id: Id,
        last: bool,
        data: Vec<u8>,
    },
    /// Somebody new here wants this name: is it free?
    Name {
        number: u32,
        name: String,
        id: Id,
    },
    /// Nothing: free. Else what shows that somebody has it
    /// ([`People::proof_of_name`]).
    Named {
        number: u32,
        proof: Vec<u8>,
    },
    /// Up to when we know what each directory said of time played.
    Times(Vec<(Id, u64)>),
    /// Other directories we reach, for a zone or game: should we be gone.
    Places(Vec<String>),
    /// What is newer.
    Played {
        last: bool,
        all: Vec<(Id, Played)>,
    },
    /// [`crate::far::Far`]: who is where, and what is said.
    Far(Vec<u8>),
    /// [`crate::results::Exchange`]: what zones say of matches and pilots.
    Results(Vec<u8>),
    /// What passwords of a group are proven with, in the hand of whoever
    /// began it.
    Lodge {
        mark: Id,
        lodge: Vec<u8>,
        sig: Proof,
    },
    /// The network of directories ([`crate::network`]), and who wants to stand in
    /// its line.
    Network(Vec<u8>),
    Wish(Vec<u8>),
}

impl Say {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Say::Sums(all) => W(vec![1]).list(all, |w, s| w.raw(s)).0,
            Say::Heap { heap, last, all } => {
                let w = W(vec![2, *heap]).u8(u8::from(*last));
                w.list(all, |w, (id, p)| w.raw(id).raw(p)).0
            }
            Say::Want(all) => W(vec![3]).list(all, |w, id| w.raw(id)).0,
            Say::Name { number, name, id } => W(vec![5]).u32(*number).text(name).raw(id).0,
            Say::Named { number, proof } => W(vec![6]).u32(*number).bytes(proof).0,
            Say::Times(all) => W(vec![9]).list(all, |w, (id, t)| w.raw(id).u64(*t)).0,
            Say::Places(all) => W(vec![11]).list(all, |w, a| w.text(a)).0,
            Say::Played { last, all } => {
                let w = W(vec![10]).u8(u8::from(*last));
                w.list(all, |w, (id, p)| p.write(w.raw(id))).0
            }
            Say::Far(b) => W(vec![8]).raw(b).0,
            Say::Results(b) => W(vec![12]).raw(b).0,
            Say::Network(b) => W(vec![13]).raw(b).0,
            Say::Wish(b) => W(vec![14]).raw(b).0,
            Say::Lodge { mark, lodge, sig } => W(vec![7]).raw(mark).bytes(lodge).raw(sig).0,
            Say::Part { id, last, data } => (W(vec![4]).raw(id).u8(u8::from(*last))).bytes(data).0,
        }
    }

    pub fn decode(b: &[u8]) -> Option<Say> {
        let mut r = R(b);
        let s = match r.u8()? {
            1 => Say::Sums((r.list(|r| r.take())).filter(|s| s.len() == 256)?),
            2 => Say::Heap {
                heap: r.u8()?,
                last: r.flag()?,
                all: r.list(|r| Some((r.take()?, r.take()?)))?,
            },
            3 => Say::Want(r.list(|r| r.take())?),
            4 => Say::Part {
                id: r.take()?,
                last: r.flag()?,
                data: r.bytes(PIECE)?,
            },
            5 => Say::Name {
                number: r.u32()?,
                name: r.text(LONGEST_NAME)?,
                id: r.take()?,
            },
            6 => Say::Named {
                number: r.u32()?,
                proof: r.bytes(PIECE)?,
            },
            9 => Say::Times(r.list(|r| Some((r.take()?, r.u64()?)))?),
            11 => Say::Places(
                (r.list(|r| r.text(net::directory::MAX_ADDRESS)))
                    .filter(|a| a.len() <= crate::say::MOST_KNOWN)?,
            ),
            10 => Say::Played {
                last: r.flag()?,
                all: r.list(|r| Some((r.take()?, Played::read(r)?)))?,
            },
            8 => Say::Far(std::mem::take(&mut r.0).to_vec()),
            12 => Say::Results(std::mem::take(&mut r.0).to_vec()),
            13 => Say::Network(std::mem::take(&mut r.0).to_vec()),
            14 => Say::Wish(std::mem::take(&mut r.0).to_vec()),
            7 => Say::Lodge {
                mark: r.take()?,
                lodge: r.bytes(1024)?,
                sig: r.take()?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(s)
    }
}

/// Who talks with whom. What passwords are proven with only directories have,
/// and the player himself (owner, 2026-12-28).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Two directories.
    Equals,
    /// We are a directory; the other end keeps a copy: a game or a zone.
    ToCopy,
    /// We keep the copy.
    Copy,
}

/// The directory at the other end.
pub struct Mate {
    kind: Kind,
    word: Word,
    /// To be sent, small things only: stories are made when there is room.
    out: VecDeque<Vec<u8>>,
    /// Heaps and pilots to send.
    heaps: VecDeque<u8>,
    due: VecDeque<Id>,
    /// Of the one that is being sent.
    rest: Option<(Id, Vec<u8>)>,
    /// To be asked for, and asked for already.
    wants: VecDeque<(Id, [u8; 16])>,
    waits: HashSet<Id>,
    asked: HashMap<Id, [u8; 16]>,
    part: Option<(Id, Vec<u8>)>,
    /// Lines of the heap that is arriving.
    heap: Vec<(Id, [u8; 16])>,
    /// So much of him was no use to us: until when not again.
    barren: HashMap<(Id, [u8; 16]), u64>,
    compared: Option<u64>,
    /// Pilots came or went since: compare soon, to say that all is there.
    moved: bool,
    /// Names the other end asked for, and its answers about ours.
    pub asks: Vec<(u32, String, Id)>,
    pub answers: Vec<(u32, Vec<u8>)>,
    pub lodges: Vec<(Id, Vec<u8>, Proof)>,
    pub far: Vec<Vec<u8>>,
    pub results: Vec<Vec<u8>>,
    pub networks: Vec<Vec<u8>>,
    pub wishes: Vec<Vec<u8>>,
    /// Other directories, as he told last.
    pub places: Option<Vec<String>>,
    /// The same of ours, as we told him.
    pub told_places: Vec<String>,
    /// When the other had the same as we for the last time.
    pub same: Option<u64>,
    /// His heaps that differ from ours, still to come.
    coming: HashSet<u8>,
    heard: bool,
    /// When he told his last.
    told: Option<u64>,
    /// Pilots that differ, and stay so.
    pub differ: usize,
    /// When each had all pilots of the other for the last time, also if the last
    /// change of some isn't taken by both.
    pub there: Option<u64>,
    /// At this comparing one of the two has a pilot that the other lacks.
    lacks: bool,
    /// Whose change wasn't taken here, and why. For the log.
    pub notes: Vec<(Id, String)>,
    /// Time played: to be asked for; what he wants, still to go; all of his
    /// came once.
    ask_times: bool,
    plays: Option<VecDeque<(Id, Played)>>,
    all_played: bool,
    /// Since when, and how much, was of no use.
    waste: (u64, Duration),
    /// Heaps that differed at the last comparing, and pilots that came since.
    heaps_then: usize,
    came: usize,
}

const JUNK: &str = "That didn't look like a directory.";

impl Mate {
    pub fn new(word: Word, kind: Kind) -> Mate {
        Mate {
            kind,
            word,
            out: VecDeque::new(),
            heaps: VecDeque::new(),
            due: VecDeque::new(),
            rest: None,
            wants: VecDeque::new(),
            waits: HashSet::new(),
            asked: HashMap::new(),
            part: None,
            heap: Vec::new(),
            barren: HashMap::new(),
            compared: None,
            moved: false,
            asks: Vec::new(),
            answers: Vec::new(),
            lodges: Vec::new(),
            far: Vec::new(),
            results: Vec::new(),
            networks: Vec::new(),
            wishes: Vec::new(),
            places: None,
            told_places: Vec::new(),
            same: None,
            coming: HashSet::new(),
            heard: false,
            told: None,
            differ: 0,
            there: None,
            lacks: false,
            notes: Vec::new(),
            ask_times: false,
            plays: None,
            all_played: false,
            waste: (0, Duration::ZERO),
            heaps_then: 0,
            came: 0,
        }
    }

    /// Whether anything of either side is on its way.
    pub fn busy(&self) -> bool {
        !(self.wants.is_empty()
            && self.asked.is_empty()
            && self.heaps.is_empty()
            && self.due.is_empty()
            && self.rest.is_none()
            && self.plays.is_none()
            && self.out.is_empty())
    }

    /// Our owner chose the other one.
    pub fn is_chosen(&self) -> bool {
        self.word != Word::None
    }

    /// How much of what differs is here, from 0 to 1.
    pub fn so_far(&self) -> Option<f32> {
        let waits = self.wants.len() + self.asked.len();
        if self.heaps_then == 0 || (waits == 0 && self.coming.is_empty()) {
            return None;
        }
        let heaps = 1.0 - self.coming.len() as f32 / self.heaps_then as f32;
        Some(heaps * self.came as f32 / (self.came + waits).max(1) as f32)
    }

    /// He gave us too much that is of no use.
    fn is_wasting(&mut self, now: u64) -> bool {
        if !(self.waste.0..self.waste.0 + SPAN).contains(&now) {
            self.waste = (now, Duration::ZERO);
        }
        self.waste.1 >= WASTE
    }

    pub fn far(&mut self, b: Vec<u8>) {
        self.out.push_back(Say::Far(b).encode());
    }

    /// Told again only if something changed.
    pub fn tell_places(&mut self, all: Vec<String>) {
        if self.told_places != all {
            self.out.push_back(Say::Places(all.clone()).encode());
            self.told_places = all;
        }
    }

    pub fn network(&mut self, b: &[u8]) {
        self.out.push_back(Say::Network(b.to_vec()).encode());
    }

    pub fn wish(&mut self, w: &crate::network::Wish) {
        self.out.push_back(Say::Wish(w.write()).encode());
    }

    pub fn lodge(&mut self, mark: Id, lodge: Vec<u8>, sig: Proof) {
        self.out.push_back(Say::Lodge { mark, lodge, sig }.encode());
    }

    /// Is this name free there?
    pub fn ask(&mut self, number: u32, name: &str, id: Id) {
        let name = name.to_owned();
        self.out.push_front(Say::Name { number, name, id }.encode());
    }

    /// `proof`: nothing if it is free.
    pub fn answer(&mut self, number: u32, proof: Vec<u8>) {
        // (Too long to tell: then he doesn't hear of it.)
        let proof = Some(proof).filter(|p| p.len() <= PIECE).unwrap_or_default();
        self.out.push_front(Say::Named { number, proof }.encode());
    }

    /// The other end told all its heaps once, and those that differ came; and
    /// time played.
    pub fn heard_all(&self) -> bool {
        self.heard && self.all_played
    }

    /// Its heaps at least.
    pub fn compared(&self) -> bool {
        self.heard
    }

    /// Something of this pilot is new here.
    pub fn tell(&mut self, id: &Id) {
        if !self.due.contains(id) {
            self.due.push_back(*id);
        }
    }

    /// The next message, if there is one. To be asked while the line has
    /// room.
    pub fn next(&mut self, p: &People, now: u64) -> Option<Vec<u8>> {
        let soon = self.moved && !self.busy();
        let wait = if soon { SOON } else { COMPARE };
        if self.compared.is_none_or(|t| now >= t + wait || now < t) {
            (self.compared, self.moved, self.ask_times) = (Some(now), false, true);
            self.barren.retain(|_, until| now < *until);
            return Some(Say::Sums(p.sums(self.kind == Kind::Equals).clone()).encode());
        }
        if let Some(m) = self.out.pop_front() {
            return Some(m);
        }
        if self.asked.len() < AT_ONCE / 2 && !self.wants.is_empty() {
            let mut ids = Vec::new();
            while self.asked.len() < AT_ONCE {
                let Some((id, print)) = self.wants.pop_front() else {
                    break;
                };
                self.waits.remove(&id);
                // (Perhaps he came from somebody else meanwhile.)
                if p.print(&id, self.kind == Kind::Equals) != Some(print)
                    && self.asked.insert(id, print).is_none()
                {
                    ids.push(id);
                }
            }
            if !ids.is_empty() {
                return Some(Say::Want(ids).encode());
            }
        }
        if self.rest.is_none() {
            if let Some(id) = self.due.pop_front() {
                let b = p.parcel(&id).map_or(Vec::new(), |mut p| {
                    if self.kind == Kind::ToCopy {
                        p.sealed.clear();
                    }
                    p.write()
                });
                self.rest = Some((id, b));
            }
        }
        if let Some((id, mut b)) = self.rest.take() {
            let more = b.split_off(b.len().min(PIECE));
            let last = more.is_empty();
            if !last {
                self.rest = Some((id, more));
            }
            self.moved = true;
            return Some(Say::Part { id, last, data: b }.encode());
        }
        if let Some(mut all) = self.plays.take() {
            let rest = all.split_off(all.len().min(PLAYS));
            let last = rest.is_empty();
            if !last {
                self.plays = Some(rest);
            }
            let all = all.into();
            return Some(Say::Played { last, all }.encode());
        }
        let nothing = self.heaps.is_empty() && self.asked.is_empty();
        // (Now all pilots are here whose time may come.)
        if self.ask_times && self.heard && nothing {
            self.ask_times = false;
            return Some(Say::Times(p.times()).encode());
        }
        let heap = self.heaps.pop_front()?;
        let all = p.heap(heap, self.kind == Kind::Equals);
        let n = all.chunks(LINES).count().max(1);
        for i in 0..n {
            let all = all.chunks(LINES).nth(i).unwrap_or_default().to_vec();
            let last = i + 1 == n;
            self.out.push_back(Say::Heap { heap, last, all }.encode());
        }
        self.out.pop_front()
    }

    /// Of which pilots something is new here: the others are to be told.
    /// `Err`: that is no directory, or ours can't save anything.
    pub fn hear(&mut self, m: &[u8], p: &mut People, now: u64) -> Result<Option<Id>, String> {
        match Say::decode(m).ok_or(JUNK)? {
            Say::Sums(theirs) => {
                if self.told.is_some_and(|t| (t..t + REST).contains(&now)) {
                    return Ok(None);
                }
                (self.told, self.differ, self.lacks) = (Some(now), 0, false);
                self.heap.clear();
                let ours = p.sums(self.kind == Kind::Equals);
                let other = (0..=255u8).filter(|n| {
                    let n = usize::from(*n);
                    ours[n] != theirs[n]
                });
                let other: Vec<u8> = other.collect();
                if other.is_empty() {
                    (self.same, self.there) = (Some(now), Some(now));
                } else if self.compared.is_none_or(|t| now >= t + REST) {
                    // (He tells what is in his heaps when he heard our sums. They
                    // would come in two minutes.)
                    self.compared = None;
                }
                self.coming = other.iter().copied().collect();
                self.heard = other.is_empty();
                if !self.busy() {
                    (self.heaps_then, self.came) = (other.len(), 0);
                }
                for n in other {
                    if !self.heaps.contains(&n) {
                        self.heaps.push_back(n);
                    }
                }
            }
            Say::Heap { heap, last, all } => {
                if !self.coming.contains(&heap) {
                    return Ok(None);
                }
                if all.iter().any(|a| a.0[0] != heap) || self.heap.len() + all.len() > MOST_HEAP {
                    return Err(JUNK.into());
                }
                self.heap.extend(all);
                if last {
                    self.heard |= self.coming.remove(&heap) && self.coming.is_empty();
                    let all = std::mem::take(&mut self.heap);
                    let ours = p.heap(heap, self.kind == Kind::Equals);
                    self.lacks |= ours.iter().any(|o| !all.iter().any(|a| a.0 == o.0));
                    for (id, print) in all {
                        self.lacks |= p.print(&id, self.kind == Kind::Equals).is_none();
                        let known = p.print(&id, self.kind == Kind::Equals) == Some(print)
                            || self.waits.contains(&id);
                        let barren = self.barren.get(&(id, print)).is_some_and(|t| now < *t);
                        self.differ += usize::from(!known && barren);
                        if !known && !barren && self.wants.len() < MOST_WANTS {
                            self.wants.push_back((id, print));
                            self.waits.insert(id);
                        }
                    }
                    if self.heard && self.coming.is_empty() && !self.lacks {
                        self.there = Some(now);
                    }
                }
            }
            Say::Name { number, name, id } => {
                if self.asks.len() < LINES {
                    self.asks.push((number, name, id));
                }
            }
            Say::Named { number, proof } => {
                if self.answers.len() < 50 {
                    self.answers.push((number, proof));
                }
            }
            Say::Times(theirs) => {
                if self.plays.is_none() {
                    self.plays = Some(p.played_since(&theirs).into());
                }
            }
            Say::Played { last, all } => {
                if !self.is_wasting(now) {
                    let began = Instant::now();
                    let news = p.take_played(all, now)?;
                    if !news {
                        self.waste.1 += began.elapsed();
                    }
                }
                self.all_played |= last;
            }
            Say::Far(b) => self.far.push(b),
            Say::Results(b) => {
                if self.results.len() < 1000 {
                    self.results.push(b);
                }
            }
            Say::Network(b) => {
                if self.networks.len() < 4 && b.len() <= crate::network::LONGEST {
                    self.networks.push(b);
                }
            }
            Say::Wish(b) => {
                if self.wishes.len() < 50 {
                    self.wishes.push(b);
                }
            }
            Say::Places(all) => self.places = Some(all),
            Say::Lodge { mark, lodge, sig } => {
                if self.lodges.len() < crate::say::MOST_MARKS {
                    self.lodges.push((mark, lodge, sig));
                }
            }
            Say::Want(ids) => {
                if ids.len() > AT_ONCE || self.due.len() > MOST_HEAP {
                    return Err(JUNK.into());
                }
                ids.iter().for_each(|id| self.tell(id));
            }
            Say::Part { id, last, data } => {
                let (whom, all) = self.part.get_or_insert((id, Vec::new()));
                if *whom != id || all.len() + data.len() > MOST_PARCEL {
                    return Err(JUNK.into());
                }
                all.extend(data);
                if !last {
                    return Ok(None);
                }
                let all = self.part.take().expect("just put in").1;
                let print = self.asked.remove(&id);
                self.moved = true;
                self.came += 1;
                if all.is_empty() {
                    return Ok(None);
                }
                let parcel = Parcel::read(&all).filter(|p| p.id() == Some(id));
                let mut parcel = parcel.ok_or(JUNK)?;
                if self.kind == Kind::Copy {
                    parcel.sealed.clear();
                }
                if self.is_wasting(now) {
                    return Ok(None);
                }
                let began = Instant::now();
                let done = p.take(&parcel, self.word, now);
                let good = |c: &crate::people::Change| c.news && c.took.lost.is_empty();
                if !done.as_ref().is_ok_and(good) {
                    self.waste.1 += began.elapsed();
                }

                if let Some(why) = &p.broken {
                    return Err(why.clone());
                }
                // (That something in it isn't right is no reason to hang up:
                // he may have it from somebody else.)
                let news = done.as_ref().is_ok_and(|c| c.news);
                let took = done.ok().map(|c| c.took).unwrap_or_default();
                let later = took.waits;
                let why = match (later, took.why) {
                    (Some(t), _) => Some(format!(
                        "a change of his counts here only from {} on",
                        crate::board::date(t)
                    )),
                    (_, Some(why)) => Some(format!("a change of his isn't taken here: {why}")),
                    _ => None,
                };
                if let Some(why) = why.filter(|_| self.notes.len() < 100) {
                    self.notes.push((id, why));
                }
                if let (Some(print), false) = (print, news) {
                    let until = later.unwrap_or(now + BARREN);
                    if self.barren.len() < MOST_HEAP {
                        self.barren.insert((id, print), until.min(now + BARREN));
                    }
                }
                return Ok(news.then_some(id));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
