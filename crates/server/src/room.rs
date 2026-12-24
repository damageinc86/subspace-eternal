//! One running zone: lets players in, passes on what they do.
//!
//! As a SubSpace server does (ASSS `game.c`): every player's own computer
//! says where his ship is; the server checks that it makes sense and passes
//! it on to the others.

use crate::name;
use net::link::{Acceptor, Link, LinkEvent};
use net::msg::{ChatKind, Flying, Position, ToClient, ToServer, Who, PROTOCOL};

/// No sign of life for this long (ASSS `Net:DropTimeout`).
const SILENCE: u32 = 3000;
/// Time to say hello after connecting.
const HELLO: u32 = 1000;
/// Messages a second one player may send before he is let go.
const FLOOD: u32 = 500;
/// Chat lines in ten seconds before the rest is dropped.
const CHATTER: u32 = 20;
/// Ids handed out: small, reused, like SubSpace's player ids.
const MOST_PLAYERS: usize = 128;
/// The map in pixels.
const MAP: i16 = 1024 * 16;

#[derive(Clone, Debug)]
pub struct Config {
    /// The built-in zone's key ("svs").
    pub zone: String,
    pub zone_name: String,
    /// The game's version, shown when versions differ.
    pub version: String,
    /// Known only to the host's own game.
    pub host_secret: u128,
    /// `Team:DesiredTeams` and `Team:MaxPerTeam` of the zone.
    pub teams: u16,
    pub max_per_team: usize,
}

struct Player {
    id: u16,
    name: String,
    flying: Flying,
    link: Box<dyn Link>,
    /// Newest position passed on.
    at: Option<Position>,
    heard: u32,
    /// Messages and chat lines in the current count, and since when.
    messages: (u32, u32),
    chatter: (u32, u32),
    /// Positions refused, for the log.
    refused: u32,
}

pub struct Room {
    config: Config,
    door: Box<dyn Acceptor>,
    /// Connected, but hasn't said hello yet, and since when.
    knocking: Vec<(Box<dyn Link>, u32)>,
    players: Vec<Player>,
    log: Vec<String>,
}

/// The team a newcomer goes on (ASSS `find_entry_freq`, as
/// `World::entry_frequency`): the first empty one of the zone's teams, else
/// the smallest that isn't full, else the first after them with room.
fn entry_team(config: &Config, players: &[Player]) -> u16 {
    let count = |f: u16| {
        players
            .iter()
            .filter(|p| !p.flying.spectating && p.flying.freq == f)
            .count()
    };
    let fits = |n: usize| config.max_per_team == 0 || n < config.max_per_team;
    (0..config.teams)
        .filter(|&f| fits(count(f)))
        .min_by_key(|&f| count(f))
        .or_else(|| (config.teams..10_000).find(|&f| fits(count(f))))
        .unwrap_or(0)
}

/// A position a ship can have now. The time may be a little off either way:
/// clocks are only read to a few ticks.
fn believable(p: &Position, now: u32) -> bool {
    let late = now.wrapping_sub(p.time) as i32;
    (0..MAP).contains(&p.x) && (0..MAP).contains(&p.y) && (-100..=SILENCE as i32).contains(&late)
}

/// Counts `n`, starting again every `every` ticks; the count so far.
fn count((n, since): &mut (u32, u32), now: u32, every: u32) -> u32 {
    if now.wrapping_sub(*since) >= every {
        (*n, *since) = (0, now);
    }
    *n += 1;
    *n
}

impl Room {
    pub fn new(config: Config, door: Box<dyn Acceptor>) -> Room {
        Room {
            config,
            door,
            knocking: Vec::new(),
            players: Vec::new(),
            log: Vec::new(),
        }
    }

    pub fn players(&self) -> usize {
        self.players.len()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// One hundredth of a second; `now` is the zone's clock.
    pub fn tick(&mut self, now: u32) {
        while let Some(l) = self.door.accept() {
            self.knocking.push((l, now));
        }
        self.answer_the_door(now);
        for i in 0..self.players.len() {
            self.listen(i, now);
        }
        self.clear_out(now);
    }

    /// Tell everybody why it ends.
    pub fn shut_down(&mut self, why: &str) {
        for p in &mut self.players {
            p.link.close(why);
        }
        for (l, _) in &mut self.knocking {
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
                Some(LinkEvent::Message(m)) => self.admit(link, &m, now),
            }
        }
        self.knocking.extend(still);
    }

