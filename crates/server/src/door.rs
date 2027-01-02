//! The way into a zone: tells whoever looks which zone it is, sends its
//! files, and hands those who say hello to the arena they want.

use crate::arena::SharedFile;
use crate::control::Desk;
use crate::listing::Listing;
use crate::pilots::{Clerk, Roll};
use net::control::Wish;
use net::directory::read_question;
use net::link::{Acceptor, Link, LinkEvent, Met, Nobody};
use net::msg::{FileInfo, ToClient, ToServer, LISTED, PIECE, PROTOCOL};
use net::player::{Id, Proof};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

/// Time to say something after connecting.
const PATIENCE: u32 = 3000;
/// The same once he knows the zone: he may be busy with its files. (A lost
/// connection ends by itself long before.)
const BUSY: u32 = 60_000;
/// Bytes waiting to be sent to one visitor before more is made ready.
const QUEUE: usize = 1 << 20;
/// Pieces sent to one player in one tick at most: more wait their turn, so
/// a big zone doesn't pile up in memory.
const PIECES: u32 = 32;

/// Somebody who said hello, on his way to an arena.
pub type Guest = (Box<dyn Link>, Vec<u8>);

/// What everybody may know of a zone.
#[derive(Clone, Debug, Default)]
pub struct About {
    /// A built-in zone's key, or the crate's file name.
    pub zone: String,
    pub zone_name: String,
    pub host: String,
    pub arenas: Vec<String>,
    /// For each arena the one it is a copy of, or itself (none told: all
    /// are their own).
    pub copies: Vec<usize>,
    /// The crate first; none for a built-in zone.
    pub files: Vec<SharedFile>,
    /// The game's version, shown when versions differ.
    pub version: String,
    /// A zone on the internet, not a home's LAN beacon.
    pub public: bool,
}

struct Visitor {
    link: Box<dyn Link>,
    heard: u32,
    looked: bool,
    /// Bytes he was sent.
    sent: u64,
}

pub struct Door {
    about: Arc<About>,
    outside: Box<dyn Acceptor>,
    /// To each arena.
    arenas: Vec<Sender<Guest>>,
    /// Where pilots are looked at first, on the way there ([`receive`]).
    pub reception: Option<Sender<(usize, Guest)>>,
    /// From the arenas: players who go to another one.
    moving: Receiver<Guest>,
    visitors: Vec<Visitor>,
    size: u64,
    log: Vec<String>,
    /// Where the owner controls a public zone from.
    pub desk: Option<Desk>,
    /// The directories it is listed in.
    pub listing: Option<Listing>,
    /// Fetches the pilots it knows.
    pub clerk: Option<Clerk>,
    /// Keeps the owner's word whether guests may come in.
    pub keep_guests: Option<KeepGuests>,
}

pub type KeepGuests = Box<dyn FnMut(bool) -> Result<(), String> + Send>;

/// Where an arena's players come from.
pub struct Corridor(pub Receiver<Guest>);

impl Acceptor for Corridor {
    fn accept(&mut self) -> Option<Box<dyn Link>> {
        Some(self.accept_met()?.0)
    }

    fn accept_met(&mut self) -> Option<Met> {
        let (link, hello) = self.0.try_recv().ok()?;
        Some((link, Some(hello)))
    }
}

/// Looks at those who come, one after the other, and sends them on: what takes
/// time there (signatures, the disk) holds up no arena. Ends with the door.
pub fn receive(roll: &Roll, from: &Receiver<(usize, Guest)>, arenas: &[Sender<Guest>]) {
    for (arena, (link, hello)) in from {
        roll.receive(&hello, &*link);
        if let Some(Err(mut e)) = arenas.get(arena).map(|a| a.send((link, hello))) {
            e.0 .0.close("This arena doesn't run any more.");
        }
    }
}

