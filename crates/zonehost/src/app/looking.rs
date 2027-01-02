//! Before the zone runs: are its directories there? They are only asked for
//! their lists, as a game does: the zone isn't told of yet.

use net::directory::{plain, Answer, Ask, PORT};
use net::link::{Link, LinkEvent};
use net::quic::{connect_to, QuicLink, Reach, Target};
use std::time::{Duration, Instant};

/// Asked again so often, as long as somebody looks at the page.
const AGAIN: Duration = Duration::from_secs(15);
/// Longer no directory needs.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Looking,
    Online,
    Silent,
    /// Why it is no use.
    No(String),
}

struct One {
    address: String,
    seen: Seen,
    link: Option<QuicLink>,
    since: Instant,
}

/// The directories of a zone that doesn't run.
#[derive(Default)]
pub struct Lookout(Vec<One>);

impl Lookout {
    pub fn of(&self, address: &str) -> Seen {
        let one = self.0.iter().find(|o| o.address == address);
        one.map_or(Seen::Looking, |o| o.seen.clone())
    }

    /// Look at these and no others.
    pub fn tick(&mut self, all: &[String]) {
        self.0.retain(|o| all.contains(&o.address));
        for a in all {
            if !self.0.iter().any(|o| o.address == *a) {
                self.0.push(One::new(a));
            }
        }
        self.0.iter_mut().for_each(One::tick);
    }
}

impl One {
    fn new(address: &str) -> One {
        let mut o = One {
            address: address.to_owned(),
            seen: Seen::Looking,
            link: None,
            since: Instant::now(),
        };
        o.ask();
        o
    }

    fn ask(&mut self) {
        self.since = Instant::now();
        let to = Target::read(&self.address, PORT);
        match to.and_then(|t| connect_to(t, None, Reach::Anywhere)) {
            Ok(mut l) => {
                l.send(true, Ask::List.encode());
                self.link = Some(l);
            }
            Err(e) => self.seen = Seen::No(e),
        }
    }

    fn tick(&mut self) {
        let Some(l) = &mut self.link else {
            if self.since.elapsed() >= AGAIN {
                self.ask();
            }
            return;
        };
        let now = match l.poll() {
            Some(LinkEvent::Message(m)) if Answer::decode(&m).is_some() => Seen::Online,
            Some(LinkEvent::Closed(why)) if why.is_empty() || why.starts_with("No answer") => {
                Seen::Silent
            }
            Some(LinkEvent::Closed(why)) => Seen::No(plain(&why, 300)),
            _ if self.since.elapsed() >= PATIENCE => Seen::Silent,
            _ => return,
        };
        l.close("");
        // (What was seen last stays there while it is asked again.)
        (self.link, self.seen, self.since) = (None, now, Instant::now());
    }
}
