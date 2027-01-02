//! One running zone: lets players in, passes on what they do.
//!
//! As a SubSpace server does (ASSS `game.c`): every player's own computer
//! says where his ship is; the server checks that it makes sense and passes
//! it on to the others.

use crate::arena::BotOrder;
use crate::arena::{Arena, House, To};
use crate::bans::{self, Bans};
use crate::book::{Book, PageIn};
use crate::chain::Sig;
use crate::control::{Owners, Wire};
use crate::door::{different, Guest};
use crate::pilots::{Roll, Taken};
use crate::records::{Match, Period};
use crate::results;
use accounts::pilot::{unix, Pass};
use net::cert::Identity;
use net::control::{ArenaNow, Order, Person};
use net::link::Nobody;
use net::link::{Acceptor, Link, LinkEvent};
use net::msg::{ChatKind, Flying, Position, ToClient, ToServer, Who, PIECE, PROTOCOL};
use net::player::{proven, Id, Proof, NOBODY};
use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// No sign of life for this long (ASSS `Net:DropTimeout`).
const SILENCE: u32 = 3000;
/// Time to say hello after connecting.
const HELLO: u32 = 1000;
/// Messages a second one player may send before he is let go.
const FLOOD: u32 = 500;
/// Chat lines in ten seconds before the rest is dropped.
const CHATTER: u32 = 20;
/// Scores go into the book this often, besides when somebody leaves.
const KEEP: u32 = 1000;
/// A page of the record at least this often, while anything happens.
const PAGE: u32 = 6000;
/// And this often while people fight.
const SOON: u32 = 1000;
/// Signatures go into the chain after a match, when it ends, and at least
/// this often.
const SIGN: u32 = 6000;
/// A player with our key in use who has said nothing for this long is a
/// connection that broke: the new one takes his place.
const GONE: u32 = 700;
/// Who can come in within ten seconds.
const RUSH: u32 = 200;
/// How long another arena has to let a broken connection go (ticks).
const LET_GO: u32 = 30;
/// Deaths in a row, each worth 100 ticks.
const DYING: u32 = 700;
/// Lines in the log about what one player's game did wrong.
const GRUMBLES: u32 = 10;
/// Lines in the log about one player's changes of ship and team.
const CHANGES: u32 = 100;
/// Antiwarp is on ([`Position::status`], `sim::ship::flags`): some of those
/// positions go to everybody (ASSS `Net:AntiWarpSendPercent`, 5).
const ANTIWARP: u8 = 8;
/// A player's screen until his game tells: 1024 x 768.
const SCREEN: i64 = 1024 + 768;
/// Nobody sees more at once.
const WIDEST: u16 = 8000;

/// How a player's connection has been.
#[derive(Default)]
struct Line {
    ping: u16,
    /// Of 1000 packets, in the last minute.
    lost: u16,
    /// Lowest and highest ping since the last line in the log.
    span: Option<(u16, u16)>,
    /// Packets sent and lost up to then.
    before: (u64, u64),
}

/// So many bytes waiting for one player: his game doesn't take them, and
/// they must not pile up without end.
const STUCK: usize = 4 << 20;
/// Messages of notes one player may send in a minute.
const NOTES: u32 = 6;
/// Longest copy of a record taken from a player.
const MOST_GIFT: usize = 96 << 20;
/// Signatures wait this long for the others'.
const SIGNING: u32 = 300;
/// How long the beacon waits for the last signatures when it ends.
const LAST_WORD: std::time::Duration = std::time::Duration::from_millis(800);
/// Only pages this new are signed.
const NEW: u32 = 2000;
/// One who goes waits no longer than this for his signature, and then for
/// the disk.
const GOING: u32 = 30;
/// Totals because somebody came: no more often than this.
const COMING: u32 = 6000;
/// Of the whole record, this much may be on its way to somebody: the game
/// goes on beside it.
const QUEUE: usize = 4 * PIECE;
pub const MOST_PLAYERS: usize = 128;
/// The map in pixels.
const MAP: i16 = 1024 * 16;

/// He told us that he is going: his last page, and its way to the disk.
struct Leaving {
    since: u32,
    page: Option<u32>,
    saving: Option<std::thread::JoinHandle<()>>,
    done: bool,
}

/// Somebody at the door, his hello, his key, and since when he waits.
type Waiting = (Box<dyn Link>, Vec<u8>, Id, u32);

#[derive(Clone, Debug)]
pub struct Config {
    /// A built-in zone's key ("svs"), or the crate's file name.
    pub zone: String,
    pub zone_name: String,
    /// The game's version, shown when versions differ.
    pub version: String,
    /// Known only to the host's own game.
    pub host_secret: u128,
    /// Which arena of the zone this is.
    pub arena: u16,
    pub house: Arc<House>,
    /// The way back to the door, for those who go to another arena.
    pub door: Option<Sender<Guest>>,
    /// Where scores are kept, and this arena's place in it.
    pub book: Option<(Arc<Book>, usize)>,
    /// The places in it of the other copies of this arena: `?stats` counts
    /// them all as one.
    pub also: Vec<usize>,
    /// Players who have the host's rights because of who they are.
    pub owners: Arc<Owners>,
    /// Who is kept out.
    pub bans: Arc<Bans>,
    /// The pilots the zone knows; none in a LAN beacon.
    pub roll: Option<Arc<Roll>>,
    /// What it signs results with, if it knows pilots.
    pub hand: Option<Arc<Identity>>,
    /// People in the whole zone at most.
    pub most: usize,
}

struct Player {
    id: u16,
    /// Whose record this is; `None`: nobody's.
    key: Option<Id>,
    name: String,
    /// For the owner, should he want him out.
    who: bans::Who,
    /// He went on to another arena.
    moved: bool,
    /// The zone knows pilots, and he is none.
    guest: bool,
    /// The name of his squad, as everybody was told.
    squad: String,
    flying: Flying,
    link: Box<dyn Link>,
    /// Newest position passed on.
    at: Option<Position>,
    /// Where others are, to go to him in one message.
    pack: Vec<(u16, Position)>,
    /// The time of his newest position or death.
    newest: Option<u32>,
    heard: u32,
    /// Messages and chat lines in the current count, and since when.
    messages: (u32, u32),
    chatter: (u32, u32),
    /// When he last asked for records.
    asked: Option<u32>,
    /// The records he waits for.
    wants: Option<Option<u32>>,
    /// Positions refused, for the log.
    refused: u32,
    host: bool,
    /// His number in the arena's chain.
    number: Option<u32>,
    /// He showed that he has the key he signs with there.
    signs: bool,
    /// He wants his score reset, or the whole record.
    clears: bool,
    wants_whole: bool,
    /// The whole record on its way to him, and how much has gone.
    whole: Option<(Vec<u8>, usize)>,
    reading: Option<std::thread::JoinHandle<Vec<u8>>>,
    /// The records he wants to see are being written out.
    showing: Option<std::thread::JoinHandle<Vec<Vec<u8>>>>,
    /// What he remembers of the chain, and `?stats` he asked for.
    remembers: Option<u32>,
    wants_stats: Vec<(Option<u16>, Period)>,
    /// When his score was last cleared.
    cleared: u32,
    showed: bool,
    /// Entries of the record when he was told of it.
    book_at: u32,
    dying: (u32, u32),
    leaving: Option<Leaving>,
    /// Messages of notes from him, in the current count.
    notes: (u32, u32),
    offered: bool,
    /// The copy he gives back, as far as it has come; and the check of it.
    gift: Option<Vec<u8>>,
    checking: Option<std::thread::JoinHandle<Result<&'static str, String>>>,
    whole_at: Option<u32>,
    grumbles: u32,
    changes: u32,
    /// How much of the map he sees, width and height together.
    screen: i64,
    /// Rides on this player.
    rides: Option<u16>,
    line: Line,
}

pub struct Room {
    config: Config,
    door: Box<dyn Acceptor>,
    arena: Box<dyn Arena>,
    /// Connected, but hasn't said hello yet, and since when.
    knocking: Vec<(Box<dyn Link>, u32)>,
    /// Those whose broken connection is let go in another arena first.
    back: Vec<Waiting>,
    /// The next tick hasn't begun yet ([`Room::pass_on`]).
    early: bool,
    players: Vec<Player>,
    /// How many are in each arena, as everybody here was told.
    counts: Vec<u16>,
    /// The season of the scores here.
    season: u32,
    /// What isn't in a page yet, and since when.
    page: PageIn,
    page_since: u32,
    /// Matches that are over, to be told ([`ToClient::Result`]).
    results: Vec<ToClient>,
    /// Calls (`?cheater`) told to the owners here.
    calls: usize,
    /// Entries of the chain everybody here was told.
    told: u32,
    /// Everybody's newest signature that isn't in the chain yet, and older
    /// ones it doesn't stand for.
    newest: BTreeMap<u32, Sig>,
    sigs: Vec<Sig>,
    /// A match ended with this page: its signatures are waited for, since
    /// when.
    ended: Option<(u32, u32)>,
    last_page: u32,
    /// When the last totals were written.
    summed: u32,
    /// The totals of this session, and who signed them.
    totals: std::collections::BTreeSet<u32>,
    sealed: std::collections::BTreeSet<(u32, u32)>,
    /// Our word how far the record goes, as last told.
    vouched: Option<(u32, Proof)>,
    signed_at: u32,
    /// Ticks this arena has run. (The clock jumps when the computer slept.)
    ran: u32,
    rush: (u32, u32),
    log: Vec<String>,
    /// The newest tick.
    now: u32,
    /// To the owner's desk, in a public zone.
    wire: Option<Wire>,
    /// How long ticks take, smoothed, in millionths of a second.
    tick_us: f32,
    dice: u32,
}

/// A place and time a ship can be at now. The time may be a little off
/// either way: clocks are only read to a few ticks.
fn believable(x: i16, y: i16, time: u32, now: u32) -> bool {
    let late = now.wrapping_sub(time) as i32;
    (0..MAP).contains(&x) && (0..MAP).contains(&y) && (-100..=SILENCE as i32).contains(&late)
}

/// Counts `n`, starting again every `every` ticks; the count so far.
fn count((n, since): &mut (u32, u32), now: u32, every: u32) -> u32 {
    if now.wrapping_sub(*since) >= every {
        (*n, *since) = (0, now);
    }
    *n += 1;
    *n
}

/// A long text as messages.
fn pieces(all: &[u8], message: impl Fn(bool, Vec<u8>) -> ToClient) -> Vec<Vec<u8>> {
    let n = all.len().div_ceil(PIECE).max(1);
    (0..n)
        .map(|k| {
            let data = all[k * PIECE..all.len().min((k + 1) * PIECE)].to_vec();
            message(k + 1 == n, data).encode()
        })
        .collect()
}

impl Player {
    /// Where player `id` is, with what this one may know of him.
    fn tell_position(&mut self, arena: &dyn Arena, id: u16, at: Position, reliable: bool) {
        let at = if arena.sees(&self.flying, id) {
            at
        } else {
            at.hidden()
        };
        if reliable || at.flash {
            (self.link).send(reliable, ToClient::Position { id, at }.encode());
            return;
        }
        // (Only the newest counts.)
        self.pack.retain(|p| p.0 != id);
        self.pack.push((id, at));
    }
}

impl Room {
    pub fn new(config: Config, door: Box<dyn Acceptor>, arena: Box<dyn Arena>) -> Room {
        let entries = |(b, place): &(Arc<Book>, usize)| b.head(*place).map(|h| h.1);
        let config_entries = config.book.as_ref().and_then(entries).unwrap_or(0);
        Room {
            season: config.book.as_ref().map_or(0, |b| b.0.season()),
            config,
            door,
            arena,
            knocking: Vec::new(),
            back: Vec::new(),
            early: false,
            players: Vec::new(),
            counts: Vec::new(),
            page: PageIn::default(),
            page_since: 0,
            calls: 0,
            results: Vec::new(),
            told: config_entries,
            newest: BTreeMap::new(),
            sigs: Vec::new(),
            ended: None,
            last_page: 0,
            summed: 0,
            totals: Default::default(),
            sealed: Default::default(),
            vouched: None,
            signed_at: 0,
            ran: 0,
            rush: (0, 0),
            now: 0,
            log: Vec::new(),
            wire: None,
            tick_us: 0.0,
            dice: 1,
        }
    }

    /// Whom the owner controls the arena from.
    pub fn obey(&mut self, wire: Wire) {
        self.wire = Some(wire);
    }

