//! What the room asks of the game itself. The room lets players in and
//! passes on their ships and chat; the arena behind this trait knows the
//! rules (bots, flags, greens, doors, game modes).

use crate::chain::Deed;
use crate::records::{Match, Period, Record, Stats};
use net::msg::{Bots, Flying, Score, Shot, ToClient, ToServer};
use net::player::Id;

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// A file of the zone, for those who join.
#[derive(Clone, Debug)]
pub struct SharedFile {
    /// Below the game folder, with `/`.
    pub path: String,
    pub data: Arc<Vec<u8>>,
    pub sha: [u8; 32],
}

impl SharedFile {
    pub fn new(path: String, data: Vec<u8>) -> SharedFile {
        SharedFile {
            sha: net::cert::sha256(&data),
            path,
            data: Arc::new(data),
        }
    }
}

/// What the arenas of one zone know of each other.
#[derive(Debug, Default)]
pub struct House {
    /// Who is in which arena: nobody's name is used twice in a zone.
    names: Mutex<Vec<(u16, String)>>,
    /// And by key: nobody's record is written by two.
    keys: Mutex<Vec<(u16, Id)>>,
    /// Pilots who are at the door of one arena while their broken connection
    /// sits in another.
    back: Mutex<Vec<Id>>,
    /// People and bots in each.
    counts: Vec<AtomicUsize>,
    /// What `?getnews` tells.
    news: Mutex<String>,
    /// `?cheater`, for the owners in all arenas.
    calls: Mutex<(usize, Vec<String>)>,
}

impl House {
    pub fn new(arenas: usize) -> House {
        House {
            names: Mutex::default(),
            keys: Mutex::default(),
            back: Mutex::default(),
            counts: (0..arenas).map(|_| AtomicUsize::new(0)).collect(),
            news: Mutex::default(),
            calls: Mutex::default(),
        }
    }

    /// The name he gets, no longer free from now on.
    pub fn name(&self, arena: u16, wanted: &str, bots: &[String]) -> String {
        let mut all = self.names.lock().unwrap_or_else(|e| e.into_inner());
        let taken: Vec<&str> = (all.iter().map(|n| &n.1))
            .chain(bots)
            .map(String::as_str)
            .collect();
        let name = crate::name::unique(wanted, &taken);
        all.push((arena, name.clone()));
        name
    }

    pub fn left(&self, arena: u16, name: &str) {
        let mut all = self.names.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|n| (n.0, &n.1[..]) != (arena, name));
    }

    /// Whether nobody else in the zone plays with this key; from now on he
    /// does.
    pub fn key(&self, arena: u16, key: &Id) -> bool {
        let mut all = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        let free = !all.iter().any(|k| k.1 == *key);
        if free {
            all.push((arena, *key));
        }
        free
    }

    /// Whether another arena than `arena` has somebody with this key; if so
    /// it is asked to let him go in case he is only a broken connection.
    pub fn elsewhere(&self, arena: u16, key: &Id) -> bool {
        let there = {
            let all = self.keys.lock().unwrap_or_else(|e| e.into_inner());
            all.iter().any(|k| k.1 == *key && k.0 != arena)
        };
        let mut back = self.back.lock().unwrap_or_else(|e| e.into_inner());
        back.retain(|k| k != key);
        if there {
            back.push(*key);
        }
        there
    }

    /// He waits no longer.
    pub fn no_more_back(&self, key: &Id) {
        let mut back = self.back.lock().unwrap_or_else(|e| e.into_inner());
        back.retain(|k| k != key);
    }

    /// Who is back at another arena's door.
    pub fn back(&self) -> Vec<Id> {
        self.back.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_news(&self, t: &str) {
        t.clone_into(&mut self.news.lock().unwrap_or_else(|e| e.into_inner()));
    }

    pub fn news(&self) -> String {
        self.news.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn call(&self, t: String) {
        let mut c = self.calls.lock().unwrap_or_else(|e| e.into_inner());
        c.1.push(t);
        if c.1.len() > 50 {
            c.1.remove(0);
            c.0 += 1;
        }
    }

    /// Calls after the first `told`.
    /// And how many there were.
    pub fn calls(&self, told: usize) -> (usize, Vec<String>) {
        let all = self.calls.lock().unwrap_or_else(|e| e.into_inner());
        let new = all.1.get(told.saturating_sub(all.0)..);
        (all.0 + all.1.len(), new.unwrap_or_default().to_vec())
    }

    /// Everybody's, once.
    pub fn keys(&self) -> Vec<Id> {
        let all = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().map(|k| k.1).collect()
    }

    pub fn key_left(&self, arena: u16, key: &Id) {
        let mut all = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|k| *k != (arena, *key));
    }

    pub fn count(&self, arena: u16, n: usize) {
        if let Some(c) = self.counts.get(arena as usize) {
            c.store(n, Relaxed);
        }
    }

    /// People in the whole zone.
    pub fn people(&self) -> usize {
        self.names.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn counts(&self) -> Vec<u16> {
        let n = |c: &AtomicUsize| c.load(Relaxed).min(65_535) as u16;
        self.counts.iter().map(n).collect()
    }
}

/// For the zone's record book: what people did, up to where a match ended
/// or began.
#[derive(Clone, Debug, Default)]
pub struct News {
    /// Whose, his name, what he did.
    pub people: Vec<(Id, String, Record<Id>)>,
    /// What happened to people, one by one.
    pub deeds: Vec<Deed<Id>>,
    /// Then the match was over (`None`: it isn't kept).
    pub end: Option<Option<Match>>,
    /// Or then one began: its kind, and when (seconds since 1970).
    pub begin: Option<(String, u64)>,
}

/// Who a message is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    All,
    /// All but this player.
    Others(u16),
    One(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Out {
    pub to: To,
    pub reliable: bool,
    pub message: ToClient,
}

/// What an owner wants of the arena's bots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotOrder {
    /// The line-up as it should be.
    Bots(Bots),
    /// Who may change them (`zones::rights::Rule` as text).
    Rule(String),
    /// Start with these from now on.
    Keep,
    /// Back to those it starts with.
    Starting,
}

/// The bots as they are, for the owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BotsNow {
    pub bots: Bots,
    pub note: String,
    pub rule: String,
    pub as_started: bool,
}

