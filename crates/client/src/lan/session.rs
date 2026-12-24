//! Being in somebody's LAN beacon: our ship is told to the server, everybody
//! else's ships are moved in our own [`Game`] by what the server passes on.

use crate::chat::{Chat, Kind, Sent};
use crate::game::Game;
use net::clock::Clock;
use net::link::{Link, LinkEvent};
use net::msg::{cut, ChatKind, Flying, Position, ToClient, ToServer, MAX_TEXT};
use sim::remote::RemoteState;
use sim::settings::ShipKind;
use sim::UNITS_PER_PIXEL;

/// Continuum's words.
pub const LOST: &str = "Connection to server lost";
/// Ask the time this often (Continuum: every 5 s), the first few quicker.
const SYNC: u32 = 500;
const FIRST_SYNCS: (u32, u32) = (6, 20);
/// Positions at most this often, whatever the settings say (nullspace).
const FASTEST: u32 = 5;
/// The most a ship is moved ahead for its position's age.
const OLDEST: u32 = 100;

/// What the server said when it let us in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Welcome {
    pub id: u16,
    pub name: String,
    pub zone: String,
    pub zone_name: String,
    pub flying: Flying,
    pub host: bool,
}

impl Welcome {
    pub fn read(data: &[u8]) -> Option<Welcome> {
        match ToClient::decode(data)? {
            ToClient::Welcome {
                id,
                name,
                zone,
                zone_name,
                flying,
                host,
            } => Some(Welcome {
                id,
                name,
                zone,
                zone_name,
                flying,
                host,
            }),
            _ => None,
        }
    }
}

struct Other {
    /// His id on the server, and in our own world.
    server: u16,
    here: u16,
    /// When his newest position was true (the server's clock).
    at: Option<u32>,
}

pub struct Session {
    link: Box<dyn Link>,
    pub welcome: Welcome,
    clock: Clock,
    others: Vec<Other>,
    /// What the server knows we fly.
    flying: Flying,
    last_position: Option<u32>,
    last_flash: u32,
    next_sync: u32,
    asked: u32,
    answered: u32,
    logged: u32,
    received: u32,
}

fn flying(game: &Game) -> Flying {
    let p = game.player();
    Flying {
        ship: p.kind.index() as u8,
        freq: p.frequency,
        spectating: p.spectating,
    }
}

fn kind(ship: u8) -> ShipKind {
    ShipKind::ALL
        .get(ship as usize)
        .copied()
        .unwrap_or(ShipKind::Warbird)
}

impl Session {
    /// `now`: this computer's clock, in ticks.
    pub fn new(link: Box<dyn Link>, welcome: Welcome, now: u32) -> Session {
        Session {
            link,
            flying: welcome.flying,
            welcome,
            clock: Clock::default(),
            others: Vec::new(),
            last_position: None,
            last_flash: 0,
            next_sync: now,
            asked: 0,
            answered: 0,
            logged: now,
            received: 0,
        }
    }

    fn send(&mut self, reliable: bool, m: &ToServer) {
        self.link.send(reliable, m.encode());
    }

    pub fn leave(&mut self) {
        self.link.close("left");
    }