impl Door {
    pub fn new(
        about: Arc<About>,
        outside: Box<dyn Acceptor>,
        arenas: Vec<Sender<Guest>>,
        moving: Receiver<Guest>,
    ) -> Door {
        Door {
            size: about.files.iter().map(|f| f.data.len() as u64).sum(),
            about,
            outside,
            arenas,
            reception: None,
            moving,
            visitors: Vec::new(),
            log: Vec::new(),
            desk: None,
            listing: None,
            clerk: None,
            keep_guests: None,
        }
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    pub fn tick(&mut self, now: u32) {
        while let Some(link) = self.outside.accept() {
            self.visitors.push(Visitor {
                link,
                heard: now,
                looked: false,
                sent: 0,
            });
        }
        while let Ok((link, hello)) = self.moving.try_recv() {
            self.lead(link, hello);
        }
        if let Some(d) = &mut self.desk {
            self.log.extend(d.tick());
            self.log
                .extend(d.bans.trouble().map(|e| format!("ERROR {e}")));
            if let Some(l) = &mut self.listing {
                for (seat, wish) in std::mem::take(&mut d.wanted) {
                    let done = match (&wish, &self.clerk) {
                        (Wish::Guests(may), Some(c)) => {
                            c.roll.set_guests(*may);
                            (self.keep_guests.as_mut()).map_or(Ok(()), |k| k(*may))
                        }
                        (Wish::NewDatabase, Some(c)) => {
                            c.roll.take_new_database();
                            Ok(())
                        }
                        _ => l.wish(&wish),
                    };
                    if let Err(why) = done {
                        d.no(seat, why);
                    }
                }
                l.tick(now);
                d.listing(l.everywhere());
                self.log.extend(l.take_log());
                if let Some(c) = &mut self.clerk {
                    c.tick(now, &l.names());
                    if now.is_multiple_of(1000) {
                        l.also(c.others(), c.reach());
                    }
                    self.log.append(&mut c.log);
                    d.pilots(c.roll.now());
                }
            }
        }
        for mut v in std::mem::take(&mut self.visitors) {
            if self.serve(&mut v, now) {
                self.visitors.push(v);
            }
        }
    }

    pub fn shut_down(&mut self, why: &str) {
        if let Some(Err(e)) = self.clerk.as_mut().map(Clerk::shut_down) {
            self.log.push(format!("ERROR {e}"));
        }
        if let Some(l) = &mut self.listing {
            l.leave();
        }
        if let Some(d) = &mut self.desk {
            d.shut_down(why);
        }
        for v in &mut self.visitors {
            v.link.close(why);
        }
        self.visitors.clear();
        while let Ok((mut link, _)) = self.moving.try_recv() {
            link.close(why);
        }
    }

    /// To the arena he asks for.
    fn lead(&mut self, mut link: Box<dyn Link>, hello: Vec<u8>) {
        let arena = match ToServer::decode(&hello) {
            Some(ToServer::Hello { arena, .. }) => arena as usize,
            // The arena itself says what is wrong with it.
            _ => 0,
        };
        match self.arenas.get(arena) {
            Some(_) if self.reception.is_some() => {
                let to = self
                    .reception
                    .as_ref()
                    .map(|r| r.send((arena, (link, hello))));
                if let Some(Err(mut e)) = to {
                    e.0 .1 .0.close("This zone doesn't run any more.");
                }
            }
            Some(a) => {
                if let Err(mut e) = a.send((link, hello)) {
                    e.0 .0.close("This arena doesn't run any more.");
                }
            }
            None => link.close("This zone has no such arena."),
        }
    }

    fn seat(&mut self, mut link: Box<dyn Link>, key: &Id, proof: &Proof) {
        let said = match &mut self.desk {
            Some(d) => d.sit_down(link, key, proof),
            None => {
                let why = "This is a LAN beacon: only its host's game controls it.";
                link.close(why);
                Err(why)
            }
        };
        self.log.push(match said {
            Ok(()) => "an owner is at the controls".into(),
            Err(why) => format!("kept somebody from the controls: {why}"),
        });
    }

    fn refuse(&mut self, v: &mut Visitor, why: &str) {
        self.log.push(format!("refused somebody: {why}"));
        v.link.close(why);
    }

    /// Hear one visitor; `false`: he is gone from here.
    fn serve(&mut self, v: &mut Visitor, now: u32) -> bool {
        for _ in 0..PIECES {
            let patience = if v.looked { BUSY } else { PATIENCE };
            if v.link.queued() > QUEUE && now.wrapping_sub(v.heard) < patience {
                return true;
            }
            let m = match v.link.poll() {
                None if now.wrapping_sub(v.heard) < patience => return true,
                None => {
                    v.link.close("");
                    return false;
                }
                Some(LinkEvent::Closed(_)) => return false,
                Some(LinkEvent::Message(m)) => m,
            };
            v.heard = now;
            if let (Some(t), false, Some(l)) = (read_question(&m), v.looked, &self.listing) {
                // A directory looks whether we are really here. (He closes.)
                v.looked = true;
                v.link.send(true, l.answer(&t).to_vec());
                continue;
            }
            if let Some(his) = ToServer::hello_protocol(&m).filter(|p| *p != PROTOCOL) {
                let why = different(&self.about.version, his);
                self.refuse(v, &why);
                return false;
            }
            match ToServer::decode(&m) {
                Some(ToServer::Hello { .. }) => {
                    // His connection goes on in the arena.
                    let link = std::mem::replace(&mut v.link, Box::new(Nobody));
                    self.lead(link, m);
                    return false;
                }
                Some(ToServer::Control { key, proof, .. }) if !v.looked => {
                    let link = std::mem::replace(&mut v.link, Box::new(Nobody));
                    self.seat(link, &key, &proof);
                    return false;
                }
                Some(ToServer::Look { .. }) if !v.looked => {
                    v.looked = true;
                    self.show(v);
                }
                Some(ToServer::Ask { file, at }) if v.looked => {
                    let f = self.about.files.get(file as usize);
                    let Some(rest) = f.and_then(|f| f.data.get(at as usize..)) else {
                        self.refuse(v, "Your game asked for a file this zone doesn't have.");
                        return false;
                    };
                    let data = rest[..rest.len().min(PIECE)].to_vec();
                    v.sent += data.len() as u64 + 64;
                    // Once would do; nobody needs it again and again.
                    if v.sent > 3 * self.size + 1_000_000 {
                        self.refuse(v, "Your game asked for too much.");
                        return false;
                    }
                    let m = ToClient::Piece { file, at, data };
                    v.link.send(true, m.encode());
                }
                _ => {
                    self.refuse(v, "That didn't look like this game.");
                    return false;
                }
            }
        }
        true
    }

    fn show(&mut self, v: &mut Visitor) {
        let a = &self.about;
        let known = self.clerk.as_ref().map(|c| c.roll.about());
        let zone = ToClient::Zone {
            zone: a.zone.clone(),
            zone_name: a.zone_name.clone(),
            host: a.host.clone(),
            arenas: a.arenas.clone(),
            files: a.files.len() as u16,
            public: a.public,
            pilots: known.and_then(|k| k.pilots),
            guests: known.is_none_or(|k| k.guests),
            tickets: known.and_then(|k| k.tickets),
        };
        v.link.send(true, zone.encode());
        for some in a.files.chunks(LISTED) {
            let list = some
                .iter()
                .map(|f| FileInfo {
                    path: f.path.clone(),
                    size: f.data.len() as u32,
                    sha: f.sha,
                })
                .collect();
            v.link.send(true, ToClient::Files(list).encode());
        }
    }
}

/// What a program of another version is told; `his`: the messages it speaks.
pub fn different(version: &str, his: u16) -> String {
    let who = if his < PROTOCOL {
        "your program is older. Get the newest one"
    } else {
        "your program is newer. The zone's owner has to update the zone"
    };
    format!(
        "This zone runs version {version} (network {PROTOCOL}) and {who} (yours: network {his})."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use net::memory::Net;
    use net::msg::Who;
    use std::sync::mpsc::channel;

    fn door(net: &Net) -> (Door, Vec<Receiver<Guest>>, Sender<Guest>) {
        let file = |path: &str, data: Vec<u8>| SharedFile::new(path.into(), data);
        let about = About {
            zone: "night".into(),
            zone_name: "Night".into(),
            host: "Dave".into(),
            arenas: vec!["a".into(), "b".into()],
            copies: Vec::new(),
            files: vec![
                file("crates/Night.crate", vec![7; 80_000]),
                file("conf/x/x.conf", Vec::new()),
            ],
            version: "1".into(),
            public: false,
        };
        let (to, from): (Vec<_>, Vec<_>) = (0..2).map(|_| channel()).unzip();
        let (back, moving) = channel();
        let d = Door::new(Arc::new(about), Box::new(net.acceptor()), to, moving);
        (d, from, back)
    }

    fn look() -> Vec<u8> {
        ToServer::Look {
            protocol: PROTOCOL,
            version: "1".into(),
        }
        .encode()
    }

    fn hello(arena: u16) -> Vec<u8> {
        ToServer::Hello {
            protocol: PROTOCOL,
            version: "1".into(),
            arena,
            who: Who::Guest("Ann".into()),
            ship: 0,
            host_secret: 0,
            key: [0; 32],
            proof: [0; 64],
        }
        .encode()
    }

    fn next(l: &mut impl Link) -> Option<ToClient> {
        match l.poll()? {
            LinkEvent::Message(m) => Some(ToClient::decode(&m).unwrap()),
            LinkEvent::Closed(why) => panic!("{why}"),
        }
    }

    #[test]
    fn shows_the_zone_sends_files_and_leads_inside() {
        let net = Net::new(1, 0, 0, 0);
        let (mut d, arenas, back) = door(&net);
        let mut l = net.connect();
        l.send(true, look());
        l.send(
            true,
            ToServer::Ask {
                file: 0,
                at: 65_536,
            }
            .encode(),
        );
        l.send(true, ToServer::Ask { file: 1, at: 0 }.encode());
        d.tick(1);
        assert!(matches!(
            next(&mut l),
            Some(ToClient::Zone { files: 2, .. })
        ));
        let Some(ToClient::Files(f)) = next(&mut l) else {
            panic!()
        };
        assert_eq!((f[0].size, &f[1].path[..]), (80_000, "conf/x/x.conf"));
        let Some(ToClient::Piece { at, data, .. }) = next(&mut l) else {
            panic!()
        };
        assert_eq!((at, data.len()), (65_536, 80_000 - 65_536));
        assert!(matches!(next(&mut l), Some(ToClient::Piece { data, .. }) if data.is_empty()));
        l.send(true, hello(1));
        d.tick(2);
        let mut inside = Corridor(arenas.into_iter().nth(1).unwrap());
        let (mut there, first) = inside.accept_met().expect("led to arena b");
        assert_eq!(first, Some(hello(1)));
        l.send(true, vec![5]);
        assert_eq!(there.poll(), Some(LinkEvent::Message(vec![5])));
        // On to a third arena, which there isn't.
        back.send((there, hello(2))).unwrap();
        d.tick(3);
        assert!(matches!(l.poll(), Some(LinkEvent::Closed(w)) if w.contains("no such arena")));
    }

    #[test]
    fn refuses_other_versions_nonsense_and_the_silent() {
        let net = Net::new(1, 0, 0, 0);
        let (mut d, _arenas, _back) = door(&net);
        let told = |d: &mut Door, first: &[Vec<u8>], at: u32| {
            let mut l = net.connect();
            for m in first {
                l.send(true, m.clone());
            }
            d.tick(at);
            d.tick(at + BUSY);
            loop {
                match l.poll() {
                    Some(LinkEvent::Closed(why)) => return why,
                    Some(_) => {}
                    None => return "?".into(),
                }
            }
        };
        assert!(told(&mut d, &[vec![1, 4, 0, 1, 0, b'x']], 0).contains("version 1"));
        assert!(told(&mut d, &[vec![9, 9]], 0).contains("look like this game"));
        assert_eq!(told(&mut d, &[], 0), "");
        assert_eq!(told(&mut d, &[look()], 0), "");
        let ask = |file, at| ToServer::Ask { file, at }.encode();
        assert!(told(&mut d, &[ask(0, 0)], 0).contains("look like this game"));
        for bad in [ask(2, 0), ask(0, 80_001)] {
            assert!(told(&mut d, &[look(), bad], 0).contains("doesn't have"));
        }
    }

    #[test]
    fn nobody_downloads_without_end() {
        let net = Net::new(1, 0, 0, 0);
        let (mut d, _arenas, _back) = door(&net);
        let mut l = net.connect();
        l.send(true, look());
        for now in 0..1000 {
            for _ in 0..4 {
                l.send(true, ToServer::Ask { file: 0, at: 0 }.encode());
            }
            d.tick(now);
            while let Some(e) = l.poll() {
                if let LinkEvent::Closed(why) = e {
                    assert!(why.contains("too much"));
                    return;
                }
            }
        }
        panic!("never stopped");
    }
}