    /// A tick took so long.
    pub fn took(&mut self, us: f32) {
        self.tick_us += (us - self.tick_us) * 0.02;
    }

    /// Carry out what the owners ordered, and show them how it is.
    fn controls(&mut self, now: u32) {
        let Some(wire) = self.wire.take() else { return };
        let mut fresh = now.is_multiple_of(50);
        while let Ok((seat, o)) = wire.orders.try_recv() {
            fresh = true;
            let done = self.obeyed(&o);
            let Ok(mut shown) = wire.shown.lock() else {
                break;
            };
            if let Order::Bots { order, .. } = o {
                shown.done.retain(|d| d.0 != seat);
                shown.done.push((seat, order));
                // (Of seats long left, too.)
                let old = shown.done.len().saturating_sub(64);
                shown.done.drain(..old);
                shown.version += 1;
            }
            if let Err(why) = done {
                self.log.push(format!("order refused: {why}"));
                shown.no.push((seat, why));
                // (He may show it as if it were done.)
                shown.version += 1;
            }
        }
        if fresh {
            let mut b = self.arena.bots_now();
            // (Names chosen while the zone wasn't running.)
            let roll = self.config.roll.as_ref();
            if let Some(r) = roll.filter(|_| b.rule.contains("\npilot = - ")) {
                let (mut rule, unknown) = r.who_is_who(&b.rule);
                // Once all pilots are known: whoever makes that name later
                // isn't who was meant.
                if unknown.is_some() && r.now().state == "in use" {
                    let good = rule.lines().filter(|l| !l.starts_with("pilot = - "));
                    rule = good.map(|l| format!("{l}\n")).collect();
                    self.log
                        .push("chosen pilots nobody knows were taken off the list".into());
                }
                if rule != b.rule {
                    let _ = self.arena.order(&BotOrder::Rule(rule));
                    b = self.arena.bots_now();
                }
            }
            let mut all = ArenaNow {
                arena: self.config.arena,
                people: (self.players.iter())
                    .map(|p| Person {
                        id: p.id,
                        name: p.name.clone(),
                        ship: p.flying.ship,
                        freq: p.flying.freq,
                        spectating: p.flying.spectating,
                        owner: p.host,
                        ping: p.line.ping,
                        lost: p.line.lost,
                    })
                    .collect(),
                order: 0,
                bots: b.bots,
                note: b.note,
                rule: b.rule,
                as_started: b.as_started,
                tick_us: self.tick_us as u32,
            };
            if let Ok(mut shown) = wire.shown.lock() {
                // (That alone is no news, but now and then.)
                if !now.is_multiple_of(500) {
                    all.tick_us = shown.now.tick_us;
                    for p in &mut all.people {
                        if let Some(o) = shown.now.people.iter().find(|o| o.id == p.id) {
                            (p.ping, p.lost) = (o.ping, o.lost);
                        }
                    }
                }
                if shown.version == 0 || shown.now != all {
                    shown.now = all;
                    shown.version += 1;
                }
            }
        }
        self.wire = Some(wire);
    }

    fn obeyed(&mut self, o: &Order) -> Result<(), String> {
        match o {
            Order::Bots { bots, .. } => self.arena.order(&BotOrder::Bots(bots.clone())),
            Order::Rule { rule, .. } => {
                let roll = self.config.roll.as_ref();
                let (rule, unknown) = match roll {
                    Some(r) => r.who_is_who(rule),
                    None => (rule.clone(), None),
                };
                if let Some(n) = unknown {
                    return Err(format!("No pilot of this zone's database is called {n}."));
                }
                self.arena.order(&BotOrder::Rule(rule))
            }
            Order::KeepBots { .. } => self.arena.order(&BotOrder::Keep),
            Order::StartingBots { .. } => self.arena.order(&BotOrder::Starting),
            Order::Owner {
                player, name, is, ..
            } => {
                let his = |p: &&mut Player| p.id == *player && p.name == *name;
                let p = self.players.iter_mut().find(his);
                let p = p.ok_or("He has left the arena.")?;
                if p.guest && *is {
                    return Err(format!(
                        "{name} has no account. He makes one in the hangar: Zones, \"Add Zone...\" beside Online Zones, \"Your pilot\". Then he can be an owner."
                    ));
                }
                let key = p.key.ok_or_else(|| {
                    format!(
                        "{}'s game has no key here, so it can't be told who he is.",
                        p.name
                    )
                })?;
                self.config.owners.set(&key, *is);
                p.host = *is;
                self.log.push(format!(
                    "player {player} is {} owner",
                    if *is { "an" } else { "no longer an" }
                ));
                self.arena.set_host(*player, *is);
                Ok(())
            }
            Order::Kick {
                player,
                name,
                minutes,
                reason,
                ..
            } => {
                let his = |p: &Player| p.id == *player && p.name == *name;
                let i = self.players.iter().position(his);
                let i = i.ok_or("He has left the arena.")?;
                if self.players[i].host {
                    return Err(format!(
                        "{name} is an owner of this zone. Press [No longer owner] first."
                    ));
                }
                let who = &self.players[i].who;
                let why = (self.config.bans).add(who, *minutes, reason, unix())?;
                let now = self.now;
                self.let_go(i, now, &why);
                Ok(())
            }
            Order::Say(t) => {
                self.say(0, t);
                Ok(())
            }
            // (The desk sees to those.)
            _ => Ok(()),
        }
    }

    pub fn players(&self) -> usize {
        self.players.len()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        self.log.extend(self.arena.take_log());
        std::mem::take(&mut self.log)
    }

    /// One hundredth of a second; `now` is the zone's clock.
    /// Who came into a squad, or left it: everybody is told.
    fn see_to_squads(&mut self) {
        let Some(roll) = &self.config.roll else {
            return;
        };
        let all: Vec<Id> = self.players.iter().map(|p| p.who.key).collect();
        let mut news = Vec::new();
        let Some(squads) = roll.squads(&all) else {
            return;
        };
        for (p, s) in self.players.iter_mut().zip(squads) {
            if !p.guest && p.squad != s {
                news.push((p.id, s.clone()));
                p.squad = s;
            }
        }
        if !news.is_empty() {
            self.tell_others(usize::MAX, true, &ToClient::Squads(news));
        }
    }

    /// What came in since the last tick goes on at once, as in the original's
    /// servers: waiting for `next`, the tick it belongs to, would cost 5 ms on
    /// average.
    pub fn pass_on(&mut self, next: u32) {
        self.early = true;
        for i in 0..self.players.len() {
            self.listen(i, next);
        }
        self.send_packs();
        self.early = false;
    }

    pub fn tick(&mut self, now: u32) {
        self.now = now;
        self.ran = self.ran.wrapping_add(1);
        while let Some((link, first)) = self.door.accept_met() {
            match first {
                Some(hello) => self.admit(link, &hello, now, false),
                None => self.knocking.push((link, now)),
            }
        }
        self.controls(now);
        self.answer_the_door(now);
        self.let_back(now);
        for i in 0..self.players.len() {
            self.listen(i, now);
        }
        let (count, calls) = self.config.house.calls(self.calls);
        self.calls = count;
        for t in calls {
            self.tell_host(&t);
        }
        self.arena.tick(now);
        self.send_out();
        self.send_packs();
        // Here everybody has been told just what the arena has counted: only
        // now a page can be compared.
        self.write_records(now, now.is_multiple_of(100));
        // (Owner, 2026-12-25: every ten seconds while anything happens; at
        // once when a match begins or ends and when somebody comes or goes.)
        let since = self.ran.wrapping_sub(self.page_since);
        if !self.page.deeds.is_empty() && since >= SOON {
            self.write_page(now, false);
        }
        if self.ran.wrapping_sub(self.page_since) >= PAGE {
            self.turn_page(now);
        }
        // (It turns a page too, so not before everybody was told.)
        self.clear_out(now);
        for i in 0..self.players.len() {
            self.serve(i, now);
        }
        if now.is_multiple_of(100) {
            self.see_to_squads();
            self.feel_lines(now.is_multiple_of(6000));
            self.tell_counts();
            self.follow_reset(now);
        }
        if now.is_multiple_of(KEEP) {
            for i in 0..self.players.len() {
                self.keep(i);
            }
        }
        if now.is_multiple_of(100) {
            self.vouch();
        }
        let all = |page: u32| {
            let mut signs = self.players.iter().filter(|p| p.signs);
            signs.all(|p| self.has_signed(p, page))
        };
        let done = |(page, since): (u32, u32)| all(page) || now.wrapping_sub(since) >= SIGNING;
        let over = self.ended.is_some_and(done);
        if over || self.ran.wrapping_sub(self.signed_at) >= SIGN {
            self.write_signatures();
            // (Signed totals after each match: whatever becomes of the
            // session, its result is confirmed.)
            if over {
                self.sum_up();
            }
        }
        self.answer_records(now);
        self.tell_entries();
    }

    /// What people did goes into the book, and into a page of the chain
    /// when a match began or ended.
    fn write_records(&mut self, now: u32, all: bool) {
        let mut news = self.arena.take_news(all).into_iter().peekable();
        let Some((book, place)) = self.config.book.clone() else {
            return;
        };
        let cut = |n: &crate::arena::News| n.end.is_some() || n.begin.is_some();
        let mut cuts = false;
        while let Some(n) = news.next() {
            for (key, name, r) in n.people {
                book.add(self.season, &key, &name, place, &r);
                self.page.did.entry(key).or_default().merge(&r);
            }
            if let Some(Some(m)) = &n.end {
                self.log.push(format!(
                    "{} over after {} s: {} ({} people)",
                    m.head.kind, m.head.seconds, m.head.result, m.head.people
                ));
            }
            self.page.deeds.extend(n.deeds);
            (self.page.end, self.page.begin) = (n.end, n.begin);
            let here = self.page.end.is_some() || self.page.begin.is_some();
            cuts |= here;
            // What came after it in the same moment has a page too.
            let more = news.peek().is_some_and(|n| cut(n) || !n.people.is_empty());
            if here || cuts && !self.page.did.is_empty() {
                self.write_page(now, more);
            }
        }
    }

    /// All that isn't in a page yet goes into one.
    fn turn_page(&mut self, now: u32) {
        self.write_records(now, true);
        self.write_page(now, false);
    }

    fn write_page(&mut self, now: u32, more: bool) {
        let Some((book, place)) = self.config.book.clone() else {
            return;
        };
        for i in 0..self.players.len() {
            self.keep(i);
        }
        let mut p = std::mem::take(&mut self.page);
        let since = self.ran.wrapping_sub(self.page_since);
        let empty = p.did.is_empty() && p.end.is_none() && p.begin.is_none();
        if empty && !more && !book.scores_wait(place) {
            // (A little of what was done may still be on its way.)
            self.page_since = self.ran.wrapping_sub(since.min(200));
            return;
        }
        p.seconds = since / 100;
        self.page_since = self.ran.wrapping_sub(since % 100);
        let end = p.end.is_some();
        let over = p.end.as_ref().and_then(|m| m.clone());
        p.season = self.season;
        p.more = more;
        p.here = (self.players.iter())
            .filter_map(|p| Some((p.key?, p.host)))
            .collect();
        p.others = (self.players.len() - p.here.len()) as u32;
        let Some((entry, _)) = book.page(place, p) else {
            return;
        };
        self.last_page = entry;
        if end {
            self.ended = Some((entry, now));
        }
        self.tell_entries();
        if let Some(m) = over {
            let r = self.result(&m, &book, place);
            self.results.extend(r);
        }
        // (Games judge all pages of one moment together.)
        if !more {
            for m in std::mem::take(&mut self.results) {
                self.tell_others(usize::MAX, true, &m);
            }
        }
    }

    /// A match is over: every pilot's game says to his directory whether that
    /// is what it saw.
    fn result(&mut self, m: &Match, book: &Book, place: usize) -> Option<ToClient> {
        let hand = self.config.hand.as_ref()?;
        let roll = self.config.roll.as_ref();
        let (chain, head) = book.last_match(place)?;
        let is_pilot = |k: &Id| roll.is_none_or(|r| r.since(k) > 0);
        let g = results::game_of(m, &head, chain, &self.config.zone_name, is_pilot);
        match accounts::results::Signed::new(g?, hand) {
            Ok(g) => {
                self.log.push(format!(
                    "match {} is told to {} pilots' games",
                    head.number,
                    g.pilots().len()
                ));
                Some(ToClient::Result(g.encode()))
            }
            Err(e) => {
                self.log.push(format!("ERROR {e}"));
                None
            }
        }
    }

