//! Two directories keep each other up to date with their pilots
//! ([`crate::people`]). Both sides do the same, whoever called. Nothing here
//! knows how the messages travel, and nothing the other says is believed:
//! every story proves itself.

use crate::book::LONGEST_NAME;
use crate::people::{Parcel, People, Sums, Word};
use net::msg::{R, W};
use net::player::{Id, Proof};
use std::collections::{HashMap, HashSet, VecDeque};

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
    Named {
        number: u32,
        taken: bool,
    },
    /// [`crate::far::Far`]: who is where, and what is said.
    Far(Vec<u8>),
    /// What passwords of a group are proven with, in the hand of whoever
    /// began it.
    Lodge {
        mark: Id,
        lodge: Vec<u8>,
        sig: Proof,
    },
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
            Say::Named { number, taken } => W(vec![6]).u32(*number).u8(u8::from(*taken)).0,
            Say::Far(b) => W(vec![8]).raw(b).0,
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
                taken: r.flag()?,
            },
            8 => Say::Far(std::mem::take(&mut r.0).to_vec()),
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

/// The directory at the other end.
pub struct Mate {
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
    pub answers: Vec<(u32, bool)>,
    pub lodges: Vec<(Id, Vec<u8>, Proof)>,
    pub far: Vec<Vec<u8>>,
    /// When the other had the same as we for the last time.
    pub same: Option<u64>,
    /// His heaps that differ from ours, still to come.
    coming: HashSet<u8>,
    heard: bool,
    /// Heaps that differed at the last comparing, and pilots that came since.
    heaps_then: usize,
    came: usize,
}

const JUNK: &str = "That didn't look like a directory.";

impl Mate {
    pub fn new(word: Word) -> Mate {
        Mate {
            word,
            out: VecDeque::new(),
            heaps: VecDeque::new(),
            due: VecDeque::new(),
            rest: None,
            wants: VecDeque::new(),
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
            same: None,
            coming: HashSet::new(),
            heard: false,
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
            && self.out.is_empty())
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

    pub fn far(&mut self, b: Vec<u8>) {
        self.out.push_back(Say::Far(b).encode());
    }

    pub fn lodge(&mut self, mark: Id, lodge: Vec<u8>, sig: Proof) {
        self.out.push_back(Say::Lodge { mark, lodge, sig }.encode());
    }

    /// Is this name free there?
    pub fn ask(&mut self, number: u32, name: &str, id: Id) {
        let name = name.to_owned();
        self.out.push_front(Say::Name { number, name, id }.encode());
    }

    pub fn answer(&mut self, number: u32, taken: bool) {
        self.out.push_front(Say::Named { number, taken }.encode());
    }

    /// The other end told all its heaps once, and those that differ came.
    pub fn heard_all(&self) -> bool {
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
            (self.compared, self.moved) = (Some(now), false);
            self.barren.retain(|_, until| now < *until);
            return Some(Say::Sums(p.sums().clone()).encode());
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
                // (Perhaps he came from somebody else meanwhile.)
                if p.print(&id) != Some(print) && self.asked.insert(id, print).is_none() {
                    ids.push(id);
                }
            }
            if !ids.is_empty() {
                return Some(Say::Want(ids).encode());
            }
        }
        if self.rest.is_none() {
            if let Some(id) = self.due.pop_front() {
                let b = p.parcel(&id).map_or(Vec::new(), |p| p.write());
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
        let heap = self.heaps.pop_front()?;
        let all = p.heap(heap);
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
                let ours = p.sums();
                let other = (0..=255u8).filter(|n| {
                    let n = usize::from(*n);
                    ours[n] != theirs[n]
                });
                let other: Vec<u8> = other.collect();
                if other.is_empty() {
                    self.same = Some(now);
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
                if all.iter().any(|a| a.0[0] != heap) || self.heap.len() + all.len() > MOST_HEAP {
                    return Err(JUNK.into());
                }
                self.heap.extend(all);
                if last {
                    self.heard |= self.coming.remove(&heap) && self.coming.is_empty();
                    let all = std::mem::take(&mut self.heap);
                    let waits: HashSet<Id> = self.wants.iter().map(|w| w.0).collect();
                    for (id, print) in all {
                        let known = p.print(&id) == Some(print) || waits.contains(&id);
                        let barren = self.barren.get(&(id, print)).is_some_and(|t| now < *t);
                        if !known && !barren {
                            self.wants.push_back((id, print));
                        }
                    }
                }
            }
            Say::Name { number, name, id } => {
                if self.asks.len() < LINES {
                    self.asks.push((number, name, id));
                }
            }
            Say::Named { number, taken } => {
                if self.answers.len() < LINES {
                    self.answers.push((number, taken));
                }
            }
            Say::Far(b) => self.far.push(b),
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
                let done = p.take(&parcel.ok_or(JUNK)?, self.word, now);

                if let Some(why) = &p.broken {
                    return Err(why.clone());
                }
                // (That something in it isn't right is no reason to hang up:
                // he may have it from somebody else.)
                let news = done.as_ref().is_ok_and(|c| c.news);
                let later = done.ok().and_then(|c| c.took.waits);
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
