//! What the copies of a Team versus arena share, so that one queue makes the
//! matches of all of them (owner, 2026-12-31: "several team versus matches at
//! once from one queue"): who is where, who waits for a match, groups,
//! ratings, and which copy has room. Each copy runs on its own thread; the
//! first one makes the matches. An arena alone has a hall of its own.

use crate::matchmaking::{Groups, Queue};
use crate::rating::Rating;
use std::sync::{Arc, Mutex, MutexGuard};

/// Who left one copy has so long to turn up in another (ticks).
const MOVING: u32 = 500;

#[derive(Clone, Debug)]
pub struct Hall(Arc<Mutex<Inner>>);

/// Why somebody goes to another copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// His match is there.
    Match,
    Sub,
    Return,
}

/// A pilot, wherever he is.
#[derive(Clone, Debug)]
pub(crate) struct Person {
    pub no: u32,
    pub name: String,
    /// The copy he is in, and his number there.
    pub at: Option<(usize, u16)>,
    gone: u32,
    pub rating: Option<Rating>,
    /// To be told him where he is.
    pub mail: Vec<String>,
    /// Where he is to go, and what for.
    pub go: Option<(usize, Want)>,
    /// He was sent.
    pub sent: bool,
}

/// How one copy is.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub name: String,
    /// Its place among the zone's arenas.
    pub zone: usize,
    /// No match is on, and none is about to begin.
    pub free: bool,
    /// Bots play in its match.
    pub bots: bool,
    /// It has a seat to sub into.
    pub open: bool,
    /// People who play there, and those who may come back to their seat.
    pub plays: Vec<String>,
    pub waits: Vec<String>,
    /// Who is to play there now.
    pub call: Option<[Vec<u32>; 2]>,
}

#[derive(Debug, Default)]
pub(crate) struct Inner {
    /// Ticks of the first copy.
    pub now: u32,
    pub queue: Queue<u32>,
    pub groups: Groups<u32>,
    /// Who must wait before he may queue, by name, and until when.
    pub barred: Vec<(String, u32)>,
    /// Who goes back into the queue after each match.
    pub again: Vec<u32>,
    pub people: Vec<Person>,
    pub arenas: Vec<State>,
    last: u32,
}

impl Hall {
    /// `arenas`: each copy's place among the zone's arenas, and its name.
    pub fn new(arenas: &[(usize, String)]) -> Hall {
        let state = |(zone, name): &(usize, String)| State {
            zone: *zone,
            name: name.clone(),
            free: true,
            ..State::default()
        };
        Hall(Arc::new(Mutex::new(Inner {
            arenas: arenas.iter().map(state).collect(),
            ..Inner::default()
        })))
    }

    /// (Nobody may hold it while he asks for it again.)
    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Inner {
    /// The number everybody knows him by, new if he is.
    pub fn person(&mut self, arena: usize, id: u16, name: &str) -> u32 {
        let at = Some((arena, id));
        for p in self.people.iter_mut().filter(|p| p.at == at) {
            if p.name == name {
                return p.no;
            }
            // (Somebody else has that number now.)
            (p.at, p.gone) = (None, self.now);
        }
        if let Some(p) = self.people.iter_mut().find(|p| p.name == name) {
            p.at = at;
            return p.no;
        }
        self.last += 1;
        self.people.push(Person {
            no: self.last,
            name: name.to_owned(),
            at,
            gone: 0,
            rating: None,
            mail: Vec::new(),
            go: None,
            sent: false,
        });
        self.last
    }

    pub fn at(&mut self, arena: usize, id: u16) -> Option<&mut Person> {
        (self.people.iter_mut()).find(|p| p.at == Some((arena, id)))
    }

    pub fn of(&self, no: u32) -> Option<&Person> {
        self.people.iter().find(|p| p.no == no)
    }

    pub fn name(&self, no: u32) -> String {
        self.of(no).map(|p| p.name.clone()).unwrap_or_default()
    }

    pub fn rating(&self, no: u32) -> Rating {
        self.of(no).and_then(|p| p.rating).unwrap_or_default()
    }

    pub fn mail(&mut self, no: u32, text: String) {
        if let Some(p) = self.people.iter_mut().find(|p| p.no == no) {
            p.mail.push(text);
        }
    }

    /// He is to go to that copy.
    pub fn send(&mut self, no: u32, to: usize, want: Want) {
        if let Some(p) = self.people.iter_mut().find(|p| p.no == no) {
            (p.go, p.sent) = (Some((to, want)), false);
        }
    }

    /// Player `id` left copy `arena`; perhaps for another one.
    pub fn went(&mut self, arena: usize, id: u16) {
        let now = self.now;
        if let Some(p) = self.at(arena, id) {
            (p.at, p.gone) = (None, now);
        }
        if self.arenas.len() < 2 {
            self.tidy(0);
        }
    }

    fn forget(&mut self, no: u32) {
        self.queue.remove(&no);
        self.groups.forget(&no);
        self.again.retain(|a| *a != no);
        self.people.retain(|p| p.no != no);
    }

    fn tidy(&mut self, wait: u32) {
        let gone: Vec<u32> = (self.people.iter())
            .filter(|p| p.at.is_none() && self.now.wrapping_sub(p.gone) >= wait)
            .map(|p| p.no)
            .collect();
        for no in gone {
            self.forget(no);
        }
    }

    /// Every tick of the first copy.
    pub fn tick(&mut self) {
        self.now = self.now.wrapping_add(1);
        self.tidy(if self.arenas.len() < 2 { 0 } else { MOVING });
    }

    /// Another copy than `arena` that is so.
    pub fn other(&self, arena: usize, is: impl Fn(&State) -> bool) -> Option<usize> {
        (0..self.arenas.len()).find(|&i| i != arena && is(&self.arenas[i]))
    }
}