    fn has_signed(&self, p: &Player, page: u32) -> bool {
        let Some(n) = p.number else { return false };
        let his = self.newest.get(&n).is_some_and(|s| s.page >= page);
        self.sealed.contains(&(n, page)) || his && !self.totals.contains(&page)
    }

    /// The totals up to now, for all to sign: when somebody comes or goes,
    /// and at the end.
    fn sum_up(&mut self) {
        let found = (self.config.book.as_ref()).and_then(|(b, place)| b.sum(*place));
        if let Some(entry) = found {
            (self.last_page, self.summed) = (entry, self.ran);
            self.totals.insert(entry);
            while self.totals.len() > 100 {
                self.totals.pop_first();
            }
            let first = self.totals.first().copied().unwrap_or(0);
            self.sealed.retain(|s| s.1 >= first);
            self.tell_entries();
        }
    }

    fn write_signatures(&mut self) {
        (self.ended, self.signed_at) = (None, self.ran);
        let mut sigs = std::mem::take(&mut self.sigs);
        sigs.extend(std::mem::take(&mut self.newest).into_values());
        // (One under an earlier page says no more than a later one, and
        // would keep that page there for good. Totals need their own.)
        let all: Vec<_> = sigs.iter().map(|s| (s.who, s.page, s.from)).collect();
        sigs.retain(|s| {
            let newer = |a: &(u32, u32, u32)| a.0 == s.who && a.1 > s.page && a.2 <= s.from;
            self.totals.contains(&s.page) || !all.iter().any(newer)
        });
        if let Some((book, place)) = self.config.book.as_ref().filter(|_| !sigs.is_empty()) {
            book.sign(*place, sigs);
        }
    }

    /// How far the record surely goes, signed, for everybody to pass on.
    fn vouch(&mut self) {
        let found = (self.config.book.as_ref()).and_then(|(b, place)| b.vouch(*place));
        let Some((entries, sig)) = found.filter(|f| self.vouched.is_none_or(|v| v.0 < f.0)) else {
            return;
        };
        self.vouched = Some((entries, sig));
        self.tell_others(usize::MAX, true, &ToClient::Vouched { entries, sig });
    }

    /// A copy of the record from a player: asked for when the host wants it,
    /// and checked on a thread of its own.
    fn take_gift(&mut self, i: usize) {
        let Some((book, place)) = self.config.book.clone() else {
            return;
        };
        let p = &mut self.players[i];
        if p.offered && p.gift.is_none() && p.checking.is_none() && book.is_wanted(place, &p.name) {
            p.gift = Some(Vec::new());
            p.link.send(true, ToClient::Give.encode());
            self.log
                .push(format!("player {}: asked for his copy of the record", p.id));
        }
        if !p.checking.as_ref().is_some_and(|c| c.is_finished()) {
            return;
        }
        let r = p.checking.take().and_then(|c| c.join().ok());
        let r = r.unwrap_or_else(|| Err("a mistake in the game".into()));
        p.offered = false;
        book.no_offer(place, &p.name);
        let what = match &r {
            Ok(real) => format!(
                "{}'s copy of this zone's records is here. {real} It is put back the next time \
                 you deploy the zone.",
                p.name
            ),
            Err(e) => format!("{}'s copy of the records can't be used: {e}.", p.name),
        };
        self.log.push(what.clone());
        book.tell(what);
    }

    /// One who is going: all he did is in a page, he signs it, and it is on
    /// the disk with the beacon's signature, before he is let go.
    fn see_off(&mut self, i: usize, now: u32) {
        let Some(l) = self.players[i].leaving.as_ref().filter(|l| !l.done) else {
            return;
        };
        let late = |t: u32| now.wrapping_sub(l.since) >= t;
        let Some(page) = l.page else {
            self.turn_page(now);
            self.sum_up();
            let last = self.last_page;
            if let Some(l) = &mut self.players[i].leaving {
                l.page = Some(last);
            }
            return;
        };
        let p = &self.players[i];
        let signed = !p.signs || self.has_signed(p, page);
        match &l.saving {
            None if signed || late(GOING) => {
                let book = self.config.book.as_ref().map(|b| b.0.clone());
                self.write_signatures();
                self.tell_entries();
                let save = move || {
                    let _ = book.map(|b| b.save());
                };
                let t = std::thread::Builder::new().spawn(save).ok();
                if let Some(l) = &mut self.players[i].leaving {
                    l.done = t.is_none();
                    l.saving = t;
                }
            }
            Some(t) if t.is_finished() || late(3 * GOING) => {
                self.vouch();
                let p = &mut self.players[i];
                p.link.send(true, ToClient::Goodbye.encode());
                if let Some(l) = &mut p.leaving {
                    l.done = true;
                }
            }
            _ => {}
        }
    }

    /// Commands to the zone itself.
    fn command(&mut self, i: usize, text: &str) {
        let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
        let rest = net::directory::plain(rest, 200);
        let answers = match word {
            "?getnews" => {
                let news = self.config.house.news();
                if news.is_empty() {
                    vec!["This zone has no news.".into()]
                } else {
                    let words: Vec<char> = news.chars().collect();
                    // (One message holds so much.)
                    let all = words.chunks(net::msg::MAX_TEXT);
                    all.map(|c| c.iter().collect()).collect()
                }
            }
            "?cheater" if rest.is_empty() => {
                vec!["Type ?cheater and what is wrong. It goes to the zone's owners.".into()]
            }
            "?cheater" => {
                let (p, c) = (&self.players[i], &self.config);
                let t = format!("?cheater from {} in arena {}: {rest}", p.name, c.arena + 1);
                self.log.push(t.clone());
                c.house.call(t);
                let here = (c.house.keys().iter()).any(|k| c.owners.has(k));
                vec![if here {
                    "The zone's owners were told.".into()
                } else {
                    "No owner is here just now. It was written down for them.".into()
                }]
            }
            // (As ASSS's `auth_ban.c`; who may not is not answered there.)
            "?kick" if self.players[i].host => {
                vec!["This command only operates when targeting one specific player.".into()]
            }
            "?listkick" if self.players[i].host => {
                let now = unix();
                let mut out = vec!["Active kicks:".to_owned()];
                for b in self.config.bans.shown(now).1 {
                    let by = if b.by.is_empty() { "Zone Host" } else { &b.by };
                    let left = match b.until {
                        0 => "for good".into(),
                        u => format!("{} left", bans::left(u.saturating_sub(now))),
                    };
                    let one = format!("{} {} by {by} ({}) ({left})", b.number, b.name, b.reason);
                    match out.last_mut() {
                        Some(l) if out_of(l, &one) => *l = format!("{l}, {one}"),
                        _ => out.push(one),
                    }
                }
                out.truncate(20);
                out
            }
            "?delkick" | "?liftkick" if self.players[i].host => {
                let n = rest.trim().parse::<u32>().ok();
                vec![match n.map(|n| self.config.bans.lift(n)) {
                    Some(Ok(name)) => {
                        self.log.push(format!("\"{name}\" is let in again"));
                        format!("{name} may come in again.")
                    }
                    Some(Err(e)) => e,
                    None => {
                        "Type ?delkick and the number in front of his name in ?listkick.".into()
                    }
                }]
            }
            _ => return,
        };
        self.answer(i, answers);
    }

    fn answer(&mut self, i: usize, all: Vec<String>) {
        for text in all {
            let m = ToClient::Chat {
                kind: ChatKind::Arena,
                from: u16::MAX,
                text,
            };
            self.players[i].link.send(true, m.encode());
        }
    }

    /// `?kick [-s SECONDS | -m MINUTES | SECONDS] [message]`, sent to a player
    /// (ASSS `auth_ban.c`, `Ckick`).
    fn kick(&mut self, i: usize, to: u16, params: &str, now: u32) {
        let me = &self.players[i];
        if !me.host || me.id == to {
            return;
        }
        let Some(t) = self.players.iter().position(|p| p.id == to) else {
            return self.answer(i, vec!["This command only works on players.".into()]);
        };
        let (secs, message) = kick_time(params);
        let (his, mine) = (self.players[t].name.clone(), self.players[i].name.clone());
        if self.players[t].host {
            self.answer(
                i,
                vec!["You don't have permission to use ?kick on that player.".into()],
            );
            return self.answer(t, vec![format!("{mine} tried to use ?kick on you.")]);
        }
        let who = &self.players[t].who;
        let bans = &self.config.bans;
        let (secs, done) = match bans.add_for(who, secs, message, &mine, unix()) {
            // (He goes at least.)
            Err(e) if secs > 0 => {
                let done = bans.add_for(who, 0, message, &mine, unix());
                self.answer(i, vec![e]);
                (0, done)
            }
            done => (secs, done),
        };
        match done {
            Err(e) => self.answer(i, vec![e]),
            Ok(why) => {
                self.log
                    .push(format!("\"{mine}\" kicked \"{his}\" for {secs} s"));
                let (m, s) = (secs / 60, secs % 60);
                self.answer(
                    i,
                    vec![match secs {
                        120.. => format!("Kicked '{his}' for {m} minutes and {s} second(s)."),
                        60.. => format!("Kicked '{his}' for 1 minute and {s} second(s)."),
                        2.. => format!("Kicked '{his}' for {s} seconds."),
                        _ => format!("Kicked '{his}'."),
                    }],
                );
                self.let_go(t, now, &why);
            }
        }
    }

    fn tell_host(&mut self, text: &str) {
        let m = ToClient::Chat {
            kind: ChatKind::Arena,
            from: u16::MAX,
            text: text.into(),
        };
        for p in self.players.iter_mut().filter(|p| p.host) {
            p.link.send(true, m.encode());
        }
    }

    /// New entries of the chain go to everybody here.
    fn tell_entries(&mut self) {
        let Some((book, place)) = &self.config.book else {
            return;
        };
        let (new, now) = book.entries_after(*place, self.told);
        self.told = now;
        for text in new {
            for m in pieces(text.as_bytes(), |last, data| ToClient::Entry { last, data }) {
                for p in &mut self.players {
                    p.link.send(true, m.clone());
                }
            }
        }
    }

    /// To a newcomer: what this arena's record is, up to now.
    fn tell_book(&mut self, i: usize) {
        // One who plays without a record has nothing to watch over.
        if self.players[i].key.is_none() {
            return;
        }
        let Some((book, place)) = self.config.book.clone() else {
            return;
        };
        self.tell_entries();
        let Some((id, entries, head)) = book.head(place) else {
            return;
        };
        // (Told to everybody a moment ago; another thread's reset since then
        // comes to them as an entry.)
        if entries != self.told {
            self.tell_entries();
            return self.tell_book(i);
        }
        self.players[i].book_at = entries;
        let here: Vec<u32> = self.players.iter().filter_map(|p| p.number).collect();
        let persons = book.persons(place, &here);
        // (And whether the host put a copy back: whoever remembers what was
        // there before learns why it isn't there any more.)
        let back = crate::chain::Block {
            returned: book.returned(place),
            ..Default::default()
        };
        let persons: String = persons.iter().map(|p| p.write()).collect();
        let persons = persons + &back.write();
        let m = ToClient::Book {
            id,
            entries,
            head,
            key: book.signs(place).unwrap_or(NOBODY),
            era: book.era(place),
            persons,
        };
        self.players[i].link.send(true, m.encode());
        if let Some((entries, sig)) = self.vouched {
            let m = ToClient::Vouched { entries, sig };
            self.players[i].link.send(true, m.encode());
        }
        let p = &mut self.players[i];
        if let Some(k) = &p.key {
            p.number = book.person(place, k, &p.name, None);
        }
    }

    /// His key, signature or question about the chain.
    fn hear_signer(&mut self, i: usize, m: ToServer) {
        let Some((book, place)) = self.config.book.clone() else {
            return;
        };
        let p = &mut self.players[i];
        let (Some(own), Some(number)) = (p.key, p.number) else {
            return;
        };
        match m {
            ToServer::Signer { key, proof } => {
                let connection = p.link.connection().unwrap_or_default();
                if key == NOBODY || !proven(&key, &connection, &proof) {
                    return self.grumble(i, "his signing key isn't his");
                }
                let had = book.signs_with(place, number);
                if had.is_some_and(|k| k != key) {
                    let what = "ERROR the record names another signing key for player";
                    return self.log.push(format!("{what} {}", p.id));
                }
                book.person(place, &own, &p.name, Some(key));
                p.signs = true;
            }
            ToServer::Signed { page, from, sig } => {
                let new = page <= self.told && page + NEW > self.told && from <= page;
                let had = self.newest.get(&number).copied();
                // (Totals he may have to count first: his signature under
                // them comes when it comes.)
                let total = self.totals.contains(&page);
                let had = match total {
                    true => self.sealed.contains(&(number, page)),
                    false => had.is_some_and(|h| h.page >= page),
                };
                if !new || !p.signs || had {
                    return;
                }
                let s = Sig {
                    page,
                    who: number,
                    from,
                    sig,
                };
                if !book.is_signed(place, &s) {
                    return self.grumble(i, "his signature doesn't fit");
                }
                if total {
                    self.sealed.insert((number, page));
                    return self.sigs.push(s);
                }
                // The new one stands for the one before, if he agreed with
                // everything between them.
                if let Some(old) = self.newest.insert(number, s).filter(|o| o.from != from) {
                    self.sigs.push(old);
                }
            }
            _ => {}
        }
    }