pub trait Arena {
    /// Somebody comes in with ship `ship` (index in `ShipKind::ALL`): his
    /// id here, and what he flies on which team.
    fn enter(&mut self, name: &str, ship: u8, host: bool) -> (u16, Flying);

    fn leave(&mut self, id: u16);

    /// Names in use that aren't people's (bots).
    fn names(&self) -> Vec<String> {
        Vec::new()
    }

    /// Bot `id`'s name.
    fn bot_name(&self, _id: u16) -> Option<String> {
        None
    }

    /// Player `id`'s line of the scoreboard.
    fn score(&self, _id: u16) -> Score {
        Score::default()
    }

    fn set_score(&mut self, _id: u16, _score: Score) {}

    /// Whose record player `id`'s is, if anybody's.
    /// The player is this pilot of the zone's pilot database.
    fn pilot(&mut self, _id: u16, _pilot: Id) {}
    fn known(&mut self, _id: u16, _key: Option<Id>) {}

    /// What he did in the zone so far, by the record book.
    fn past(&mut self, _id: u16, _stats: &Stats) {}

    /// What player `id` did since he came in, for `?stats`: for those who
    /// have no record of their own, and for the game being played.
    fn stats(&self, _id: u16, _period: Period) -> Stats {
        Stats::default()
    }

    /// What people did since the last call, in order; the last is what goes
    /// on. Unless `all`, only when a match began or ended since.
    fn take_news(&mut self, _all: bool) -> Vec<News> {
        Vec::new()
    }

    /// The beacon ends: so does what is being played.
    fn end(&mut self) {}

    /// The host reset the zone's scores: everybody's, bots too.
    fn reset_scores(&mut self) {}

    /// All that newcomer `id` must be told to see the arena as it is, after
    /// who the other people are.
    fn show(&mut self, _id: u16) -> Vec<ToClient> {
        Vec::new()
    }

    /// Player `id` said this. Positions and shots are of a possible time
    /// and place; `false` refuses a change of ship or team.
    fn hear(&mut self, id: u16, m: &ToServer, now: u32) -> bool;

    /// One hundredth of a second, after everybody was heard.
    fn tick(&mut self, now: u32);

    /// Player `id` is an owner now, or no longer.
    fn set_host(&mut self, _id: u16, _is: bool) {}

    /// The owner's order. `Err`: why it can't be carried out.
    fn order(&mut self, _o: &BotOrder) -> Result<(), String> {
        Err("There are no bots here.".into())
    }

    fn bots_now(&self) -> BotsNow {
        BotsNow::default()
    }

    /// Whether `viewer` may see how much energy and which items player `id`
    /// has.
    fn sees(&self, _viewer: &Flying, _id: u16) -> bool {
        true
    }

    /// From this far away nobody hears of a ship's positions, in pixels
    /// (ASSS `Net:PositionExtraPixels`).
    fn position_range(&self) -> i64 {
        8000
    }

    /// How far away a shot is told of, in pixels (ASSS `Net:BulletPixels`,
    /// `Net:WeaponPixels`). None: everybody hears of it.
    fn shot_range(&self, _: &Shot) -> Option<i64> {
        None
    }

    /// What to send, in order.
    fn take_out(&mut self) -> Vec<Out> {
        Vec::new()
    }

    fn take_log(&mut self) -> Vec<String> {
        Vec::new()
    }
}
