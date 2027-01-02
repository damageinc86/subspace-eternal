//! Being in somebody's LAN beacon: our ship is told to the server, everybody
//! else's ships are moved in our own [`Game`] by what the server passes on.

use super::orders;
use super::wire::{self, kind, Teller};
use super::witness::{Keeps, Known, Witness};
use crate::chat::{Chat, Kind, Sent};
use crate::game::Game;
use accounts::results::{Game as Over, Signed};
use bots::lineup::Lineup;
use net::clock::Clock;
use net::link::{Link, LinkEvent};
use net::msg::{
    cut, BotAsk, BotRights, ChatKind, Flying, Hurt, Item, ToClient, ToServer, MAX_TEXT,
};
use net::player::Key;
use server::records::Period;
use sim::greens::Green;
use sim::player::Score;
use sim::remote::Sent as Done;
use sim::world::Event;
use sim::{UNITS_PER_PIXEL, UNITS_PER_TILE};
use std::path::PathBuf;

/// A ship not heard of for so many ticks is gone until it is (nullspace
/// `kPlayerTimeout`): those far away are told rarely or not at all.
const UNHEARD: i32 = 200;

/// Continuum's words.
pub const LOST: &str = "Connection to server lost";
/// Ask the time this often (Continuum: every 5 s), the first few quicker.
const SYNC: u32 = 500;
const FIRST_SYNCS: (u32, u32) = (6, 20);
/// Messages kept until the clock is read (a tenth of a second or so).
const MOST_WAITING: usize = 10_000;

/// What the server said when it let us in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Welcome {
    pub id: u16,
    pub name: String,
    pub zone: String,
    pub zone_name: String,
    pub arena: u16,
    pub flying: Flying,
    pub host: bool,
    /// The zone knows us as our pilot.
    pub pilot: bool,
}

impl Welcome {
    pub fn read(data: &[u8]) -> Option<Welcome> {
        match ToClient::decode(data)? {
            ToClient::Welcome {
                id,
                name,
                zone,
                zone_name,
                arena,
                flying,
                host,
                pilot,
            } => Some(Welcome {
                id,
                name,
                zone,
                zone_name,
                arena,
                flying,
                host,
                pilot,
            }),
            _ => None,
        }
    }
}

struct Other {
    /// His id on the server, and in our own world.
    server: u16,
    here: u16,
    bot: bool,
    /// When his newest position or his death was (the server's clock).
    at: Option<u32>,
}

/// So long after coming in our game checks the whole record.
const CHECK: u32 = 300;
/// Longest whole record taken from a host.
const MOST_WHOLE: usize = 96 << 20;

/// Records asked for, as far as they have come.
struct Wanted {
    of: Option<u32>,
    asked: u32,
    data: Vec<u8>,
}

pub struct Session {
    wanted: Option<Wanted>,
    /// Records that came: which, and their text.
    pub records: Vec<(Option<u32>, String)>,
    /// Our own eye on the arena's record; `None`: we have no key.
    pub witness: Option<Witness>,
    /// Matches of ours that are over, and whether the zone says what our
    /// game saw.
    pub results: Vec<(Signed<Over>, bool)>,
    /// The whole record we asked for: as far as it has come, and once it is
    /// all here.
    coming: Vec<u8>,
    /// When we ask by ourselves, and that we did.
    check_at: Option<u32>,
    checks: bool,
    asked_whole: Option<(Known, u32)>,
    /// Our copy for the host: being read, and how far it is sent.
    reading: Option<std::thread::JoinHandle<Option<Vec<u8>>>>,
    gift: Option<(Vec<u8>, usize)>,
    /// With what we knew when we asked.
    pub whole: Option<(Vec<u8>, Known)>,
    link: Box<dyn Link>,
    pub welcome: Welcome,
    clock: Clock,
    others: Vec<Other>,
    /// What the server knows we fly.
    flying: Flying,
    /// The host put us somewhere: he hears of it even if nothing changed.
    answer: bool,
    teller: Teller,
    /// How often the server has sent us to a tile.
    warps: u8,
    /// Whom we ride on (his server id), as the server knows it.
    rides: Option<u16>,
    /// Our score, as the server knows it.
    score: Score,
    /// The host's: the beacon's bots as it told them (or as we ordered
    /// them); what differs in the game was changed there. `None`: not told
    /// yet.
    lineup: Option<Lineup>,
    /// Orders for bots sent so far.
    orders: u32,
    /// What we may do with the bots of a public zone.
    pub rights: BotRights,
    /// The zone sends us to this arena: our match is there.
    pub go: Option<usize>,
    /// Came before we could read the server's clock.
    waiting: Vec<ToClient>,
    next_sync: u32,
    asked: u32,
    answered: u32,
    logged: u32,
    /// How much of the map our screen shows, and what the server knows.
    pub screen: (u16, u16),
    screen_told: (u16, u16),
    received: u32,
    /// How many messages were positions of several ships at once.
    together: u32,
}

impl Session {
    /// `now`: this computer's clock, in ticks.
    pub fn new(link: Box<dyn Link>, welcome: Welcome, now: u32) -> Session {
        Session {
            link,
            flying: welcome.flying,
            answer: false,
            welcome,
            clock: Clock::default(),
            others: Vec::new(),
            teller: Teller::default(),
            witness: None,
            results: Vec::new(),
            coming: Vec::new(),
            check_at: None,
            checks: false,
            asked_whole: None,
            whole: None,
            reading: None,
            gift: None,
            wanted: None,
            records: Vec::new(),
            warps: 0,
            rides: None,
            score: Score::default(),
            lineup: None,
            orders: 0,
            rights: BotRights::None,
            go: None,
            waiting: Vec::new(),
            next_sync: now,
            asked: 0,
            answered: 0,
            screen: (0, 0),
            screen_told: (0, 0),
            logged: now,
            received: 0,
            together: 0,
        }
    }

    fn send(&mut self, reliable: bool, m: &ToServer) {
        if let Some(w) = &mut self.witness {
            w.sent(m);
        }
        self.link.send(reliable, m.encode());
    }

    /// Watch over the arena's record with our key; `path`: where what we
    /// remember of it is kept.
    /// `me`: whom the record knows us by: our key, or our pilot.
    pub fn watch(&mut self, key: Key, me: net::player::Id, path: PathBuf, keeps: Keeps, now: u32) {
        let w = Witness::new((key, me), &*self.link, path, keeps, &self.welcome, now);
        self.witness = Some(w);
    }

    /// Our game asks for the whole record by itself, a while after we came.
    pub fn check_soon(&mut self, now: u32) {
        // Nothing more came for a while: he doesn't want it to be checked.
        let late = |a: &(Known, u32)| now.wrapping_sub(a.1) >= 6000;
        if self.asked_whole.as_ref().is_some_and(late) {
            self.asked_whole = None;
            if let Some(w) = &mut self.witness {
                w.once("the host doesn't show his whole record");
            }
        }
        let say = self.witness.as_mut().map(|w| {
            w.tick(now);
            std::mem::take(&mut w.say)
        });
        for m in say.into_iter().flatten() {
            self.send(true, &m);
        }
        self.give_copy();
        let since = *self.check_at.get_or_insert(now.wrapping_add(CHECK));
        if !self.checks && now.wrapping_sub(since) as i32 >= 0 {
            self.checks = true;
            self.ask_whole(now);
        }
    }

    /// The arena's whole record, to check it; it comes in `whole`.
    pub fn ask_whole(&mut self, now: u32) {
        let known = self.witness.as_ref().map(|w| w.known());
        if let (None, Some(m)) = (&self.asked_whole, known) {
            self.asked_whole = Some((m, now));
            self.coming.clear();
            self.send(true, &ToServer::Whole);
        }
    }

    /// Our copy goes to the host: read on a thread of its own, and sent no
    /// faster than it leaves.
    fn give_copy(&mut self) {
        if let Some(f) = self.witness.as_mut().and_then(|w| w.give.take()) {
            self.reading = std::thread::Builder::new().spawn(move || f.read()).ok();
        }
        if self.reading.as_ref().is_some_and(|t| t.is_finished()) {
            let read = self.reading.take().and_then(|t| t.join().ok()).flatten();
            if read.is_none() {
                crate::freeze_log::event("ERROR lan: our copy of the record can't be read");
            }
            self.gift = read.map(|all| (all, 0));
        }
        for _ in 0..2 {
            if self.link.queued() > 4 * net::msg::PIECE {
                return;
            }
            let Some((all, at)) = &mut self.gift else {
                return;
            };
            let to = all.len().min(*at + net::msg::PIECE);
            let (last, data) = (to == all.len(), all[*at..to].to_vec());
            *at = to;
            if last {
                self.gift = None;
            }
            self.link.send_bulk(ToServer::Gift { last, data }.encode());
        }
    }