    /// A line in the log about what somebody's game did wrong; not without
    /// end.
    fn grumble(&mut self, i: usize, what: &str) {
        let p = &mut self.players[i];
        p.grumbles += 1;
        if p.grumbles <= GRUMBLES {
            self.log.push(format!("ERROR player {}: {what}", p.id));
        }
    }

    /// At the end of a tick: what he asked for that needs a page first.
    fn serve(&mut self, i: usize, now: u32) {
        for (of, period) in std::mem::take(&mut self.players[i].wants_stats) {
            self.write_records(now, true);
            self.show_stats(i, of, period);
        }
        let Some((book, place)) = self.config.book.clone() else {
            let p = &mut self.players[i];
            if std::mem::take(&mut p.clears) {
                self.arena.hear(p.id, &ToServer::ScoreReset, now);
            }
            return;
        };
        self.see_off(i, now);
        self.take_gift(i);
        let p = &mut self.players[i];
        if p.clears && now.wrapping_sub(p.cleared) >= 100 {
            (p.clears, p.cleared) = (false, now);
            self.turn_page(now);
            let p = &self.players[i];
            if let Some(k) = &p.key {
                // (Nothing to clear is no news.)
                for place in std::iter::once(place).chain(self.config.also.iter().copied()) {
                    if !book.stats(k, place, false).is_empty() || book.score(k, place).is_some() {
                        book.reset_own(k, place);
                    }
                }
            }
            self.arena.hear(p.id, &ToServer::ScoreReset, now);
        }
        let p = &mut self.players[i];
        // (Once is enough for anybody.)
        if let Some(n) = p.remembers.take().filter(|_| !p.showed) {
            p.showed = true;
            // (Only up to where it was when he came: the rest comes as
            // entries.)
            let to = self.players[i].book_at;
            let all = book.proof_after(place, n, to);
            for m in pieces(&all, |last, data| ToClient::Since { last, data }) {
                self.players[i].link.send(true, m);
            }
        }
        let p = &mut self.players[i];
        let ready = p.whole_at.is_none_or(|t| now.wrapping_sub(t) >= 1000);
        if p.wants_whole && p.whole.is_none() && p.reading.is_none() && ready {
            (p.wants_whole, p.whole_at) = (false, Some(now));
            self.turn_page(now);
            if let Some((view, path, len)) = book.snapshot(place) {
                // (A long file takes a while: not on the arena's time.)
                let read = move || {
                    use std::io::Read;
                    let mut all = format!("place\t{place}\n{}", view.write()).into_bytes();
                    let mut file = Vec::new();
                    let r = std::fs::File::open(path);
                    let _ = r.and_then(|f| f.take(len).read_to_end(&mut file));
                    all.extend(net::veil::salvage(Default::default(), &file).0);
                    all
                };
                self.players[i].reading = std::thread::Builder::new().spawn(read).ok();
            }
        }
        let p = &mut self.players[i];
        if p.reading.as_ref().is_some_and(|t| t.is_finished()) {
            let all = p.reading.take().and_then(|t| t.join().ok());
            p.whole = all.map(|a| (a, 0));
        }
        let p = &mut self.players[i];
        if let Some((all, at)) = &mut p.whole {
            for _ in 0..4 {
                if p.link.queued() > QUEUE {
                    break;
                }
                let to = all.len().min(*at + PIECE);
                let (last, data) = (to == all.len(), all[*at..to].to_vec());
                p.link.send_bulk(ToClient::Whole { last, data }.encode());
                *at = to;
                if last {
                    p.whole = None;
                    break;
                }
            }
        }
    }

    /// Records can be long: each player gets some five times a second at
    /// most, and only what he asked for last.
    fn answer_records(&mut self, now: u32) {
        for i in 0..self.players.len() {
            self.records_ready(i);
            let p = &mut self.players[i];
            if p.asked.is_some_and(|t| now.wrapping_sub(t) < 20) {
                continue;
            }
            if let Some(of) = p.wants.take_if(|_| p.showing.is_none()) {
                p.asked = Some(now);
                self.show_records(i, of, now);
            }
        }
    }

    /// The records, or one match, for player `i`.
    fn show_records(&mut self, i: usize, of: Option<u32>, now: u32) {
        self.write_records(now, true);
        let Some((book, _)) = self.config.book.clone() else {
            return;
        };
        // (Thousands may be in it: not on the arena's time.)
        let make = move || {
            let text = match of {
                None => Some(book.view().write()),
                Some(n) => book.a_match(n).map(|m| m.write(false)),
            };
            let text = text.unwrap_or_default().into_bytes();
            pieces(&text, |last, data| ToClient::Records { of, last, data })
        };
        let p = &mut self.players[i];
        p.showing = std::thread::Builder::new().spawn(make).ok();
    }

    /// The records he asked for are ready.
    fn records_ready(&mut self, i: usize) {
        let p = &mut self.players[i];
        if p.showing.as_ref().is_some_and(|t| t.is_finished()) {
            let all = p.showing.take().and_then(|t| t.join().ok());
            for m in all.into_iter().flatten() {
                p.link.send_bulk(m);
            }
        }
    }

    /// `?stats`, as ASSS answers it (`stats.c`).
    fn show_stats(&mut self, i: usize, of: Option<u16>, period: Period) {
        let id = of.unwrap_or(self.players[i].id);
        let him = self.players.iter().find(|p| p.id == id);
        let name = match him {
            Some(p) => p.name.clone(),
            None => match self.arena.bot_name(id) {
                Some(n) => n,
                None => return,
            },
        };
        let key = him.and_then(|p| p.key);
        let stats = match (&self.config.book, key, period) {
            (Some((b, place)), Some(k), Period::Forever | Period::Reset) => {
                let mut all = b.stats(&k, *place, period == Period::Forever);
                for other in &self.config.also {
                    all.merge(&b.stats(&k, *other, period == Period::Forever));
                }
                all
            }
            _ => self.arena.stats(id, period),
        };
        let who = if of.is_some() { &name } else { "you" };
        let first = format!("The server is keeping track of the following stats about {who}:");
        for text in std::iter::once(first).chain(stats.lines()) {
            let m = ToClient::Chat {
                kind: ChatKind::Arena,
                from: u16::MAX,
                text,
            };
            self.players[i].link.send(true, m.encode());
        }
    }

    /// Player `i`'s score goes into the book.
    fn keep(&self, i: usize) {
        let p = &self.players[i];
        if let (Some((book, place)), Some(key)) = (&self.config.book, &p.key) {
            book.put(self.season, key, &p.name, *place, self.arena.score(p.id));
        }
    }

    /// He is about to go: his score is kept, and his name and key are free.
    fn part(&self, i: usize) {
        self.keep(i);
        let (c, p) = (&self.config, &self.players[i]);
        c.house.left(c.arena, &p.name);
        if let Some((book, place)) = &c.book {
            book.no_offer(*place, &p.name);
        }
        if let Some(k) = &p.key {
            c.house.key_left(c.arena, k);
        }
    }

    fn say(&mut self, to: usize, text: &str) {
        let m = ToClient::Chat {
            kind: ChatKind::Arena,
            from: u16::MAX,
            text: text.into(),
        };
        for p in self.players.iter_mut().skip(to) {
            p.link.send(true, m.encode());
        }
    }

    /// The host reset the zone's scores.
    fn follow_reset(&mut self, now: u32) {
        let Some(season) = self.config.book.as_ref().map(|b| b.0.season()) else {
            return;
        };
        if season != self.season {
            // What was done before it counts for all time only.
            self.turn_page(now);
            self.season = season;
            self.arena.reset_scores();
            self.log.push("the host reset the scores".into());
            self.say(0, "The host reset the scores of this zone.");
        }
    }

    /// Every second: how many are where, if that changed.
    fn tell_counts(&mut self) {
        let c = &self.config;
        c.house
            .count(c.arena, self.players.len() + self.arena.names().len());
        let counts = c.house.counts();
        if self.counts != counts {
            self.counts = counts.clone();
            self.tell_others(usize::MAX, true, &ToClient::Arenas(counts));
        }
    }

    /// How is everybody's connection? `log`: once a minute.
    fn feel_lines(&mut self, log: bool) {
        for p in &mut self.players {
            let Some(h) = p.link.health() else { continue };
            let l = &mut p.line;
            l.ping = h.ping.min(9999) as u16;
            let (low, high) = l.span.unwrap_or((l.ping, l.ping));
            l.span = Some((low.min(l.ping), high.max(l.ping)));
            let sent = h.sent.saturating_sub(l.before.0);
            let lost = h.lost.saturating_sub(l.before.1);
            // (Of a few packets one lost says nothing.)
            if sent >= 200 {
                l.lost = (lost * 1000 / sent).min(1000) as u16;
            }
            if !log {
                continue;
            }
            l.before = (h.sent, h.lost);
            let (low, high) = l.span.take().unwrap_or_default();
            self.log.push(format!(
                "player {}: ping {} ms ({low} to {high}), {}.{} % lost on the way to him",
                p.id,
                l.ping,
                l.lost / 10,
                l.lost % 10
            ));
        }
    }

    /// Who hears of a ship's position `at`, as in ASSS (`core/game.c`):
    /// whoever may have it on his screen, others by chance, the further the
    /// rarer, and from [`Arena::position_range`] on nobody.
    /// Who rides on ship `id` always does.
    fn hears(&mut self, id: u16, at: &Position) -> impl Fn(&Player) -> bool + use<> {
        let far = self.arena.position_range();
        // (One throw for all, as there.)
        self.dice = self.dice.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let dice = i64::from(self.dice >> 16) % 1000;
        let everybody = at.flash || at.status & ANTIWARP != 0 && dice >= 950;
        let (x, y) = (f64::from(at.x), f64::from(at.y));
        move |p: &Player| {
            // Who watches may look anywhere.
            let Some(me) = p.at.filter(|_| !everybody && p.rides != Some(id)) else {
                return true;
            };
            let d = (x - f64::from(me.x)).hypot(y - f64::from(me.y)) as i64;
            d <= p.screen || d <= far && dice * far > d * 1000
        }
    }

    /// Who hears of a shot fired by `id` at `s`: whoever is within `range`,
    /// or has a screen so big that he would miss it there.
    fn hears_shot(id: u16, s: &net::msg::Shot, range: i64) -> impl Fn(&Player) -> bool + use<> {
        let (x, y) = (f64::from(s.x), f64::from(s.y));
        move |p: &Player| {
            let Some(me) = p.at.filter(|_| p.rides != Some(id)) else {
                return true;
            };
            let d = (x - f64::from(me.x)).hypot(y - f64::from(me.y)) as i64;
            d <= range.max(p.screen / 2)
        }
    }

    /// The positions of this moment, together (ASSS groups a player's packets
    /// too). None of them waited: they all came in since the last time.
    fn send_packs(&mut self) {
        for p in &mut self.players {
            for some in p.pack.chunks(net::msg::TOGETHER) {
                (p.link).send(false, ToClient::Positions(some.to_vec()).encode());
            }
            p.pack.clear();
        }
    }