    fn admit(&mut self, mut link: Box<dyn Link>, hello: &[u8], now: u32) {
        let mut refuse = |why: String| {
            self.log.push(format!("refused somebody: {why}"));
            link.close(&why);
        };
        match ToServer::hello_protocol(hello) {
            Some(PROTOCOL) => {}
            Some(_) => {
                return refuse(format!(
                    "This beacon runs version {} of the game, yours is different. Both need the \
                     same version.",
                    self.config.version
                ))
            }
            None => return refuse("That didn't look like this game.".into()),
        }
        let Some(ToServer::Hello {
            version,
            who,
            ship,
            host_secret,
            ..
        }) = ToServer::decode(hello)
        else {
            return refuse("That didn't look like this game.".into());
        };
        let wanted = match who {
            Who::Guest(n) => n,
            Who::Pass(_) => return refuse("This server doesn't take logins.".into()),
        };
        let id = (0..MOST_PLAYERS as u16).find(|i| !self.players.iter().any(|p| p.id == *i));
        let Some(id) = id else {
            return refuse("This beacon is full.".into());
        };
        let taken: Vec<&str> = self.players.iter().map(|p| p.name.as_str()).collect();
        let name = name::unique(&wanted, &taken);
        let flying = Flying {
            ship: if ship < 9 { ship } else { 0 },
            freq: entry_team(&self.config, &self.players),
            spectating: false,
        };
        let host = host_secret != 0 && host_secret == self.config.host_secret;
        let mut new = Player {
            id,
            name: name.clone(),
            flying,
            link,
            at: None,
            heard: now,
            messages: (0, now),
            chatter: (0, now),
            refused: 0,
        };
        let welcome = ToClient::Welcome {
            id,
            name: name.clone(),
            zone: self.config.zone.clone(),
            zone_name: self.config.zone_name.clone(),
            flying,
            host,
        };
        new.link.send(true, welcome.encode());
        for p in &mut self.players {
            let there = ToClient::Entered {
                id: p.id,
                name: p.name.clone(),
                flying: p.flying,
                already: true,
            };
            new.link.send(true, there.encode());
            // Where he was last: a ship standing still in a safe zone
            // shows at once.
            if let Some(at) = p.at.filter(|_| !p.flying.spectating) {
                new.link
                    .send(true, ToClient::Position { id: p.id, at }.encode());
            }
            let came = ToClient::Entered {
                id,
                name: name.clone(),
                flying,
                already: false,
            };
            p.link.send(true, came.encode());
        }
        self.log.push(format!(
            "player {id} \"{name}\" entered (asked for \"{}\", version {}, freq {}{})",
            wanted.escape_debug(),
            version.escape_debug(),
            flying.freq,
            if host { ", the host" } else { "" }
        ));
        self.players.push(new);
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
            self.handle(i, m, now);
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
            // Once is enough.
            ToServer::Hello { .. } => {}
            ToServer::SyncAsk(asked) => {
                let a = ToClient::SyncAnswer { asked, server: now };
                p.link.send(false, a.encode());
            }
            ToServer::Position(at) => {
                if p.flying.spectating {
                    return;
                }
                if !believable(&at, now) {
                    p.refused += 1;
                    if p.refused == 1 || p.refused.is_multiple_of(1000) {
                        self.log.push(format!(
                            "player {id}: {} impossible positions, the last {at:?} at {now}",
                            p.refused
                        ));
                    }
                    return;
                }
                // Overtaken by a newer one.
                let newer = |old: Position| (at.time.wrapping_sub(old.time) as i32) > 0;
                if !p.at.is_none_or(newer) {
                    return;
                }
                p.at = Some(at);
                // An arrival must not get lost (ASSS sends them reliably).
                self.tell_others(i, at.flash, &ToClient::Position { id, at });
            }
            ToServer::Flying(f) => {
                if f.ship >= 9 || f.freq >= 10_000 || f == p.flying {
                    return;
                }
                if f.ship != p.flying.ship || f.spectating != p.flying.spectating {
                    p.at = None;
                }
                p.flying = f;
                self.log.push(format!("player {id} flies {f:?}"));
                self.tell_others(i, true, &ToClient::Flying { id, flying: f });
            }
            ToServer::Chat { kind, to, text } => {
                let text: String = text.chars().filter(|c| !c.is_control()).collect();
                let lines = count(&mut p.chatter, now, 1000);
                if text.trim().is_empty() || lines > CHATTER {
                    return;
                }
                let freq = p.flying.freq;
                let m = ToClient::Chat {
                    kind,
                    from: id,
                    text,
                }
                .encode();
                for o in &mut self.players {
                    let hears = o.id != id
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
            }
        }
    }

    /// Players whose connection ended, or who fell silent.
    fn clear_out(&mut self, now: u32) {
        while let Some(i) = self
            .players
            .iter()
            .position(|p| now.wrapping_sub(p.heard) >= SILENCE)
        {
            let mut p = self.players.remove(i);
            p.link.close("");
            self.log
                .push(format!("player {} \"{}\" left", p.id, p.name));
            self.tell_others(usize::MAX, true, &ToClient::Left { id: p.id });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use net::memory::{MemLink, Net};

    pub fn config() -> Config {
        Config {
            zone: "svs".into(),
            zone_name: "SVS".into(),
            version: "1.2.3".into(),
            host_secret: 99,
            teams: 2,
            max_per_team: 0,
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
            let room = Room::new(config(), Box::new(net.acceptor()));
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
                who,
                ship: 1,
                host_secret: secret,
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
        assert_eq!(end(&mut l), "This server doesn't take logins.");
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
    fn ship_team_and_spectating_are_passed_on() {
        let mut t = Test::new();
        let (mut a, mut b) = (t.join("a"), t.join("b"));
        all(&mut b);
        let f = Flying {
            ship: 4,
            freq: 8025,
            spectating: true,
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
}
