//! A network that exists only in memory, for tests: delay, loss and
//! reordering come from a seed, and time moves when the test says so.

use crate::link::{Acceptor, Link, LinkEvent};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// A small random number generator (xorshift).
pub struct Rng(pub u64);

impl Rng {
    pub fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % u64::from(n.max(1))) as u32
    }
}

struct Flight {
    due: u32,
    event: LinkEvent,
}

/// What travels one way: reliable things keep their order.
#[derive(Default)]
struct Way {
    reliable: VecDeque<Flight>,
    loose: Vec<Flight>,
}

struct Shared {
    now: u32,
    rng: Rng,
    delay: u32,
    loss: u32,
    jitter: u32,
    /// Two per pair: a to b, b to a.
    ways: Vec<Way>,
    /// Connected, not accepted yet.
    waiting: VecDeque<MemLink>,
}

#[derive(Clone)]
pub struct Net(Arc<Mutex<Shared>>);

pub struct MemLink {
    net: Arc<Mutex<Shared>>,
    out: usize,
    into: usize,
    done: bool,
}

pub struct MemAcceptor(Arc<Mutex<Shared>>);

impl Net {
    /// `delay` and `jitter` in ticks each way, `loss` in percent.
    pub fn new(seed: u64, delay: u32, loss: u32, jitter: u32) -> Net {
        Net(Arc::new(Mutex::new(Shared {
            now: 0,
            rng: Rng(seed | 1),
            delay,
            loss,
            jitter,
            ways: Vec::new(),
            waiting: VecDeque::new(),
        })))
    }

    /// One hundredth of a second passes.
    pub fn advance(&self) {
        self.0.lock().unwrap().now += 1;
    }

    pub fn pair(&self) -> (MemLink, MemLink) {
        let mut s = self.0.lock().unwrap();
        let i = s.ways.len();
        s.ways.push(Way::default());
        s.ways.push(Way::default());
        let link = |out, into| MemLink {
            net: self.0.clone(),
            out,
            into,
            done: false,
        };
        (link(i, i + 1), link(i + 1, i))
    }

    /// Connect to whoever holds [`Net::acceptor`].
    pub fn connect(&self) -> MemLink {
        let (a, b) = self.pair();
        self.0.lock().unwrap().waiting.push_back(b);
        a
    }

    pub fn acceptor(&self) -> MemAcceptor {
        MemAcceptor(self.0.clone())
    }
}

impl Acceptor for MemAcceptor {
    fn accept(&mut self) -> Option<Box<dyn Link>> {
        let l = self.0.lock().unwrap().waiting.pop_front()?;
        Some(Box::new(l))
    }
}

impl MemLink {
    /// `alone`: it can't get lost, but neither waits for others.
    fn put_alone(&mut self, event: LinkEvent) {
        let s = &mut *self.net.lock().unwrap();
        let lost = s.rng.below(100) < s.loss;
        let again = if lost { 2 * s.delay + 2 } else { 0 };
        let due = s.now + s.delay + s.rng.below(s.jitter + 1) + again;
        s.ways[self.out].loose.push(Flight { due, event });
    }

    fn put(&mut self, reliable: bool, event: LinkEvent) {
        let s = &mut *self.net.lock().unwrap();
        let lost = s.rng.below(100) < s.loss;
        if lost && !reliable {
            return;
        }
        // A lost reliable message comes a round trip later, holding up the
        // ones after it.
        let again = if lost { 2 * s.delay + 2 } else { 0 };
        let due = s.now + s.delay + s.rng.below(s.jitter + 1) + again;
        let way = &mut s.ways[self.out];
        if reliable {
            let due = due.max(way.reliable.back().map_or(0, |f| f.due));
            way.reliable.push_back(Flight { due, event });
        } else {
            way.loose.push(Flight { due, event });
        }
    }
}

impl Link for MemLink {
    fn send(&mut self, reliable: bool, data: Vec<u8>) {
        if !self.done {
            self.put(reliable, LinkEvent::Message(data));
        }
    }

    fn send_alone(&mut self, data: Vec<u8>) {
        if !self.done {
            self.put_alone(LinkEvent::Message(data));
        }
    }

    fn poll(&mut self) -> Option<LinkEvent> {
        if self.done {
            return None;
        }
        let e = {
            let s = &mut *self.net.lock().unwrap();
            let now = s.now;
            let way = &mut s.ways[self.into];
            if way.reliable.front().is_some_and(|f| f.due <= now) {
                way.reliable.pop_front().map(|f| f.event)
            } else {
                let next = (0..way.loose.len())
                    .filter(|&i| way.loose[i].due <= now)
                    .min_by_key(|&i| way.loose[i].due)?;
                Some(way.loose.remove(next).event)
            }
        };
        self.done = matches!(e, Some(LinkEvent::Closed(_)));
        e
    }

    fn connection(&self) -> Option<[u8; 32]> {
        Some([(self.out.min(self.into) / 2) as u8; 32])
    }

    fn close(&mut self, reason: &str) {
        if !self.done {
            self.put(true, LinkEvent::Closed(reason.to_owned()));
            self.done = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(l: &mut MemLink) -> Vec<u8> {
        std::iter::from_fn(|| l.poll())
            .filter_map(|e| match e {
                LinkEvent::Message(b) => Some(b[0]),
                LinkEvent::Closed(_) => None,
            })
            .collect()
    }

    #[test]
    fn reliable_arrives_once_in_order_and_loose_does_not() {
        let net = Net::new(3, 5, 20, 4);
        let (mut a, mut b) = net.pair();
        let (mut sure, mut loose) = (Vec::new(), Vec::new());
        for i in 0..100u8 {
            a.send(true, vec![i]);
            a.send(false, vec![100 + i]);
            net.advance();
            for v in drain(&mut b) {
                if v < 100 {
                    sure.push(v)
                } else {
                    loose.push(v)
                }
            }
        }
        for _ in 0..500 {
            net.advance();
            for v in drain(&mut b) {
                if v < 100 {
                    sure.push(v)
                } else {
                    loose.push(v)
                }
            }
        }
        assert_eq!(sure, (0..100).collect::<Vec<u8>>());
        assert!((60..95).contains(&loose.len()), "{}", loose.len());
        assert!(!loose.is_sorted(), "some overtake others");
    }

    #[test]
    fn alone_none_is_lost_and_none_waits() {
        let net = Net::new(3, 5, 20, 0);
        let (mut a, mut b) = net.pair();
        let mut got = Vec::new();
        for i in 0..300 {
            if i < 200 {
                a.send_alone(vec![i as u8]);
            }
            net.advance();
            got.extend(drain(&mut b).into_iter().map(|v| (v, i - i32::from(v))));
        }
        assert_eq!(got.len(), 200);
        let in_time = got.iter().filter(|g| g.1 <= 5).count();
        assert!((140..185).contains(&in_time), "{in_time}");
    }

    #[test]
    fn nothing_arrives_before_its_time_and_closing_says_why() {
        let net = Net::new(1, 3, 0, 0);
        let (mut a, mut b) = net.pair();
        a.send(true, vec![1]);
        a.close("bye");
        a.send(true, vec![2]);
        assert_eq!(b.poll(), None);
        for _ in 0..3 {
            net.advance();
        }
        assert_eq!(b.poll(), Some(LinkEvent::Message(vec![1])));
        assert_eq!(b.poll(), Some(LinkEvent::Closed("bye".into())));
        assert_eq!(b.poll(), None);
    }
}