    /// Send what the arena has to say.
    fn send_out(&mut self) {
        for o in self.arena.take_out() {
            let data = o.message.encode();
            if let ToClient::Ride { id, carrier } = &o.message {
                if let Some(p) = self.players.iter_mut().find(|p| p.id == *id) {
                    p.rides = *carrier;
                }
            }
            type Near = Box<dyn Fn(&Player) -> bool>;
            let near: Option<Near> = match &o.message {
                _ if matches!(o.to, To::One(_)) => None,
                ToClient::Position { id, at } => Some(Box::new(self.hears(*id, at))),
                ToClient::Shot { id, shot } => (self.arena.shot_range(shot))
                    .map(|range| Box::new(Self::hears_shot(*id, shot, range)) as Near),
                _ => None,
            };
            let shot = matches!(o.message, ToClient::Shot { .. });
            for p in &mut self.players {
                let his = match o.to {
                    To::All => true,
                    To::Others(id) => p.id != id,
                    To::One(id) => p.id == id,
                };
                if !his || near.as_ref().is_some_and(|n| !n(p)) {
                    continue;
                }
                if let ToClient::Position { id, at } = o.message {
                    p.tell_position(&*self.arena, id, at, o.reliable);
                } else if shot && !o.reliable {
                    p.link.send_alone(data.clone());
                } else {
                    p.link.send(o.reliable, data.clone());
                }
            }
        }
    }