    fn here(&self, server: u16) -> Option<u16> {
        self.others
            .iter()
            .find(|o| o.server == server)
            .map(|o| o.here)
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
                        Some(m) => self.hear(m, game, chat, now),
                        None => crate::freeze_log::event("ERROR lan: unreadable message"),
                    }
                }
            }
        }
        None
    }

    fn hear(&mut self, m: ToClient, game: &mut Game, chat: &mut Chat, now: u32) {
        match m {
            ToClient::Welcome { .. } => {}
            ToClient::Entered {
                id,
                name,
                flying: f,
                already,
            } => {
                if id == self.welcome.id || self.here(id).is_some() {
                    return;
                }
                let here = game.world.add_remote(kind(f.ship), f.freq);
                game.world
                    .set_remote(here, kind(f.ship), f.freq, f.spectating);
                game.names.retain(|(i, _)| *i != here);
                game.names.push((here, name.clone()));
                self.others.push(Other {
                    server: id,
                    here,
                    at: None,
                });
                crate::freeze_log::event(format_args!(
                    "lan: player {id} \"{name}\" {} flying {f:?}",
                    if already { "was here," } else { "entered," }
                ));
                if !already {
                    chat.add(Kind::Arena, "", &format!("{name} entered arena"));
                }
            }
            ToClient::Left { id } => {
                let Some(here) = self.here(id) else { return };
                chat.add(
                    Kind::Arena,
                    "",
                    &format!("{} left arena", game.player_name(here)),
                );
                game.world.remove_player(here);
                game.names.retain(|(i, _)| *i != here);
                self.others.retain(|o| o.server != id);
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
                // A clock not read yet, or a little fast: take it as new.
                let age = self
                    .clock
                    .server_tick(now)
                    .map_or(0, |t| t.wrapping_sub(at.time) as i32)
                    .clamp(0, OLDEST as i32) as u32;
                game.world.move_remote(
                    here,
                    &RemoteState {
                        x: at.x.into(),
                        y: at.y.into(),
                        vx: at.vx.into(),
                        vy: at.vy.into(),
                        direction: at.direction,
                        status: at.status,
                        flash: at.flash,
                        energy: at.energy.into(),
                        bounty: at.bounty,
                    },
                    age,
                );
            }
            ToClient::Flying { id, flying: f } => {
                if let Some(here) = self.here(id) {
                    game.world
                        .set_remote(here, kind(f.ship), f.freq, f.spectating);
                }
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
    pub fn after_ticks(&mut self, game: &Game, now: u32) {
        if now.wrapping_sub(self.next_sync) as i32 >= 0 {
            self.send(false, &ToServer::SyncAsk(now));
            self.asked += 1;
            let (few, soon) = FIRST_SYNCS;
            self.next_sync = now.wrapping_add(if self.asked < few { soon } else { SYNC });
        }
        let f = flying(game);
        if f != self.flying {
            self.flying = f;
            self.last_position = None;
            self.send(true, &ToServer::Flying(f));
        }
        self.tell_position(game, now);
        if now.wrapping_sub(self.logged) >= 1000 {
            self.logged = now;
            crate::freeze_log::event(format_args!(
                "lan: {} others={} messages={}",
                self.lag_text(),
                self.others.len(),
                std::mem::take(&mut self.received)
            ));
        }
    }

    fn tell_position(&mut self, game: &Game, now: u32) {
        let p = game.player();
        // A new flash: we appeared or warped this frame.
        let flash = p.flash_ticks > self.last_flash;
        self.last_flash = p.flash_ticks;
        if !p.in_game || p.is_dead() || p.spectating {
            return;
        }
        let Some(mut time) = self.clock.server_tick(now) else {
            return;
        };
        if let Some(last) = self.last_position {
            let wait = game
                .cfg
                .number("Misc", "SendPositionDelay")
                .map_or(FASTEST, |n| n.clamp(i64::from(FASTEST), 100) as u32);
            let since = time.wrapping_sub(last) as i32;
            if !flash && since < wait as i32 {
                return;
            }
            // Always newer than the last one (nullspace).
            if since <= 0 {
                time = last.wrapping_add(1);
            }
        }
        // The first position of a ship is an arrival for the others.
        let flash = flash || self.last_position.is_none();
        self.last_position = Some(time);
        let s = &p.ship;
        let at = Position {
            time,
            x: (s.x / UNITS_PER_PIXEL) as i16,
            y: (s.y / UNITS_PER_PIXEL) as i16,
            vx: s.vx.clamp(-32_768, 32_767) as i16,
            vy: s.vy.clamp(-32_768, 32_767) as i16,
            direction: s.direction() as u8,
            status: s.status,
            flash,
            energy: s.energy_points().min(65_535) as u16,
            bounty: s.bounty,
        };
        self.send(flash, &ToServer::Position(at));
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
            let here = match &line.to {
                Some(name) => self
                    .others
                    .iter()
                    .map(|o| o.here)
                    .find(|&h| game.player_name(h).eq_ignore_ascii_case(name)),
                None => selected,
            };
            match here.and_then(|h| self.others.iter().find(|o| o.here == h)) {
                Some(o) => to = o.server,
                None => return Some("That player isn't here: nobody got your message."),
            }
        }
        let text = cut(&line.text, MAX_TEXT).to_owned();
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
    use net::memory::Net;
    use net::msg::{Who, PROTOCOL};
    use server::room::Room;
    use sim::ship::Input;

    struct Pilot {
        game: Game,
        chat: Chat,
        session: Session,
        /// His computer's clock runs from anywhere.
        clock: u32,
    }

    struct Lan {
        net: Net,
        room: Room,
        pilots: Vec<Pilot>,
        now: u32,
    }

    impl Lan {
        fn new(delay: u32, loss: u32, jitter: u32) -> Lan {
            let net = Net::new(7, delay, loss, jitter);
            let config = crate::lan::config("svs", 0).unwrap();
            let room = Room::new(config, Box::new(net.acceptor()));
            Lan {
                net,
                room,
                pilots: Vec::new(),
                now: 0,
            }
        }

        fn join(&mut self, name: &str, clock: u32) -> usize {
            let mut link = self.net.connect();
            let hello = ToServer::Hello {
                protocol: PROTOCOL,
                version: "x".into(),
                who: Who::Guest(name.into()),
                ship: 0,
                host_secret: 0,
            };
            link.send(true, hello.encode());
            let welcome = loop {
                self.tick(&[]);
                match link.poll() {
                    Some(LinkEvent::Message(m)) => break Welcome::read(&m).unwrap(),
                    Some(e) => panic!("{e:?}"),
                    None => {}
                }
            };
            let game = Game::lan(&welcome.zone, kind(0), welcome.flying.freq, &welcome.name);
            self.pilots.push(Pilot {
                game: game.unwrap(),
                chat: Chat::default(),
                session: Session::new(Box::new(link), welcome, clock.wrapping_add(self.now)),
                clock,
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
                p.session.after_ticks(&p.game, now);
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
            assert!(seen.in_game, "his ship shows");
            (real.x - seen.ship.x)
                .abs()
                .max((real.y - seen.ship.y).abs())
                / UNITS_PER_PIXEL
        }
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
        l.run(100, &[]);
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
        assert!(x <= 2 && y <= 2, "{x} and {y} pixels off");
        assert!(worst <= 40, "{worst} pixels off while flying");
    }

    #[test]
    fn two_ships_see_each_other_fly() {
        fly_together(0, 0, 0);
    }

    #[test]
    fn also_over_a_bad_connection() {
        fly_together(15, 5, 4);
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
    fn a_lan_game_starts_bare() {
        let g = Game::lan("svs", ShipKind::Lancaster, 3, "Zed").unwrap();
        assert_eq!(g.world.players.len(), 1);
        assert_eq!((g.kind(), g.player().frequency), (ShipKind::Lancaster, 3));
        assert!(g.world.flags_off && g.bots.lineup.bots.is_empty());
        assert!(g.lan);
        let mut g = g;
        for _ in 0..2000 {
            g.run_tick(Input::NONE);
            assert_eq!(g.world.map.doors_closed, 0, "the same doors for all");
        }
        assert!(g.world.greens.list.is_empty());
        assert!(Game::lan("nowhere", ShipKind::Warbird, 0, "Zed").is_err());
        assert!(Game::lan("trench", ShipKind::Warbird, 0, "Zed").is_ok());
    }
}