    /// `?givecopy`: what to say.
    pub fn offer_copy(&mut self) -> &'static str {
        match self.witness.as_mut().is_some_and(|w| w.offer_copy()) {
            true => "Your copy is offered to the host.",
            false => {
                "You have no copy with more in it than this host has, or it is offered already."
            }
        }
    }

    /// Before we go: the beacon writes down all we did up to now, we sign
    /// it, and our copy has it (owner, 2026-12-25). It takes a moment, and
    /// never longer than `most`.
    pub fn finish(&mut self, most: std::time::Duration) {
        if self.witness.as_ref().is_none_or(|w| !w.watches()) {
            return;
        }
        self.send(true, &ToServer::Leaving);
        let until = std::time::Instant::now() + most;
        while std::time::Instant::now() < until {
            let Some(e) = self.link.poll() else {
                std::thread::sleep(std::time::Duration::from_millis(2));
                continue;
            };
            let LinkEvent::Message(m) = e else { return };
            let Some(m) = ToClient::decode(&m) else {
                continue;
            };
            if self.hear_last(&m) {
                return;
            }
        }
        crate::freeze_log::event("lan: left before the last page was signed");
    }

    /// Whether that was the beacon's goodbye.
    fn hear_last(&mut self, m: &ToClient) -> bool {
        let answers = self.witness.as_mut().map(|w| w.hear_now(m));
        for a in answers.into_iter().flatten() {
            self.send(true, &a);
        }
        *m == ToClient::Goodbye
    }

    /// The connection, to go to another arena with.
    /// The zone's identity.
    pub fn zone_id(&self) -> Option<net::cert::Fingerprint> {
        self.link.server()
    }

    pub fn into_link(self) -> Box<dyn Link> {
        self.link
    }

    pub fn leave(&mut self) {
        self.link.close("left");
    }

    /// Somebody else's number in our world.
    fn here(&self, server: u16) -> Option<u16> {
        self.others
            .iter()
            .find(|o| o.server == server)
            .map(|o| o.here)
    }

    /// Anybody's number in our world, us included.
    fn anyone(&self, server: u16, game: &Game) -> Option<u16> {
        if server == self.welcome.id {
            Some(game.me)
        } else {
            self.here(server)
        }
    }

    /// The server's number of a player in our world.
    fn server_id(&self, here: u16, game: &Game) -> Option<u16> {
        if here == game.me {
            return Some(self.welcome.id);
        }
        self.others
            .iter()
            .find(|o| o.here == here)
            .map(|o| o.server)
    }

    /// How old something of the server's time `time` is. A clock not read
    /// yet, or a little fast: take it as new.
    fn age(&self, now: u32, time: u32) -> u32 {
        self.clock
            .server_tick(now)
            .map_or(0, |t| wire::age(t, time))
    }

    /// Take in everything that arrived (before the game's ticks). The
    /// reason, when it is over.
    pub fn poll(&mut self, game: &mut Game, chat: &mut Chat, now: u32) -> Option<String> {
        while let Some(e) = self.link.poll() {
            match e {
                LinkEvent::Closed(why) if why.is_empty() => return Some(LOST.into()),
                LinkEvent::Closed(why) => return Some(why),
                LinkEvent::Message(m) => {
                    self.received += 1;
                    match ToClient::decode(&m) {
                        Some(m) => {
                            if let Some(w) = &mut self.witness {
                                let answers = w.hear(&m, now);
                                for n in std::mem::take(&mut w.notices) {
                                    chat.add(Kind::Arena, "", &n);
                                }
                                for a in &answers {
                                    self.send(true, a);
                                }
                            }
                            self.hear(m, game, chat, now)
                        }
                        None => crate::freeze_log::event("ERROR lan: unreadable message"),
                    }
                }
            }
        }
        if self.clock.server_tick(now).is_some() {
            for m in std::mem::take(&mut self.waiting) {
                self.hear(m, game, chat, now);
            }
        }
        None
    }

    fn hear(&mut self, m: ToClient, game: &mut Game, chat: &mut Chat, now: u32) {
        let clock = self.clock.server_tick(now);
        // How old it is counts, and we can't tell yet.
        let timed = matches!(
            m,
            ToClient::Shot { .. }
                | ToClient::Greens(_)
                | ToClient::GreenGone { .. }
                | ToClient::Bricks { .. }
        );
        if timed && clock.is_none() {
            if self.waiting.len() < MOST_WAITING {
                self.waiting.push(m);
            }
            return;
        }
        let clock = clock.unwrap_or(0);
        match m {
            // Said on the way in.
            ToClient::Welcome { .. }
            | ToClient::Zone { .. }
            | ToClient::Files(_)
            // The witness has heard these.
            | ToClient::Book { .. }
            | ToClient::Entry { .. }
            | ToClient::Since { .. }
            | ToClient::Vouched { .. }
            | ToClient::Notes(_)
            | ToClient::Give
            | ToClient::Goodbye
            | ToClient::Piece { .. } => {}
            ToClient::Whole { last, data } => {
                if self.asked_whole.is_none() {
                    return;
                }
                self.coming.extend(data);
                if let Some(a) = &mut self.asked_whole {
                    a.1 = now;
                }
                if self.coming.len() > MOST_WHOLE {
                    self.coming.clear();
                    self.asked_whole = None;
                    if let Some(w) = &mut self.witness {
                        w.once("the whole record is too long to check");
                    }
                } else if last {
                    let known = self.asked_whole.take();
                    self.whole = known.map(|(m, _)| (std::mem::take(&mut self.coming), m));
                }
            }
            ToClient::Records { of, last, data } => {
                let Some(w) = self.wanted.as_mut().filter(|w| w.of == of) else {
                    return;
                };
                w.data.extend(data);
                if w.data.len() > server::records::MOST_TEXT {
                    self.wanted = None;
                } else if last {
                    let text = std::mem::take(&mut w.data);
                    self.wanted = None;
                    self.records
                        .push((of, String::from_utf8_lossy(&text).into_owned()));
                }
            }
            ToClient::Arenas(n) => game.arena_counts = n,
            // (Its place in the record was heard before.)
            ToClient::Result(b) => {
                let Some(g) = Signed::<Over>::decode(&b) else {
                    return;
                };
                let saw = self.witness.as_ref().and_then(|w| w.saw(&g.it));
                let here = self.zone_id().is_none_or(|z| z == g.zone());
                if let Some(yes) = saw.filter(|_| here) {
                    crate::freeze_log::event(format_args!(
                        "online: match {} is {} what we saw",
                        g.it.number,
                        if yes { "just" } else { "NOT" }
                    ));
                    self.results.push((g, yes));
                }
            }
            ToClient::Squads(all) => {
                for (id, name) in all {
                    let Some(here) = self.anyone(id, game) else {
                        continue;
                    };
                    game.squads.retain(|s| s.0 != here);
                    if !name.is_empty() {
                        let name = net::directory::plain(&name, 32);
                        game.squads.push((here, name));
                    }
                }
            }
            ToClient::Entered {
                id,
                name,
                flying: f,
                already,
                bot,
            } => {
                if id == self.welcome.id {
                    return;
                }
                if let Some(here) = self.here(id) {
                    game.names.retain(|(i, _)| *i != here);
                    game.names.push((here, name));
                    return;
                }
                let here = game.world.add_remote(kind(f.ship), f.freq);
                game.world
                    .outside(|w| w.set_remote(here, kind(f.ship), f.freq, f.spectating, f.entries));
                game.names.retain(|(i, _)| *i != here);
                game.names.push((here, name.clone()));
                self.others.push(Other {
                    server: id,
                    here,
                    bot,
                    at: None,
                });
                crate::freeze_log::event(format_args!(
                    "lan: player {id} \"{name}\" {} flying {f:?}",
                    if already { "was here," } else { "entered," }
                ));
                if !already && !bot {
                    let text = format!("{name} entered arena");
                    chat.place(chat.enter, text, crate::ui::TextColour::Green);
                }
            }
            ToClient::Left { id } => {
                let Some(o) = self.others.iter().find(|o| o.server == id) else {
                    return;
                };
                let here = o.here;
                // Bots come and go quietly, as when playing alone.
                if !o.bot {
                    let text = format!("{} left arena", game.player_name(here));
                    chat.place(chat.leave, text, crate::ui::TextColour::Green);
                }
                game.world.outside(|w| w.remove_player(here));
                game.names.retain(|(i, _)| *i != here);
                game.squads.retain(|s| s.0 != here);
                self.others.retain(|o| o.server != id);
            }
            ToClient::Positions(all) => {
                self.together += 1;
                for (id, at) in all {
                    self.hear(ToClient::Position { id, at }, game, chat, now);
                }
            }
            ToClient::Position { id, at } => {
                let Some(o) = self.others.iter_mut().find(|o| o.server == id) else {
                    return;
                };
                // Overtaken by a newer one on the way.
                if o.at.is_some_and(|t| at.time.wrapping_sub(t) as i32 <= 0) {
                    return;
                }
                o.at = Some(at.time);
                let here = o.here;
                let age = self.age(now, at.time);
                game.world
                    .outside(|w| w.move_remote(here, &wire::state(&at), age));
            }
            ToClient::Flying { id, flying: f } if id == self.welcome.id => {
                // The game mode puts us on another team, or out to watch.
                let (me, p) = (game.me, *game.player());
                if f.spectating && !p.spectating {
                    game.world.outside(|w| w.spectate(me, true));
                } else if !f.spectating && p.spectating {
                    game.world.outside(|w| w.enter(me, f.freq));
                } else if !f.spectating && p.frequency != f.freq {
                    game.world.outside(|w| w.change_frequency(me, f.freq));
                }
                // (In Killer Wasp the role decides the ship, and where it is.)
                if let Some(w) = game.mode.wasp() {
                    w.show_homes(&mut game.world);
                } else {
                    if !f.spectating && kind(f.ship) != p.kind {
                        game.world.outside(|w| w.change_ship(me, kind(f.ship)));
                    }
                    // Also when nothing had to change: the host waits for it.
                    self.answer = true;
                }
            }
            ToClient::Flying { id, flying: f } => {
                if let Some(here) = self.here(id) {
                    game.world.outside(|w| {
                        w.set_remote(here, kind(f.ship), f.freq, f.spectating, f.entries)
                    });
                }
            }
            ToClient::Shot { id, shot } => {
                let Some(here) = self.here(id) else { return };
                if let Some(s) = wire::sim_shot(here, &shot) {
                    if let Some(age) = wire::shot_age(clock, &shot) {
                        game.world.outside(|w| w.fire_remote(&s, age));
                    }
                }
            }
            ToClient::Strike { id, strike } => {
                let Some(here) = self.here(id) else { return };
                let s = wire::sim_strike(here, &strike);
                let age = wire::age(clock, strike.time);
                game.world.outside(|w| w.strike_remote(&s, age));
            }
            ToClient::Shield { id, by, left } => {
                let by = self.anyone(by, game).unwrap_or(u16::MAX);
                if let Some(here) = self.here(id) {
                    game.world.outside(|w| w.shield_remote(here, by, left));
                }
            }
            ToClient::Go(arena) => {
                crate::freeze_log::event(format_args!("lan: sent to arena {arena}"));
                self.go = Some(arena.into());
            }
            ToClient::Limit(most) => {
                let me = game.me;
                modes::versus::limit_items(&mut game.world, me, &most);
            }
            ToClient::Doom => {
                let me = game.me;
                let p = game.player();
                if p.in_game && !p.is_dead() {
                    game.world.outside(|w| w.kill(me as usize, me));
                }
            }
            ToClient::ModeState(b) => {
                let ids: Vec<(u16, u16)> = (self.others.iter())
                    .map(|o| (o.server, o.here))
                    .chain([(self.welcome.id, game.me)])
                    .collect();
                let here = |id: u16| ids.iter().find(|i| i.0 == id).map(|i| i.1);
                if let Some(w) = game.mode.wasp_mut() {
                    w.hear(&mut game.world, &b, &here);
                } else if let Some(v) = game.mode.versus_mut() {
                    v.hear(&mut game.world, &b, &here);
                }
            }
            ToClient::Killed { id, death } => {
                let killer = self.anyone(death.killer, game);
                let Some(o) = self.others.iter_mut().find(|o| o.server == id) else {
                    return;
                };
                // Positions from before it that come later count no more.
                if o.at.is_none_or(|t| death.time.wrapping_sub(t) as i32 > 0) {
                    o.at = Some(death.time);
                }
                let here = o.here;
                let killer = killer.unwrap_or(here);
                let blow = death.blow.and_then(|b| {
                    let owner = self.anyone(b.owner, game)?;
                    wire::sim_blow(&b, owner, game.world.tick, clock)
                });
                let state = wire::dead_state(&death);
                game.world
                    .outside(|w| w.died_remote(here, killer, &state, blow));
            }
            ToClient::Greens(list) => {
                let new = list.iter().filter_map(|g| {
                    let remaining_ticks = wire::left(clock, g.until)?;
                    let (px, py) = (i64::from(g.x), i64::from(g.y));
                    Some(Green {
                        x: px.div_euclid(UNITS_PER_TILE),
                        y: py.div_euclid(UNITS_PER_TILE),
                        px,
                        py,
                        prize_id: g.prize.into(),
                        remaining_ticks,
                        age_ticks: 0,
                    })
                });
                game.world.greens.list.extend(new);
            }
            ToClient::GreenGone { x, y } => {
                let at = (i64::from(x), i64::from(y));
                let list = &mut game.world.greens.list;
                if let Some(i) = list.iter().position(|g| (g.px, g.py) == at) {
                    list.remove(i);
                }
            }
            ToClient::GreenTaken { id, prize } => {
                if let Some(by) = self.anyone(id, game) {
                    game.world.outside(|w| w.share_prize(by, prize.into()));
                }
            }
            ToClient::Doors(closed) => game.world.outside(|w| w.set_doors(closed)),
            ToClient::Bricks {
                id,
                freq,
                until,
                tiles,
            } => {
                let Some(ticks) = wire::left(clock, until) else {
                    return;
                };
                let tiles: Vec<(i64, i64)> =
                    tiles.iter().map(|t| (t.0.into(), t.1.into())).collect();
                let count = tiles.len();
                game.world.add_bricks(freq, ticks, &tiles);
                if let Some(player) = self.anyone(id, game) {
                    let e = Event::BricksDropped { player, count };
                    game.world.outside(|w| w.events.push(e));
                }
            }
            ToClient::Ride { id, carrier } => {
                let Some(here) = self.anyone(id, game) else {
                    return;
                };
                if id == self.welcome.id {
                    self.rides = carrier;
                }
                let carrier = carrier.and_then(|c| self.anyone(c, game));
                game.world.outside(|w| w.ride(here, carrier));
            }
            ToClient::Flags(list) => {
                let flags = list
                    .iter()
                    .map(|f| wire::flag_state(f, |id| self.anyone(id, game)))
                    .collect();
                game.world.set_flags(flags);
            }
            ToClient::FlagNews(n) => {
                if let Some(e) = wire::news_event(&n, |id| self.anyone(id, game)) {
                    game.world.outside(|w| w.events.push(e));
                }
            }
            ToClient::Score { id, score } => {
                let score = wire::sim_score(&score);
                if id == self.welcome.id {
                    self.score = score;
                }
                if let Some(here) = self.anyone(id, game) {
                    game.world.players[here as usize].set_score(score);
                }
            }
            ToClient::Warp { to, reset } => {
                let me = game.me;
                if to.is_some() {
                    self.warps = self.warps.wrapping_add(1);
                }
                game.world.outside(|w| match to {
                    Some((x, y)) => w.warp_to_tile(me, x.into(), y.into(), reset),
                    None => w.send_to_start(me, reset),
                });
            }
            ToClient::Round(r) => game.mode.show(&wire::view(&r)),
            ToClient::Match(m) => game.mode.show_duel(&wire::duel_shown(&m)),
            ToClient::King(k) => {
                let me = game.me;
                let shown = k.map(|mut k| {
                    // (Numbers here are ours, not the server's.)
                    k.crowns = (k.crowns.iter())
                        .filter_map(|&id| self.anyone(id, game))
                        .collect();
                    wire::crowns_shown(k)
                });
                game.mode.show_king(me, shown.as_ref());
            }
            ToClient::Stats { which, stats } => {
                game.mode.show_stats(which, stats.map(wire::table));
            }
            ToClient::Table { which, data } => {
                let ids: Vec<(u16, u16)> = (self.others.iter())
                    .map(|o| (o.server, o.here))
                    .chain([(self.welcome.id, game.me)])
                    .collect();
                let here = |id: u16| ids.iter().find(|i| i.0 == id).map(|i| i.1);
                game.mode.show_table(which, &data, &here);
            }
            ToClient::Says(s) => game.mode_out.extend(wire::mode_out(s)),
            ToClient::Rights(r) => {
                let all = r == BotRights::All;
                if let Some(w) = &mut self.witness {
                    w.owner(all);
                }
                if all != self.welcome.host {
                    // From now on an owner, or no longer; his orders are
                    // counted anew.
                    self.welcome.host = all;
                    (self.orders, self.lineup) = (0, None);
                    game.bots.lineup = Lineup::default();
                    game.bots.note = None;
                }
                self.rights = r;
            }
            ToClient::Bots { order, bots, note } => {
                // Told before our last order arrived, or while we have a
                // new one: the answer to that comes.
                let edited = (self.lineup.as_ref()).is_some_and(|l| *l != game.bots.lineup);
                if !self.welcome.host || order != self.orders || edited {
                    return;
                }
                let Some(l) = orders::lineup(&bots, |id| self.here(id)) else {
                    crate::freeze_log::event("ERROR lan: bots that make no sense");
                    return;
                };
                game.bots.note = Some(note).filter(|n| !n.is_empty());
                game.bots.lineup = l.clone();
                self.lineup = Some(l);
            }
            ToClient::Chat { kind, from, text } => {
                let sender = self
                    .here(from)
                    .map(|h| game.player_name(h))
                    .unwrap_or_default();
                let kind = match kind {
                    ChatKind::Public => Kind::Public,
                    ChatKind::Team => Kind::Team,
                    ChatKind::Private => Kind::Private,
                    ChatKind::Arena => Kind::Arena,
                };
                chat.add(kind, &sender, &text);
            }
            ToClient::SyncAnswer { asked, server } => {
                self.answered += 1;
                self.clock.answer(asked, server, now);
            }
        }
    }

    /// Tell the server about us (after the game's ticks).
    pub fn after_ticks(&mut self, game: &mut Game, now: u32) {
        if now.wrapping_sub(self.next_sync) as i32 >= 0 {
            self.send(false, &ToServer::SyncAsk(now));
            self.asked += 1;
            let (few, soon) = FIRST_SYNCS;
            self.next_sync = now.wrapping_add(if self.asked < few { soon } else { SYNC });
        }
        if let Some(time) = self.clock.server_tick(now) {
            game.world.clock_ahead = time.wrapping_sub(game.world.tick);
            for o in &self.others {
                let silent = |t: u32| time.wrapping_sub(t) as i32 >= UNHEARD;
                if o.at.is_some_and(silent) {
                    game.world.lose_sight(o.here);
                }
            }
        }
        if let Some(w) = game.mode.wasp_mut() {
            w.bots.clear();
            w.bots
                .extend(self.others.iter().filter(|o| o.bot).map(|o| o.here));
        }
        if self.screen != self.screen_told {
            self.screen_told = self.screen;
            let (w, h) = self.screen;
            self.send(true, &ToServer::Screen { w, h });
        }
        let f = wire::flying(game.player());
        if f != self.flying || std::mem::take(&mut self.answer) {
            self.flying = f;
            self.teller.again();
            self.send(true, &ToServer::Flying(f));
        }
        self.tell_done(game, now);
        self.tell_ride(game);
        self.tell_bots(game);
        // `?scorereset`: only that brings it back to nothing here.
        if game.player().score() == Score::default() && self.score != Score::default() {
            self.score = Score::default();
            self.send(true, &ToServer::ScoreReset);
        }
        for line in std::mem::take(&mut game.asks) {
            self.command(&line);
        }
        if std::mem::take(&mut game.king_reset) {
            self.send(true, &ToServer::ResetKing);
        }
        if let Some(time) = self.clock.server_tick(now) {
            let wait = wire::position_wait(&game.cfg);
            if let Some(mut at) = self.teller.tell(game.player(), time, wait) {
                at.warps = self.warps;
                self.send(at.flash, &ToServer::Position(at));
            }
        }
        if now.wrapping_sub(self.logged) >= 1000 {
            self.logged = now;
            crate::freeze_log::event(format_args!(
                "lan: {} others={} messages={} positions={} deaths={}",
                self.lag_text(),
                self.others.len(),
                std::mem::take(&mut self.received),
                std::mem::take(&mut self.together),
                // (Whose shot was still flying here, was gone, never came.)
                game.world.take_blow_log()
            ));
        }
    }

    /// What our ship did in these ticks.
    fn tell_done(&mut self, game: &mut Game, now: u32) {
        let tick = game.world.tick;
        let clock = self.clock.server_tick(now);
        let sent = std::mem::take(&mut game.world.sent);
        self.tell_hurt(&sent, game);
        for d in sent {
            match d {
                Done::Shot(s) => {
                    let shot = clock.and_then(|t| wire::shot(&s, tick, t));
                    if let Some(shot) = shot {
                        let mine = wire::is_mine(&shot);
                        let m = ToServer::Shot(shot);
                        if mine {
                            self.send(true, &m);
                        } else {
                            // Like the shots themselves: each for itself.
                            if let Some(w) = &mut self.witness {
                                w.sent(&m);
                            }
                            self.link.send_alone(m.encode());
                        }
                    }
                }
                Done::Died {
                    killer,
                    tick: at,
                    blow,
                    ..
                } => {
                    let t = clock.unwrap_or(0);
                    let time = t.wrapping_sub(tick.wrapping_sub(at));
                    let blow = blow.and_then(|b| {
                        let owner = self.server_id(b.owner, game)?;
                        Some(wire::blow(&b, owner, tick, t))
                    });
                    let killer = self.server_id(killer, game).unwrap_or(self.welcome.id);
                    let death = wire::death(game.player(), killer, time, blow);
                    self.teller.again();
                    self.send(true, &ToServer::Died(death));
                }
                Done::Strike(s) => {
                    if let Some(t) = clock {
                        self.send(true, &ToServer::Strike(wire::strike(&s, tick, t)));
                    }
                }
                Done::Shield { by, left, .. } => {
                    if let Some(by) = self.server_id(by, game) {
                        self.send(true, &ToServer::Shield { by, left });
                    }
                }
                Done::Press(key) => {
                    // Where he is and looks when he presses it.
                    self.teller.soon();
                    if let Some(t) = clock {
                        let wait = wire::position_wait(&game.cfg);
                        if let Some(mut at) = self.teller.tell(game.player(), t, wait) {
                            at.warps = self.warps;
                            self.send(true, &ToServer::Position(at));
                        }
                    }
                    self.send(true, &ToServer::Press(key as u8));
                }
                Done::Picked { px, py } => {
                    let (x, y) = (px as i32, py as i32);
                    self.send(true, &ToServer::Picked { x, y });
                }
                Done::Brick { .. } => {
                    let s = game.ship();
                    let m = ToServer::Brick {
                        x: (s.x / UNITS_PER_PIXEL) as i16,
                        y: (s.y / UNITS_PER_PIXEL) as i16,
                        direction: s.direction() as u8,
                    };
                    self.send(true, &m);
                }
                Done::Rocket { .. } => self.send(true, &ToServer::Used(Item::Rocket)),
                Done::Portal { .. } => self.send(true, &ToServer::Used(Item::Portal)),
                Done::DropRider { player } => {
                    if let Some(id) = self.server_id(player, game) {
                        self.send(true, &ToServer::DropRider(id));
                    }
                }
                // Only a beacon says these; damage was told above.
                Done::Bricks { .. }
                | Done::Took { .. }
                | Done::Doom { .. }
                | Done::Limit { .. }
                | Done::Order { .. }
                | Done::Warp { .. }
                | Done::ToStart { .. }
                | Done::Hurt { .. } => {}
            }
        }
    }

    /// Damage taken, for the host's records (before a death it caused).
    fn tell_hurt(&mut self, sent: &[Done], game: &Game) {
        let mut all: Vec<Hurt> = Vec::new();
        for d in sent {
            let Done::Hurt { by, weapon, amount } = *d else {
                continue;
            };
            let Some(by) = self.server_id(by, game) else {
                continue;
            };
            let weapon = weapon as u8;
            let i = match all.iter().position(|h| (h.by, h.weapon) == (by, weapon)) {
                Some(i) => i,
                None => {
                    all.push(Hurt {
                        by,
                        weapon,
                        ..Default::default()
                    });
                    all.len() - 1
                }
            };
            all[i].hits = all[i].hits.saturating_add(1);
            all[i].amount = all[i].amount.saturating_add(amount);
        }
        if !all.is_empty() {
            self.send(true, &ToServer::Hurt(all));
        }
    }

    /// Ask for the zone's records (`of`: one match). What is on its way
    /// already isn't asked for twice; the answer comes in `records`.
    pub fn ask_records(&mut self, of: Option<u32>, now: u32) {
        // Some of it here already: the rest is on its way.
        let patience = |w: &Wanted| if w.data.is_empty() { 300 } else { 6000 };
        let waiting = |w: &Wanted| w.of == of && now.wrapping_sub(w.asked) < patience(w);
        if !self.wanted.as_ref().is_some_and(waiting) {
            self.wanted = Some(Wanted {
                of,
                asked: now,
                data: Vec::new(),
            });
            self.send(true, &ToServer::Records(of));
        }
    }

    /// The names of the bots here.
    pub fn bot_names(&self, game: &Game) -> Vec<String> {
        (self.others.iter().filter(|o| o.bot))
            .map(|o| game.player_name(o.here))
            .collect()
    }

    /// Change the bots where everybody may.
    pub fn ask_bots(&mut self, ask: BotAsk) {
        crate::freeze_log::event(format_args!("lan: asks {ask:?}"));
        self.send(true, &ToServer::AskBots(ask));
    }

    /// The host changed the bots (Zone Admin, `?bot`).
    fn tell_bots(&mut self, game: &Game) {
        let wants = &game.bots.lineup;
        if self.lineup.as_ref().is_none_or(|l| l == wants) {
            return;
        }
        let bots = orders::message(wants, |here| self.server_id(here, game));
        self.lineup = Some(wants.clone());
        self.orders = self.orders.wrapping_add(1);
        let order = self.orders;
        crate::freeze_log::event(format_args!(
            "lan: order {order} for bots: {} listed",
            bots.bots.len()
        ));
        self.send(true, &ToServer::Bots { order, bots });
    }

    fn tell_ride(&mut self, game: &Game) {
        let carrier = game.player().attached_to;
        let carrier = carrier.and_then(|c| self.server_id(c, game));
        if carrier != self.rides {
            self.rides = carrier;
            self.send(true, &ToServer::Ride(carrier));
        }
    }

    /// A chat line we typed goes to the others. `selected`: the player
    /// ticked in the roster, for `/` messages. What to tell the player when
    /// it reached nobody.
    pub fn say(&mut self, line: &Sent, selected: Option<u16>, game: &Game) -> Option<&'static str> {
        let kind = match line.kind {
            Kind::Public => ChatKind::Public,
            Kind::Team => ChatKind::Team,
            Kind::Private => ChatKind::Private,
            _ => return None,
        };
        let mut to = 0;
        if kind == ChatKind::Private {
            let him = self.told(line, selected, game);
            match him.filter(|h| *h != self.welcome.id) {
                Some(id) => to = id,
                None => return Some("That player isn't here: nobody got your message."),
            }
        }
        let text = cut(&line.text, MAX_TEXT).to_owned();
        self.send(true, &ToServer::Chat { kind, to, text });
        None
    }

    /// A command the zone itself answers.
    pub fn command(&mut self, line: &str) {
        let (kind, to) = (ChatKind::Public, 0);
        let text = cut(line, MAX_TEXT).to_owned();
        self.send(true, &ToServer::Chat { kind, to, text });
    }

    /// The pilot a private line is for, if it is one between pilots. Not
    /// for bots and guests, nor commands to the zone.
    pub fn pilot_for(&self, line: &Sent, selected: Option<u16>, game: &Game) -> Option<String> {
        let command = line.text.starts_with(['?', '*'])
            && line.text[1..].starts_with(|c: char| c.is_ascii_alphabetic());
        if line.kind != Kind::Private || !self.welcome.pilot || command {
            return None;
        }
        let here = match &line.to {
            Some(name) => (self.others.iter().map(|o| o.here))
                .chain([game.me])
                .find(|&h| game.player_name(h).eq_ignore_ascii_case(name.trim())),
            None => Some(selected?),
        };
        let name = match (here, &line.to) {
            (Some(h), _) if self.others.iter().any(|o| o.here == h && o.bot) => return None,
            (Some(h), _) => game.player_name(h),
            (None, to) => to.as_deref()?.trim().to_owned(),
        };
        (!name.starts_with('^') && !name.is_empty()).then_some(name)
    }

    /// The host's number of the player a private line is meant for.
    fn told(&self, line: &Sent, selected: Option<u16>, game: &Game) -> Option<u16> {
        let here = match &line.to {
            Some(name) => (self.others.iter().map(|o| o.here))
                .chain([game.me])
                .find(|&h| game.player_name(h).eq_ignore_ascii_case(name.trim())),
            None => selected,
        };
        self.server_id(here?, game)
    }

    /// `?stats [forever|game|reset]`, sent to a player to hear about him;
    /// the host's computer answers in the chat.
    pub fn ask_stats(
        &mut self,
        line: &Sent,
        selected: Option<u16>,
        game: &Game,
    ) -> Option<&'static str> {
        let of = match line.kind {
            Kind::Private => match self.told(line, selected, game) {
                Some(id) => Some(id),
                None => return Some("That player isn't here."),
            },
            _ => None,
        };
        let period = Period::of(crate::commands::arg(&line.text).unwrap_or("")) as u8;
        self.send(true, &ToServer::Stats { of, period });
        None
    }

    /// `?kick`, to a player. What is wrong with it, if anything.
    pub fn kick(
        &mut self,
        line: &Sent,
        selected: Option<u16>,
        game: &Game,
    ) -> Option<&'static str> {
        let Some(to) = self.told(line, selected, game) else {
            return Some("That player isn't here.");
        };
        let text = cut(&line.text, MAX_TEXT).to_owned();
        let kind = ChatKind::Private;
        self.send(true, &ToServer::Chat { kind, to, text });
        None
    }

    /// `?lag`, in Continuum's form.
    pub fn lag_text(&self) -> String {
        let [now, ave, low, high] = self.clock.ping_ms().unwrap_or_default();
        // The last question may still be on its way.
        let sent = self.asked.saturating_sub(1).max(1);
        let lost = 100 - (self.answered.min(sent) * 100 / sent);
        format!(
            "PING Current:{now} ms  Average:{ave} ms  Low:{low} ms  High:{high} ms  LOSS: {lost}%"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::host::Host;
    use crate::lan::testzone;
    use crate::lan::witness;
    use crate::lan::zone::Zone;
    use net::memory::Net;
    use net::msg::{Position, Who, PROTOCOL};
    use server::room::Room;
    use sim::flaggame::FlagState;
    use sim::settings::ShipKind;
    use sim::ship::Input;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Pilot {
        game: Game,
        chat: Chat,
        session: Session,
        /// His computer's clock runs from anywhere.
        clock: u32,
        /// What the checks of the record said.
        lines: Vec<String>,
    }

    /// The beacon's game, for the tests to look into.
    #[derive(Clone)]
    struct Shared(Rc<RefCell<Host>>, Rc<std::cell::Cell<u64>>);

    impl server::Arena for Shared {
        fn enter(&mut self, name: &str, ship: u8, host: bool) -> (u16, Flying) {
            self.0.borrow_mut().enter(name, ship, host)
        }
        fn leave(&mut self, id: u16) {
            self.0.borrow_mut().leave(id)
        }
        fn names(&self) -> Vec<String> {
            self.0.borrow().names()
        }
        fn show(&mut self, id: u16) -> Vec<ToClient> {
            self.0.borrow_mut().show(id)
        }
        fn hear(&mut self, id: u16, m: &ToServer, now: u32) -> bool {
            self.0.borrow_mut().hear(id, m, now)
        }
        fn tick(&mut self, now: u32) {
            self.0.borrow_mut().tick(now)
        }
        fn score(&self, id: u16) -> net::msg::Score {
            self.0.borrow().score(id)
        }
        fn set_score(&mut self, id: u16, s: net::msg::Score) {
            self.0.borrow_mut().set_score(id, s)
        }
        fn reset_scores(&mut self) {
            self.0.borrow_mut().reset_scores()
        }
        fn bot_name(&self, id: u16) -> Option<String> {
            self.0.borrow().bot_name(id)
        }
        fn stats(&self, id: u16, period: Period) -> server::records::Stats {
            self.0.borrow().stats(id, period)
        }
        fn set_host(&mut self, id: u16, is: bool) {
            self.0.borrow_mut().set_host(id, is)
        }
        fn known(&mut self, id: u16, key: Option<net::player::Id>) {
            self.0.borrow_mut().known(id, key)
        }
        fn past(&mut self, id: u16, s: &server::records::Stats) {
            self.0.borrow_mut().past(id, s)
        }
        fn take_news(&mut self, all: bool) -> Vec<server::arena::News> {
            // (A host whose game writes down more than happened.)
            let mut news = self.0.borrow_mut().take_news(all);
            for n in news.iter_mut().filter(|_| self.1.get() > 0) {
                if let Some(p) = n.people.first_mut() {
                    // (100 and more: crowns.)
                    match self.1.take() {
                        n @ 100.. => p.2.stats.add(Number::KingWon, n - 99),
                        n => p.2.stats.add(Number::KillsPeople, n),
                    }
                }
            }
            news
        }
        fn end(&mut self) {
            self.0.borrow_mut().end()
        }
        fn take_out(&mut self) -> Vec<server::arena::Out> {
            self.0.borrow_mut().take_out()
        }
    }

    struct Lan {
        net: Net,
        room: Room,
        zone: Zone,
        /// The zone's record book, and where it is.
        book: std::sync::Arc<server::Book>,
        folder: std::path::PathBuf,
        /// The host does wrong in this test: faults are expected.
        cheated: bool,
        /// The games check the whole record by themselves, keep copies and
        /// compare notes, and the beacon saves, as they really do.
        checks: bool,
        /// Where the players' own folders are, and which arena this is.
        people: std::path::PathBuf,
        place: [u8; 16],
        host: Shared,
        pilots: Vec<Pilot>,
        /// Matches the zone told, each to one of them.
        told: usize,
        now: u32,
    }

    const SECRET: u128 = 99;

    impl Lan {
        fn new(delay: u32, loss: u32, jitter: u32) -> Lan {
            Lan::zone("svs", delay, loss, jitter)
        }

        fn zone(zone: &str, delay: u32, loss: u32, jitter: u32) -> Lan {
            Lan::arena(Zone::built_in(zone).unwrap(), 0, delay, loss, jitter)
        }

        fn arena(zone: Zone, arena: u16, delay: u32, loss: u32, jitter: u32) -> Lan {
            static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let folder = testzone::folder(&format!("session{n}"));
            Lan::in_folder(zone, arena, folder, (delay, loss, jitter))
        }

        /// The host ends the beacon, does something to its files, and deploys
        /// it again another day.
        fn another_day(mut self, f: impl FnOnce(&std::path::Path)) -> Lan {
            self.room.shut_down("bye");
            let folder = std::mem::take(&mut self.folder);
            drop(self);
            f(&folder);
            Lan::in_folder(Zone::built_in("svs").unwrap(), 0, folder, (0, 0, 0))
        }

        fn faults(&self, i: usize) -> Vec<String> {
            let w = self.pilots[i].session.witness.as_ref().unwrap();
            w.memory.faults.iter().map(|f| f.1.clone()).collect()
        }

        fn in_folder(
            zone: Zone,
            arena: u16,
            folder: std::path::PathBuf,
            (delay, loss, jitter): (u32, u32, u32),
        ) -> Lan {
            let mut host = Host::new(zone.host(arena.into()).unwrap(), "test");
            // The same greens every time.
            let every = sim::greens::SeedSource::INTERVAL_TICKS;
            host.game.world.seed_source = Some(sim::greens::SeedSource::new(7, every));
            let host = Shared(Rc::new(RefCell::new(host)), Rc::default());
            let net = Net::new(7, delay, loss, jitter);
            let (book, _) = server::Book::open(&folder.join("z.scores"), "Z").unwrap();
            let book = std::sync::Arc::new(book);
            let places = book.places(&zone.numbered_arenas());
            let config = server::Config {
                also: Vec::new(),
                bans: Default::default(),
                zone: zone.key.clone(),
                zone_name: zone.name().into(),
                version: "x".into(),
                host_secret: SECRET,
                arena,
                house: Default::default(),
                door: None,
                book: Some((book.clone(), places[arena as usize])),
                owners: Default::default(),
                most: 128,
                roll: None,
                hand: Some(net::cert::Identity::make().unwrap().into()),
            };
            let room = Room::new(config, Box::new(net.acceptor()), Box::new(host.clone()));
            Lan {
                net,
                room,
                zone,
                book,
                people: folder.clone(),
                place: [1; 16],
                folder,
                cheated: false,
                checks: false,
                host,
                pilots: Vec::new(),
                told: 0,
                now: 0,
            }
        }

        fn join(&mut self, name: &str, clock: u32) -> usize {
            self.enter(name, clock, 0)
        }

        fn join_as_host(&mut self, name: &str) -> usize {
            self.enter(name, 3, SECRET)
        }

        fn enter(&mut self, name: &str, clock: u32, host_secret: u128) -> usize {
            let mut link = self.net.connect();
            // Everybody has a key of his own.
            let key = net::player::Key::load_or_make(&self.people.join(name)).unwrap();
            let hello = ToServer::Hello {
                protocol: PROTOCOL,
                version: "x".into(),
                arena: 0,
                who: Who::Guest(name.into()),
                ship: 0,
                host_secret,
                key: key.id(),
                proof: key.prove(&link.connection().unwrap()),
            };
            link.send(true, hello.encode());
            let welcome = loop {
                self.tick(&[]);
                match link.poll() {
                    Some(LinkEvent::Message(m)) => {
                        // Positions may overtake it.
                        if let Some(w) = Welcome::read(&m) {
                            break w;
                        }
                    }
                    Some(e) => panic!("{e:?}"),
                    None => {}
                }
            };
            let (i, freq) = (welcome.arena.into(), welcome.flying.freq);
            let game = self.zone.member(i, kind(0), freq, &welcome.name);
            let now = clock.wrapping_add(self.now);
            let mut session = Session::new(Box::new(link), welcome, now);
            let own = self.people.join(name);
            let keeps = Keeps {
                place: self.place,
                notes: crate::lan::notes::Notes::load(&own),
                copies: Some(crate::lan::copies::Copies::new(
                    &own,
                    "zone",
                    "arena",
                    &self.place,
                    crate::lan::copies::About {
                        zone: "Zone".into(),
                        host: "Dave".into(),
                        group: format!("{:?}", self.place),
                        own: host_secret != 0,
                    },
                )),
                host: "Dave".into(),
            };
            let me = key.id();
            session.watch(key, me, witness::path(&own, &self.place), keeps, now);
            self.pilots.push(Pilot {
                game: game.unwrap(),
                chat: Chat::default(),
                session,
                clock,
                lines: Vec::new(),
            });
            self.pilots.len() - 1
        }

        fn tick(&mut self, keys: &[Input]) {
            self.now += 1;
            self.net.advance();
            self.room.tick(self.now);
            for (i, p) in self.pilots.iter_mut().enumerate() {
                let now = p.clock.wrapping_add(self.now);
                assert_eq!(p.session.poll(&mut p.game, &mut p.chat, now), None);
                p.game.run_tick(keys.get(i).copied().unwrap_or(Input::NONE));
                p.session.after_ticks(&mut p.game, now);
                for (g, yes) in std::mem::take(&mut p.session.results) {
                    assert!(yes || self.cheated, "{g:?}");
                    assert!(g.is_real() && g.it.entrants.iter().any(|e| e.pilot.is_some()));
                    self.told += 1;
                }
                if !self.checks {
                    continue;
                }
                p.session.check_soon(now);
                if let Some((data, known)) = p.session.whole.take() {
                    let mut c = witness::check(&data, &known);
                    if !self.cheated {
                        assert!(c.good, "{:?}", c.lines);
                    }
                    p.lines.extend(c.lines.clone());
                    p.session.witness.as_mut().unwrap().found(&mut c);
                }
            }
            if self.checks && self.now.is_multiple_of(500) {
                self.book.save().unwrap();
            }
        }

        fn run(&mut self, ticks: u32, keys: &[Input]) {
            for _ in 0..ticks {
                self.tick(keys);
            }
        }

        /// How far off pilot `a`'s picture of pilot `b` is, in pixels.
        fn error(&self, a: usize, b: usize) -> i64 {
            let real = &self.pilots[b].game.player().ship;
            let id = self.pilots[b].session.welcome.id;
            let here = self.pilots[a].session.here(id).unwrap();
            let seen = &self.pilots[a].game.world.players[here as usize];
            if seen.unheard {
                let me = self.pilots[a].game.ship();
                let (dx, dy) = (real.x - me.x, real.y - me.y);
                let far = (dx as f64).hypot(dy as f64) / UNITS_PER_PIXEL as f64;
                assert!(far > 4000.0, "unheard of, {far} away");
                return 0;
            }
            assert!(seen.in_game, "his ship shows");
            (real.x - seen.ship.x)
                .abs()
                .max((real.y - seen.ship.y).abs())
                / UNITS_PER_PIXEL
        }
    }

    impl Lan {
        /// Everybody (and the beacon) gets these settings.
        fn set(&mut self, f: impl Fn(&mut sim::world::World)) {
            f(&mut self.host.0.borrow_mut().game.world);
            for p in &mut self.pilots {
                f(&mut p.game.world);
            }
        }

        fn put(&mut self, i: usize, x: i64, y: i64) {
            let g = &mut self.pilots[i].game;
            let me = g.me;
            g.world.warp_to_tile(me, x, y, false);
        }

        fn id(&self, i: usize) -> u16 {
            self.pilots[i].session.welcome.id
        }

        /// A tile with nothing for 20 tiles around it.
        fn open(&self) -> (i64, i64) {
            let map = &self.pilots[0].game.world.map;
            let free = |x: i64, y: i64| {
                (y - 20..y + 20).all(|j| (x - 20..x + 20).all(|i| map.get(i, j) == 0))
            };
            let all = (100..900).step_by(20);
            all.clone()
                .flat_map(|y| all.clone().map(move |x| (x, y)))
                .find(|&(x, y)| free(x, y))
                .unwrap()
        }

        /// What pilot `a` sees of pilot `b`.
        fn seen(&self, a: usize, b: usize) -> sim::player::Player {
            let here = self.pilots[a].session.here(self.id(b)).unwrap();
            self.pilots[a].game.world.players[here as usize]
        }

        /// Everybody's picture of what is shared is the beacon's.
        fn agree(&self) {
            let host = self.host.0.borrow();
            let h = &host.game.world;
            for p in &self.pilots {
                let w = &p.game.world;
                let who = &p.session.welcome.name;
                let server = |id: u16| p.session.server_id(id, &p.game).unwrap();
                let flags: Vec<FlagState> = (w.flag_game.flags.iter())
                    .map(|f| match *f {
                        FlagState::Carried { player } => FlagState::Carried {
                            player: server(player),
                        },
                        f => f,
                    })
                    .collect();
                assert_eq!(flags, h.flag_game.flags, "flags of {who}");
                assert_eq!(w.map.doors_closed, h.map.doors_closed, "doors of {who}");
                let bricks = |w: &sim::world::World| -> Vec<(i64, i64, u16)> {
                    let b = w.map.bricks.iter();
                    b.map(|b| (b.x, b.y, b.frequency)).collect()
                };
                assert_eq!(bricks(w), bricks(h), "bricks of {who}");
                let greens = |w: &sim::world::World| -> Vec<(i64, i64, i32)> {
                    // Those about to go may be gone already.
                    let g = w.greens.list.iter().filter(|g| g.remaining_ticks > 60);
                    g.map(|g| (g.px, g.py, g.prize_id)).collect()
                };
                // One just taken or placed may be on its way.
                let (mine, his) = (greens(w), greens(h));
                let odd = mine.iter().filter(|g| !his.contains(g)).count()
                    + his.iter().filter(|g| !mine.contains(g)).count();
                assert!(odd <= 2, "greens of {who}: {mine:?} {his:?}");
                let players = |w: &sim::world::World| w.players.iter().filter(|p| !p.left).count();
                assert_eq!(players(w), players(h), "players of {who}");
                for q in w.players.iter().filter(|p| !p.left) {
                    let there = &h.players[server(q.id) as usize];
                    assert_eq!(
                        (q.kind, q.frequency, q.spectating, q.score()),
                        (there.kind, there.frequency, there.spectating, there.score())
                    );
                    assert_eq!(q.attached_to.map(server), there.attached_to);
                    assert_eq!(q.ship.flags, there.ship.flags);
                }
                assert_eq!(p.game.mode.status(), host.game.mode.status());
                assert_eq!(p.game.mode.playing(), host.game.mode.playing());
            }
        }

        fn kills(&self, i: usize) -> Vec<(u16, u16)> {
            let p = &self.pilots[i];
            let server = |id| p.session.server_id(id, &p.game).unwrap();
            (p.game.events.iter())
                .filter_map(|e| match *e {
                    Event::Killed { player, killer } => Some((server(player), server(killer))),
                    _ => None,
                })
                .collect()
        }
    }

    impl Drop for Lan {
        fn drop(&mut self) {
            // In every test: nobody's game saw anything else than what the
            // record says.
            if !self.cheated && !std::thread::panicking() {
                for p in &self.pilots {
                    let w = p.session.witness.as_ref().unwrap();
                    assert_eq!(w.memory.faults, [], "{}", p.session.welcome.name);
                }
            }
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    impl Lan {
        /// Pilot `i`'s all-time record in the arena, from the book as others
        /// see it over the network.
        fn records(&mut self, i: usize) -> server::records::View {
            let now = self.pilots[i].clock.wrapping_add(self.now);
            self.pilots[i].session.ask_records(None, now);
            for _ in 0..200 {
                // (They are written out on a thread of their own, in real time.)
                std::thread::sleep(std::time::Duration::from_millis(10));
                self.tick(&[]);
                if let Some((None, t)) = self.pilots[i].session.records.pop() {
                    return server::records::View::read(&t).expect("readable");
                }
            }
            panic!("no records came");
        }

        fn a_match(&mut self, i: usize, n: u32) -> server::records::Match {
            let now = self.pilots[i].clock.wrapping_add(self.now);
            self.pilots[i].session.ask_records(Some(n), now);
            for _ in 0..200 {
                // (They are written out on a thread of their own, in real time.)
                std::thread::sleep(std::time::Duration::from_millis(10));
                self.tick(&[]);
                if let Some((Some(_), t)) = self.pilots[i].session.records.pop() {
                    return server::records::Match::read(&t).expect("readable");
                }
            }
            panic!("no match came");
        }
    }

    use server::records::{Number, Record, View};

    fn of<'a>(v: &'a View, name: &str) -> &'a Record<String> {
        let p = v.pilots.iter().find(|p| p.name == name);
        p.unwrap_or_else(|| panic!("{name} has a record"))
            .all
            .values()
            .next()
            .unwrap()
    }

    /// Bob dies by Ann, on his own computer.
    fn die(l: &mut Lan, by: usize, who: usize) {
        l.run(100, &[]);
        let here = l.pilots[who].session.here(l.id(by)).unwrap();
        let g = &mut l.pilots[who].game;
        let me = g.me as usize;
        g.world.outside(|w| w.kill(me, here));
        l.run(1000, &[]);
    }

    fn win(l: &mut Lan) {
        l.host.0.borrow_mut().game.world.outside(|w| {
            w.events.push(Event::FlagGameWon {
                frequency: 0,
                points: 500,
            })
        });
        l.run(500, &[]);
    }

    use server::records::Mark;

    fn marks(l: &Lan) -> Vec<Mark> {
        l.book.view().matches.iter().map(|m| m.mark).collect()
    }

    fn whole(l: &mut Lan, i: usize) -> (Vec<u8>, Known) {
        l.pilots[i].session.ask_whole(0);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < end {
            l.tick(&[]);
            // (The file is read on a thread, in real time.)
            std::thread::sleep(std::time::Duration::from_micros(200));
            if let Some(w) = l.pilots[i].session.whole.take() {
                return w;
            }
        }
        panic!("the record didn't come");
    }

    /// Every match shows who confirmed it; the whole record can be checked;
    /// and it goes on another day.
    #[test]
    fn matches_are_signed_by_those_who_were_there() {
        let mut l = Lan::new(3, 5, 4);
        let h = l.join_as_host("Dave");
        l.run(3500, &[]);
        win(&mut l);
        assert_eq!(marks(&l), [Mark::Nobody], "the host alone proves nothing");
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        // (That game began when Dave was alone; the next one is all of
        // theirs.)
        win(&mut l);
        die(&mut l, a, b);
        die(&mut l, h, b);
        win(&mut l);
        assert_eq!(marks(&l)[0], Mark::Everyone);
        let m = l.a_match(a, 3);
        assert_eq!(m.head.mark, Mark::Everyone);
        assert_eq!(m.signers, [("Ann".into(), true), ("Bob".into(), true)]);
        // Bob's game doesn't sign: by some.
        l.pilots[b].session.witness.as_mut().unwrap().forget();
        die(&mut l, h, a);
        win(&mut l);
        assert_eq!(marks(&l)[0], Mark::Few);
        assert_eq!(
            l.a_match(a, 4).signers,
            [("Ann".into(), true), ("Bob".into(), false)]
        );

        let (w, memory) = whole(&mut l, a);
        let c = witness::check(&w, &memory);
        assert!(c.good, "{:?}", c.lines);
        assert_eq!(c.marks[&3], Mark::Everyone);
        // No player's own key goes to anybody.
        let text = String::from_utf8(w.clone()).unwrap();
        for name in ["Dave", "Ann", "Bob"] {
            let k = Key::load_or_make(&l.folder.join(name)).unwrap().id();
            let hex: String = k.iter().map(|b| format!("{b:02x}")).collect();
            assert!(!text.contains(&hex), "{name}'s key");
        }
        // A host who shows other numbers, or another record.
        let bad = text.replacen("stats\t0\tall\tkills=", "stats\t0\tall\tkills=7", 1);
        assert!(!witness::check(bad.as_bytes(), &memory).good);
        let mut other = memory;
        other.now.1 = [1; 32];
        assert!(!witness::check(&w, &other).good);

        let mut l = l.another_day(|_| {});
        let a = l.join("Ann", 9);
        l.join("Bob", 4);
        l.run(200, &[]);
        win(&mut l);
        assert_eq!(l.faults(a), [""; 0]);
        assert!(marks(&l).contains(&Mark::Everyone));
    }

    /// The host alters his files between two days: whoever was there knows.
    #[test]
    fn the_witnesses_find_what_was_altered() {
        let files = |f: &std::path::Path| {
            let all = std::fs::read_dir(f).unwrap().flatten().map(|e| e.path());
            let mine =
                |p: &std::path::PathBuf| p.file_name().unwrap().to_string_lossy().starts_with("z.");
            all.filter(mine).collect::<Vec<_>>()
        };
        let mut l = Lan::new(0, 0, 0);
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        die(&mut l, a, b);
        win(&mut l);
        // An old copy of everything.
        let mut l = l.another_day(|f| {
            std::fs::create_dir_all(f.join("old")).unwrap();
            for p in files(f) {
                std::fs::copy(&p, f.join("old").join(p.file_name().unwrap())).unwrap();
            }
        });
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        die(&mut l, a, b);
        win(&mut l);
        assert_eq!(l.faults(a), [""; 0]);
        let mut l = l.another_day(|f| {
            for p in files(f) {
                let old = f.join("old").join(p.file_name().unwrap());
                std::fs::copy(old, p).unwrap();
            }
        });
        l.cheated = true;
        let a = l.join("Ann", 77);
        l.run(200, &[]);
        assert!(
            l.faults(a)[0].contains("changed or is missing"),
            "{:?}",
            l.faults(a)
        );
        assert!(l.pilots[a]
            .chat
            .messages
            .iter()
            .any(|m| m.text.starts_with("Records: ")));

        // One number edited: the check soon after joining finds it.
        let mut l = l.another_day(|f| {
            let p = f.join("z.0.chain");
            let t = net::veil::read_text(&p, Default::default()).unwrap();
            assert!(t.contains("\tkills=1 "), "{t}");
            std::fs::write(p, t.replacen("\tkills=1 ", "\tkills=8 ", 1)).unwrap();
        });
        l.cheated = true;
        let a = l.join("Ann", 77);
        l.run(200, &[]);
        let (w, memory) = whole(&mut l, a);
        let mut c = witness::check(&w, &memory);
        assert!(
            !c.good && c.flaws.iter().any(|f| f.contains("it was changed")),
            "{:?}",
            c.lines
        );
        let w = l.pilots[a].session.witness.as_mut().unwrap();
        let had = w.memory.faults.len();
        w.found(&mut c);
        w.found(&mut c);
        assert_eq!(w.memory.faults.len(), had + c.flaws.len(), "told once");

        // Everything thrown away.
        let mut l = l.another_day(|f| {
            files(f)
                .iter()
                .for_each(|p| std::fs::remove_file(p).unwrap())
        });
        l.cheated = true;
        let a = l.join("Ann", 77);
        l.run(200, &[]);
        assert!(
            l.faults(a).last().unwrap().contains("began a new record"),
            "{:?}",
            l.faults(a)
        );
    }

    /// The host's records are gone. A friend's game has a copy: he takes it
    /// back, everybody's numbers are there again, and nobody is accused.
    #[test]
    fn a_lost_record_comes_back() {
        let mut l = Lan::new(0, 0, 0);
        l.checks = true;
        let d = l.join_as_host("Dave");
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        for _ in 0..3 {
            die(&mut l, a, b);
            die(&mut l, d, a);
            win(&mut l);
        }
        settle(&mut l);
        // Ann's computer goes off here; the others play on for a moment, so
        // that her copy lacks the end Bob knows.
        let mut ann = l.pilots.remove(a);
        ann.session.witness.as_mut().unwrap().forget();
        drop(ann);
        l.run(4000, &[]);
        let (d, b) = (d, b - 1);
        die(&mut l, d, b);
        let view = l.book.view();
        let (kills, matches) = (of(&view, "Ann").stats.kills(), view.matches.len());
        assert_eq!((kills.0, matches), (3, 3));
        let id = chain_of(&l).id;

        // The scores folder is lost, keys and all.
        let mut l = l.another_day(|f| {
            for e in std::fs::read_dir(f).unwrap().flatten() {
                if e.file_name().to_string_lossy().starts_with("z.") {
                    std::fs::remove_file(e.path()).unwrap();
                }
            }
        });
        (l.checks, l.cheated) = (true, true);
        l.join_as_host("Dave");
        l.run(100, &[]);
        assert_ne!(chain_of(&l).id, id);
        let a = l.join("Ann", 9);
        settle(&mut l);
        assert!(l.faults(a)[0].contains("began a new record"));
        let named = |s: &String| s.contains("3 matches that the host's record doesn't have");
        assert!(
            l.pilots[a].lines.iter().any(named),
            "{:?}",
            l.pilots[a].lines
        );
        // (Dave's own game has a copy too.)
        let mut offers = l.book.offers();
        offers.retain(|o| o.from == "Ann");
        assert_eq!(offers.len(), 1);
        assert_eq!(
            (offers[0].offer.matches, &offers[0].offer.host[..]),
            (3, "Dave")
        );
        let told = |l: &Lan| {
            let all = &l.pilots[0].chat.messages;
            all.iter()
                .filter(|m| m.text.contains("[Put back records]"))
                .count()
        };
        assert_eq!(told(&l), 2);
        // Not before he says so.
        assert!(!l.book.waits());
        l.book.want_back(offers[0].place, &offers[0].from);
        settle(&mut l);
        let news = l.book.take_told();
        assert!(news[0].contains("no longer has the key"), "{news:?}");
        assert!(l.book.waits() && l.book.offers().is_empty());

        let mut l = l.another_day(|_| {});
        (l.checks, l.cheated) = (true, true);
        assert_eq!(chain_of(&l).id, id);
        assert_eq!(chain_of(&l).flaws, [""; 0]);
        let view = l.book.view();
        assert_eq!(of(&view, "Ann").stats.kills(), kills);
        let won = |v: &View| {
            let all = v.matches.iter();
            all.filter(|m| m.result.contains(" won ")).count()
        };
        assert_eq!(won(&view), matches);
        // Bob knows a little more of the old one than Ann's copy had: he is
        // told why that is gone, and nobody is accused.
        let b = l.join("Bob", 5);
        settle(&mut l);
        let f = l.faults(b);
        assert!(
            f.len() == 1 && f[0].contains("put a player's copy"),
            "{f:?}"
        );
        // Ann remembers the one that was there meanwhile: she is told why it
        // is gone, and isn't offered it back.
        let a = l.join("Ann", 5);
        die(&mut l, a, b);
        win(&mut l);
        settle(&mut l);
        let f = l.faults(a);
        assert!(f.last().unwrap().contains("put a player's copy"), "{f:?}");
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(l.book.offers().iter().all(|o| o.from != "Ann"));
        assert_eq!(of(&l.book.view(), "Ann").stats.kills().0, 4);
    }

    /// What happens is in the record within ten seconds, and who goes has all
    /// of it in his own copy, signed, whatever becomes of the host then.
    #[test]
    fn everything_up_to_leaving_is_in_everybodys_copy() {
        use crate::lan::copies;
        let mut l = Lan::new(0, 0, 0);
        l.checks = true;
        let d = l.join_as_host("Dave");
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        settle(&mut l);
        let entries = |l: &Lan| l.book.head(0).unwrap().1;
        let kills = |l: &Lan| {
            let v = l.book.view();
            let p = v.pilots.iter().find(|p| p.name == "Ann").unwrap();
            p.all.values().next().unwrap().stats.kills().0
        };
        let kill = |l: &mut Lan, by: usize, who: usize| {
            let here = l.pilots[who].session.here(l.id(by)).unwrap();
            let g = &mut l.pilots[who].game;
            let me = g.me as usize;
            g.world.outside(|w| w.kill(me, here));
        };
        let had = (entries(&l), kills(&l));
        kill(&mut l, a, b);
        l.run(1010, &[]);
        assert_eq!((entries(&l) > had.0, kills(&l)), (true, had.1 + 1));
        // Not one entry for each kill in a fight.
        let before = entries(&l);
        for _ in 0..6 {
            kill(&mut l, d, b);
            l.run(300, &[]);
        }
        assert!(entries(&l) - before <= 6, "{}", entries(&l) - before);
        // Again, and Ann goes at once.
        kill(&mut l, a, d);
        l.run(4, &[]);
        l.pilots[a].session.send(true, &ToServer::Leaving);
        for _ in 0..90 {
            l.run(1, &[]);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let all = kills(&l);
        assert_eq!(all, had.1 + 2);
        assert_eq!(l.faults(a), [""; 0]);
        let ann = l.pilots.remove(a);
        drop(ann);
        let groups = copies::groups(&l.people.join("Ann"));
        assert_eq!(groups.len(), 1);
        assert_eq!(
            (&groups[0].about.host[..], groups[0].about.own),
            ("Dave", false)
        );
        let chains = copies::chains(&groups[0].files);
        let v = server::book::view_chains("Zone", &chains);
        assert_eq!(of(&v, "Ann").stats.kills().0, all);
        // Bob's and Dave's are there for her to look at too.
        assert!(!of(&v, "Bob").is_empty() && !of(&v, "Dave").is_empty());
        // And she signed up to the end.
        let c = &chains[0];
        let me = c.souls.iter().position(|s| s.name == "Ann").unwrap();
        assert_eq!(c.signed_to(me as u32), c.last_page_of(me as u32));
        // The beacon signed it as well: it can be put back.
        let signed = net::veil::read_text(
            &groups[0].files[0].with_extension("signed"),
            Default::default(),
        );
        let n: u32 = signed.unwrap().split('\t').next().unwrap().parse().unwrap();
        assert!(n + 3 >= c.head().0, "{n} of {}", c.head().0);
        // Only its results are left in her copy.
        let text = net::veil::read_text(&groups[0].files[0], Default::default()).unwrap();
        assert!(
            text.contains("\nsum\t") && !text.contains("\npage\t"),
            "{text}"
        );
    }

    /// When a beacon closes, its record shrinks to the results; what is
    /// shown of it stays the same, and everybody still knows it.
    #[test]
    fn a_closed_beacons_record_is_small_and_says_the_same() {
        for gone in [true, false] {
            closed(gone);
        }
    }

    /// `gone`: Ann and Bob leave before it closes.
    fn closed(gone: bool) {
        let mut l = Lan::new(0, 0, 0);
        l.checks = true;
        let d = l.join_as_host("Dave");
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        settle(&mut l);
        for _ in 0..3 {
            die(&mut l, a, b);
            // (They come in one every three seconds.)
            l.run(3000, &[]);
            die(&mut l, d, a);
            // (They come in one every three seconds.)
            l.run(3000, &[]);
            win(&mut l);
            settle(&mut l);
        }
        if gone {
            for i in [a, b] {
                l.pilots[i].session.send(true, &ToServer::Leaving);
            }
            for _ in 0..90 {
                l.run(1, &[]);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        let before = l.book.view();
        let size = |f: &std::path::Path| std::fs::metadata(f.join("z.0.chain")).unwrap().len();
        let (was, mut is) = (size(&l.folder), 0);
        let mut l = l.another_day(|f| {
            is = size(f);
            let t = net::veil::read_text(&f.join("z.0.chain"), Default::default()).unwrap();
            // (If they are still there: here they can't sign the end any
            // more, as all runs in one thread. So a bit of it stays.)
            let pages = t.matches("\npage\t").count();
            assert!(pages <= if gone { 0 } else { 4 }, "{t}");
        });
        assert!(is * 2 < was, "{was} bytes, then {is}");
        let after = l.book.view();
        for p in &before.pilots {
            let q = after.pilots.iter().find(|q| q.name == p.name).unwrap();
            let (p, q) = (&p.all[&0], &q.all[&0]);
            assert_eq!((p.stats.kills(), &p.beaten), (q.stats.kills(), &q.beaten));
        }
        // (The one that was on when it closed is new.)
        for h in &before.matches {
            let g = after.matches.iter().find(|g| g.number == h.number).unwrap();
            assert_eq!(g, h);
            assert!(!l.book.a_match(h.number).unwrap().entrants.is_empty());
        }
        assert_eq!(before.matches[0].mark, Mark::Everyone);
        // All of them come again: nobody finds anything wrong, whole check
        // and all.
        l.checks = true;
        l.join_as_host("Dave");
        l.join("Ann", 77);
        l.join("Bob", 5);
        settle(&mut l);
        for i in 0..3 {
            assert_eq!(l.faults(i), [""; 0]);
        }
    }

    /// A changed game says that its player dies over and over: that spoils
    /// nobody's record, and the host isn't the one who is suspected.
    #[test]
    fn dying_without_end_spoils_nothing() {
        for wait in [2, 40] {
            let mut l = Lan::new(0, 0, 0);
            (l.checks, l.cheated) = (true, true);
            l.join_as_host("Dave");
            let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
            settle(&mut l);
            let (x, y) = l.open();
            let (x, y) = ((x * 16) as i16, (y * 16) as i16);
            for _ in 0..60 {
                let time = l.now;
                let s = &mut l.pilots[a].session;
                let killer = s.welcome.id;
                let at = net::msg::Position {
                    time,
                    x,
                    y,
                    energy: 100,
                    flash: true,
                    ..Default::default()
                };
                s.link.send(true, ToServer::Position(at).encode());
                let d = net::msg::Death {
                    time: time + 1,
                    killer,
                    x,
                    y,
                    ..Default::default()
                };
                s.send(true, &ToServer::Died(d));
                l.run(wait, &[]);
            }
            settle(&mut l);
            let c = chain_of(&l);
            assert_eq!((c.flaws.len(), c.odd.len()), (0, 0), "{:?}", c.odd);
            assert_eq!(l.faults(b), [""; 0]);
            let cy = l.join("Cy", 9);
            settle(&mut l);
            assert_eq!(l.faults(cy), [""; 0]);
            let copies = crate::lan::copies::groups(&l.people.join("Cy"));
            assert_eq!(copies.len(), 1);
        }
    }

    /// A bot goes and another one comes in his place in the same tick
    /// (owner's test, 2026-12-31: "Indigo killing masterofpuppets, which
    /// didn't happen"). The record has the name everybody sees.
    #[test]
    fn a_bot_in_the_place_of_another_kills_by_his_own_name() {
        let set = |name: &str| {
            let mut s = (bots::set::builtin_sets().into_iter())
                .find(|s| s.name == bots::set::KILLER_WASP_SET)
                .unwrap();
            s.bots.truncate(1);
            s.bots[0].name = name.into();
            s
        };
        // Told at once, or while his word is on the way.
        for late in [false, true] {
            let mut l = Lan::new(5, 0, 0);
            let a = l.join("Ann", 77);
            l.join("Bob", 5);
            {
                let mut h = l.host.0.borrow_mut();
                h.game.bots.lineup.load(&set("Indigo"));
                h.game.bots.lineup.deploy_all = true;
            }
            l.run(1000, &[]);
            let slot = |l: &Lan, name: &str| {
                let h = l.host.0.borrow();
                let ids = h.game.bots.ids();
                ids.into_iter().find(|b| h.game.player_name(*b) == name)
            };
            let bot = slot(&l, "Indigo").expect("Indigo is there");
            let kill = |l: &mut Lan| {
                let here = l.pilots[a].session.here(bot).unwrap();
                let g = &mut l.pilots[a].game;
                let me = g.me as usize;
                g.world.outside(|w| w.kill(me, here));
            };
            if late {
                kill(&mut l);
                l.run(1, &[]);
            }
            l.host.0.borrow_mut().game.bots.lineup.load(&set("Tide"));
            l.run(if late { 1000 } else { 300 }, &[]);
            assert_eq!(slot(&l, "Tide"), Some(bot), "in the same place");
            if !late {
                kill(&mut l);
                l.run(1000, &[]);
            }
            settle(&mut l);
            assert_eq!(l.faults(a), [""; 0], "late {late}");
        }
    }

    /// The host leaves out her deaths: she is told, in a quiet arena as in a
    /// busy one.
    #[test]
    fn deaths_left_out_are_noticed() {
        for busy in [false, true] {
            let mut l = Lan::new(0, 0, 0);
            l.cheated = true;
            let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
            l.join("Cy", 6);
            l.run(1000, &[]);
            for k in 0..60 {
                if k < 20 {
                    let killer = l.id(b);
                    let w = l.pilots[a].session.witness.as_mut().unwrap();
                    w.sent(&ToServer::Died(net::msg::Death {
                        killer,
                        ..Default::default()
                    }));
                }
                if busy {
                    let here = l.pilots[b].session.here(l.id(2)).unwrap();
                    let g = &mut l.pilots[b].game;
                    let me = g.me as usize;
                    g.world.outside(|w| w.kill(me, here));
                }
                l.run(600, &[]);
            }
            let f = l.faults(a);
            let told = f.iter().any(|f| f.contains("of your deaths aren't in it"));
            assert!(told, "busy {busy}: {f:?}");
        }
    }

    /// The host brings back an old copy of his files, to undo a bad evening:
    /// one who was never there before finds out, from a note somebody gave
    /// him in another beacon. And what is missing has a name.
    #[test]
    fn players_compare_notes() {
        let files = |f: &std::path::Path| {
            let all = std::fs::read_dir(f).unwrap().flatten().map(|e| e.path());
            all.filter(|p| p.is_file()).collect::<Vec<_>>()
        };
        let mut l = Lan::new(0, 0, 0);
        l.checks = true;
        let (d, a) = (l.join_as_host("Dave"), l.join("Ann", 77));
        die(&mut l, d, a);
        win(&mut l);
        settle(&mut l);
        let mut l = l.another_day(|f| {
            std::fs::create_dir_all(f.join("old")).unwrap();
            for p in files(f) {
                std::fs::copy(&p, f.join("old").join(p.file_name().unwrap())).unwrap();
            }
        });
        l.checks = true;
        let (d, a) = (l.join_as_host("Dave"), l.join("Ann", 77));
        die(&mut l, a, d);
        win(&mut l);
        settle(&mut l);
        // Ann and Cy meet at Eve's.
        let mut eve = Lan::new(0, 0, 0);
        (eve.checks, eve.place, eve.people) = (true, [2; 16], l.folder.clone());
        eve.join("Ann", 5);
        eve.join("Cy", 9);
        settle(&mut eve);
        eve.room.shut_down("bye");
        drop(eve);
        let mut l = l.another_day(|f| {
            for p in files(f) {
                let old = f.join("old").join(p.file_name().unwrap());
                std::fs::copy(old, p).unwrap();
            }
        });
        (l.checks, l.cheated) = (true, true);
        l.join_as_host("Dave");
        let c = l.join("Cy", 77);
        settle(&mut l);
        let f = l.faults(c);
        assert!(f.len() == 1 && f[0].contains("once signed"), "{f:?}");
        let a = l.join("Ann", 77);
        settle(&mut l);
        let named = |s: &String| s.contains("has a copy with a match that the host's");
        assert!(
            l.pilots[a].lines.iter().any(named),
            "{:?}",
            l.pilots[a].lines
        );
        // He can have it back; nothing false is taken for it.
        let o = l.book.offers();
        assert_eq!(o[0].offer.matches, 1);
        let copy = l.pilots[a]
            .session
            .witness
            .as_ref()
            .unwrap()
            .gift()
            .unwrap();
        let text = String::from_utf8(copy.clone()).unwrap();
        let bad = |t: String| l.book.receive(0, t.as_bytes()).unwrap_err();
        let e = bad(text.replacen("kills=1", "kills=9", 1));
        assert!(e.contains("changed"), "{e}");
        let less = text.trim_end().rfind("\n=\t").unwrap();
        let less = text[..less].rfind("\n=\t").unwrap();
        let end = less + 1 + text[less + 1..].find('\n').unwrap() + 1;
        assert!(bad(text[..end].to_owned()).contains("signed"));
        assert!(!l.book.waits());
        let real = l.book.receive(0, &copy).unwrap();
        assert!(real.contains("it is real"), "{real}");
        let l = l.another_day(|_| {});
        let all = l.book.view().matches;
        let won = all.iter().filter(|m| m.result.contains(" won "));
        assert_eq!(won.count(), 2, "{all:?}");
    }

    /// Everything the games do by themselves is done.
    fn settle(l: &mut Lan) {
        for _ in 0..30 {
            l.run(300, &[]);
            // (Files are read on threads, in real time.)
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// How big the record of an ordinary hour gets, with its details and
    /// without: `cargo test --release -- --ignored an_ordinary_hour
    /// --nocapture`.
    #[test]
    #[ignore]
    fn an_ordinary_hour() {
        let mut l = Lan::new(2, 0, 1);
        l.checks = true;
        l.join_as_host("Dave");
        for n in ["Ann", "Bob", "Cy", "Eve"] {
            l.join(n, 77);
        }
        settle(&mut l);
        for minute in 0..60 {
            for k in 0..10 {
                let who = (minute + k) % 5;
                let by = (who + 1 + k % 4) % 5;
                let here = l.pilots[who].session.here(l.id(by)).unwrap();
                let g = &mut l.pilots[who].game;
                let me = g.me as usize;
                g.world.outside(|w| w.kill(me, here));
                l.run(600, &[]);
            }
            if minute % 8 == 7 {
                win(&mut l);
            }
        }
        // Everybody goes home, the host last.
        for p in &mut l.pilots[1..] {
            p.session.send(true, &ToServer::Leaving);
        }
        for _ in 0..90 {
            l.run(1, &[]);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        l.book.save().unwrap();
        let size = |f: &std::path::Path| std::fs::metadata(f.join("z.0.chain")).unwrap().len();
        println!("with its details {} bytes", size(&l.folder));
        for i in 0..5 {
            assert_eq!(l.faults(i), [""; 0]);
        }
        let l = l.another_day(|f| {
            println!("without {} bytes", size(f));
            if std::env::var("KEEP").is_ok() {
                std::fs::copy(f.join("z.0.chain"), "/tmp/hour.short").unwrap();
            }
        });
        assert_eq!(l.book.view().matches.len(), 8);
    }

    /// Hours of everything at once, on a bad connection: an honest host is
    /// never accused. (`SEEDS`: how many such games.)
    #[test]
    fn an_honest_host_is_never_accused() {
        let var = |k: &str, or: u64| std::env::var(k).map_or(or, |v| v.parse().unwrap());
        let first = var("FIRST", 1);
        for seed in first..first + var("SEEDS", 1) {
            for zone in ["trench", "svs", "king", "crowns"] {
                busy(zone, seed, var("TICKS", 12_000) as u32);
            }
        }
    }

    fn busy(zone: &str, seed: u64, ticks: u32) {
        // ("crowns": as an add-on, beside the flag game.)
        let of = if zone == "crowns" { "trench" } else { zone };
        let mut l = Lan::zone(of, 6, 6, 5);
        if zone == "crowns" {
            l.host.0.borrow_mut().game.set_crowns(true);
        }
        let mut rng = net::memory::Rng(seed * 7919 + 3);
        l.checks = true;
        l.join_as_host("Dave");
        for n in ["Ann", "Bob", "Cy"] {
            l.join(n, seed as u32);
        }
        {
            let host = &mut l.host.0.borrow_mut().game;
            for i in 0..6 {
                host.world.add_player(ShipKind::ALL[i % 8], (i % 2) as u16);
            }
        }
        let mut keys = vec![Input::NONE; 4];
        for _ in 0..ticks {
            l.tick(&keys);
            let i = rng.below(l.pilots.len() as u32) as usize;
            match rng.below(400) {
                0..=30 => {
                    keys[i] = Input {
                        forward: rng.below(2) == 0,
                        left: rng.below(3) == 0,
                        bullet: rng.below(2) == 0,
                        bomb: rng.below(4) == 0,
                        ..Input::NONE
                    }
                }
                // Killed by anybody, himself too; or a bot is.
                31..=33 => {
                    let g = &mut l.pilots[i].game;
                    let (me, n) = (g.me as usize, g.world.players.len() as u32);
                    let by = rng.below(n) as usize;
                    let can = g.world.players[me].in_game && !g.world.players[me].is_dead();
                    if can && !g.world.players[by].left {
                        g.world.outside(|w| w.kill(me, by as u16));
                    }
                }
                34..=36 => {
                    let w = &mut l.host.0.borrow_mut().game.world;
                    let n = w.players.len() as u32;
                    let (a, b) = (rng.below(n) as usize, rng.below(n) as u16);
                    let bot = w.players[a].remote.is_none() && w.players[a].in_game;
                    if bot && !w.players[a].left && !w.players[b as usize].left {
                        w.outside(|w| w.kill(a, b));
                    }
                }
                37 => l.pilots[i]
                    .game
                    .change_ship(ShipKind::ALL[rng.below(8) as usize]),
                38 => {
                    let g = &mut l.pilots[i].game;
                    let (me, f) = (g.me, rng.below(2) as u16);
                    g.world.change_frequency(me, f);
                }
                39 => l.pilots[i].game.toggle_spectate(),
                42 if rng.below(8) == 0 => {
                    l.host.0.borrow_mut().game.restart_king();
                }
                40 if rng.below(3) == 0 => {
                    l.pilots[i].game.player_mut().set_score(Score::default())
                }
                // Out and in again.
                41 if i > 0 => {
                    let mut p = l.pilots.remove(i);
                    let w = p.session.witness.as_ref().unwrap();
                    assert_eq!(w.memory.faults, [], "{zone}, seed {seed}");
                    let name = p.session.welcome.name.clone();
                    // Politely, or his computer goes off.
                    if rng.below(2) == 0 {
                        p.session.send(true, &ToServer::Leaving);
                        l.pilots.push(p);
                        l.run(100, &[]);
                        p = l.pilots.pop().unwrap();
                        let w = p.session.witness.as_ref().unwrap();
                        assert_eq!(w.memory.faults, [], "{zone}, seed {seed}");
                    }
                    p.session.leave();
                    drop(p);
                    l.run(20 + rng.below(100), &[]);
                    l.join(&name, rng.below(9999));
                }
                42 => {
                    // Flags go round, and somebody wins now and then.
                    let w = &mut l.host.0.borrow_mut().game.world;
                    let n = w.players.len() as u32;
                    let (player, to) = (rng.below(n) as u16, rng.below(n) as u16);
                    let count = 1 + rng.below(3) as u16;
                    let e = match rng.below(5) {
                        0 => Event::FlagTaken { player, flag: 0 },
                        1 => Event::FlagsDropped { player, count },
                        2 => Event::FlagsTransferred {
                            from: player,
                            to,
                            count,
                        },
                        3 => Event::FlagGameWon {
                            frequency: player % 2,
                            points: 100,
                        },
                        _ => Event::FlagGameReset,
                    };
                    w.outside(|w| w.events.push(e));
                }
                43 if rng.below(4) == 0 => {
                    l.book.reset();
                }
                44 => {
                    let w = &mut l.host.0.borrow_mut().game.world;
                    let i = rng.below(w.players.len() as u32) as usize;
                    w.players[i].points += 7;
                    w.players[i].kill_points += 3;
                }
                _ => {}
            }
        }
        l.run(7000, &[]);
        l.checks = false;
        for p in &l.pilots {
            let w = p.session.witness.as_ref().unwrap();
            assert_eq!(w.memory.faults, [], "{zone}, seed {seed}");
        }
        let (w, memory) = whole(&mut l, 1);
        let c = witness::check(&w, &memory);
        assert!(c.good, "{zone}, seed {seed}: {:?}", c.lines);
        let m = marks(&l);
        assert!(
            // (A turf round can last longer than such a game.)
            (zone == "trench" || !m.is_empty())
                && !m.contains(&Mark::Altered)
                && !m.contains(&Mark::Nobody),
            "{zone}, seed {seed}: {m:?}\n{}",
            String::from_utf8_lossy(&w)
        );
        // Without the details it says the same, and is much smaller.
        l.book.save().unwrap();
        let full = net::veil::read_text(&l.folder.join("z.0.chain"), Default::default()).unwrap();
        let short = server::chain::Chain::shrink(&full, None).unwrap();
        let (a, _) = server::chain::Chain::read(&full).unwrap();
        let (b, _) = server::chain::Chain::read(&short).unwrap();
        assert_eq!(
            (&b.flaws, a.falls_short(&b), b.falls_short(&a)),
            (&vec![], None, None)
        );
        for (n, mark) in b.marks() {
            assert!(
                ![Mark::Altered, Mark::Nobody].contains(&mark),
                "{zone}, seed {seed}: match {n} is {mark:?}, was {:?}",
                a.marks()[&n]
            );
        }
        println!(
            "{zone}, seed {seed}: {} bytes, {} left",
            full.len(),
            short.len()
        );
        if std::env::var("KEEP").is_ok() {
            std::fs::write(format!("/tmp/{zone}.short"), &short).unwrap();
        }
    }

    /// The host's game writes down something that never happened.
    #[test]
    fn a_false_page_isnt_signed() {
        let mut l = Lan::new(8, 5, 4);
        l.cheated = true;
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        l.run(100, &[]);
        l.host.1.set(3);
        die(&mut l, a, b);
        win(&mut l);
        for i in [a, b] {
            let f = l.faults(i);
            assert_eq!(f.len(), 1, "{f:?}");
            assert!(f[0].contains("don't add up"), "{f:?}");
        }
        // (The match's own table says the truth: they don't fit.)
        assert_eq!(marks(&l), [Mark::Altered]);
    }

    /// Nor one with a round for the crown that nobody won.
    #[test]
    fn a_false_crown_isnt_signed() {
        let mut l = Lan::zone("king", 2, 0, 0);
        l.cheated = true;
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        l.run(700, &[]);
        l.host.1.set(100);
        die(&mut l, a, b);
        l.run(7000, &[]);
        let f = [l.faults(a), l.faults(b)].concat();
        assert!(
            f.iter()
                .any(|f| f.contains("rounds for the crown won or lost")),
            "{f:?}"
        );
    }

    /// Her connection breaks and she joins again at once: her old self makes
    /// place, or else she plays without a record; nobody is accused.
    #[test]
    fn a_broken_connection_accuses_nobody() {
        for wait in [50, 1500] {
            let mut l = Lan::new(2, 0, 0);
            let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
            die(&mut l, a, b);
            // (Not a word to the beacon.)
            let mut old = l.pilots.remove(a);
            l.run(wait, &[]);
            let b = 0;
            let a = l.join("Ann", 9);
            die(&mut l, b, a);
            let me = l.pilots[a].game.me;
            l.pilots[a].game.world.outside(|w| w.kill(me as usize, me));
            for _ in 0..3 {
                l.run(6000, &[]);
            }
            assert_eq!(l.faults(a), [""; 0], "after {wait}");
            assert_eq!(l.faults(b), [""; 0], "after {wait}");
            let n = l.pilots[a].session.welcome.name.clone();
            assert_eq!(n == "Ann", wait == 1500, "{n}");
            old.session.witness.as_mut().unwrap().forget();
        }
    }

    fn chain_of(l: &Lan) -> server::chain::Chain {
        let t = net::veil::read_text(&l.folder.join("z.0.chain"), Default::default()).unwrap();
        server::chain::Chain::read(&t).unwrap().0
    }

    /// The host's computer slept for an hour.
    #[test]
    fn a_nap_of_the_host_harms_nothing() {
        let mut l = Lan::new(0, 0, 0);
        l.cheated = true;
        l.join_as_host("Dave");
        l.run(2000, &[]);
        l.now += 360_000;
        for _ in 0..300 {
            l.now += 1;
            l.net.advance();
            l.room.tick(l.now);
        }
        l.room.shut_down("bye");
        assert_eq!(chain_of(&l).flaws, [""; 0]);
    }

    /// Guests who try to fill the beacon's disk, lines or tables.
    #[test]
    fn nobody_can_flood_the_record() {
        let mut l = Lan::new(0, 0, 0);
        l.cheated = true;
        let a = l.join("Ann", 77);
        l.run(200, &[]);
        let before = l.book.head(0).unwrap().1;
        for _ in 0..1000 {
            let s = &mut l.pilots[a].session;
            s.send(true, &ToServer::ScoreReset);
            s.send(true, &ToServer::Whole);
            s.send(true, &ToServer::Remembers(0));
            l.run(1, &[]);
        }
        let after = l.book.head(0).unwrap().1;
        assert!(after - before < 45, "{before} to {after}");
        let sinces = l.pilots[a].session.received;
        assert!(sinces < 2000, "{sinces} messages back");
        // In and out without end, without a key.
        for _ in 0..20 {
            let mut all = Vec::new();
            for _ in 0..70 {
                let mut link = l.net.connect();
                let hello = ToServer::Hello {
                    protocol: PROTOCOL,
                    version: "x".into(),
                    arena: 0,
                    who: Who::Guest("x".into()),
                    ship: 0,
                    host_secret: 0,
                    key: net::player::NOBODY,
                    proof: [0; 64],
                };
                link.send(true, hello.encode());
                all.push(link);
            }
            l.run(25, &[]);
            all.iter_mut().for_each(|k| k.close("bye"));
            l.run(500, &[]);
        }
        win(&mut l);
        l.room.shut_down("bye");
        let c = chain_of(&l);
        assert_eq!(c.flaws, [""; 0]);
        assert!(c.matches[0].game.entrants.len() <= 301);
    }

    /// Her computer stands still for ten seconds: nobody is accused.
    #[test]
    fn a_stall_accuses_nobody() {
        let mut l = Lan::new(2, 0, 0);
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        for i in 0..4 {
            l.run(5500 + i * 100, &[]);
            let ann = l.pilots.remove(a);
            l.run(1000, &[]);
            l.pilots.insert(a, ann);
            die(&mut l, a, b);
        }
        assert_eq!(l.faults(a), [""; 0]);
    }

    /// `?stats` as ASSS answers it: about yourself, another, a bot; for each
    /// period; after `?scorereset`, leaving and the host's reset.
    #[test]
    fn stats_are_told_in_the_chat() {
        fn ask(l: &mut Lan, i: usize, to: Option<&str>, text: &str) -> Vec<String> {
            let line = Sent {
                kind: to.map_or(Kind::Public, |_| Kind::Private),
                to: to.map(str::to_owned),
                text: text.into(),
            };
            l.run(100, &[]);
            let p = &mut l.pilots[i];
            p.chat.messages.clear();
            assert_eq!(p.session.ask_stats(&line, None, &p.game), None);
            l.run(100, &[]);
            let all = &l.pilots[i].chat.messages;
            (all.iter().filter(|m| m.kind == Kind::Arena))
                .map(|m| m.text.clone())
                .collect()
        }
        fn has(all: &[String], line: &str) -> bool {
            all.iter().any(|l| l.trim() == line)
        }
        let mut l = Lan::new(8, 5, 4);
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        l.run(100, &[]);
        let (ann, bob) = (l.id(a), l.id(b));
        let freq = l.pilots[a].game.player().frequency;
        let mut bot = 0;
        l.host.0.borrow_mut().game.world.outside(|w| {
            bot = w.add_player(ShipKind::Javelin, 1 - freq);
        });
        l.run(100, &[]);
        l.host.0.borrow_mut().game.world.outside(|w| {
            w.kill(bot as usize, ann);
            let p = &mut w.players[ann as usize];
            (p.points, p.kill_points) = (p.points + 40, p.kill_points + 30);
            w.events.push(Event::FlagTaken {
                player: ann,
                flag: 0,
            });
        });
        // Bob dies by Ann, on his own computer.
        let here = l.pilots[b].session.here(ann).unwrap();
        let g = &mut l.pilots[b].game;
        let me = g.me as usize;
        g.world.outside(|w| w.kill(me, here));

        let own = ask(&mut l, a, None, "?stats");
        assert_eq!(
            own[0],
            "The server is keeping track of the following stats about you:"
        );
        assert!(own[1].starts_with("  kill points: "), "{own:?}");
        for line in ["kills: 1", "kills on bots: 1", "flag pickups: 1"] {
            assert!(has(&own, line), "{line}: {own:?}");
        }
        let p = l.host.0.borrow().game.world.players[ann as usize].score();
        assert!(has(&own, &format!("kill points: {}", p.kill_points)));
        assert!(has(
            &own,
            &format!("flag points: {}", p.points - p.kill_points)
        ));
        // From another, by private message, whatever the letters' size.
        let told = ask(&mut l, b, Some("ann"), "?stats FOREVER");
        assert!(told[0].ends_with(" about Ann:"), "{told:?}");
        assert!(has(&told, "kills: 1"));
        assert!(has(&ask(&mut l, a, Some("Bob"), "?stats"), "deaths: 1"));
        let name = server::Arena::bot_name(&*l.host.0.borrow(), bot).unwrap();
        assert!(has(
            &ask(&mut l, a, Some(&name), "?stats game"),
            "deaths: 1"
        ));

        // The game ends: that period begins anew, alone.
        l.host
            .0
            .borrow_mut()
            .game
            .world
            .outside(|w| w.events.push(Event::FlagGameReset));
        assert!(!has(&ask(&mut l, a, None, "?stats game"), "kills: 1"));
        assert!(has(&ask(&mut l, a, None, "?stats reset"), "kills: 1"));
        // Her own ?scorereset: only since the reset.
        l.pilots[a].game.player_mut().set_score(Score::default());
        assert!(!has(&ask(&mut l, a, None, "?stats"), "kills: 1"));
        assert!(has(&ask(&mut l, a, None, "?stats forever"), "kills: 1"));
        let v = l.records(a);
        let p = v.pilots.iter().find(|p| p.name == "Ann").unwrap();
        let season = p.season.values().next().unwrap();
        assert_eq!(season.stats.get(Number::KillsPeople), 1, "her record stays");
        // The host's reset, for everybody.
        assert!(has(&ask(&mut l, b, None, "?stats"), "deaths: 1"));
        l.book.reset();
        l.run(200, &[]);
        assert!(!has(&ask(&mut l, b, None, "?stats"), "deaths: 1"));
        assert!(!has(&ask(&mut l, a, Some(&name), "?stats"), "deaths: 1"));
        assert!(has(&ask(&mut l, b, None, "?stats forever"), "deaths: 1"));
        assert_ne!(ann, bob);
    }

    /// Ann shoots Bob, fights a bot, takes flags and wins a game, over a
    /// bad connection: all of it stands in the book, bots apart.
    #[test]
    fn what_everybody_does_is_recorded() {
        let mut l = Lan::new(8, 5, 4);
        let (a, b) = (l.join("Ann", 77), l.join("Bob", 5));
        let (x, y) = l.open();
        l.put(a, x, y + 12);
        l.put(b, x, y);
        l.run(100, &[]);
        l.pilots[a].game.player_mut().ship.rotation = 0;
        while !l.pilots[b].game.player().is_dead() {
            l.tick(&[FIRE]);
            assert!(l.now < 3_000, "Bob never dies");
        }
        l.run(100, &[]);
        let v = l.records(b);
        let (ann, bob) = (of(&v, "Ann"), of(&v, "Bob"));
        let n = |r: &Record<String>, n| r.stats.get(n);
        assert_eq!(
            (n(ann, Number::KillsPeople), n(ann, Number::KillsBots)),
            (1, 0)
        );
        assert_eq!(
            (n(bob, Number::DeathsPeople), n(bob, Number::DeathsBots)),
            (1, 0)
        );
        assert_eq!(n(ann, Number::WithBullet), 1);
        assert_eq!(n(ann, Number::KillsShip1), 1);
        assert_eq!(ann.beaten, [("Bob".to_owned(), 1)].into());
        assert!(n(ann, Number::HitsBullet) >= 2);
        assert!(n(ann, Number::ShotsBullet) >= n(ann, Number::HitsBullet) / 3);
        assert!(n(ann, Number::Given) > 0);
        assert_eq!(n(ann, Number::Given), n(bob, Number::Taken));
        assert!(n(ann, Number::Played) > 100 && n(ann, Number::Watched) == 0);

        // A bot, each way; and a teammate by mistake.
        let me = l.id(a);
        let host = |l: &Lan, f: &mut dyn FnMut(&mut sim::world::World)| {
            l.host.0.borrow_mut().game.world.outside(|w| f(w));
        };
        let freq = l.pilots[a].game.player().frequency;
        let mut bot = 0;
        host(&l, &mut |w| bot = w.add_player(ShipKind::Javelin, 1 - freq));
        l.run(100, &[]);
        host(&l, &mut |w| w.kill(bot as usize, me));
        l.run(700, &[]);
        let here = l.pilots[a].session.here(bot).unwrap();
        let g = &mut l.pilots[a].game;
        let my = g.me as usize;
        g.world.outside(|w| w.kill(my, here));
        l.run(100, &[]);
        // Flags, and the game won by her team.
        host(&l, &mut |w| {
            w.events.push(Event::FlagTaken {
                player: me,
                flag: 0,
            });
            w.events.push(Event::FlagGameWon {
                frequency: freq,
                points: 500,
            });
        });
        l.run(20, &[]);
        let v = l.records(a);
        let (ann, bob) = (of(&v, "Ann"), of(&v, "Bob"));
        assert_eq!(
            (n(ann, Number::KillsPeople), n(ann, Number::KillsBots)),
            (1, 1)
        );
        assert_eq!(
            (n(ann, Number::DeathsPeople), n(ann, Number::DeathsBots)),
            (0, 1)
        );
        assert_eq!(n(ann, Number::Streak), 2);
        assert_eq!(
            (n(ann, Number::GamesWon), n(bob, Number::GamesLost)),
            (1, 1)
        );
        assert_eq!(n(ann, Number::FlagsTaken), 1);
        assert!(
            !v.pilots.iter().any(|p| p.name.starts_with("Player")),
            "no bots"
        );

        // The flag game stands there as a match, the bot in its table.
        assert_eq!(v.matches.len(), 1, "{:?}", v.matches);
        let m = l.a_match(b, v.matches[0].number);
        assert_eq!(m.head.kind, "Flag game");
        assert_eq!(m.head.result, format!("Freq {freq} won 500 points"));
        assert_eq!((m.head.people, m.head.version.as_str()), (2, "test"));
        assert_eq!(l.told, 2);
        assert_eq!(m.entrants.iter().filter(|e| e.bot).count(), 1);
        assert!(
            m.entrants.iter().all(|e| e.key.is_none()),
            "no keys are told"
        );

        // The season ends; all time goes on. Then the beacon ends.
        l.book.reset();
        l.run(200, &[]);
        let v = l.records(a);
        let p = v.pilots.iter().find(|p| p.name == "Ann").unwrap();
        let kills = |r: &std::collections::BTreeMap<usize, Record<String>>| {
            r.values().map(|r| n(r, Number::KillsBots)).sum::<u64>()
        };
        assert_eq!((kills(&p.season), kills(&p.all)), (0, 1));
        l.run(6100, &[]);
        l.room.shut_down("bye");
        let last = l.book.view().matches[0].clone();
        assert_eq!(
            (last.kind.as_str(), last.result.as_str()),
            ("Flag game", "not finished")
        );
        assert_eq!(last.season, 1);
    }

    const FIRE: Input = Input {
        bullet: true,
        ..Input::NONE
    };

    /// Ann shoots Bob dead, 200 pixels away; Cy watches.
    fn duel(delay: u32, loss: u32, jitter: u32) {
        let mut l = Lan::new(delay, loss, jitter);
        let (a, b, c) = (l.join("Ann", 77), l.join("Bob", 5), l.join("Cy", 9));
        assert_ne!(
            l.pilots[a].game.player().frequency,
            l.pilots[b].game.player().frequency
        );
        let (x, y) = l.open();
        l.put(a, x, y + 12);
        l.put(b, x, y);
        l.put(c, x + 15, y);
        l.run(100, &[]);
        l.pilots[a].game.player_mut().ship.rotation = 0;
        l.pilots[b].game.player_mut().ship.bounty = 9;
        let full = l.pilots[b].game.player().ship.energy;
        let was = l.pilots[a].game.player().ship.bounty;
        let mut hurt = false;
        let mut shots = 0;
        while !l.pilots[b].game.player().is_dead() {
            l.tick(&[FIRE]);
            let g = &l.pilots[b].game;
            hurt |= g.player().ship.energy < full;
            shots += (g.world.events.iter())
                .filter(|e| matches!(e, Event::Fired { .. }))
                .count();
            assert!(l.now < 3_000, "Bob never dies");
        }
        assert!(hurt && shots >= 3, "{shots} shots heard");
        assert!(!l.pilots[a].game.player().is_dead());
        l.run(3 * delay + 80, &[]);
        let kill = (l.id(b), l.id(a));
        for i in [a, b, c] {
            assert_eq!(l.kills(i), [kill], "pilot {i} hears of it once");
        }
        assert!(l.seen(a, b).is_dead() && l.seen(c, b).is_dead());
        // His bounty (9) in points for Ann, on every screen.
        for (i, points) in [
            (a, l.pilots[a].game.player().points),
            (b, l.seen(b, a).points),
        ] {
            assert_eq!(points, 9, "as pilot {i} sees it");
        }
        assert_eq!(l.seen(c, a).points, 9);
        let ann = l.seen(c, a);
        assert_eq!((ann.wins, ann.losses), (1, 0));
        let bob = l.seen(a, b);
        assert_eq!((bob.wins, bob.losses), (0, 1));
        // And 6 more bounty for her, told with her position.
        let bounty = l.pilots[a].game.player().ship.bounty;
        assert_eq!((bounty, l.seen(b, a).ship.bounty), (was + 6, was + 6));
        // Blown up and gone, until he comes back.
        let mut gone = false;
        for _ in 0..1000 {
            l.tick(&[]);
            gone |= !l.seen(a, b).in_game && !l.seen(c, b).in_game;
        }
        assert!(gone, "a dead ship isn't shown");
        assert!(l.pilots[b].game.player().in_game, "Bob is back");
        assert!(l.error(a, b) <= 2 && l.error(c, b) <= 2);
        // (Not in the moment the doors change.)
        let doors = |l: &Lan| l.host.0.borrow().game.world.map.doors_closed;
        while l
            .pilots
            .iter()
            .any(|p| p.game.world.map.doors_closed != doors(&l))
        {
            l.tick(&[]);
        }
        l.agree();
    }

    #[test]
    fn a_fight_ends_the_same_for_everybody() {
        duel(0, 0, 0);
    }

    #[test]
    fn a_fight_over_a_bad_connection() {
        duel(8, 5, 4);
    }

    #[test]
    fn a_green_is_taken_once_and_death_greens_show() {
        let mut l = Lan::new(1, 0, 0);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        // (They come in one every three seconds.)
        l.run(3000, &[]);
        let green = l.pilots[a].game.world.greens.list[0];
        l.agree();
        let bounty = |l: &Lan, i: usize| l.pilots[i].game.player().ship.bounty;
        let (was_a, was_b) = (bounty(&l, a), bounty(&l, b));
        l.put(a, green.x, green.y);
        l.run(10, &[]);
        assert!(bounty(&l, a) != was_a && bounty(&l, b) == was_b);
        for p in &l.pilots {
            assert!(!p.game.world.greens.list.contains(&green));
            let there = p.game.world.greens.list.iter();
            assert_eq!(
                there
                    .filter(|g| (g.px, g.py) == (green.px, green.py))
                    .count(),
                0
            );
        }
        l.agree();
        // Bob dies on the move: a green for all to see.
        l.set(|w| {
            w.arena.weapons.death_prize_time = 3000;
        });
        l.put(b, 300, 300);
        l.run(20, &[]);
        let g = &mut l.pilots[b].game;
        g.player_mut().ship.vx = 500;
        let me = g.me;
        g.world.kill(me as usize, me);
        l.run(10, &[]);
        for p in &l.pilots {
            let near = |g: &&Green| (g.x - 300).abs() < 4 && (g.y - 300).abs() < 4;
            assert_eq!(p.game.world.greens.list.iter().filter(near).count(), 1);
        }
    }

    /// A green is his teammates' too, over the network: another pilot's and a
    /// bot's (`PrizeShareLimit`).
    #[test]
    fn a_teammate_shares_his_green() {
        let mut l = Lan::new(1, 0, 0);
        let (a, b, c) = (l.join("Ann", 1), l.join("Bob", 2), l.join("Cid", 3));
        l.run(3000, &[]);
        let team = |i: usize| l.pilots[i].game.player().frequency;
        assert!(team(a) == team(c) && team(a) != team(b));
        let repel = sim::prize::Prize::Repel as i32;
        l.set(|w| {
            for s in &mut w.ships {
                s.weapons.prize_share_limit = 20_000;
                s.weapons.max_repel = 200;
            }
            for g in &mut w.greens.list {
                g.prize_id = repel;
            }
        });
        // (The zone tells of the changed greens.)
        l.run(50, &[]);
        let repels = |l: &Lan, i: usize| l.pilots[i].game.ship().repels;
        let was = [a, b, c].map(|i| repels(&l, i));
        let green = l.pilots[a].game.world.greens.list[0];
        l.put(a, green.x, green.y);
        l.run(20, &[]);
        let now = [a, b, c].map(|i| repels(&l, i));
        assert_eq!(now, [was[0] + 1, was[1], was[2] + 1]);
    }

    #[test]
    fn flags_are_carried_dropped_and_won_for_all() {
        let mut l = Lan::new(2, 0, 0);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        l.set(|w| {
            w.flags_off = false;
            let f = &mut w.arena.flags;
            f.flag_mode = 0;
            f.max_flags = 2;
            f.flag_drop_delay = 3000;
            f.enter_game_flagging_delay = 0;
            f.flag_reward = 5000;
            for p in &mut w.players {
                p.flagging_delay = 0;
            }
        });
        l.host.0.borrow_mut().game.world.flag_game.flags.clear();
        l.run(700, &[]);
        l.agree();
        let flags = |l: &Lan| l.pilots[a].game.world.flag_game.flags.clone();
        let spot = |f: FlagState| match f {
            FlagState::OnMap { x, y, .. } => (x, y),
            f => panic!("{f:?}"),
        };
        let all = flags(&l);
        assert_eq!(all.len(), 2);
        let (x, y) = spot(all[0]);
        l.put(a, x, y);
        l.run(12, &[]);
        l.agree();
        assert_eq!(l.pilots[a].game.player().ship.flags, 1);
        assert!(l.pilots[a].game.player().ship.flag_timer > 2900);
        assert_eq!(l.seen(b, a).ship.flags, 1);
        // Bob kills him and takes it.
        let bob = l.pilots[a].session.here(l.id(b)).unwrap();
        l.put(b, x + 10, y);
        l.run(10, &[]);
        let g = &mut l.pilots[a].game;
        g.world.kill(g.me as usize, bob);
        l.run(12, &[]);
        l.agree();
        assert_eq!(l.pilots[b].game.player().ship.flags, 1);
        assert_eq!(l.pilots[a].game.player().ship.flags, 0);
        // The other one too: won, with points.
        let (x, y) = spot(flags(&l)[1]);
        l.put(b, x, y);
        l.run(12, &[]);
        assert!(flags(&l).is_empty());
        for p in &l.pilots {
            let won = |e: &Event| matches!(e, Event::FlagGameWon { .. });
            assert_eq!(p.game.events.iter().filter(|e| won(e)).count(), 1);
        }
        assert!(l.pilots[b].game.player().points > 0);
        l.agree();
    }

    #[test]
    fn bricks_doors_and_items_are_the_same_for_all() {
        let mut l = Lan::new(2, 0, 0);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        l.set(|w| w.arena.weapons.brick_time = 6000);
        l.put(a, 300, 300);
        l.run(50, &[]);
        l.pilots[a].game.player_mut().ship.bricks = 1;
        l.pilots[a].game.player_mut().ship.repels = 2;
        let brick = Input {
            brick: true,
            ..Input::NONE
        };
        l.tick(&[brick]);
        l.run(20, &[]);
        assert!(!l.pilots[b].game.world.map.bricks.is_empty());
        for p in &l.pilots {
            let dropped = |e: &Event| matches!(e, Event::BricksDropped { .. });
            assert_eq!(p.game.events.iter().filter(|e| dropped(e)).count(), 1);
        }
        let ship = l.seen(b, a).ship;
        assert_eq!((ship.bricks, ship.repels), (0, 2));
        l.agree();
        let mut doors = Vec::new();
        for _ in 0..3000 {
            l.tick(&[]);
            let now = l.pilots[a].game.world.map.doors_closed;
            if doors.last() != Some(&now) {
                doors.push(now);
            }
        }
        l.run(5, &[]);
        assert!(doors.len() > 1, "doors move: {doors:?}");
        // A newcomer finds it all.
        l.join("Cy", 3);
        l.run(10, &[]);
        l.agree();
    }

    #[test]
    fn riding_on_a_teammate() {
        let mut l = Lan::new(3, 0, 0);
        let (a, b, c) = (l.join("Ann", 1), l.join("Bob", 2), l.join("Cy", 3));
        l.pilots[b].game.world.change_frequency(0, 0);
        l.pilots[c].game.world.change_frequency(0, 0);
        l.set(|w| {
            for s in &mut w.ships {
                s.weapons.turret_limit = 1;
                s.weapons.attach_bounty = 0;
            }
        });
        l.run(150, &[]);
        let on = |l: &Lan, i: usize, to: usize| Input {
            attach: Some(l.pilots[i].session.here(l.id(to)).unwrap()),
            ..Input::NONE
        };
        // Both want the one place at the same moment.
        let keys = [Input::NONE, on(&l, b, a), on(&l, c, a)];
        l.tick(&keys);
        let rides = |l: &Lan, i: usize| l.pilots[i].game.player().attached_to.is_some();
        assert!(rides(&l, b) && rides(&l, c));
        l.run(30, &[]);
        assert!(rides(&l, b) && !rides(&l, c), "the first one gets it");
        l.agree();
        let ahead = Input {
            forward: true,
            ..Input::NONE
        };
        l.run(50, &[ahead]);
        l.run(150, &[]);
        assert!(l.error(a, b) <= 2 && l.error(b, a) <= 2 && l.error(c, b) <= 2);
        // Ann shakes him off.
        let off = Input {
            detach_turrets: true,
            ..Input::NONE
        };
        l.tick(&[off]);
        l.run(20, &[]);
        assert!(!rides(&l, b));
        l.agree();
        // He rides again; she dies.
        l.pilots[b].game.player_mut().ship.energy = l.pilots[b].game.player().ship.max_energy;
        let again = on(&l, b, a);
        l.tick(&[Input::NONE, again]);
        l.run(20, &[]);
        assert!(rides(&l, b));
        l.agree();
        let g = &mut l.pilots[a].game;
        g.world.kill(g.me as usize, g.me);
        l.run(20, &[]);
        assert!(!rides(&l, b));
        l.agree();
    }

    /// Too far away to be told of: gone, not flying on without its pilot
    /// (nullspace `IsSynchronized`), but a teammate can still ride on it.
    #[test]
    fn a_ship_far_away_is_gone_until_it_is_near() {
        let mut l = Lan::new(3, 0, 0);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        l.pilots[b].game.world.change_frequency(0, 0);
        l.set(|w| {
            for s in &mut w.ships {
                s.weapons.turret_limit = 1;
                s.weapons.attach_bounty = 0;
            }
        });
        l.run(150, &[]);
        l.put(a, 100, 100);
        l.put(b, 900, 900);
        l.run(150, &[]);
        assert!(l.seen(b, a).in_game, "one packet late is no reason");
        l.run(150, &[]);
        assert!(!l.seen(a, b).in_game && !l.seen(b, a).in_game);
        assert!(l
            .host
            .0
            .borrow()
            .game
            .world
            .players
            .iter()
            .all(|p| !p.unheard));
        let ship = &mut l.pilots[b].game.player_mut().ship;
        ship.energy = ship.max_energy;
        let on = Input {
            attach: Some(l.pilots[b].session.here(l.id(a)).unwrap()),
            ..Input::NONE
        };
        l.tick(&[Input::NONE, on]);
        l.run(50, &[]);
        assert!(l.pilots[b].game.player().attached_to.is_some());
        assert!(l.seen(b, a).in_game && l.seen(a, b).in_game);
        assert!(l.error(a, b) <= 2 && l.error(b, a) <= 2);
        l.agree();
    }

    #[test]
    fn the_same_ship_again_is_a_new_ship_for_all() {
        let mut l = Lan::new(2, 0, 0);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        let (x, y) = l.open();
        l.put(a, x, y);
        l.run(50, &[]);
        let id = l.id(a);
        let free = FlagState::OnMap {
            x: 9,
            y: 9,
            owner: None,
        };
        l.host
            .0
            .borrow_mut()
            .game
            .world
            .set_flags(vec![FlagState::Carried { player: id }, free]);
        l.run(10, &[]);
        assert_eq!(l.pilots[a].game.player().ship.flags, 1);
        l.tick(&[FIRE]);
        l.run(5, &[]);
        assert_eq!(l.pilots[b].game.world.weapons.list.len(), 1);
        // (The Ships menu does nothing then; a match that begins does this.)
        let kind = l.pilots[a].game.kind();
        l.pilots[a].game.pick_ship(kind);
        l.run(20, &[]);
        assert_eq!(l.pilots[a].game.player().ship.flags, 0);
        assert!(l.pilots[b].game.world.weapons.list.is_empty());
        assert!(l.error(b, a) <= 1);
        l.agree();
        // His score is his to reset.
        l.host.0.borrow_mut().game.world.players[id as usize].points = 50;
        l.run(5, &[]);
        assert_eq!(l.seen(b, a).points, 50);
        l.pilots[a].game.player_mut().set_score(Score::default());
        l.run(8, &[]);
        assert_eq!(l.seen(b, a).points, 0);
        l.agree();
    }

    /// Ann's game stands still for `ticks`; the others go on.
    fn stall(l: &mut Lan, ticks: u32, keys: &[Input]) {
        let ann = l.pilots.remove(0);
        l.run(ticks, keys);
        l.pilots.insert(0, ann);
    }

    #[test]
    fn after_standing_still_shots_and_bricks_are_where_they_should_be() {
        let mut l = Lan::new(1, 0, 0);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        let (x, y) = l.open();
        l.put(a, x + 15, y);
        l.put(b, x, y + 15);
        l.set(|w| w.arena.weapons.brick_time = 1000);
        l.run(50, &[]);
        l.pilots[b].game.player_mut().ship.rotation = 0;
        stall(&mut l, 200, &[FIRE]);
        l.run(2, &[]);
        let shots = |l: &Lan, i: usize| -> Vec<i64> {
            let w = l.pilots[i].game.world.weapons.list.iter();
            let mut y: Vec<i64> = w.map(|w| w.y / UNITS_PER_PIXEL).collect();
            y.sort_unstable();
            y
        };
        let (his, hers) = (shots(&l, b), shots(&l, a));
        assert!(his.len() > 2 && his.len() == hers.len(), "{his:?} {hers:?}");
        for (p, q) in his.iter().zip(&hers) {
            assert!((p - q).abs() < 12, "{his:?} {hers:?}");
        }
        // Bricks laid while she stands still end with everybody's; new ones
        // on the same place hold.
        l.pilots[b].game.player_mut().ship.bricks = 2;
        let brick = Input {
            brick: true,
            ..Input::NONE
        };
        stall(&mut l, 1, &[brick]);
        stall(&mut l, 300, &[]);
        l.run(690, &[]);
        l.agree();
        l.run(20, &[]);
        assert!(l.pilots[a].game.world.map.bricks.is_empty());
        l.tick(&[Input::NONE, brick]);
        l.run(500, &[]);
        assert!(!l.pilots[a].game.world.map.bricks.is_empty());
        l.agree();
    }

    #[test]
    fn nonsense_neither_harms_nor_floods_the_beacon() {
        let mut l = Lan::new(0, 0, 0);
        let a = l.join("Ann", 1);
        l.run(50, &[]);
        let s = *l.pilots[a].game.ship();
        let (x, y) = (
            (s.x / UNITS_PER_PIXEL) as i16,
            (s.y / UNITS_PER_PIXEL) as i16,
        );
        for m in [
            ToServer::Ride(Some(60_000)),
            ToServer::DropRider(60_000),
            ToServer::Picked { x: -1, y: 5 },
        ] {
            l.pilots[a].session.send(true, &m);
            l.run(3, &[]);
        }
        for _ in 0..100 {
            for x in [x, x.wrapping_add(5000)] {
                let direction = 0;
                l.pilots[a]
                    .session
                    .send(true, &ToServer::Brick { x, y, direction });
            }
            l.tick(&[]);
        }
        let host = l.host.0.borrow();
        assert!(host.game.world.map.bricks.len() < 60);
        // No stronger than his ship may be.
        let w = &host.game.world;
        let most = w.ships[0].weapons;
        let bomb = sim::weapon::BombWeapon {
            shrapnel_count: 31,
            ..sim::weapon::BombWeapon::new(3, false, true, 200)
        };
        let k = w.allowed(l.id(a), sim::weapon::WeaponKind::Bomb(bomb));
        let b = k.bomb().unwrap();
        assert!(b.shrapnel_count <= most.shrapnel_max && b.emp == most.emp_bomb);
        assert_eq!(b.remaining_bounces, u32::from(most.bomb_bounce_count));
    }

    fn deploys_bots(delay: u32, loss: u32, jitter: u32) {
        use bots::lineup::State;
        use bots::set::Freq;
        let mut l = Lan::new(delay, loss, jitter);
        let (h, g) = (l.join_as_host("Dave"), l.join("Guest", 8));
        assert!(l.pilots[h].session.welcome.host && !l.pilots[g].session.welcome.host);
        // SVS takes six a team; room for all sixteen here.
        l.set(|w| w.arena.flags.max_per_team = 0);
        let wait = 3 * delay + 120;
        l.run(wait, &[]);
        let (sets, _) = crate::bot_files::library_in(std::path::Path::new("nowhere"));
        let set = sets.iter().find(|s| s.name == "TW base (16)").unwrap();
        let count = |l: &Lan, i: usize| {
            let w = &l.pilots[i].game.world;
            w.players.iter().filter(|p| !p.left).count()
        };
        let lineup = |l: &mut Lan, f: &dyn Fn(&mut Lineup)| f(&mut l.pilots[h].game.bots.lineup);
        let quiet = |l: &Lan| {
            // Bots come and go without a word.
            let said = l.pilots[g].chat.messages.iter();
            assert_eq!(said.filter(|m| m.kind == Kind::Arena).count(), 0);
        };

        // As Zone Admin does: a set loaded, then deployed.
        lineup(&mut l, &|x| x.add_set(set));
        l.run(wait, &[]);
        assert_eq!(count(&l, g), 2, "loaded, not deployed");
        lineup(&mut l, &|x| x.deploy_all = true);
        // They come one every 3 s; meanwhile he goes on editing.
        l.run(300, &[]);
        lineup(&mut l, &|x| x.bots[0].spec.name = "Zed".into());
        l.run(5_000, &[]);
        assert_eq!((count(&l, h), count(&l, g)), (18, 18));
        let names = |l: &Lan, i: usize| -> Vec<String> {
            let g = &l.pilots[i].game;
            let mut v: Vec<String> = (g.world.players.iter().filter(|p| !p.left))
                .map(|p| g.player_name(p.id))
                .collect();
            v.sort();
            v
        };
        assert_eq!(names(&l, h), names(&l, g));
        assert!(names(&l, g).contains(&"Zed".to_owned()));
        let playing = l.pilots[h].game.bots.lineup.in_play();
        assert_eq!(playing, 16, "his Zone Admin shows them in play");
        quiet(&l);

        // Renamed and moved to another team; one called back; one deleted.
        lineup(&mut l, &|x| {
            x.bots[0].spec.name = "Yan".into();
            x.bots[1].spec.freq = Freq::Fixed(7);
            x.bots[2].held = true;
            x.bots.remove(3);
        });
        l.run(wait + 700, &[]);
        assert_eq!((count(&l, h), count(&l, g)), (16, 16));
        assert!(names(&l, g).contains(&"Yan".to_owned()));
        let bots = &l.pilots[h].game.bots.lineup.bots;
        assert_eq!((bots.len(), bots[2].state), (15, State::Waiting));
        let State::InPlay { id, freq: 7, .. } = bots[1].state else {
            panic!("{:?}", bots[1]);
        };
        assert_eq!(l.pilots[h].game.world.players[id as usize].frequency, 7);
        quiet(&l);

        // Nobody else can.
        l.pilots[g].game.bots.lineup.add_set(set);
        l.run(wait, &[]);
        let m = ToServer::Bots {
            order: 1,
            bots: Default::default(),
        };
        l.pilots[g].session.send(true, &m);
        l.run(wait, &[]);
        assert_eq!(count(&l, h), 16);
        assert_eq!(l.host.0.borrow().game.bots.lineup.bots.len(), 15);

        // He leaves and comes back: the bots stayed, and he has them again.
        l.pilots.remove(h).session.leave();
        l.run(wait, &[]);
        let h = l.join_as_host("Dave");
        l.run(wait, &[]);
        assert_eq!(l.pilots[h].game.bots.lineup.in_play(), 14);
        l.pilots[h].game.bots.lineup.bots.clear();
        l.run(wait, &[]);
        for p in &l.pilots {
            let here = p.game.world.players.iter().filter(|p| !p.left);
            assert_eq!(here.count(), 2, "all sent away");
        }
    }

    #[test]
    fn the_host_deploys_bots() {
        deploys_bots(0, 0, 0);
    }

    #[test]
    fn the_host_deploys_bots_over_a_bad_connection() {
        deploys_bots(8, 5, 4);
    }

    /// Trench Wars with its bots, a round won, and somebody coming late.
    fn trench(delay: u32, loss: u32, jitter: u32) {
        let mut l = Lan::zone("trench", delay, loss, jitter);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        let mut started = 0;
        let mut kills = 0;
        let mut worst = 0;
        let (mut far, mut looks) = (0, 0);
        for t in 0..9000 {
            l.tick(&[]);
            for o in std::mem::take(&mut l.pilots[a].game.mode_out) {
                started += u32::from(o == modes::Out::RoundStarted);
            }
            if t == 6000 {
                l.join("Cy", 3);
            }
            if t > 500 && t % 50 == 0 {
                let host = l.host.0.borrow();
                let p = &l.pilots[b];
                let me = p.game.ship();
                for q in p.game.world.players.iter().filter(|q| q.in_game) {
                    let id = p.session.server_id(q.id, &p.game).unwrap();
                    let real = &host.game.world.players[id as usize];
                    // (Those off the screen are told less often.)
                    let (dx, dy) = (real.ship.x - me.x, real.ship.y - me.y);
                    let near = dx.abs().max(dy.abs()) < 1200 * UNITS_PER_PIXEL;
                    // (Still where it appeared: attached or warped away since.)
                    let fresh = (q.ship.vx, q.ship.vy) == (0, 0);
                    let there = real.in_game && !real.is_dead() && !q.is_dead();
                    if near && real.remote.is_none() && there && !fresh {
                        let off = (real.ship.x - q.ship.x).abs() / UNITS_PER_PIXEL;
                        worst = worst.max(off);
                        looks += 1;
                        far += u32::from(off > 40);
                    }
                }
            }
        }
        for i in [a, b] {
            kills = l.kills(i).len();
            assert!(kills > 0, "bots fight");
        }
        println!("{kills} kills, bots at most {worst} px off, {far} of {looks} looks over 40");
        // Only one who has just gone somewhere else is far off.
        // (The longer the way, the longer one is still seen where he was.)
        // (Few looks, only at those on the screen: about 5 of 350 whether or
        // not the far ones are told less often.)
        let most = looks * (delay / 5).max(1) * 2;
        assert!(far * 100 < most, "{far} of {looks}");
        assert_eq!(started, 1);
        assert!(
            l.pilots[a].game.world.players.len() > 10,
            "the bots are here"
        );
        assert!(!l.pilots[a].game.world.flag_game.flags.is_empty());
        // With nobody shooting, everything on its way arrives.
        for _ in 0..200 {
            l.tick(&[]);
        }
        let quiet = |l: &mut Lan| {
            for _ in 0..500 {
                l.tick(&[]);
                let flags = l.host.0.borrow().game.world.flag_game.flags.clone();
                if l.pilots
                    .iter()
                    .all(|p| p.game.world.flag_game.flags == flags)
                {
                    return;
                }
            }
            panic!("flags never agree");
        };
        quiet(&mut l);
        if delay == 0 {
            l.agree();
        }
    }

    /// Whoever blows up on a player's screen was hit there too: by a shot, or
    /// by a blast around him. Three games, so that luck doesn't decide.
    fn nobody_dies_unhit(delay: u32, loss: u32, jitter: u32) {
        // (Each begins another moment before she joins.)
        let games = [0, 150, 310].map(|early| {
            std::thread::spawn(move || {
                let mut l = Lan::zone("trench", delay, loss, jitter);
                l.run(early, &[]);
                unhit_deaths(l, 18_000, delay, jitter)
            })
        });
        let (mut unhit, mut deaths) = (0, 0);
        for game in games {
            let (u, d) = game.join().unwrap();
            (unhit, deaths) = (unhit + u, deaths + d);
        }
        assert!(deaths > 300);
        assert!(unhit * 25 <= deaths, "{unhit} of {deaths}");
    }

    /// How many died without a hit on a player's screen, and how many died.
    fn unhit_deaths(mut l: Lan, ticks: u32, delay: u32, jitter: u32) -> (usize, usize) {
        let a = l.join("Ann", 1);
        let (mut hits, mut deaths) = (Vec::new(), Vec::new());
        for t in 0..ticks {
            l.tick(&[]);
            let p = &mut l.pilots[a];
            if t == 4000 && p.game.mode.wasp().is_some() {
                let line = Sent {
                    kind: Kind::Public,
                    to: None,
                    text: ".startkw".into(),
                };
                p.session.say(&line, None, &p.game);
            }
            let w = &l.pilots[a].game.world;
            for e in &w.events {
                match e {
                    Event::Explosion(e) => {
                        // How far it reaches; a thor a step further. (And he
                        // may have moved on a little since.)
                        let steps = e.kind.bomb().map(|b| {
                            let thor = matches!(e.kind, sim::weapon::WeaponKind::Thor(_));
                            i64::from(b.level) + 1 + i64::from(thor)
                        });
                        let pixels = i64::from(w.arena.weapons.bomb_explode_pixels);
                        let blast = steps.map(|n| (n * pixels + 40) * UNITS_PER_PIXEL);
                        hits.push((t, e.hit_player, blast, e.x, e.y));
                    }
                    Event::Killed { player, .. } => {
                        let s = &w.players[*player as usize].ship;
                        deaths.push((t, *player, s.x, s.y));
                    }
                    _ => {}
                }
            }
        }
        // (The hit may show a little before or after, by the way's length;
        // what got lost is sent again a round trip later.)
        let late = 3 + 3 * delay + jitter;
        let unhit = (deaths.iter())
            .filter(|&&(t, p, x, y)| {
                !hits.iter().any(|&(at, hit, blast, hx, hy)| {
                    let off = (hx - x).abs().max((hy - y).abs());
                    at.abs_diff(t) <= late && (hit == Some(p) || blast.is_some_and(|b| off < b))
                })
            })
            .count();
        println!("{unhit} of {} deaths without a hit", deaths.len());
        (unhit, deaths.len())
    }

    /// Not only the Trench bots: every set that comes with the game (owner,
    /// 2027-01-02), over a bad connection. (Not Killer Wasp, where nobody died
    /// in minutes of this.)
    #[test]
    fn bots_of_every_set_die_of_shots_we_see() {
        let (delay, loss, jitter) = (8, 2, 4);
        let (mut unhit, mut deaths) = (0, 0);
        for set in bots::set::builtin_sets() {
            if set.name == bots::set::KILLER_WASP_SET {
                continue;
            }
            // (Those of the Trench fight for a base.)
            let zone = if set.name.starts_with("TW") {
                "trench"
            } else {
                "svs"
            };
            let l = Lan::zone(zone, delay, loss, jitter);
            {
                let g = &mut l.host.0.borrow_mut().game;
                g.world.arena.flags.max_per_team = 0;
                g.bots.lineup.load(&set);
                g.bots.lineup.deploy_all = true;
            }
            print!("{}: ", set.name);
            let (u, d) = unhit_deaths(l, 12_000, delay, jitter);
            (unhit, deaths) = (unhit + u, deaths + d);
        }
        assert!(deaths > 200, "{deaths}");
        assert!(unhit * 50 <= deaths, "{unhit} of {deaths}");
    }

    #[test]
    fn bots_die_of_shots_we_see() {
        nobody_dies_unhit(0, 0, 0);
    }

    #[test]
    fn bots_die_of_shots_we_see_over_a_bad_connection() {
        nobody_dies_unhit(8, 2, 4);
    }

    #[test]
    fn a_trench_round_with_bots() {
        trench(0, 0, 0);
    }

    #[test]
    fn a_trench_round_over_a_bad_connection() {
        trench(8, 5, 4);
    }

    /// The original's King of the Hill zone: everybody sees the same crowns
    /// and his own time, wins one back, wins the round; one comes late.
    fn king(delay: u32, loss: u32, jitter: u32) {
        let mut l = Lan::zone("king", delay, loss, jitter);
        l.join_as_host("Dave");
        for (i, name) in ["Ann", "Bob"].iter().enumerate() {
            l.join(name, 10 * i as u32);
        }
        let slow = 4 * delay + 4 * jitter + 60;
        l.run(600 + slow, &[]);
        l.pilots[0].game.bots.lineup.bots.clear();
        l.run(slow, &[]);
        // Without bots: a round of three.
        l.host.0.borrow_mut().game.restart_king();
        l.run(slow, &[]);
        let crowns = |l: &Lan, i: usize| {
            let p = &l.pilots[i];
            let k = p.game.mode.king().unwrap();
            let mut all: Vec<u16> = (k.crowns().into_iter())
                .map(|c| p.session.server_id(c, &p.game).unwrap())
                .collect();
            all.sort_unstable();
            all
        };
        let same = |l: &Lan| {
            let host = l.host.0.borrow();
            let real = host.game.mode.king().unwrap();
            for (i, p) in l.pilots.iter().enumerate() {
                assert_eq!(crowns(l, i), real.crowns(), "pilot {i}");
                let mine = p.game.mode.king().unwrap().time_left(p.game.me);
                let told = real.time_left(l.id(i));
                assert_eq!(mine.is_some(), told.is_some());
                if let (Some(a), Some(b)) = (mine, told) {
                    assert!(a.abs_diff(b) <= slow, "{a} {b}");
                }
            }
        };
        assert_eq!(crowns(&l, 1).len(), 3);
        same(&l);
        // Bob dies twice: his crown is gone.
        for _ in 0..2 {
            die(&mut l, 0, 2);
            l.run(700, &[]);
        }
        let (dave, ann, bob) = (l.id(0), l.id(1), l.id(2));
        assert!(!crowns(&l, 1).contains(&bob));
        same(&l);
        // He comes back with two crowned kills, and only he is told.
        let heard = |l: &Lan, i: usize, t: &str| {
            let all = &l.pilots[i].chat.messages;
            all.iter().filter(|m| m.text == t).count()
        };
        die(&mut l, 2, 0);
        l.run(700, &[]);
        assert_eq!(heard(&l, 2, "1 kill left to earn back a crown."), 1);
        assert_eq!(
            l.pilots[2].game.crown_line(l.pilots[2].game.me),
            "1 kill left to earn back a crown."
        );
        die(&mut l, 2, 1);
        l.run(700, &[]);
        assert_eq!(heard(&l, 2, "You earned back a crown."), 1);
        assert_eq!(heard(&l, 1, "You earned back a crown."), 0);
        assert_eq!(crowns(&l, 0), [dave, ann, bob]);
        // Somebody new sees them, and has none.
        l.join("Cy", 5);
        l.run(slow, &[]);
        assert_eq!(crowns(&l, 3).len(), 3);
        same(&l);
        // Only the host may begin anew.
        for i in [1, 0] {
            assert!(l.pilots[i].game.restart_king());
            l.run(slow, &[]);
            assert_eq!(crowns(&l, 1).len(), if i == 0 { 4 } else { 3 });
        }
        assert_eq!(
            heard(&l, 1, "Only the host of this zone can use ?resetkoth."),
            1
        );
        // The others lose theirs: Ann is king.
        for who in [0, 2, 3] {
            for _ in 0..2 {
                assert!(crowns(&l, 1).len() > 1);
                die(&mut l, 1, who);
                l.run(700, &[]);
            }
        }
        for p in &l.pilots {
            assert!(p.game.mode_out.iter().any(|o| matches!(o,
                modes::Out::Message { text, .. }
                    if text == "King of the Hill: Ann awarded 16 points")));
        }
        // All of it is in the records, and nobody's game says otherwise.
        l.run(1000, &[]);
        let v = l.records(1);
        let n = |who: &str, n| of(&v, who).stats.get(n);
        assert_eq!(n("Ann", Number::KingWon), 1);
        assert_eq!(n("Ann", Number::KingPoints), 16);
        assert_eq!(n("Ann", Number::CrownKills), 6);
        assert!(n("Ann", Number::CrownedKills) >= 6);
        assert!(n("Ann", Number::CrownTime) >= n("Ann", Number::Reign));
        assert!(n("Ann", Number::Reign) > 1000);
        assert_eq!(n("Bob", Number::KingWon), 0);
        assert_eq!(n("Bob", Number::KingLost), 1);
        assert_eq!(n("Bob", Number::CrownsBack), 1);
        assert_eq!(n("Bob", Number::CrownsDied), 2);
        assert_eq!(n("Bob", Number::CrownsLeft), 0);
        assert!(n("Bob", Number::KingRounds) >= 2);
        let won = v.matches.iter().find(|m| m.result == "Ann is king");
        let won = won.expect("the round is a match").clone();
        assert_eq!((&won.kind[..], won.people), (server::records::KING, 4));
        let m = l.a_match(2, won.number);
        let ann = m.entrants.iter().find(|e| e.name == "Ann").unwrap();
        assert_eq!(ann.stats.get(Number::KingWon), 1);
        assert_eq!(ann.stats.get(Number::FlagPoints), 16);
        for p in &l.pilots {
            let w = p.session.witness.as_ref().unwrap();
            assert_eq!(w.memory.faults, [], "{}", p.session.welcome.name);
        }
    }

    #[test]
    fn king_of_the_hill() {
        king(0, 0, 0);
    }

    #[test]
    fn king_of_the_hill_over_a_bad_connection() {
        king(8, 5, 4);
    }

    /// Two on two in a zone of the host's own: rounds won by tagging and by
    /// wiping the others out, everybody told the same.
    fn base_duel(delay: u32, loss: u32, jitter: u32) {
        let d = testzone::folder(&format!("duel{delay}"));
        testzone::build(&d);
        let zone = Zone::own(testzone::shared(&d)).unwrap();
        assert_eq!(zone.arenas(), ["myduel", "nightturf", "svs"]);
        let mut l = Lan::arena(zone, 0, delay, loss, jitter);
        for (i, name) in ["Ann", "Bob", "Cy", "Di"].iter().enumerate() {
            l.join(name, 10 * i as u32);
        }
        let freqs: Vec<u16> = (l.pilots.iter())
            .map(|p| p.game.player().frequency)
            .collect();
        assert_eq!(freqs, [0, 1, 0, 1]);
        l.run(200, &[]);
        let say = |l: &mut Lan, i: usize, text: &str| {
            let line = Sent {
                kind: Kind::Public,
                to: None,
                text: text.into(),
            };
            let p = &mut l.pilots[i];
            p.session.say(&line, None, &p.game);
        };
        say(&mut l, 1, ".startbd");
        let slow = 4 * delay + 4 * jitter + 60;
        l.run(slow, &[]);
        for p in &mut l.pilots {
            assert!(p.game.mode_out.iter().any(|o| matches!(o,
                modes::Out::Message { text, .. } if text.starts_with("Bob started"))));
            assert!(p
                .game
                .mode_out
                .iter()
                .any(|o| matches!(o, modes::Out::DuelCountdown { seconds: 10, .. })));
            assert_eq!(p.game.mode.score_line().as_deref(), Some("Base -   0 - 0"));
        }
        let rules = |l: &Lan| match &l.pilots[0].game.mode_info.kind {
            modes::ModeKind::BaseDuel(r) => r.clone(),
            _ => panic!("a Base Duel"),
        };
        let rules = rules(&l);
        let points = |l: &Lan| {
            let line = l.host.0.borrow().game.mode.score_line();
            line.map(|l| l.rsplit("   ").next().unwrap().to_owned())
        };
        let mut hurt = 0;
        for round in 0..5 {
            // Everybody is in the base, and the round goes on.
            let started = l.now;
            while l.host.0.borrow().game.mode.round_clock().is_none() {
                l.tick(&[]);
                assert!(l.now < started + 1500, "round {round} never starts");
            }
            l.run(slow + 200, &[]);
            let score = format!("{round} - 0");
            assert_eq!(points(&l), Some(score), "it doesn't end by itself");
            let base = l.host.0.borrow().game.mode.duel_shown().unwrap().base;
            let warp = rules.bases[base.unwrap() as usize].warp;
            for (i, p) in l.pilots.iter().enumerate() {
                let s = p.game.ship();
                let off = |a: i64, b: i64| (a / UNITS_PER_TILE - b).abs();
                let (x, y) = warp[freqs[i] as usize];
                assert!(off(s.x, x) < 20 && off(s.y, y) < 20, "pilot {i} is there");
                assert!(p.game.mode.round_clock().is_some());
            }
            if round % 2 == 0 {
                // Cy touches the others' tile.
                let (x, y) = warp[1];
                l.put(2, x, y);
            } else {
                // Ann's shots kill both.
                for i in [1, 3] {
                    let g = &mut l.pilots[i].game;
                    let me = g.me;
                    let ann = l.pilots[i].session.here(0).unwrap();
                    let g = &mut l.pilots[i].game;
                    g.world.sent.push(Done::Hurt {
                        by: ann,
                        weapon: sim::weapon::Class::Bomb,
                        amount: 300,
                    });
                    hurt += 300;
                    g.world.outside(|w| w.kill(me as usize, ann));
                }
            }
            l.run(slow, &[]);
            let score = format!("{} - 0", round + 1);
            if round < 4 {
                assert_eq!(points(&l), Some(score.clone()));
                for p in &l.pilots {
                    let line = p.game.mode.score_line().unwrap();
                    assert!(line.ends_with(&score), "{line}");
                }
            }
        }
        // Won: five to nothing, the stats the same everywhere.
        l.run(slow, &[]);
        let v = l.records(1);
        let n = |name: &str, n| of(&v, name).stats.get(n);
        assert_eq!(
            (n("Ann", Number::MatchesWon), n("Di", Number::MatchesLost)),
            (1, 1)
        );
        assert_eq!((n("Cy", Number::DuelsWon), n("Cy", Number::Tags)), (5, 3));
        assert_eq!(n("Ann", Number::KillsPeople), 4);
        assert_eq!(n("Ann", Number::HitsBomb), 4);
        let m = l.a_match(0, v.matches[0].number);
        assert_eq!(m.head.kind, "Base Duel");
        assert_eq!(m.head.result, "Freq 0 won 5 - 0");
        assert_eq!(l.told, l.pilots.len(), "everybody's game saw it so");
        assert_eq!((v.matches.len(), m.entrants.len()), (1, 4));
        assert_eq!(m.entrants[0].name, "Ann");
        let host = l.host.0.borrow();
        let r = host.game.mode.stats().unwrap();
        let table = r.last_match.clone().expect("a match's stats");
        assert_eq!(table.winner, Some(0));
        let line = |n: &str| table.lines.iter().find(|l| l.name == n).unwrap().clone();
        let (ann, cy, bob) = (line("Ann"), line("Cy"), line("Bob"));
        assert_eq!((ann.k, ann.dg, cy.st), (4, hurt, 3));
        assert_eq!((bob.d, bob.dt), (2, 600));
        for p in &l.pilots {
            assert_eq!(p.game.mode.score_line(), None);
            let mine = p.game.mode.stats().unwrap();
            assert_eq!(mine.last_match.as_ref(), Some(&table));
            assert_eq!(mine.last_round, r.last_round);
            assert_eq!(mine.this_match, None);
            assert!(p.game.mode_out.contains(&modes::Out::MatchWon { team: 0 }));
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Everybody's game shows the same Team versus match as the host's.
    fn versus_agree(l: &Lan) {
        let host = l.host.0.borrow();
        let real = host.game.mode.versus().unwrap();
        for p in &l.pilots {
            let v = p.game.mode.versus().unwrap();
            assert_eq!(v.score(), real.score());
            // (The clock may be a second apart.)
            let some = |v: &modes::versus::Versus| v.board().map(|[a, b, _]| [a, b]);
            assert_eq!(some(v), some(real));
            for q in host.game.world.players.iter().filter(|q| !q.left) {
                let here = p.session.anyone(q.id, &p.game).unwrap();
                let me = p.game.world.players[here as usize];
                let name = host.game.player_name(q.id);
                assert_eq!(
                    (q.kind, q.frequency, q.spectating),
                    (me.kind, me.frequency, me.spectating),
                    "{name} as {} sees him",
                    p.session.welcome.name
                );
            }
        }
    }

    /// Two people and two bots; a third one takes a bot's seat, one goes home
    /// and comes back; the match and all its numbers are written down.
    fn versus(delay: u32, loss: u32, jitter: u32) {
        let mut l = Lan::zone("versus", delay, loss, jitter);
        l.host.0.borrow_mut().game.mode.versus_mut().unwrap().rules = modes::versus::VersusRules {
            size: 2,
            lives: 2,
            bots_after: 4,
            ready: 20,
            ..Default::default()
        };
        for (i, name) in ["Ann", "Bob"].iter().enumerate() {
            l.join(name, 10 * i as u32);
        }
        let slow = 4 * delay + 4 * jitter + 60;
        l.host.0.borrow_mut().game.set_crowns(delay == 0);
        l.run(slow, &[]);
        let ask = |l: &mut Lan, i: usize, t: &str| {
            assert!(l.pilots[i].game.mode_command(t));
            l.run(slow, &[]);
        };
        let heard = |l: &Lan, i: usize, t: &str| {
            let all = &l.pilots[i].chat.messages;
            all.iter().any(|m| m.text.contains(t))
        };
        let on = |l: &Lan| {
            let h = l.host.0.borrow();
            h.game.mode.versus().unwrap().bot_view().playing
        };
        let lives = |l: &Lan, i: usize| {
            let h = l.host.0.borrow();
            let v = h.game.mode.versus().unwrap().bot_view();
            v.lives.get(l.id(i) as usize).copied().unwrap_or(0)
        };
        ask(&mut l, 0, "?next");
        assert!(
            heard(&l, 0, "You wait for a match"),
            "{:?}",
            l.pilots[0].chat.messages
        );
        assert!(!heard(&l, 1, "You wait for a match"), "only he is told");
        ask(&mut l, 1, "?next");
        // Both show that they are ready.
        let turn = |i: u32| Input {
            left: i % 200 < 60,
            ..Input::NONE
        };
        for i in 0..4000 {
            l.tick(&[turn(i), turn(i + 100)]);
            if on(&l) {
                break;
            }
        }
        assert!(on(&l), "{:?}", l.pilots[0].chat.messages);
        l.run(slow, &[]);
        versus_agree(&l);
        let team = |l: &Lan, i: usize| l.pilots[i].game.player().frequency;
        assert_ne!(team(&l, 0), team(&l, 1), "bots share them evenly");
        assert_eq!(
            (lives(&l, 0), lives(&l, 1)),
            (2, 2),
            "{:?}",
            l.pilots[0]
                .chat
                .messages
                .iter()
                .map(|m| &m.text)
                .collect::<Vec<_>>()
        );
        // At their start spots, not where they flew before.
        let (a, b) = (l.pilots[0].game.ship(), l.pilots[1].game.ship());
        assert!((a.x - b.x).abs() + (a.y - b.y).abs() > 50 * 16_000);
        // His ship and team are the match's.
        l.pilots[0].game.change_ship(kind(3));
        l.run(slow, &[]);
        assert_eq!(l.pilots[0].game.kind(), kind(0));
        assert!(!l.pilots[0].game.may_change_team());
        let host_says = |l: &Lan, i: usize| {
            let h = l.host.0.borrow();
            let p = h.game.world.players[l.id(i) as usize];
            (p.kind, p.frequency, p.spectating)
        };
        let is = host_says(&l, 1);
        l.pilots[1].game.pick_ship(kind(4));
        l.run(2 * slow, &[]);
        assert_eq!((host_says(&l, 1), l.pilots[1].game.kind()), (is, kind(0)));
        // Somebody new watches, and takes a bot's seat.
        let cy = l.join("Cy", 5);
        l.run(slow, &[]);
        assert!(l.pilots[cy].game.spectating());
        assert!(heard(&l, cy, "A match is on"));
        ask(&mut l, cy, "?sub");
        for _ in 0..100 {
            if !l.pilots[cy].game.spectating() {
                break;
            }
            l.run(100, &[]);
        }
        l.run(slow, &[]);
        assert!(!l.pilots[cy].game.spectating());
        versus_agree(&l);
        assert!(lives(&l, cy) > 0);
        // Without the last bot: it would shoot.
        l.host
            .0
            .borrow_mut()
            .game
            .mode
            .versus_mut()
            .unwrap()
            .rules
            .bots = false;
        let bots: Vec<u16> = {
            let h = l.host.0.borrow();
            h.game.bots.ids()
        };
        l.host.0.borrow_mut().game.world.outside(|w| {
            for b in bots {
                w.kill(b as usize, b);
            }
        });
        l.run(slow, &[]);
        // Bob goes home; his seat waits for him.
        let left = lives(&l, 1);
        l.pilots.remove(1);
        // (Until his connection is given up.)
        l.run(3100, &[]);
        let bob = l.join("Bob", 40);
        l.run(slow, &[]);
        assert!(l.pilots[bob].game.spectating());
        assert!(
            heard(&l, bob, "Your seat waits"),
            "{:?}",
            l.pilots[0]
                .chat
                .messages
                .iter()
                .map(|m| &m.text)
                .collect::<Vec<_>>()
        );
        ask(&mut l, bob, "?return");
        l.run(slow, &[]);
        assert!(!l.pilots[bob].game.spectating());
        assert_eq!(lives(&l, bob), left);
        versus_agree(&l);
        // Ann beats all enemies there are.
        let ann = l.id(0);
        for _ in 0..12 {
            if !on(&l) {
                break;
            }
            for i in 1..l.pilots.len() {
                let p = *l.pilots[i].game.player();
                if p.frequency != team(&l, 0) && p.in_game && !p.is_dead() {
                    let here = l.pilots[i].session.here(ann).unwrap();
                    let g = &mut l.pilots[i].game;
                    let me = g.me as usize;
                    g.world.outside(|w| w.kill(me, here));
                }
            }
            let (f, bots) = (team(&l, 0), l.host.0.borrow().game.bots.ids());
            l.host.0.borrow_mut().game.world.outside(|w| {
                for b in bots {
                    if w.players[b as usize].frequency != f {
                        w.kill(b as usize, ann);
                    }
                }
            });
            l.run(700, &[]);
        }
        assert!(!on(&l));
        versus_agree(&l);
        l.run(700 + slow, &[]);
        for p in &l.pilots {
            assert!(!p.game.spectating(), "everybody flies again");
            assert!(p
                .game
                .mode_out
                .iter()
                .any(|o| matches!(o, modes::Out::MatchWon { .. })));
        }
        versus_agree(&l);
        let host = l.host.0.borrow();
        let table = host
            .game
            .mode
            .versus()
            .unwrap()
            .stats
            .last_match
            .clone()
            .unwrap();
        drop(host);
        for p in &l.pilots {
            let mine = &p.game.mode.versus().unwrap().stats;
            let same = |t: &modes::versus_stats::Table| {
                t.lines
                    .iter()
                    .map(|l| (l.name.clone(), l.numbers()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(same(mine.last_match.as_ref().unwrap()), same(&table));
        }
        let v = l.records(0);
        let n = |who: &str, n| of(&v, who).stats.get(n);
        assert_eq!(n("Ann", Number::TvMatchesWon), 1);
        assert_eq!(n("Ann", Number::TvAlive), 1);
        assert_eq!(n("Bob", Number::TvMatchesLost), 1);
        assert_eq!(n("Bob", Number::TvOut), 1);
        assert_eq!(n("Bob", Number::TvLeft), 1);
        assert_eq!(n("Cy", Number::TvSubbed), 1);
        // Ann killed people: what she won, they lost.
        let sum = |x| ["Ann", "Bob", "Cy"].iter().map(|w| n(w, x)).sum::<u64>();
        assert!(n("Ann", Number::TvRatingWon) >= 20);
        assert_eq!(sum(Number::TvRatingWon), sum(Number::TvRatingLost));
        assert_eq!(sum(Number::TvRatedKills), sum(Number::TvRatedDeaths));
        let rating = 1500 + n("Ann", Number::TvRatingWon);
        // It is hers still when she comes again another time.
        l.pilots.remove(0);
        l.run(3100, &[]);
        let again = l.join("Ann", 9);
        l.run(slow, &[]);
        ask(&mut l, again, "?rating");
        assert!(
            heard(&l, again, &format!("rating is {rating},")),
            "{rating} {:?}",
            l.pilots[again].chat.messages.last().map(|m| &m.text)
        );
        ask(&mut l, 0, "?rating ann");
        assert!(heard(&l, 0, &format!("rating is {rating},")));
        assert!(n("Ann", Number::TvKills) >= 2);
        assert_eq!(n("Ann", Number::KingRounds) > 0, delay == 0);
        let m = v.matches.iter().find(|m| m.kind == "Team versus").unwrap();
        assert!(m
            .result
            .starts_with(&format!("Freq {} won", table.winner.unwrap())));
    }

    #[test]
    fn a_team_versus_match() {
        versus(0, 0, 0);
    }

    #[test]
    fn a_team_versus_match_over_a_bad_connection() {
        versus(8, 5, 4);
    }

    use modes::wasp::game::{Phase, PodView, Role, View as WaspView};
    use modes::wasp::stats::Stat;

    /// Everybody's game shows the same Killer Wasp match as the host's.
    fn wasps_agree(l: &Lan) {
        let host = l.host.0.borrow();
        let real = host.game.mode.wasp().unwrap().view();
        for (i, p) in l.pilots.iter().enumerate() {
            let v = p.game.mode.wasp().unwrap().view();
            let here = |id: u16| p.session.anyone(id, &p.game);
            let same = |a: Option<u16>, b: Option<u16>| assert_eq!(a.and_then(here), b, "{i}");
            assert_eq!((v.lives, v.rounds), (real.lives, real.rounds), "{i}");
            assert_eq!(v.filled, real.filled, "{i}");
            assert_eq!(
                std::mem::discriminant(&v.phase),
                std::mem::discriminant(&real.phase)
            );
            let (a, b) = (real.freighter.unwrap(), v.freighter.unwrap());
            assert!(a.along.abs_diff(b.along) < 12, "{} {}", a.along, b.along);
            for f in 0..2 {
                same(a.dock[f], b.dock[f]);
                for (a, b) in real.seats[f].iter().zip(&v.seats[f]) {
                    same(*a, *b);
                }
            }
            for (a, b) in real.stations.iter().zip(&v.stations) {
                assert_eq!(a.owner, b.owner);
                same(a.inside.map(|x| x.player), b.inside.map(|x| x.player));
            }
            for (a, b) in real.pods.iter().zip(&v.pods) {
                match (*a, *b) {
                    (PodView::Carried(a), PodView::Carried(b)) => same(Some(a), Some(b)),
                    (PodView::Flying(..), PodView::Flying(..)) => {}
                    (a, b) => assert_eq!(a, b),
                }
            }
            for q in host.game.world.players.iter().filter(|q| !q.left) {
                let me = here(q.id).unwrap() as usize;
                assert_eq!(real.roles[q.id as usize], v.roles[me], "{i}");
                assert_eq!(
                    q.kind,
                    p.game.world.players[me].kind,
                    "{i}: {} {} of {}",
                    q.id,
                    q.in_game,
                    host.game.player_name(q.id)
                );
                let shield = |w: &sim::world::World, id| w.duty(id).map_or(0, |d| d.shield);
                assert_eq!(
                    shield(&host.game.world, q.id),
                    shield(&p.game.world, me as u16)
                );
            }
        }
    }

    /// A table without the ids, which each computer has its own of.
    fn whose(t: &modes::wasp::stats::Table) -> modes::wasp::stats::Table {
        let mut t = t.clone();
        t.lines.iter_mut().for_each(|l| l.id = 0);
        t
    }

    fn wasp_view(l: &Lan) -> WaspView {
        l.host.0.borrow().game.mode.wasp().unwrap().view()
    }

    fn killer_wasp(delay: u32, loss: u32, jitter: u32) {
        let d = testzone::folder(&format!("wasp{delay}"));
        testzone::build_wasp(&d);
        let zone = Zone::own(testzone::shared_wasp(&d)).unwrap();
        let mut l = Lan::arena(zone, 0, delay, loss, jitter);
        for (i, name) in ["Ann", "Bob", "Cy", "Di"].iter().enumerate() {
            l.join(name, 10 * i as u32);
        }
        let slow = 4 * delay + 4 * jitter + 60;
        // (With crowns beside it, where the line is good.)
        l.host.0.borrow_mut().game.set_crowns(delay == 0);
        l.run(200, &[]);
        let say = |l: &mut Lan, i: usize, text: &str| {
            let line = Sent {
                kind: Kind::Public,
                to: None,
                text: text.into(),
            };
            let p = &mut l.pilots[i];
            p.session.say(&line, None, &p.game);
        };
        say(&mut l, 1, ".startkw");
        l.run(slow, &[]);
        assert!(matches!(wasp_view(&l).phase, Phase::Choosing(_)));
        wasps_agree(&l);
        // Ann and Bob are queens.
        for (i, seat) in ["0 0", "1 0", "0 1", "1 1"].iter().enumerate() {
            say(&mut l, i, &format!(".kwpick {seat}"));
            l.run(slow, &[]);
        }
        wasps_agree(&l);
        let wait = |l: &mut Lan, most: u32, what: &str, f: &dyn Fn(&WaspView) -> bool| {
            let since = l.now;
            while !f(&wasp_view(l)) {
                l.tick(&[]);
                assert!(l.now < since + most, "never: {what}");
            }
        };
        wait(&mut l, 1000, "countdown", &|v| {
            matches!(v.phase, Phase::Countdown(..))
        });
        l.run(slow, &[]);
        let layout = {
            let h = l.host.0.borrow();
            h.game.mode.wasp().unwrap().layout().unwrap().clone()
        };
        // Bob is shut in his first pod, on every screen.
        let near = |l: &Lan, i: usize, t: (i64, i64), far: i64| {
            let s = l.pilots[i].game.ship();
            let off = |a: i64, b: i64| (a.div_euclid(UNITS_PER_TILE) - b).abs();
            assert!(off(s.x, t.0) <= far && off(s.y, t.1) <= far, "{i} {t:?}");
        };
        near(&l, 0, layout.pods[0][0].seat, 0);
        near(&l, 1, layout.pods[1][0].seat, 0);
        assert!(l.pilots[1].game.world.duty(1).is_some() || l.pilots[1].game.me != 1);
        wait(&mut l, 1500, "round", &|v| {
            matches!(v.phase, Phase::Playing(_))
        });
        l.run(slow, &[]);
        wasps_agree(&l);
        for (i, k) in [(0, 8), (1, 8), (2, 2), (3, 2)] {
            assert_eq!(l.pilots[i].game.kind().index(), k, "{i}");
        }

        // Cy fetches a pod, throws it, fetches another and takes it home.
        let pods: Vec<(i64, i64)> = (wasp_view(&l).pods.iter())
            .filter_map(|p| match *p {
                PodView::Lying(x, y) => Some((x / UNITS_PER_TILE, y / UNITS_PER_TILE)),
                _ => None,
            })
            .collect();
        let carried = |v: &WaspView| v.pods.iter().any(|p| matches!(p, PodView::Carried(_)));
        l.put(2, pods[0].0, pods[0].1);
        wait(&mut l, slow, "a pod is taken", &carried);
        l.run(slow, &[]);
        wasps_agree(&l);
        let fire = Input {
            bullet: true,
            ..Input::NONE
        };
        let none = Input::NONE;
        l.run(3, &[none, none, fire]);
        l.run(slow, &[]);
        assert!(!carried(&wasp_view(&l)), "thrown");
        l.put(2, pods[8].0, pods[8].1);
        wait(&mut l, slow, "another pod is taken", &carried);
        let bay = layout.bays[0][5][0];
        l.put(2, bay.0, bay.1);
        wait(&mut l, slow, "a bay is filled", &|v| v.filled[0][5]);
        l.run(slow, &[]);
        wasps_agree(&l);

        // He pushes the freighter, and lets go.
        let dock = |l: &Lan, f: usize| {
            let h = l.host.0.borrow();
            let (x, y) = h.game.mode.wasp().unwrap().docks().unwrap()[f];
            (x / UNITS_PER_TILE, y / UNITS_PER_TILE)
        };
        let at = dock(&l, 0);
        l.put(2, at.0, at.1);
        wait(&mut l, slow, "docked", &|v| {
            v.freighter.unwrap().dock[0].is_some()
        });
        l.run(400 + slow, &[]);
        wasps_agree(&l);
        near(&l, 2, dock(&l, 0), 1);
        assert!(wasp_view(&l).freighter.unwrap().along < 480);
        // Di blocks him and burns up.
        let at = dock(&l, 1);
        l.put(3, at.0, at.1);
        wait(&mut l, slow, "blocked", &|v| {
            v.freighter.unwrap().heat[1] > 0
        });
        l.run(slow, &[]);
        assert!(l.pilots[3].game.player().in_game && !l.pilots[3].game.player().is_dead());
        l.run(460 + slow, &[]);
        assert!(l.pilots[3].game.player().is_dead() || l.pilots[3].game.player().losses > 0);
        l.run(3, &[none, none, fire]);
        l.run(slow, &[]);
        assert_eq!(wasp_view(&l).freighter.unwrap().dock[0], None, "let go");
        let v = l.pilots[2].game.ship();
        assert!(v.vx != 0, "and pushed off");
        wasps_agree(&l);

        // Ann claims a station; Cy comes out of it with a mace.
        let s = &layout.stations[2];
        let middle = {
            let t = &s.sides[1].1;
            t[0]
        };
        l.put(0, middle.0, middle.1);
        wait(&mut l, slow, "claimed", &|v| v.stations[2].owner == Some(0));
        l.put(0, 512, 500);
        l.put(2, pods[16].0, pods[16].1);
        wait(&mut l, slow, "a third pod", &carried);
        let c = wasp_view(&l).stations[2];
        l.put(2, c.x / UNITS_PER_TILE, c.y / UNITS_PER_TILE);
        wait(&mut l, slow, "inside", &|v| v.stations[2].inside.is_some());
        l.run(delay + jitter + 4, &[]);
        let right = Input {
            right: true,
            ..Input::NONE
        };
        l.run(3, &[none, none, right]);
        l.run(300 + slow, &[]);
        wasps_agree(&l);
        let warrior = Role::Warrior(modes::wasp::scan::Upgrade::Mace);
        assert_eq!(l.pilots[2].game.kind(), sim::settings::ShipKind::Javelin);
        assert!(wasp_view(&l).roles.contains(&warrior));

        // His mace kills Di, and Ann's dash Bob, on everybody's screen.
        l.run(400, &[]);
        let deaths = |l: &Lan, i: usize| l.pilots[i].game.player().losses;
        let _ = deaths;
        let spot = (505, 500);
        for (by, who, lives) in [(2, 3, 3), (0, 1, 2)] {
            l.put(by, spot.0, spot.1);
            l.put(who, spot.0 + if by == 0 { 5 } else { 2 }, spot.1);
            for i in [by, who] {
                let g = &mut l.pilots[i].game;
                let me = g.me;
                g.world.players[me as usize].ship.rotation = 10_000;
                g.world.duty_mut(me).unwrap().protected = false;
            }
            l.run(slow, &[]);
            let mut keys = [none; 4];
            keys[by] = fire;
            l.run(2, &keys);
            l.run(slow, &[]);
            assert!(l.pilots[who].game.player().is_dead(), "{by} hits {who}");
            assert_eq!(wasp_view(&l).lives, [3, lives]);
            let her = l.pilots[who].session.welcome.id;
            for i in (0..4).filter(|&i| i != who) {
                let here = l.pilots[i].session.here(her).unwrap();
                assert!(l.pilots[i].game.world.players[here as usize].is_dead());
            }
            wasps_agree(&l);
        }
        // Bob's screen waits at his next pod, and he comes out of it.
        l.run(80, &[]);
        let seat = layout.pods[1][1].seat;
        let v = l.pilots[1].game.view_ship();
        assert_eq!((v.x / UNITS_PER_TILE, v.y / UNITS_PER_TILE), seat);
        l.run(280, &[]);
        assert!(!l.pilots[1].game.player().is_dead());
        near(&l, 1, seat, 1);
        assert!(
            l.pilots[1]
                .game
                .world
                .duty(l.pilots[1].game.me)
                .unwrap()
                .protected
        );

        // A shield takes Ann's dash; she is thrown back.
        l.run(400, &[]);
        {
            let mut h = l.host.0.borrow_mut();
            let id = l.pilots[3].session.welcome.id;
            let g = &mut h.game;
            g.mode.wasp_mut().unwrap().give_shield(&mut g.world, id);
        }
        l.run(slow, &[]);
        wasps_agree(&l);
        l.put(0, spot.0, spot.1);
        l.put(3, spot.0 + 5, spot.1);
        for (i, way) in [(0, 10_000), (3, 30_000)] {
            let g = &mut l.pilots[i].game;
            let me = g.me;
            g.world.players[me as usize].ship.rotation = way;
            g.world.duty_mut(me).unwrap().protected = false;
        }
        l.run(slow, &[]);
        l.run(2, &[fire]);
        l.run(slow, &[]);
        assert!(!l.pilots[3].game.player().is_dead());
        let di = &l.pilots[3].game;
        assert_eq!(di.world.duty(di.me).unwrap().shield, 3);
        let x = l.pilots[0].game.ship().x / UNITS_PER_TILE;
        assert!(x < spot.0 + 5, "{x}");
        wasps_agree(&l);

        // Bob dies until the match is over.
        for round in 1..=2 {
            wait(&mut l, 2000, "a round", &|v| {
                matches!(v.phase, Phase::Playing(_))
            });
            l.run(slow, &[]);
            while wasp_view(&l).rounds[0] < round {
                let ann = l.pilots[1].session.here(0).unwrap();
                let g = &mut l.pilots[1].game;
                let me = g.me;
                if !g.player().is_dead() && g.player().in_game {
                    g.world.outside(|w| w.kill(me as usize, ann));
                }
                l.run(20, &[]);
                assert!(l.now < 60_000);
            }
        }
        l.run(slow, &[]);
        assert!(matches!(wasp_view(&l).phase, Phase::Idle));
        let v = l.records(1);
        let n = |name: &str, n| of(&v, name).stats.get(n);
        assert_eq!(
            (n("Ann", Number::MatchesWon), n("Bob", Number::MatchesLost)),
            (1, 1)
        );
        // The record has the same numbers as the window.
        for (name, what, much) in [
            ("Ann", Number::KwMatchesWon, 1),
            ("Ann", Number::KwWonQueen, 2),
            ("Ann", Number::KwDecidedQueen, 2),
            ("Ann", Number::KwMatchesDecided, 1),
            ("Ann", Number::KwKilledQueens, 6),
            ("Ann", Number::KwAsQueen, 2),
            ("Bob", Number::KwLostQueen, 2),
            ("Bob", Number::KwDeathsQueen, 6),
            ("Cy", Number::KwDelivered, 1),
            ("Di", Number::KwBlocks, 1),
            ("Di", Number::KingRounds, u64::from(delay == 0)),
        ] {
            assert_eq!(n(name, what), much, "{name} {what:?}");
        }
        let m = l.a_match(0, v.matches[0].number);
        assert_eq!(m.head.kind, "Killer Wasp");
        let told = |t: &str| m.story.iter().any(|s| s.1.contains(t));
        assert!(told("(last queen kill: Ann)"), "{:?}", m.story);
        assert_eq!(m.head.result, "Orange won 2 - 0");
        let host = l.host.0.borrow();
        let table = host.game.mode.wasp().unwrap().stats.last_match.clone();
        let table = table.expect("a match's stats");
        let line = |n: &str| table.lines.iter().find(|l| l.name == n).unwrap().clone();
        assert_eq!(
            (line("Ann").get(Stat::KilledQueens), line("Bob").deaths()),
            (6, 6)
        );
        assert_eq!((line("Cy").pods(), line("Cy").upgrades()), (1, 1));
        assert_eq!((line("Cy").kills(), line("Di").get(Stat::Blocks)), (1, 1));
        // (While he is blocked he doesn't push.)
        assert!(line("Cy").get(Stat::PushTime) > 500 && line("Ann").get(Stat::Claims) == 1);
        for p in &l.pilots {
            let mine = &p.game.mode.wasp().unwrap().stats;
            assert_eq!(whose(mine.last_match.as_ref().unwrap()), whose(&table));
            assert!(p.game.mode_out.contains(&modes::Out::MatchWon { team: 0 }));
        }
        drop(host);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Bots on the host: a friend takes a bot's place, before the match and in
    /// the middle of it, and a bot comes back when he goes.
    #[test]
    fn killer_wasp_with_bots() {
        let d = testzone::folder("waspbots");
        testzone::build_wasp(&d);
        let zone = Zone::own(testzone::shared_wasp(&d)).unwrap();
        let mut l = Lan::arena(zone, 0, 6, 2, 3);
        {
            let mut h = l.host.0.borrow_mut();
            let set = (bots::set::builtin_sets().into_iter())
                .find(|s| s.name == bots::set::KILLER_WASP_SET)
                .unwrap();
            h.game.bots.lineup.load(&set);
            h.game.bots.lineup.deploy_all = true;
        }
        l.join("Ann", 1);
        l.run(4000, &[]);
        let teams = |l: &Lan| {
            let h = l.host.0.borrow();
            let on = |f: u16| {
                (h.game.world.players.iter())
                    .filter(|p| !p.left && !p.spectating && p.frequency == f)
                    .count()
            };
            [on(0), on(1)]
        };
        assert_eq!(teams(&l), [5, 5]);
        l.join("Bob", 2);
        l.run(100, &[]);
        assert!(l.pilots[1].game.player().frequency < 2);
        assert_eq!(teams(&l), [5, 5], "a bot made room");
        wasps_agree(&l);
        let line = Sent {
            kind: Kind::Public,
            to: None,
            text: ".startkw".into(),
        };
        let p = &mut l.pilots[0];
        p.session.say(&line, None, &p.game);
        l.run(100, &[]);
        // Hurt as she is, she may watch and come back (nowhere else: the other
        // modes ask for full energy).
        for watching in [true, false] {
            let g = &mut l.pilots[0].game;
            let me = g.me as usize;
            g.world.players[me].ship.energy = 1;
            g.toggle_spectate();
            assert_eq!(g.spectating(), watching);
            l.run(100, &[]);
        }
        for p in &mut l.pilots {
            let me = p.game.me as usize;
            p.game.world.players[me].ship.energy = 1;
        }
        // Ann wants to be Blue's queen, Bob to push for Orange.
        l.pilots[0].session.command(".kwpick 1 0");
        l.pilots[1].session.command(".kwpick 0 3");
        let since = l.now;
        while !matches!(wasp_view(&l).phase, Phase::Playing(_)) {
            l.tick(&[]);
            assert!(l.now < since + 4000);
        }
        l.run(100, &[]);
        assert_eq!(teams(&l), [5, 5]);
        wasps_agree(&l);
        let v = wasp_view(&l);
        assert_eq!(v.seats[1][0], Some(l.id(0)), "Ann is the queen");
        assert_eq!(v.seats[0][3], Some(l.id(1)));
        assert!(v.seats.iter().flatten().all(Option::is_some));
        assert_eq!(l.pilots[0].game.kind().index(), 8);
        // Cy comes into the round.
        l.join("Cy", 3);
        l.run(200, &[]);
        assert_eq!(teams(&l), [5, 5]);
        let cy = l.id(2);
        let watches = |l: &Lan| l.pilots[2].game.player().spectating;
        assert!(watches(&l), "he watches until he joins");
        assert!(!wasp_view(&l).seats.iter().flatten().any(|s| *s == Some(cy)));
        // F11 doesn't bring him in: it asks which role.
        l.pilots[2].game.toggle_spectate();
        assert!(watches(&l) && l.pilots[2].game.wants_role);
        // A person's place isn't to be had; the bot queen's is, at once.
        l.pilots[2].session.command(".kwjoin 0 3");
        l.run(60, &[]);
        assert!(watches(&l));
        let bot = wasp_view(&l).seats[0][0].unwrap();
        for p in &l.pilots {
            let v = p.game.mode.wasp().unwrap().view();
            assert!(v.bots.contains(&v.seats[0][0].unwrap()));
        }
        l.pilots[2].session.command(".kwjoin 0 0");
        l.run(20, &[]);
        assert!(!watches(&l), "in play at once");
        l.run(10, &[]);
        let v = wasp_view(&l);
        assert_eq!(v.seats[0][0], Some(cy));
        assert_ne!(cy, bot);
        assert_eq!(l.pilots[2].game.kind().index(), 8);
        assert_eq!(l.pilots[2].game.player().frequency, 0);
        // Just outside the first pod, on his screen and for the others.
        let (px, py) = (v.nests[0][0].x, v.nests[0][0].y);
        let s = *l.pilots[2].game.ship();
        assert!(
            (s.x - px).abs() < 16_000 * 3 && (py + 16_000 * 4..py + 16_000 * 13).contains(&s.y),
            "{s:?} {px} {py}"
        );
        let h = l.host.0.borrow().game.world.players[cy as usize].ship;
        assert!((h.x - s.x).abs() + (h.y - s.y).abs() < 16_000 * 4);
        l.run(100, &[]);
        assert_eq!(teams(&l), [5, 5]);
        wasps_agree(&l);
        // The queen's computer goes; the round goes on with another one.
        let ann = l.pilots.remove(0);
        drop(ann);
        l.run(4000, &[]);
        assert_eq!(teams(&l), [5, 5]);
        // A match among them all, to its end.
        let since = l.now;
        while wasp_view(&l).phase != Phase::Idle {
            l.run(100, &[]);
            assert!(l.now < since + 400_000, "{:?}", wasp_view(&l).phase);
        }
        l.run(100, &[]);
        wasps_agree(&l);
        for p in &l.pilots {
            let mine = &p.game.mode.wasp().unwrap().stats;
            let host = l.host.0.borrow();
            let real = &host.game.mode.wasp().unwrap().stats;
            let t = mine.last_match.as_ref().unwrap();
            assert_eq!(whose(t), whose(real.last_match.as_ref().unwrap()));
            assert!(t.lines.iter().any(|l| l.name == "Ann" && l.left));
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_killer_wasp_match() {
        killer_wasp(2, 0, 0);
    }

    #[test]
    fn a_killer_wasp_match_over_a_bad_connection() {
        killer_wasp(9, 5, 4);
    }

    /// Bob dies while the order to go into the base is on its way to him.
    #[test]
    fn dying_as_the_round_starts_loses_nothing() {
        for early in [0, 1, 3, 30] {
            let d = testzone::folder(&format!("early{early}"));
            testzone::build(&d);
            let zone = Zone::own(testzone::shared(&d)).unwrap();
            let mut l = Lan::arena(zone, 0, 4, 0, 0);
            l.join("Ann", 1);
            l.join("Bob", 2);
            l.run(200, &[]);
            assert!(l.host.0.borrow_mut().game.mode_command_of(0, ".startbd"));
            l.run(1000 - early, &[]);
            let ann = l.pilots[1].session.here(0).unwrap();
            let g = &mut l.pilots[1].game;
            let me = g.me as usize;
            g.world.outside(|w| w.kill(me, ann));
            // Back, and warped in; nobody has a point.
            // (They come in one every three seconds.)
            l.run(3000, &[]);
            let host = l.host.0.borrow();
            let shown = host.game.mode.duel_shown().unwrap();
            assert_eq!((shown.phase, shown.score), (3, [0, 0]), "{early} early");
            let (x, y) = match &host.game.mode_info.kind {
                modes::ModeKind::BaseDuel(r) => r.bases[shown.base.unwrap() as usize].warp[1],
                _ => panic!(),
            };
            let s = l.pilots[1].game.ship();
            assert!((s.x / UNITS_PER_TILE - x).abs() < 20 && (s.y / UNITS_PER_TILE - y).abs() < 20);
            drop(host);
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_base_duel_match() {
        base_duel(0, 0, 0);
    }

    #[test]
    fn a_base_duel_match_over_a_bad_connection() {
        base_duel(15, 5, 6);
    }

    fn fly_together(delay: u32, loss: u32, jitter: u32) {
        let mut l = Lan::new(delay, loss, jitter);
        let a = l.join("Ann", 4_000_000_000);
        let b = l.join("Bob", 17);
        // Somewhere with room.
        for (i, x) in [(a, 300), (b, 310)] {
            let g = &mut l.pilots[i].game;
            let me = g.me;
            g.world.warp_to_tile(me, x, 300, false);
        }
        // (Until both have heard of each other, on a slow line too.)
        l.run(100 + 6 * delay, &[]);
        let turning = Input {
            forward: true,
            right: true,
            ..Input::NONE
        };
        let ahead = Input {
            forward: true,
            ..Input::NONE
        };
        // Flying about: never lost sight of.
        let mut worst = 0;
        for t in 0..300 {
            let keys = if t % 60 < 15 {
                [turning, ahead]
            } else {
                [ahead, turning]
            };
            l.tick(&keys);
            worst = worst.max(l.error(a, b)).max(l.error(b, a));
        }
        // Coasting: nothing left to guess.
        l.run(100, &[]);
        let (x, y) = (l.error(a, b), l.error(b, a));
        println!("delay {delay}: worst {worst} px flying, {x} and {y} px coasting");
        // (On a line that wavers, the clocks may be a tick or two apart.)
        let most = 2 + i64::from(jitter.div_ceil(3));
        assert!(x <= most && y <= most, "{x} and {y} pixels off");
        assert!(worst <= 40, "{worst} pixels off while flying");
    }

    /// So a wormhole sends everybody round the same place (`SwitchTime`).
    #[test]
    fn everybody_has_the_same_clock() {
        for (delay, loss, jitter) in [(0, 0, 0), (15, 5, 6)] {
            let mut l = Lan::new(delay, loss, jitter);
            l.join("Ann", 4_000_000_000);
            l.join("Bob", 17);
            l.run(300, &[]);
            let host = l.host.0.borrow().game.world.shared_clock();
            for p in &l.pilots {
                let off = p.game.world.shared_clock().wrapping_sub(host) as i32;
                assert!(off.abs() <= 3 + jitter as i32, "{off} ticks off");
            }
        }
    }

    #[test]
    fn two_ships_see_each_other_fly() {
        fly_together(0, 0, 0);
    }

    #[test]
    fn also_over_a_bad_connection() {
        fly_together(15, 5, 4);
    }

    /// An SVS zone where `who` may change the bots.
    fn public(who: zones::rights::Who, most: u16) -> Lan {
        let l = Lan::new(2, 0, 0);
        let sets = bots::set::builtin_sets();
        let rule = zones::rights::Rule {
            who,
            sets: vec![sets[0].name.clone()],
            pilots: Vec::new(),
            most,
        };
        l.host
            .0
            .borrow_mut()
            .make_public(sets, rule, Box::new(|_, _| Ok(())));
        l
    }

    fn listed(l: &Lan) -> usize {
        l.host.0.borrow().game.bots.lineup.bots.len()
    }

    #[test]
    fn everybody_may_add_the_sets_the_owner_allows() {
        use net::msg::{BotAsk, BotRights};
        use zones::rights::Who;
        let (good, other) = {
            let s = bots::set::builtin_sets();
            (s[0].clone(), s[1].name.clone())
        };
        let n = good.bots.len();
        let add = || BotAsk::AddSet(good.name.to_uppercase());

        // The owner only.
        let mut l = public(Who::Staff, 20);
        let a = l.join("Ann", 1);
        l.run(20, &[]);
        assert_eq!(l.pilots[a].session.rights, BotRights::None);
        l.pilots[a].session.ask_bots(add());
        l.run(20, &[]);
        assert_eq!(listed(&l), 0);

        // Everybody.
        let mut l = public(Who::Everyone, (2 * n - 1) as u16);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        l.run(20, &[]);
        let some = BotRights::Some {
            sets: vec![good.name.clone()],
            most: (2 * n - 1) as u16,
        };
        assert_eq!(l.pilots[a].session.rights, some);
        l.pilots[a].session.ask_bots(BotAsk::AddSet(other));
        l.run(10, &[]);
        assert_eq!(listed(&l), 0, "not allowed");
        l.pilots[a].session.ask_bots(add());
        l.run(10, &[]);
        assert_eq!(listed(&l), n);
        // Too many; too soon; a spectator.
        l.pilots[b].session.ask_bots(add());
        l.run(10, &[]);
        assert_eq!(listed(&l), n, "too many");
        l.pilots[a].session.ask_bots(BotAsk::RemoveAll);
        l.run(10, &[]);
        assert_eq!(listed(&l), n, "too soon after his last");
        // (They come in one every three seconds.)
        l.run(3000, &[]);
        assert_eq!(l.pilots[a].session.bot_names(&l.pilots[a].game).len(), n);
        l.pilots[b].game.toggle_spectate();
        l.run(50, &[]);
        l.pilots[b].session.ask_bots(BotAsk::RemoveAll);
        l.run(10, &[]);
        assert_eq!(listed(&l), n, "he only watches");
        let name = l.pilots[a].session.bot_names(&l.pilots[a].game)[0].clone();
        l.pilots[a].session.ask_bots(BotAsk::Remove(name));
        l.run(20, &[]);
        assert_eq!(listed(&l), n - 1);
        // A whole line-up isn't his to send.
        let bots = orders::message(&Default::default(), Some);
        l.pilots[a]
            .session
            .send(true, &ToServer::Bots { order: 1, bots });
        l.run(20, &[]);
        assert_eq!(listed(&l), n - 1);
        // The rule changes under him.
        use server::arena::{Arena as _, BotOrder};
        let rule = zones::rights::Rule::default().text();
        l.host.0.borrow_mut().order(&BotOrder::Rule(rule)).unwrap();
        l.run(400, &[]);
        assert_eq!(l.pilots[a].session.rights, BotRights::None);
        l.pilots[a].session.ask_bots(BotAsk::RemoveAll);
        l.run(20, &[]);
        assert_eq!(listed(&l), n - 1);
        // As it started: no bots.
        assert!(!l.host.0.borrow().bots_now().as_started);
        l.host.0.borrow_mut().order(&BotOrder::Starting).unwrap();
        assert!(l.host.0.borrow().bots_now().as_started);
        l.run(200, &[]);
        assert_eq!(l.pilots[a].session.bot_names(&l.pilots[a].game).len(), 0);
    }

    /// Made an owner while he is inside, he has Zone Admin's bots as a LAN
    /// host has; two at once see each other's changes; and it can end.
    #[test]
    fn owners_change_the_bots_like_a_host() {
        use server::arena::Arena as _;
        let mut l = public(zones::rights::Who::Staff, 20);
        let (a, b) = (l.join("Ann", 1), l.join("Bob", 2));
        l.run(20, &[]);
        for i in [a, b] {
            let id = l.id(i);
            l.host.0.borrow_mut().set_host(id, true);
        }
        l.run(20, &[]);
        assert!(l.pilots[a].session.welcome.host && l.pilots[b].session.welcome.host);
        let sets = bots::set::builtin_sets();
        l.pilots[a].game.bots.lineup.add_set(&sets[0]);
        l.pilots[a].game.bots.lineup.deploy_all = true;
        l.run(30, &[]);
        assert_eq!(listed(&l), sets[0].bots.len());
        assert_eq!(
            l.pilots[b].game.bots.lineup.bots.len(),
            sets[0].bots.len(),
            "the other owner sees them"
        );
        l.pilots[b].game.bots.lineup.bots.pop();
        l.run(30, &[]);
        assert_eq!(listed(&l), sets[0].bots.len() - 1);
        assert_eq!(
            l.pilots[a].game.bots.lineup.bots.len(),
            sets[0].bots.len() - 1
        );
        let id = l.id(a);
        l.host.0.borrow_mut().set_host(id, false);
        l.run(20, &[]);
        assert!(!l.pilots[a].session.welcome.host);
        assert!(l.pilots[a].game.bots.lineup.bots.is_empty());
        l.pilots[a].game.bots.lineup.add_set(&sets[0]);
        l.run(30, &[]);
        assert_eq!(listed(&l), sets[0].bots.len() - 1, "his orders are over");
    }

    /// Who owns a public zone changes while people play, and there may be
    /// several: the record says so, and no game takes that for a lie.
    #[test]
    fn owners_come_and_go_and_nobody_is_accused() {
        use net::control::Order;
        let mut l = public(zones::rights::Who::Everyone, 20);
        let (line, wire) = server::control::wire();
        l.room.obey(wire);
        l.checks = true;
        for (i, n) in ["Ann", "Bob", "Cy"].iter().enumerate() {
            l.join(n, i as u32);
        }
        let mut rng = net::memory::Rng(5);
        let mut most = 0;
        for i in 0..60 {
            let player = l.id(rng.below(3) as usize);
            let is = i % 20 < 10 || rng.below(2) == 0;
            let o = Order::Owner {
                arena: 0,
                player,
                name: l.pilots[(0..3).find(|i| l.id(*i) == player).unwrap()]
                    .session
                    .welcome
                    .name
                    .clone(),
                is,
            };
            line.orders.send((1, o)).unwrap();
            l.run(100 + rng.below(200), &[]);
            let (g, by) = (&mut l.pilots[i % 3].game, (i as u16 + 1) % 3);
            let me = g.me as usize;
            if g.world.players[me].in_game && !g.world.players[me].is_dead() {
                g.world.outside(|w| w.kill(me, by));
            }
            let owners = l.pilots.iter().filter(|p| p.session.welcome.host);
            most = most.max(owners.count());
        }
        l.run(7000, &[]);
        assert!(most > 1, "{:?}", line.shown.lock().unwrap().no);
        for i in 0..3 {
            assert_eq!(l.faults(i), Vec::<String>::new());
        }
    }

    /// Sixty people at it all the time: the limit holds, and the arena goes
    /// on in time.
    #[test]
    fn a_crowd_changing_bots_does_no_harm() {
        use net::msg::BotAsk;
        use server::arena::Arena as _;
        let sets = bots::set::builtin_sets();
        let l = public(zones::rights::Who::Everyone, 20);
        let mut h = l.host.0.borrow_mut();
        let ids: Vec<u16> = (0..60)
            .map(|i| h.enter(&format!("P{i}"), 0, false).0)
            .collect();
        let mut worst = std::time::Duration::ZERO;
        for now in 1..3000u32 {
            let t = std::time::Instant::now();
            for id in &ids {
                let ask = if now / 300 % 2 == 0 {
                    BotAsk::AddSet(sets[0].name.clone())
                } else {
                    BotAsk::RemoveAll
                };
                h.hear(*id, &ToServer::AskBots(ask), now);
            }
            h.tick(now);
            h.take_out();
            h.take_log();
            worst = worst.max(t.elapsed());
            assert!(h.game.bots.lineup.bots.len() <= 20);
        }
        println!("the longest tick took {worst:?}");
        #[cfg(not(debug_assertions))]
        assert!(worst < std::time::Duration::from_millis(100), "{worst:?}");
    }

    /// Everything over the internet's distances: 50, 100 and 200 ms each
    /// way, one message in twenty lost, some overtaking others.
    const FAR: [(u32, u32, u32); 3] = [(5, 5, 3), (10, 5, 3), (20, 5, 3)];

    #[test]
    fn far_ships_agree() {
        for (delay, loss, jitter) in FAR {
            fly_together(delay, loss, jitter);
        }
    }

    #[test]
    fn far_kills_count_once() {
        for (delay, loss, jitter) in FAR {
            duel(delay, loss, jitter);
        }
    }

    #[test]
    fn far_bots_come_and_go() {
        for (delay, loss, jitter) in FAR {
            deploys_bots(delay, loss, jitter);
        }
    }

    #[test]
    fn a_far_trench_round() {
        for (delay, loss, jitter) in FAR {
            trench(delay, loss, jitter);
        }
    }

    #[test]
    fn a_far_base_duel_match() {
        for (delay, loss, jitter) in FAR {
            base_duel(delay, loss, jitter);
        }
    }

    /// What one sees of another's ship: how far it is from where he has it,
    /// and that it flies there rather than jumps.
    #[test]
    fn far_ships_fly_smoothly() {
        for (delay, loss, jitter) in FAR {
            let mut l = Lan::new(delay, loss, jitter);
            l.join("Ann", 7);
            l.join("Bob", 4_000_000);
            let (x, y) = l.open();
            l.put(1, x, y);
            l.put(0, x, y + 8);
            l.run(6 * delay + 200, &[]);
            let mut rng = net::memory::Rng(11);
            let mut keys = [Input::NONE; 2];
            let id = l.id(1);
            let at = |l: &Lan| {
                let g = &l.pilots[0].game;
                let p = &g.world.players[l.pilots[0].session.here(id).unwrap() as usize];
                (p.ship.x / UNITS_PER_PIXEL, p.ship.y / UNITS_PER_PIXEL)
            };
            let (mut errors, mut steps) = (Vec::new(), Vec::new());
            let mut was = at(&l);
            for t in 0..6000 {
                if t % 40 == 0 {
                    keys[1] = Input {
                        forward: rng.below(3) > 0,
                        left: rng.below(3) == 0,
                        right: rng.below(3) == 0,
                        ..Input::NONE
                    };
                }
                // Back to the middle before he meets a wall.
                if t % 400 == 399 {
                    l.put(1, x, y);
                    l.run(2 * delay + 60, &[]);
                    was = at(&l);
                }
                l.tick(&keys);
                let now = at(&l);
                steps.push((now.0 - was.0).abs().max((now.1 - was.1).abs()));
                errors.push(l.error(0, 1));
                was = now;
            }
            errors.sort_unstable();
            steps.sort_unstable();
            let part = |v: &[i64], p: usize| v[(v.len() - 1) * p / 100];
            println!(
                "{} ms: off by {} px mostly, {} at worst in 95 of 100, {} ever; step {} in 99 of 100, {} ever",
                delay * 10,
                part(&errors, 50),
                part(&errors, 95),
                errors.last().unwrap(),
                part(&steps, 99),
                steps.last().unwrap()
            );
            assert!(*steps.last().unwrap() < 64, "it jumps");
        }
    }

    #[test]
    fn names_ships_teams_and_leaving() {
        let mut l = Lan::new(1, 0, 0);
        let a = l.join("Ann", 5);
        let b = l.join("Bob", 900);
        l.run(150, &[]);
        let says =
            |l: &Lan, i: usize, t: &str| l.pilots[i].chat.messages.iter().any(|m| m.text == t);
        assert!(says(&l, a, "Bob entered arena"));
        assert!(!says(&l, b, "Ann entered arena"), "she was already here");
        let here = l.pilots[a].session.here(l.pilots[b].session.welcome.id);
        let here = here.unwrap() as usize;
        assert_eq!(l.pilots[a].game.player_name(here as u16), "Bob");
        assert_eq!(l.pilots[b].game.player_name(l.pilots[b].game.me), "Bob");
        assert_ne!(
            l.pilots[a].game.player().frequency,
            l.pilots[b].game.player().frequency
        );
        l.error(a, b);

        l.pilots[b].game.change_ship(ShipKind::Shark);
        l.run(60, &[]);
        let seen = |l: &Lan| l.pilots[a].game.world.players[here];
        assert_eq!(seen(&l).kind, ShipKind::Shark);
        assert!(l.error(a, b) <= 1);
        l.pilots[b].game.toggle_spectate();
        l.run(60, &[]);
        assert!(seen(&l).spectating && !seen(&l).in_game);
        l.pilots[b].game.toggle_spectate();
        l.run(60, &[]);
        assert!(l.error(a, b) <= 1);

        let line = |kind, to: Option<&str>| Sent {
            kind,
            to: to.map(str::to_owned),
            text: format!("{kind:?}"),
        };
        let p = &mut l.pilots[b];
        p.session.say(&line(Kind::Public, None), None, &p.game);
        p.session.say(&line(Kind::Team, None), None, &p.game);
        p.session
            .say(&line(Kind::Private, Some("ann")), None, &p.game);
        let nobody = p.session.say(&line(Kind::Private, None), None, &p.game);
        assert!(nobody.unwrap().contains("nobody got"));
        l.run(10, &[]);
        let heard: Vec<&str> = l.pilots[a]
            .chat
            .messages
            .iter()
            .filter(|m| m.sender == "Bob")
            .map(|m| m.text.as_str())
            .collect();
        assert_eq!(heard, ["Public", "Private"], "other team, nobody ticked");

        l.pilots.remove(b).session.leave();
        l.run(10, &[]);
        assert!(says(&l, a, "Bob left arena"));
        assert!(seen(&l).left);
        // Somebody new may take his place.
        l.join("Cy", 3);
        l.run(150, &[]);
        assert!(l.error(a, 1) <= 1);
    }

    #[test]
    fn a_position_overtaken_on_the_way_is_dropped() {
        let mut l = Lan::new(0, 0, 0);
        l.join("Ann", 5);
        l.join("Bob", 5);
        l.run(50, &[]);
        let time = l.now + 10;
        let p = &mut l.pilots[0];
        let mut hear = |time, x| {
            let at = Position {
                time,
                x,
                y: 5000,
                flash: true,
                ..Default::default()
            };
            let m = ToClient::Position { id: 1, at };
            p.session.hear(m, &mut p.game, &mut p.chat, 5);
            p.game.world.players[1].ship.x / UNITS_PER_PIXEL
        };
        assert_eq!(hear(time, 3000), 3000);
        assert_eq!(hear(time - 4, 100), 3000);
        assert_eq!(hear(time + 1, 3100), 3100);
    }

    #[test]
    fn the_end_is_told_in_words() {
        let mut l = Lan::new(0, 0, 0);
        l.join("Ann", 5);
        l.room.shut_down(server::SHUT_DOWN);
        let p = &mut l.pilots[0];
        let why = p.session.poll(&mut p.game, &mut p.chat, 10);
        assert_eq!(why.as_deref(), Some(server::SHUT_DOWN));
    }

    #[test]
    fn a_lan_game_makes_nothing_shared_itself() {
        let zone = |z| Zone::built_in(z).map(|z| z.member(0, ShipKind::Lancaster, 3, "Zed"));
        let g = zone("svs").unwrap().unwrap();
        assert_eq!(g.world.players.len(), 1);
        assert_eq!((g.kind(), g.player().frequency), (ShipKind::Lancaster, 3));
        assert!(g.bots.lineup.bots.is_empty());
        assert!(g.lan);
        let mut g = g;
        for _ in 0..2000 {
            g.run_tick(Input::NONE);
        }
        assert!(g.world.greens.list.is_empty() && g.world.flag_game.flags.is_empty());
        assert!(zone("nowhere").is_err());
        assert!(zone("trench").unwrap().is_ok());
    }
}