    /// Tell everybody why it ends.
    pub fn shut_down(&mut self, why: &str) {
        self.arena.end();
        let now = self.now;
        self.turn_page(now);
        self.follow_reset(now);
        self.sum_up();
        // The others may still sign the last page.
        let mine = |p: &Player| p.signs && !p.host;
        let others = self.players.iter().filter(|p| mine(p)).count();
        let until = std::time::Instant::now() + LAST_WORD;
        while others > 0 && std::time::Instant::now() < until {
            for i in 0..self.players.len() {
                while let Some(LinkEvent::Message(m)) = self.players[i].link.poll() {
                    if let Some(m @ ToServer::Signed { .. }) = ToServer::decode(&m) {
                        self.hear_signer(i, m);
                    }
                }
            }
            let last = self.last_page;
            let done = |p: &Player| !mine(p) || self.has_signed(p, last);
            if self.players.iter().all(done) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.write_signatures();
        self.tell_entries();
        // (So that everybody's copy counts up to the end.)
        if let Some((book, _)) = &self.config.book {
            if let Err(e) = book.save() {
                self.log.push(format!("ERROR {e}"));
            }
        }
        self.vouch();
        for i in 0..self.players.len() {
            self.part(i);
            self.players[i].link.close(why);
        }
        for (l, _) in &mut self.knocking {
            l.close(why);
        }
        for (mut l, ..) in std::mem::take(&mut self.back) {
            l.close(why);
        }
        self.players.clear();
        self.knocking.clear();
    }

    fn answer_the_door(&mut self, now: u32) {
        let mut still = Vec::new();
        for (mut link, since) in std::mem::take(&mut self.knocking) {
            match link.poll() {
                None if now.wrapping_sub(since) < HELLO => still.push((link, since)),
                None => link.close(""),
                Some(LinkEvent::Closed(_)) => {}
                Some(LinkEvent::Message(m)) => self.admit(link, &m, now, false),
            }
        }
        self.knocking.extend(still);
    }

    /// Somebody's connection broke while he was here, and he is at another
    /// arena's door; or the other way round.
    fn let_back(&mut self, now: u32) {
        let house = self.config.house.clone();
        let mut gone = false;
        for key in house.back() {
            let old = |p: &Player| p.key == Some(key) && now.wrapping_sub(p.heard) >= GONE;
            if let Some(p) = self.players.iter_mut().find(|p| old(p)) {
                p.heard = now.wrapping_sub(SILENCE);
                gone = true;
            }
        }
        if gone {
            self.clear_out(now);
        }
        for (link, hello, key, since) in std::mem::take(&mut self.back) {
            let there = house.elsewhere(self.config.arena, &key);
            if there && now.wrapping_sub(since) < LET_GO {
                self.back.push((link, hello, key, since));
            } else {
                house.no_more_back(&key);
                self.admit(link, &hello, now, true);
            }
        }
    }

    /// `waited`: another arena was asked to let his old connection go.
    fn admit(&mut self, mut link: Box<dyn Link>, hello: &[u8], now: u32, waited: bool) {
        let connection = link.connection().unwrap_or_default();
        let life = link.life();
        let home = bans::Who::home_of(link.from());
        let mut refuse = |why: String| {
            self.log.push(format!("refused somebody: {why}"));
            link.close(&why);
        };
        match ToServer::hello_protocol(hello) {
            Some(PROTOCOL) => {}
            Some(his) => {
                let why = different(&self.config.version, his);
                return refuse(why);
            }
            None => return refuse("That didn't look like this game.".into()),
        }
        let Some(ToServer::Hello {
            version,
            who,
            ship,
            host_secret,
            key,
            proof,
            ..
        }) = ToServer::decode(hello)
        else {
            return refuse("That didn't look like this game.".into());
        };
        let (wanted, pass) = match who {
            Who::Guest(n) => (n, None),
            Who::Pass(b) => match Pass::decode(&b) {
                Some(p) => (p.name.clone(), Some(p)),
                None => return refuse("That didn't look like this game.".into()),
            },
        };
        if key != NOBODY && !proven(&key, &connection, &proof) {
            return refuse("Your game couldn't prove who you are. Join again.".into());
        }
        // (Before anything is looked at that takes time.)
        if count(&mut self.rush, now, 1000) > RUSH {
            return refuse("Too many are coming in at once. Try again in a moment.".into());
        }
        let taken = match &self.config.roll {
            Some(r) => match r.take(&key, &wanted, pass.as_ref(), (connection, life)) {
                Ok(t) => t,
                Err(why) => return refuse(why),
            },
            None => Taken::AsTyped(wanted.clone()),
        };
        // A pilot is the same with each of his computers.
        let hand = key;
        let known = match (&self.config.roll, &taken) {
            (Some(r), Taken::Pilot { id, .. }) => r.since(id),
            _ => 0,
        };
        let mut told = Vec::new();
        let (key, name, pilot, guest) = match taken {
            Taken::AsTyped(n) => (key, n, false, false),
            Taken::Guest(n) => (key, n, false, true),
            Taken::Pilot { id, name, warnings } => {
                told = warnings;
                (id, name, true, false)
            }
        };
        // (An owner gets in all the same.)
        let owner = self.config.owners.has(&key) && !guest;
        let who = bans::Who {
            name: name.clone(),
            key,
            hand,
            home,
            guest,
            known,
        };
        let bans = &self.config.bans;
        if let Some(why) = bans.keeps_out(&who, unix()).filter(|_| !owner) {
            return refuse(why);
        }
        bans.is_here(&who);
        let full = self.config.house.people() >= self.config.most && !owner;
        if full || self.players.len() >= MOST_PLAYERS {
            return refuse("This zone is full.".into());
        }
        // His own connection from before that broke: he takes his place.
        let old = |p: &Player| p.key == Some(key) && now.wrapping_sub(p.heard) >= GONE;
        if let Some(p) = self.players.iter_mut().find(|p| old(p)) {
            p.heard = now.wrapping_sub(SILENCE);
            self.clear_out(now);
        }
        if !waited && key != NOBODY && self.config.house.elsewhere(self.config.arena, &key) {
            return self.back.push((link, hello.to_vec(), key, now));
        }
        // What was done before he came is on a page he needn't sign.
        self.turn_page(now);
        if self.ran.wrapping_sub(self.summed) >= COMING {
            self.sum_up();
        }
        let c = &self.config;
        let mine = key != NOBODY && c.house.key(c.arena, &key);
        if pilot && !mine {
            self.log.push("refused a pilot who is here already".into());
            return link.close(&format!(
                "{name} is in this zone already, from another computer or a connection that has \
                 just broken. Try again in half a minute."
            ));
        }
        let name = c.house.name(c.arena, &name, &self.arena.names());
        let host = (host_secret != 0 && host_secret == self.config.host_secret) || mine && owner;
        let (id, flying) = self
            .arena
            .enter(&name, if ship < 9 { ship } else { 0 }, host);
        let kept = (c.book.as_ref())
            .filter(|_| mine)
            .and_then(|(b, place)| b.score(&key, *place));
        if let Some(s) = kept {
            self.arena.set_score(id, s);
        }
        if pilot {
            self.arena.pilot(id, key);
        }
        self.arena.known(id, mine.then_some(key));
        if let (Some((b, _)), true) = (&c.book, mine) {
            self.arena.past(id, &b.all_stats(&key));
        }
        let mut new = Player {
            id,
            key: mine.then_some(key),
            name: name.clone(),
            who: bans::Who {
                name: name.clone(),
                ..who
            },
            moved: false,
            guest,
            squad: String::new(),
            flying,
            link,
            at: None,
            pack: Vec::new(),
            newest: None,
            heard: now,
            messages: (0, now),
            chatter: (0, now),
            asked: None,
            wants: None,
            refused: 0,
            host,
            number: None,
            signs: false,
            clears: false,
            wants_whole: false,
            whole: None,
            reading: None,
            showing: None,
            remembers: None,
            wants_stats: Vec::new(),
            cleared: now.wrapping_sub(100),
            showed: false,
            book_at: 0,
            dying: (0, now),
            leaving: None,
            notes: (0, now),
            offered: false,
            gift: None,
            checking: None,
            whole_at: None,
            grumbles: 0,
            changes: 0,
            screen: SCREEN,
            rides: None,
            line: Line::default(),
        };
        let welcome = ToClient::Welcome {
            id,
            name: name.clone(),
            zone: self.config.zone.clone(),
            zone_name: self.config.zone_name.clone(),
            arena: self.config.arena,
            flying,
            host,
            pilot,
        };
        new.link.send(true, welcome.encode());
        for p in &mut self.players {
            let there = ToClient::Entered {
                id: p.id,
                name: p.name.clone(),
                flying: p.flying,
                already: true,
                bot: false,
            };
            new.link.send(true, there.encode());
            // Where he was last: a ship standing still in a safe zone
            // shows at once.
            if let Some(at) = p.at.filter(|_| !p.flying.spectating) {
                new.tell_position(&*self.arena, p.id, at, true);
            }
            let came = ToClient::Entered {
                id,
                name: name.clone(),
                flying,
                already: false,
                bot: false,
            };
            p.link.send(true, came.encode());
        }
        for m in self.arena.show(id) {
            match m {
                ToClient::Position { id, at } => new.tell_position(&*self.arena, id, at, true),
                m => new.link.send(true, m.encode()),
            }
        }
        let squads = self.players.iter().filter(|p| !p.squad.is_empty());
        let squads: Vec<_> = squads.map(|p| (p.id, p.squad.clone())).collect();
        if !squads.is_empty() {
            new.link.send(true, ToClient::Squads(squads).encode());
        }
        new.link
            .send(true, ToClient::Arenas(self.counts.clone()).encode());
        self.log.push(format!(
            "player {id} \"{name}\" entered (asked for \"{}\", version {}, freq {}{})",
            wanted.escape_debug(),
            version.escape_debug(),
            flying.freq,
            match (host, pilot, guest) {
                (true, ..) => ", the host",
                (_, true, _) => ", a pilot",
                (_, _, true) => ", without an account",
                _ => "",
            }
        ));
        if let Some(s) = kept {
            self.log
                .push(format!("player {id} has his score back: {s:?}"));
        }
        self.players.push(new);
        self.tell_book(self.players.len() - 1);
        for w in told {
            self.say(self.players.len() - 1, &w);
        }
        if key != NOBODY && !mine {
            self.log
                .push(format!("player {id} plays without a record: key in use"));
            self.say(
                self.players.len() - 1,
                "Somebody in this zone plays with the same player key as you, so your score \
                 isn't kept this time.",
            );
        }
    }

    fn tell_others(&mut self, i: usize, reliable: bool, m: &ToClient) {
        let data = m.encode();
        for (j, p) in self.players.iter_mut().enumerate() {
            if j != i {
                p.link.send(reliable, data.clone());
            }
        }
    }

    fn listen(&mut self, i: usize, now: u32) {
        if self.players[i].link.queued() > STUCK {
            self.let_go(i, now, "Your connection is too slow for this zone.");
            return;
        }
        while let Some(e) = self.players[i].link.poll() {
            let m = match e {
                LinkEvent::Closed(why) => {
                    self.players[i].heard = now.wrapping_sub(SILENCE);
                    self.log.push(format!(
                        "player {} is gone: {}",
                        self.players[i].id,
                        if why.is_empty() {
                            "connection ended".into()
                        } else {
                            why.escape_debug().to_string()
                        }
                    ));
                    return;
                }
                LinkEvent::Message(m) => m,
            };
            let p = &mut self.players[i];
            p.heard = now;
            if count(&mut p.messages, now, 100) > FLOOD {
                self.let_go(i, now, "Your game sent too much at once.");
                return;
            }
            let Some(m) = ToServer::decode(&m) else {
                self.let_go(i, now, "Your game sent something this beacon can't read.");
                return;
            };
            if let (ToServer::Hello { .. }, Some(door)) = (&m, &self.config.door) {
                // On to another arena, with the connection he has.
                // His name is his there too.
                self.part(i);
                let p = &mut self.players[i];
                (p.key, p.moved) = (None, true);
                let link = std::mem::replace(&mut p.link, Box::new(Nobody));
                let _ = door.send((link, m.encode()));
                p.heard = now.wrapping_sub(SILENCE);
                self.log
                    .push(format!("player {} goes to another arena", p.id));
                return;
            }
            self.handle(i, m, now);
            // At once, so that everything goes out in the order it came.
            self.send_out();
        }
    }

    fn let_go(&mut self, i: usize, now: u32, why: &str) {
        let p = &mut self.players[i];
        p.link.close(why);
        p.heard = now.wrapping_sub(SILENCE);
        self.log.push(format!("player {} let go: {why}", p.id));
    }

    fn handle(&mut self, i: usize, m: ToServer, now: u32) {
        let p = &mut self.players[i];
        let id = p.id;
        match m {
            // Once is enough; and here are no files.
            ToServer::Hello { .. }
            | ToServer::Look { .. }
            | ToServer::Ask { .. }
            | ToServer::Control { .. } => {}
            ToServer::Records(of) => {
                p.wants = Some(of);
            }
            ToServer::Screen { w, h } => {
                p.screen = i64::from(w.min(WIDEST)) + i64::from(h.min(WIDEST));
            }
            ToServer::Leaving => {
                p.leaving.get_or_insert(Leaving {
                    since: now,
                    page: None,
                    saving: None,
                    done: false,
                });
            }
            ToServer::SyncAsk(asked) => {
                let a = ToClient::SyncAnswer {
                    asked,
                    // (Between two ticks it is still the one before.)
                    server: now.wrapping_sub(u32::from(self.early)),
                };
                p.link.send(false, a.encode());
            }
            ToServer::Position(at) => {
                if p.flying.spectating {
                    return;
                }
                if !believable(at.x, at.y, at.time, now) {
                    p.refused += 1;
                    if p.refused == 1 || p.refused.is_multiple_of(1000) {
                        self.log.push(format!(
                            "player {id}: {} impossible positions, the last {at:?} at {now}",
                            p.refused
                        ));
                    }
                    return;
                }
                // Overtaken by a newer one, or by his death.
                if p.newest
                    .is_some_and(|t| at.time.wrapping_sub(t) as i32 <= 0)
                {
                    return;
                }
                p.at = Some(at);
                p.newest = Some(at.time);
                self.arena.hear(id, &m, now);
                // An arrival must not get lost (ASSS sends them reliably).
                let hears = self.hears(id, &at);
                for (j, p) in self.players.iter_mut().enumerate() {
                    if j != i && hears(p) {
                        p.tell_position(&*self.arena, id, at, at.flash);
                    }
                }
            }
            ToServer::Flying(f) => {
                if f.ship >= 9 || f.freq >= 10_000 || f == p.flying || !self.arena.hear(id, &m, now)
                {
                    return;
                }
                if f.ship != p.flying.ship || f.spectating != p.flying.spectating {
                    p.at = None;
                }
                p.flying = f;
                p.changes += 1;
                if p.changes <= CHANGES {
                    self.log.push(format!("player {id} flies {f:?}"));
                }
                self.tell_others(i, true, &ToClient::Flying { id, flying: f });
            }
            ToServer::Shot(s) => {
                if !p.flying.spectating && believable(s.x, s.y, s.time, now) {
                    self.arena.hear(id, &m, now);
                }
            }
            ToServer::Died(d) => {
                let again = p
                    .newest
                    .is_some_and(|t| d.time.wrapping_sub(t) as i32 <= -100);
                if p.flying.spectating || again || !believable(d.x, d.y, d.time, now) {
                    return;
                }
                // Nobody dies faster than ships come back: a changed game
                // that says so would leave impossible numbers in the record.
                let (level, at) = p.dying;
                let level = level.saturating_sub(now.wrapping_sub(at)) + 100;
                if level > DYING {
                    return self.grumble(i, "he says he dies again and again");
                }
                p.dying = (level, now);
                // Dead: he shows nowhere until his next position.
                p.at = None;
                p.newest = Some(d.time);
                self.arena.hear(id, &m, now);
            }
            ToServer::Strike(s) => {
                if !p.flying.spectating && believable(s.x, s.y, s.time, now) {
                    self.arena.hear(id, &m, now);
                }
            }
            ToServer::Shield { .. } | ToServer::Press(_) => {
                self.arena.hear(id, &m, now);
            }
            ToServer::Picked { .. }
            | ToServer::Brick { .. }
            | ToServer::Hurt(_)
            | ToServer::Bots { .. }
            | ToServer::AskBots(_)
            | ToServer::DropRider(_) => {
                self.arena.hear(id, &m, now);
            }
            ToServer::Ride(carrier) => {
                p.rides = carrier;
                self.arena.hear(id, &m, now);
            }
            ToServer::ScoreReset => p.clears = true,
            ToServer::ResetKing | ToServer::Used(_) => {
                self.arena.hear(id, &m, now);
            }
            ToServer::Whole => p.wants_whole = true,
            ToServer::Remembers(n) => p.remembers = Some(n),
            ToServer::Differs { page, why } => {
                let why = why.escape_debug();
                self.grumble(i, &format!("saw something else than entry {page}: {why}"));
            }
            ToServer::Signer { .. } | ToServer::Signed { .. } => self.hear_signer(i, m),
            // (Each game checks them itself: nobody can make one up.)
            ToServer::Notes(all) => {
                if count(&mut p.notes, now, 6000) <= NOTES {
                    self.tell_others(i, true, &ToClient::Notes(all));
                }
            }
            ToServer::Offer(o) => {
                if std::mem::replace(&mut p.offered, true) || p.key.is_none() {
                    return;
                }
                let name = p.name.clone();
                let Some((book, place)) = &self.config.book else {
                    return;
                };
                let new = book.offered(*place, &name, o.clone());
                self.log.push(format!(
                    "player {id} has a copy of the record: {} entries, {} more matches",
                    o.entries, o.matches
                ));
                if !new {
                    return;
                }
                self.tell_host(&format!(
                    "{name}'s game has a copy of this zone's records that has more in it ({} \
                     matches). To put it back: hangar, Deployment, Currently deployed LAN \
                     beacons, [Put back records].",
                    o.matches
                ));
            }
            ToServer::Gift { last, data } => {
                let Some(all) = &mut p.gift else { return };
                all.extend(data);
                if all.len() > MOST_GIFT {
                    p.gift = Some(Vec::new());
                    return self.grumble(i, "his copy is too long");
                }
                if let (true, Some((book, place))) = (last, self.config.book.clone()) {
                    let all = p.gift.take().unwrap_or_default();
                    let check = move || book.receive(place, &all);
                    p.checking = std::thread::Builder::new().spawn(check).ok();
                }
            }
            ToServer::Stats { of, period } => {
                if count(&mut p.chatter, now, 1000) <= CHATTER {
                    p.wants_stats.push((of, Period::from_number(period)));
                }
            }
            ToServer::Chat { kind, to, text } => {
                let text: String = text.chars().filter(|c| !c.is_control()).collect();
                let lines = count(&mut p.chatter, now, 1000);
                if text.trim().is_empty() || lines > CHATTER {
                    return;
                }
                if kind == ChatKind::Public && text.starts_with('?') {
                    return self.command(i, &text);
                }
                if kind == ChatKind::Private && text.split(' ').next() == Some("?kick") {
                    return self.kick(i, to, text[5..].trim(), now);
                }
                let freq = p.flying.freq;
                let m = ToClient::Chat {
                    kind,
                    from: id,
                    text: text.clone(),
                }
                .encode();
                // (A click in the role window of Killer Wasp isn't talk, nor are
                // the commands of Team versus.)
                let quiet = kind == ChatKind::Public
                    && [".kwpick ", ".kwjoin ", ".tv "]
                        .iter()
                        .any(|c| text.starts_with(c));
                for o in &mut self.players {
                    let hears = o.id != id
                        && !quiet
                        && match kind {
                            ChatKind::Public => true,
                            ChatKind::Team => o.flying.freq == freq,
                            ChatKind::Private => o.id == to,
                            // Only the server itself speaks so.
                            ChatKind::Arena => false,
                        };
                    if hears {
                        o.link.send(true, m.clone());
                    }
                }
                if kind != ChatKind::Arena {
                    self.arena.hear(id, &ToServer::Chat { kind, to, text }, now);
                }
            }
        }
    }

    /// Players whose connection ended, or who fell silent.
    fn clear_out(&mut self, now: u32) {
        let goes = |p: &Player| now.wrapping_sub(p.heard) >= SILENCE;
        if self.players.iter().any(goes) {
            // All he did is written down while he is still there.
            self.turn_page(now);
            self.sum_up();
        }
        while let Some(i) = self
            .players
            .iter()
            .position(|p| now.wrapping_sub(p.heard) >= SILENCE)
        {
            self.part(i);
            let mut p = self.players.remove(i);
            p.link.close("");
            self.arena.leave(p.id);
            self.log
                .push(format!("player {} \"{}\" left", p.id, p.name));
            self.tell_others(usize::MAX, true, &ToClient::Left { id: p.id });
            // (Not one who only went to another arena.)
            let bans = &self.config.bans;
            if !p.moved && bans.keeps_out(&p.who, unix()).is_none() {
                bans.left_now(p.who, unix());
            }
        }
    }
}

/// Whether another one still fits in this line of a list.
fn out_of(line: &str, one: &str) -> bool {
    !line.ends_with(':') && line.len() + one.len() + 2 <= net::msg::MAX_TEXT
}

/// Seconds, and what is left of the line: the message.
fn kick_time(params: &str) -> (u64, &str) {
    let (each, rest) = match (params.get(..2), params.get(2..)) {
        (Some("-s" | "-t"), Some(r)) => (1, r.trim_start()),
        (Some("-m"), Some(r)) => (60, r.trim_start()),
        _ => (1, params),
    };
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    // (As long as a computer can count in the original: 68 years.)
    let n = rest[..end].parse::<u64>().unwrap_or(0).min(1 << 31);
    ((n * each).min(1 << 31), rest[end..].trim())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use net::memory::{MemLink, Net};
    use net::msg::Shot;

    pub fn config() -> Config {
        Config {
            zone: "svs".into(),
            zone_name: "SVS".into(),
            version: "1.2.3".into(),
            host_secret: 99,
            arena: 0,
            house: Arc::new(House::new(1)),
            door: None,
            book: None,
            also: Vec::new(),
            owners: Default::default(),
            bans: Default::default(),
            roll: None,
            hand: None,
            most: MOST_PLAYERS,
        }
    }

    /// Two teams, ids from 0, nobody but people.
    #[derive(Default)]
    pub struct Bare(
        Vec<(u16, u16)>,
        Vec<ToServer>,
        std::collections::BTreeMap<u16, net::msg::Score>,
        /// How long its end takes.
        pub std::time::Duration,
    );

    impl Arena for Bare {
        fn end(&mut self) {
            std::thread::sleep(self.3);
        }
        fn enter(&mut self, _: &str, ship: u8, _: bool) -> (u16, Flying) {
            let id = (0..).find(|i| !self.0.iter().any(|p| p.0 == *i)).unwrap();
            let on = |f| self.0.iter().filter(|p| p.1 == f).count();
            let freq = u16::from(on(1) < on(0));
            self.0.push((id, freq));
            let spectating = false;
            (
                id,
                Flying {
                    ship,
                    freq,
                    spectating,
                    entries: 0,
                },
            )
        }
        fn leave(&mut self, id: u16) {
            self.0.retain(|p| p.0 != id);
            self.2.remove(&id);
        }
        fn score(&self, id: u16) -> net::msg::Score {
            self.2.get(&id).copied().unwrap_or_default()
        }
        fn set_score(&mut self, id: u16, score: net::msg::Score) {
            self.2.insert(id, score);
        }
        fn reset_scores(&mut self) {
            self.2.clear();
        }
        fn hear(&mut self, id: u16, m: &ToServer, _: u32) -> bool {
            self.1.push(m.clone());
            if let ToServer::Flying(f) = m {
                self.0.iter_mut().find(|p| p.0 == id).unwrap().1 = f.freq;
            }
            true
        }
        fn tick(&mut self, _: u32) {}
        /// (Kind 9: told to all.)
        fn shot_range(&self, s: &Shot) -> Option<i64> {
            (s.weapon.kind != 9).then_some(1500)
        }
        fn take_out(&mut self) -> Vec<crate::arena::Out> {
            // Whatever was shot goes round.
            let shots = self.1.drain(..).filter_map(|m| match m {
                ToServer::Shot(shot) => Some(ToClient::Shot { id: 0, shot }),
                ToServer::Died(death) => Some(ToClient::Killed { id: 0, death }),
                _ => None,
            });
            shots
                .map(|message| crate::arena::Out {
                    to: To::Others(0),
                    reliable: true,
                    message,
                })
                .collect()
        }
    }

    struct Test {
        net: Net,
        room: Room,
        now: u32,
    }

    impl Test {
        fn new() -> Test {
            let net = Net::new(1, 0, 0, 0);
            let room = Room::new(config(), Box::new(net.acceptor()), Box::<Bare>::default());
            Test { net, room, now: 0 }
        }
        fn run(&mut self, ticks: u32) {
            for _ in 0..ticks {
                self.now += 1;
                self.net.advance();
                self.room.tick(self.now);
            }
        }
        fn hello(&mut self, who: Who, protocol: u16, secret: u128) -> MemLink {
            let mut l = self.net.connect();
            let m = ToServer::Hello {
                protocol,
                version: "1.2.3".into(),
                arena: 0,
                who,
                ship: 1,
                host_secret: secret,
                key: NOBODY,
                proof: [0; 64],
            };
            l.send(true, m.encode());
            self.run(1);
            l
        }
        fn join(&mut self, name: &str) -> MemLink {
            self.hello(Who::Guest(name.into()), PROTOCOL, 0)
        }
        fn say(&mut self, l: &mut MemLink, m: ToServer) {
            l.send(true, m.encode());
            self.run(1);
        }
    }

    fn all(l: &mut MemLink) -> Vec<ToClient> {
        std::iter::from_fn(|| l.poll())
            .map(|e| match e {
                LinkEvent::Message(m) => ToClient::decode(&m).unwrap(),
                LinkEvent::Closed(w) => panic!("closed: {w}"),
            })
            .filter(|m| !matches!(m, ToClient::Arenas(_)))
            .flat_map(|m| match m {
                ToClient::Positions(all) => all
                    .into_iter()
                    .map(|(id, at)| ToClient::Position { id, at })
                    .collect(),
                m => vec![m],
            })
            .collect()
    }

    fn end(l: &mut MemLink) -> String {
        std::iter::from_fn(|| l.poll())
            .find_map(|e| match e {
                LinkEvent::Closed(w) => Some(w),
                LinkEvent::Message(_) => None,
            })
            .expect("closed")
    }

    fn at(time: u32, x: i16) -> Position {
        Position {
            time,
            x,
            y: 8000,
            ..Default::default()
        }
    }

    /// A link to somebody whose game doesn't take what it is sent.
    struct Stuck(Box<dyn Link>);

    impl Link for Stuck {
        fn send(&mut self, reliable: bool, data: Vec<u8>) {
            self.0.send(reliable, data);
        }
        fn poll(&mut self) -> Option<LinkEvent> {
            self.0.poll()
        }
        fn close(&mut self, reason: &str) {
            self.0.close(reason);
        }
        fn queued(&self) -> usize {
            STUCK + 1
        }
    }

    #[test]
    fn who_takes_nothing_is_let_go() {
        let mut t = Test::new();
        let (mut a, _b) = (t.join("Dave"), t.join("Erin"));
        let link = t.room.players.remove(0);
        let link = Player {
            link: Box::new(Stuck(link.link)),
            ..link
        };
        t.room.players.insert(0, link);
        t.run(2);
        assert_eq!(t.room.players.len(), 1);
        assert!(end(&mut a).contains("too slow"));
    }

    /// (Owner, 2026-12-25: far ships less often, as in the original.)
    #[test]
    fn far_ships_are_told_less_often() {
        let mut t = Test::new();
        let mut a = t.join("Mover");
        let mut others: Vec<_> = ["Near", "Mid", "Far"].iter().map(|n| t.join(n)).collect();
        let mut watcher = t.join("Watcher");
        for (l, x) in others.iter_mut().zip([1000, 5000, 9500]) {
            t.say(l, ToServer::Position(at(t.now, x)));
        }
        t.run(200);
        let seen = |l: &mut MemLink| {
            let all = all(l).into_iter();
            all.filter(|m| matches!(m, ToClient::Position { id: 0, .. }))
                .count()
        };
        for l in others.iter_mut().chain([&mut watcher]) {
            seen(l);
        }
        for i in 0..1000 {
            t.say(&mut a, ToServer::Position(at(t.now, 100)));
            t.run(4);
            // (Who says nothing at all is let go.)
            if i % 100 == 0 {
                for l in others.iter_mut().chain([&mut watcher]) {
                    l.send(true, ToServer::SyncAsk(0).encode());
                }
            }
        }
        t.run(10);
        assert_eq!(seen(&mut others[0]), 1000);
        // 4900 of 8000 pixels away: about four of ten.
        let mid = seen(&mut others[1]);
        assert!((330..440).contains(&mid), "{mid}");
        assert_eq!(seen(&mut others[2]), 0);
        assert_eq!(
            seen(&mut watcher),
            1000,
            "whoever watches may look anywhere"
        );
        // Who rides on him always hears of him.
        t.say(&mut others[2], ToServer::Ride(Some(0)));
        t.say(&mut a, ToServer::Position(at(t.now, 100)));
        t.run(3);
        assert_eq!(seen(&mut others[2]), 1);
        t.say(&mut others[2], ToServer::Ride(None));
        for l in &mut others {
            seen(l);
        }
        // A bigger screen, and who warps in.
        t.say(&mut others[1], ToServer::Screen { w: 3840, h: 2160 });
        t.say(&mut a, ToServer::Position(at(t.now, 101)));
        let warped = Position {
            flash: true,
            ..at(t.now + 1, 102)
        };
        t.say(&mut a, ToServer::Position(warped));
        t.run(5);
        assert_eq!(seen(&mut others[1]), 2);
        assert_eq!(seen(&mut others[2]), 1);
    }

    /// (Owner, 2026-12-25: as in the original.)
    #[test]
    fn shots_go_to_those_near() {
        let mut t = Test::new();
        let mut a = t.join("Shooter");
        let names = ["Near", "Beyond", "Wide", "Rider", "Watcher"];
        let mut others: Vec<_> = names.iter().map(|n| t.join(n)).collect();
        for (l, x) in others.iter_mut().zip([1600, 1700, 2000, 9000]) {
            t.say(l, ToServer::Position(at(t.now, x)));
        }
        t.say(&mut others[2], ToServer::Screen { w: 2560, h: 1440 });
        t.say(&mut others[3], ToServer::Ride(Some(0)));
        t.run(5);
        let mut heard = |t: &mut Test, kind| {
            let mut shot = Shot {
                time: t.now,
                x: 100,
                y: at(0, 0).y,
                ..Default::default()
            };
            shot.weapon.kind = kind;
            t.say(&mut a, ToServer::Shot(shot));
            t.run(5);
            let hears = |l: &mut MemLink| {
                let all = all(l);
                all.iter().any(|m| matches!(m, ToClient::Shot { .. }))
            };
            others.iter_mut().map(hears).collect::<Vec<_>>()
        };
        assert_eq!(heard(&mut t, 0), [true, false, true, true, true]);
        assert_eq!(heard(&mut t, 9), [true; 5]);
    }

    #[test]
    fn changing_ships_doesnt_fill_the_log() {
        let mut t = Test::new();
        let mut a = t.join("Dave");
        for i in 0..1000u32 {
            let f = Flying {
                ship: (i % 8) as u8,
                freq: 0,
                spectating: false,
                entries: 0,
            };
            t.say(&mut a, ToServer::Flying(f));
        }
        let lines = t.room.log.iter().filter(|l| l.contains("flies"));
        assert_eq!(lines.count(), CHANGES as usize);
    }

    #[test]
    fn newcomers_and_those_inside_learn_of_each_other() {
        let mut t = Test::new();
        let mut a = t.join("Dave");
        let ToClient::Welcome {
            id, name, flying, ..
        } = &all(&mut a)[0]
        else {
            panic!()
        };
        assert_eq!(
            (*id, name.as_str(), flying.freq, flying.ship),
            (0, "Dave", 0, 1)
        );
        let time = t.now;
        t.say(&mut a, ToServer::Position(at(time, 500)));
        let mut b = t.hello(Who::Guest("dave".into()), PROTOCOL, 99);
        let got = all(&mut b);
        assert!(
            matches!(&got[0], ToClient::Welcome { id: 1, name, host: true, flying, .. }
                if name == "dave (2)" && flying.freq == 1),
            "{got:?}"
        );
        assert!(
            matches!(&got[1], ToClient::Entered { id: 0, name, already: true, .. } if name == "Dave")
        );
        assert!(matches!(&got[2], ToClient::Position { id: 0, at } if at.x == 500));
        let got = all(&mut a);
        assert!(
            matches!(
                &got[..],
                [ToClient::Entered {
                    id: 1,
                    already: false,
                    ..
                }]
            ),
            "{got:?}"
        );
        // A third evens out the teams; a wrong secret isn't the host.
        let mut c = t.hello(Who::Guest("Al".into()), PROTOCOL, 98);
        assert!(
            matches!(&all(&mut c)[0], ToClient::Welcome { host: false, flying, .. } if flying.freq == 0)
        );
        assert_eq!(t.room.players(), 3);
    }

    #[test]
    fn strangers_are_refused_in_words() {
        let mut t = Test::new();
        let mut l = t.hello(Who::Guest("x".into()), PROTOCOL + 1, 0);
        t.run(1);
        assert!(end(&mut l).contains("version 1.2.3"));
        let mut l = t.hello(Who::Pass(vec![1]), PROTOCOL, 0);
        t.run(1);
        assert_eq!(end(&mut l), "That didn't look like this game.");
        let mut l = t.net.connect();
        l.send(true, vec![200, 1, 2]);
        t.run(2);
        assert!(end(&mut l).contains("didn't look like"));
        // Says nothing at all.
        let mut l = t.net.connect();
        t.run(HELLO + 2);
        end(&mut l);
        assert_eq!(t.room.players(), 0);
    }

    #[test]
    fn positions_go_to_the_others_newest_only() {
        let mut t = Test::new();
        let (mut a, mut b) = (t.join("a"), t.join("b"));
        all(&mut a);
        all(&mut b);
        t.run(500);
        let now = t.now;
        for p in [
            at(now, 100),
            at(now - 5, 90),                 // overtaken
            at(now + 1, -1),                 // off the map
            at(now + 1, MAP),                // off the map
            at(now + 5000, 101),             // from the future
            at(now.wrapping_sub(9000), 102), // long ago
            at(now + 2, 103),
        ] {
            t.say(&mut a, ToServer::Position(p));
        }
        let xs: Vec<i16> = all(&mut b)
            .into_iter()
            .map(|m| match m {
                ToClient::Position { id: 0, at } => at.x,
                m => panic!("{m:?}"),
            })
            .collect();
        assert_eq!(xs, [100, 103]);
        assert_eq!(all(&mut a), [], "nobody hears about himself");
    }

    #[test]
    fn positions_of_a_moment_go_together() {
        let mut t = Test::new();
        let mut all_of: Vec<_> = (0..4).map(|n| t.join(&format!("p{n}"))).collect();
        t.run(3);
        for l in &mut all_of {
            all(l);
        }
        for (i, l) in all_of.iter_mut().enumerate() {
            l.send(
                false,
                ToServer::Position(at(t.now, 8000 + i as i16)).encode(),
            );
        }
        t.run(2);
        let came: Vec<_> = std::iter::from_fn(|| all_of[0].poll())
            .filter_map(|e| match e {
                LinkEvent::Message(m) => match ToClient::decode(&m) {
                    Some(ToClient::Positions(p)) => Some(p),
                    Some(ToClient::Position { .. }) => panic!("one alone"),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let ids: Vec<Vec<u16>> = (came.iter())
            .map(|p| p.iter().map(|p| p.0).collect())
            .collect();
        assert_eq!(ids, [[1, 2, 3]], "in one message, his own not among them");
    }

    /// A position doesn't wait for the next tick.
    #[test]
    fn what_comes_in_goes_on_at_once() {
        let mut t = Test::new();
        let (mut a, mut b) = (t.join("a"), t.join("b"));
        t.run(3);
        all(&mut b);
        a.send(false, ToServer::Position(at(t.now, 8000)).encode());
        t.net.advance();
        t.room.pass_on(t.now + 1);
        t.net.advance();
        let came = all(&mut b);
        let is = |m: &ToClient| matches!(m, ToClient::Position { at, .. } if at.x == 8000);
        assert!(came.iter().any(is), "{came:?}");
    }

    #[test]
    fn after_a_death_older_positions_count_no_more() {
        use net::msg::{Death, Shot};
        let mut t = Test::new();
        let (mut a, mut b) = (t.join("a"), t.join("b"));
        all(&mut b);
        t.run(500);
        let now = t.now;
        // Appearing: sent in order with the rest.
        let there = |time, x| {
            ToServer::Position(Position {
                flash: true,
                ..at(time, x)
            })
        };
        let died = |time| {
            ToServer::Died(Death {
                time,
                ..Default::default()
            })
        };
        let shot = |time| {
            ToServer::Shot(Shot {
                time,
                ..Default::default()
            })
        };
        t.say(&mut a, there(now, 100));
        t.say(&mut a, died(now + 1));
        t.say(&mut a, there(now - 1, 100));
        // A shot from before still flies.
        t.say(&mut a, shot(now - 1));
        t.say(&mut a, shot(now + 5000));
        t.say(&mut a, died(now + 5000));
        t.say(&mut a, there(now + 3, 101));
        let got: Vec<&str> = all(&mut b)
            .iter()
            .map(|m| match m {
                ToClient::Position { at, .. } if at.x == 100 => "before",
                ToClient::Position { .. } => "back",
                ToClient::Killed { .. } => "dead",
                ToClient::Shot { .. } => "shot",
                m => panic!("{m:?}"),
            })
            .collect();
        assert_eq!(got, ["before", "dead", "shot", "back"]);
    }

    #[test]
    fn ship_team_and_spectating_are_passed_on() {
        let mut t = Test::new();
        let (mut a, mut b) = (t.join("a"), t.join("b"));
        all(&mut b);
        let f = Flying {
            ship: 4,
            freq: 8025,
            spectating: true,
            entries: 0,
        };
        t.say(&mut a, ToServer::Flying(f));
        t.say(&mut a, ToServer::Flying(f));
        t.say(&mut a, ToServer::Flying(Flying { ship: 9, ..f }));
        let now = t.now;
        t.say(&mut a, ToServer::Position(at(now, 5)));
        assert_eq!(all(&mut b), [ToClient::Flying { id: 0, flying: f }]);
        // A spectator takes no place in a team.
        let mut c = t.join("c");
        assert!(matches!(&all(&mut c)[0], ToClient::Welcome { flying, .. } if flying.freq == 0));
    }

    #[test]
    fn chat_reaches_who_it_is_for() {
        let mut t = Test::new();
        let mut l: Vec<MemLink> = ["a", "b", "c"].iter().map(|n| t.join(n)).collect();
        for x in &mut l {
            all(x);
        }
        let chat = |kind, to, text: &str| ToServer::Chat {
            kind,
            to,
            text: text.into(),
        };
        // a and c are on team 0, b on 1.
        for m in [
            chat(ChatKind::Public, 0, "all\u{7}"),
            chat(ChatKind::Team, 0, "team"),
            chat(ChatKind::Private, 1, "psst"),
            chat(ChatKind::Arena, 0, "I am the server"),
            chat(ChatKind::Public, 0, "  "),
        ] {
            t.say(&mut l[0], m);
        }
        let heard = |l: &mut MemLink| -> Vec<String> {
            all(l)
                .into_iter()
                .map(|m| match m {
                    ToClient::Chat { from: 0, text, .. } => text,
                    m => panic!("{m:?}"),
                })
                .collect()
        };
        assert_eq!(heard(&mut l[0]), [""; 0]);
        assert_eq!(heard(&mut l[1]), ["all", "psst"]);
        assert_eq!(heard(&mut l[2]), ["all", "team"]);
        for i in 0..50 {
            t.say(&mut l[0], chat(ChatKind::Public, 0, &i.to_string()));
        }
        assert!(heard(&mut l[1]).len() < 25, "chatterboxes are cut short");
    }

    #[test]
    fn owners_kick_while_they_play() {
        assert_eq!(kick_time("-m 5 bad words"), (300, "bad words"));
        assert_eq!(kick_time("-s90"), (90, ""));
        assert_eq!(kick_time("30 x"), (30, "x"));
        assert_eq!(kick_time("just go"), (0, "just go"));
        let mut t = Test::new();
        let mut l: Vec<MemLink> = [("a", 99), ("b", 0), ("c", 0), ("d", 99)]
            .map(|(n, s)| t.hello(Who::Guest(n.into()), PROTOCOL, s))
            .into();
        l.iter_mut().for_each(|l| drop(all(l)));
        let chat = |kind, to, text: &str| ToServer::Chat {
            kind,
            to,
            text: text.into(),
        };
        let heard = |l: &mut MemLink| -> Vec<String> {
            let f = |m: ToClient| match m {
                ToClient::Chat { text, .. } => Some(text),
                _ => None,
            };
            all(l).into_iter().filter_map(f).collect()
        };
        let private = ChatKind::Private;
        // Who isn't an owner can't; nor can owners kick each other.
        t.say(&mut l[1], chat(private, 2, "?kick x"));
        assert!(heard(&mut l[1]).is_empty() && heard(&mut l[2]).is_empty());
        t.say(&mut l[0], chat(private, 3, "?kick"));
        assert!(heard(&mut l[0])[0].contains("don't have permission"));
        assert_eq!(heard(&mut l[3]), ["a tried to use ?kick on you."]);
        t.room.players[1].who.key = [5; 32];
        t.say(&mut l[0], chat(private, 1, "?kick -m 5 bad words"));
        assert_eq!(t.room.players(), 3);
        let said = heard(&mut l[0]);
        assert_eq!(said, ["Kicked 'b' for 5 minutes and 0 second(s)."]);
        let why = end(&mut l[1]);
        assert!(
            why.starts_with("You have been temporarily kicked for bad words."),
            "{why}"
        );
        t.say(&mut l[0], chat(ChatKind::Public, 0, "?listkick"));
        let said = heard(&mut l[0]);
        assert!(said[1].contains("b by a (bad words) ("), "{said:?}");
        let n = said[1].split(' ').next().unwrap();
        let back = format!("?delkick {n}");
        t.say(&mut l[0], chat(ChatKind::Public, 0, &back));
        assert_eq!(heard(&mut l[0]), ["b may come in again."]);
    }

    #[test]
    fn news_and_calls_for_the_owners() {
        let mut t = Test::new();
        let mut l = [t.join("a"), t.join("b")];
        l.iter_mut().for_each(|l| drop(all(l)));
        let chat = |text: &str| ToServer::Chat {
            kind: ChatKind::Public,
            to: 0,
            text: text.into(),
        };
        let heard = |l: &mut MemLink| -> Vec<String> {
            let text = |m| match m {
                ToClient::Chat {
                    kind: ChatKind::Arena,
                    text,
                    ..
                } => text,
                m => panic!("{m:?}"),
            };
            all(l).into_iter().map(text).collect()
        };
        t.say(&mut l[0], chat("?getnews"));
        assert_eq!(heard(&mut l[0]), ["This zone has no news."]);
        t.room.config.house.set_news(&"n".repeat(1000));
        t.say(&mut l[0], chat("?getnews"));
        let n: usize = heard(&mut l[0]).iter().map(String::len).sum();
        assert_eq!(n, 1000);
        t.say(&mut l[0], chat("?cheater he flies through walls"));
        assert!(heard(&mut l[0])[0].contains("No owner is here"));
        // An owner in any arena hears of it, others don't.
        t.room.players[1].host = true;
        t.room
            .config
            .house
            .call("?cheater from c in arena 2: hm".into());
        t.run(3);
        assert_eq!(heard(&mut l[1]), ["?cheater from c in arena 2: hm"]);
        assert!(heard(&mut l[0]).is_empty());
    }

    #[test]
    fn leaving_killed_and_flooding_players_go() {
        let mut t = Test::new();
        let (mut a, mut b, mut c, mut d) = (t.join("a"), t.join("b"), t.join("c"), t.join("d"));
        all(&mut a);
        b.close("");
        t.run(2);
        assert_eq!(all(&mut a), [ToClient::Left { id: 1 }]);
        // d floods, c sends rubbish.
        for _ in 0..FLOOD + 10 {
            d.send(false, ToServer::SyncAsk(1).encode());
        }
        c.send(true, vec![77]);
        t.run(2);
        assert!(end(&mut d).contains("too much"));
        assert!(end(&mut c).contains("can't read"));
        assert_eq!(t.room.players(), 1);
        // a's program is killed: not a word. His name is free again after
        // the silence, and so is his id.
        t.run(SILENCE + 1);
        assert_eq!(t.room.players(), 0);
        let mut again = t.join("a");
        assert!(
            matches!(&all(&mut again)[0], ToClient::Welcome { id: 0, name, .. } if name == "a")
        );
    }

    #[test]
    fn shutting_down_tells_everybody() {
        let mut t = Test::new();
        let mut a = t.join("a");
        t.room.shut_down("over");
        assert_eq!(end(&mut a), "over");
    }

    /// Somebody with a key comes back, moves, meets his own copy, and lives
    /// through a reset.
    #[test]
    fn scores_come_back_to_their_owner() {
        use crate::book::Book;
        use net::msg::Score;
        use net::player::Key;
        let d = std::env::temp_dir().join(format!("sse-room-scores-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (book, _) = Book::open(&d.join("z.scores"), "Z").unwrap();
        let book = Arc::new(book);
        let place = book.places(&[(String::new(), "a".into())])[0];
        let mut t = Test::new();
        t.room.config.book = Some((book.clone(), place));
        let (ann, bob) = (
            Key::load_or_make(&d.join("ann")).unwrap(),
            Key::load_or_make(&d.join("bob")).unwrap(),
        );
        let join = |t: &mut Test, name: &str, key: Id, by: &Key| {
            let mut l = t.net.connect();
            let hello = ToServer::Hello {
                protocol: PROTOCOL,
                version: "1.2.3".into(),
                arena: 0,
                who: Who::Guest(name.into()),
                ship: 0,
                host_secret: 0,
                key,
                proof: by.prove(&l.connection().unwrap()),
            };
            l.send(true, hello.encode());
            t.run(1);
            l
        };
        let score = Score {
            points: 70,
            kill_points: 50,
            wins: 2,
            losses: 1,
        };
        let has = |t: &Test, i: usize| t.room.arena.score(t.room.players[i].id);
        let mut a = join(&mut t, "Ann", ann.id(), &ann);
        assert_eq!(has(&t, 0), Score::default());
        let id = t.room.players[0].id;
        t.room.arena.set_score(id, score);
        a.close("left");
        t.run(2);
        assert_eq!(t.room.players(), 0);
        // Back under another name; Bob has nothing.
        let mut a = join(&mut t, "Annie", ann.id(), &ann);
        let mut b = join(&mut t, "Bob", bob.id(), &bob);
        assert_eq!((has(&t, 0), has(&t, 1)), (score, Score::default()));
        // Somebody who only claims to be Ann.
        let mut c = join(&mut t, "Ann", ann.id(), &bob);
        assert!(end(&mut c).contains("prove"));
        // Ann's key a second time: he plays, but writes nothing of hers.
        let mut twin = join(&mut t, "Ann", ann.id(), &ann);
        assert_eq!(has(&t, 2), Score::default());
        assert!(all(&mut twin).iter().any(|m| matches!(m,
            ToClient::Chat { text, .. } if text.contains("same player key"))));
        twin.close("left");
        t.run(KEEP);
        assert_eq!(book.score(&ann.id(), place), Some(score));
        // The host's reset: at once, and for good.
        all(&mut a);
        all(&mut b);
        book.reset();
        t.run(100);
        assert_eq!(
            (has(&t, 0), has(&t, 1)),
            (Score::default(), Score::default())
        );
        for l in [&mut a, &mut b] {
            assert!(all(l).iter().any(|m| matches!(m,
                ToClient::Chat { text, .. } if text.contains("reset the scores"))));
        }
        // Shutting down keeps them too.
        t.room.arena.set_score(id, score);
        t.room.shut_down("bye");
        assert_eq!(book.score(&ann.id(), place), Some(score));
        let _ = std::fs::remove_dir_all(d);
    }
}
