//! The directory's side: it keeps pilots, knows them by their password
//! without knowing it, and sends recovery codes. Other directories do the
//! same with the same pilots ([`links`]).

use crate::board::{Board, Books};
use crate::book::{good_name, Deed, NAME_TAKEN};
use crate::far::Far;
use crate::lock::mark;
use crate::lock::worked;
use crate::login::{Asked, Lodge};
use crate::mail::clean_address;
use crate::people::{Parcel, People, Played, Sealed, Word};
use crate::results::{Exchange, Results, Told as Record};
use crate::say::{
    email_words, lodge_words, prove_directory, proven_computer, speaks, Computer, Mark, Named, Say,
    Tell, PAGE, SPEAKS,
};
use crate::story::{not_numbered, Face, Step, Told};
use crate::swap::{Kind, Mate};
use crate::talk::{Down, Up};
use net::directory::plain;
use net::link::{Link, LinkEvent};
use net::msg::{R, W};
use net::player::{random, signed_words, Id, Key, Proof};
use net::quic::one_home;
use net::veil::{self, Lock};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

pub mod cluster;
mod links;
pub(crate) mod sessions;
mod tickets;
pub mod watch;
pub use cluster::Order;
pub use links::{but, Connect, Linked, Shown as LinkShown};

const MINUTE: u64 = 60;
/// Time played is told so long after it changed.
const TELL: u64 = 5 * MINUTE;
const DAY: u64 = 24 * 3600;
/// Seconds without a word; zones ask more often.
const PATIENCE: u64 = 400;
/// Messages of one visitor in ten seconds.
const MOST_MESSAGES: u32 = 400;
/// Of one that swaps pilots with us.
const MOST_SWAPS: u32 = 6000;
/// So many bytes wait for somebody who doesn't take them: he goes.
const STUCK: usize = 1 << 20;
/// Passwords tried for one name from one home in 15 minutes, and in a day
/// from homes that never had it right.
const TRIES: u32 = 5;
const TRIES_A_DAY: u32 = 1000;
/// First steps of proving any password, from one home in 15 minutes.
const LOGINS: u32 = 60;
/// New pilots a day, from one home and in all.
const NEW: u32 = 3;
const NEW_IN_ALL: u32 = 500;
/// Emails a day: asked for by one home, to one pilot, and in all.
const MAILS_ASKED: u32 = 20;
const MAILS_TO_ONE: u32 = 30;
/// For one pilot from one home.
const MAILS_HE_ASKED: u32 = 10;
/// So long after the mail server failed everybody is told.
const MAIL_TROUBLE: u64 = 5 * MINUTE;
const MAILS: u32 = 300;
const CODE_LASTS: u64 = 10 * MINUTE;
/// Wrong codes: from one home, and from all (of a hundred million codes).
const CODE_TRIES: u32 = 5;
const CODE_TRIES_ALL: u32 = 1000;
/// Everything one pilot signs in a day.
const DEEDS: u32 = 200;
const SLOWLY: &str = "Too many tries. Wait a while and try again.";
const JUNK: &str = "That didn't look like this game.";

const NO_MAILS: &str = "This database sends no recovery emails: leave the address empty.";

/// What the work for a new pilot is done on: no use for another one.
pub fn effort_for(book: &Id, pilot: &Id, name: &str) -> [u8; 32] {
    net::cert::sha256(&[&book[..], pilot, name.as_bytes()].concat())
}

/// Sends a text to an address; waits until it is out.
pub type Post = Box<dyn FnMut(&str, &str, &str) -> Result<(), String> + Send>;

/// What only the database knows of a pilot.
#[derive(Clone, Default, PartialEq, Eq)]
struct Private {
    /// His email address, scrambled.
    mark: Option<[u8; 32]>,
    computers: Vec<Computer>,
    sessions: sessions::Sessions,
}

impl Private {
    fn bytes(&self) -> Vec<u8> {
        let w = W::new(4).u8(u8::from(self.mark.is_some()));
        let w = w.raw(&self.mark.unwrap_or_default());
        let w = w.list(&self.computers, |w, c| {
            w.raw(&c.key).text(&c.label).u64(c.seen)
        });
        self.sessions.write(w).0
    }

    fn read(b: &[u8]) -> Option<Private> {
        let mut r = R(b);
        // (3: before there were sessions.)
        let kind = r.u8()?;
        if !(3..=4).contains(&kind) {
            return None;
        }
        let has = r.flag()?;
        let mark = r.take()?;
        Some(Private {
            mark: has.then_some(mark),
            computers: r.list(|r| {
                Some(Computer {
                    key: r.take()?,
                    label: r.text(usize::MAX)?,
                    seen: r.u64()?,
                })
            })?,
            sessions: match kind {
                3 => Default::default(),
                _ => sessions::Sessions::read(&mut r)?,
            },
        })
    }
}

/// How often something happened lately.
#[derive(Default)]
struct Tally {
    all: HashMap<String, (u64, u64, u32)>,
    /// When what is over was thrown out last.
    swept: u64,
}

impl Tally {
    /// Once more; whether it is too often now.
    fn over(&mut self, what: String, within: u64, most: u32, now: u64) -> bool {
        if self.all.len() > 50_000 && now >= self.swept + MINUTE {
            self.swept = now;
            self.all.retain(|_, (since, w, _)| now < *since + *w);
        }
        if self.all.len() > 500_000 && !self.all.contains_key(&what) {
            // (Whatever strangers do, a pilot can still see to his own.)
            return !(what.starts_with("deed|") || what.starts_with("ask|"));
        }
        let e = self.all.entry(what).or_insert((now, within, 0));
        if now >= e.0 + within {
            *e = (now, within, 0);
        }
        e.2 = e.2.saturating_add(1);
        e.2 > most
    }

    fn forget(&mut self, what: &str) {
        self.all.remove(what);
    }
}

struct Visitor {
    number: u64,
    /// He stays on the line ([`Board`]).
    line: bool,
    /// He keeps pilots too: a zone, a game that wants its copy, or
    /// (`peer`) a directory.
    mate: Option<Mate>,
    /// With a directory: what zones say.
    exchange: Exchange,
    peer: Option<links::Peer>,
    /// Our network as he has it: which one, and its last entry.
    network: Option<(Id, crate::book::Hash)>,
    link: Box<dyn Link>,
    from: IpAddr,
    /// The same, whole.
    at: SocketAddr,
    heard: u64,
    count: (u64, u32),
    /// Is proving the password of this pilot.
    /// (Under which master key.)
    asked: Option<(Id, Id, Asked)>,
    /// He just proved it, registered, or had the code: good while that master key is.
    proved: Option<(Id, Id)>,
    /// Whom he is logged in as, and what his token hashes to.
    session: Option<(Id, crate::book::Hash)>,
    /// Whose line it is, by which login.
    me: Option<(Id, crate::book::Hash)>,
    /// In which second it was last looked whether that is so still.
    looked: u64,
}

/// What a code is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum What {
    /// A new password, or a computer off the list.
    Change,
    /// This is his address from now on.
    New,
    /// And this was it.
    Old,
}

/// A code on its way to a pilot's mailbox.
struct Code {
    digits: String,
    made: u64,
    tries: u32,
}

/// An address he wants to link, until its code came.
#[derive(Clone)]
struct Linking {
    mark: [u8; 32],
    step: Option<Step>,
    /// The old one has to say yes, too.
    old: bool,
}

/// Slow things, done on a thread of their own.
enum Job {
    /// Send the pilot a code if this address is his.
    Check {
        pilot: Id,
        name: String,
        mark: [u8; 32],
        address: String,
        digits: String,
        what: What,
        link: Option<Box<Linking>>,
        /// The last step of his story when it was asked for.
        last: crate::book::Hash,
    },
}

enum Did {
    /// The code is out, or why not.
    Sent(
        (Id, What),
        (String, Option<Box<Linking>>, crate::book::Hash),
        Result<(), String>,
    ),
    NotHis,
    /// The work for the name of a pilot from before.
    Worked(Id, u64),
}

fn letter(name: &str, digits: &str, what: What) -> String {
    let wants = match what {
        What::Change => format!("wants a new password for the pilot {name} in Subspace Eternal"),
        What::New => format!(
            "wants the codes for the pilot {name} in Subspace Eternal to come to this address"
        ),
        What::Old => format!(
            "wants the codes for the pilot {name} in Subspace Eternal to go to another address \
             from now on"
        ),
    };
    format!(
        "Somebody, probably you, {wants}.\n\nThe code is: {} {}\n\nType it in the game within 10 \
         minutes. It counts at once.\n\nIf this wasn't you, do nothing: without the code nothing \
         happens. Never give it to anybody, whoever asks for it.\n",
        &digits[..4],
        &digits[4..]
    )
}

fn work(jobs: &Receiver<Job>, done: &Sender<Did>, mut post: Post) {
    for j in jobs {
        let d = match j {
            Job::Check {
                pilot,
                name,
                mark: m,
                address,
                digits,
                what,
                link,
                last,
            } => {
                if mark(&pilot, &address).is_ok_and(|x| x == m) {
                    let text = letter(&name, &digits, what);
                    let r = post(&address, "Your Subspace Eternal code", &text);
                    Did::Sent((pilot, what), (digits, link, last), r)
                } else {
                    Did::NotHis
                }
            }
        };
        if done.send(d).is_err() {
            return;
        }
    }
}

/// How the pilots are, for the directory's owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub pilots: usize,
    /// Of them, online now.
    pub online: usize,
    /// Codes sent today, and what the mail server said last if it failed.
    pub mails: u32,
    pub mail_trouble: Option<String>,
    /// It can't save anything any more, and why; or its clock is wrong.
    pub trouble: Option<String>,
    /// Other directories.
    pub links: Vec<links::Shown>,
    /// Which network it is in; none until it reached another directory.
    pub network: Option<cluster::Shown>,
    /// One of them has the same folder as this one ([`Desk::is_the_copy`]).
    pub copied: bool,
    /// Pilots of older builds: those made ready for other directories, and all
    /// there were.
    pub ready: Option<(usize, usize)>,
}

/// What the passwords of one group are proven with.
struct Lodging {
    lodge: Lodge,
    bytes: Vec<u8>,
    /// Of whoever began the group (zeros: he never said it).
    sig: Proof,
    /// Whose word it is: 2 his who began it, 1 ours or a directory's our owner
    /// chose, 0 a stranger's.
    trust: u8,
}

/// Somebody waits for his name: other directories are asked for it.
struct Naming {
    visitor: u64,
    number: u32,
    until: u64,
    /// Links that haven't answered.
    waits: HashSet<u64>,
    /// The directory that leads hasn't answered; or it said no.
    asks_leader: bool,
    again: u64,
    refused: Option<&'static str>,
    /// Not a new pilot: one that wants another name.
    renames: bool,
    mark: Id,
    steps: Vec<Step>,
    sealed: Sealed,
    work: u64,
    label: String,
    name: String,
    from: IpAddr,
}

pub struct Desk {
    dir: PathBuf,
    key: Key,
    /// The group its new pilots are of.
    mark: Id,
    lodges: HashMap<Id, Lodging>,
    pub people: People,
    private: HashMap<Id, Private>,
    visitors: Vec<Visitor>,
    /// Visitors so far.
    came: u64,
    board: Board,
    /// What zones say of matches and pilots; when it was saved last.
    pub results: Results,
    results_saved: u64,
    /// Of these the other directories hear.
    new_results: Vec<(Id, u64)>,
    /// The second in which it saw to squads last.
    squads_seen: u64,
    tally: Tally,
    /// Homes that proved this pilot's password.
    right: HashSet<(Id, IpAddr)>,
    /// By pilot, purpose, and the address that is linked with it (zeros: none).
    codes: HashMap<(Id, What, Mark), Code>,
    linking: HashMap<(Id, Mark), Linking>,
    jobs: Sender<Job>,
    done: Receiver<Did>,
    /// It has an account to send codes from.
    pub mails: bool,
    /// What its owner calls it: games show this.
    pub title: String,
    /// Everybody comes by way of a relay: homes can't be told apart.
    pub relay: bool,
    shown: Shown,
    mail_day: u64,
    /// When the mail server failed last.
    mail_fails: u64,
    naming: Vec<Naming>,
    links: links::Links,
    watch: watch::Watch,
    cluster: cluster::Cluster,
    tickets: tickets::Tickets,
    /// Pilots with something new, and the visitor it came from.
    news: Vec<(Id, u64)>,
    /// Answers for visitors, once all were served.
    late: Vec<(u64, Tell)>,
    /// Groups heard of just now: the other directories are told.
    learned: Vec<(Id, Vec<u8>, Proof)>,
    /// Lines to other directories that just ended.
    ended: Vec<u64>,
    /// Whose time played is to be told, not before.
    playing: HashMap<Id, u64>,
    far: links::Ways,
    /// Messages of other directories for others, and where they came from.
    passing: Vec<(Far, u64)>,
    pub log: Vec<String>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Pilots from before have no work to show, and nobody else would take them.
/// Their owners may never come again, so it is done here, one by one.
/// How many there are.
fn see_to_work(people: &People, done: Sender<Did>) -> Result<usize, String> {
    let of = |id: Id| people.story(&id).map(|s| (id, s.what_work()));
    let all: Vec<_> = people.without_work().into_iter().filter_map(of).collect();
    let n = all.len();
    if n == 0 {
        return Ok(0);
    }
    let run = move || {
        for (id, what) in all {
            if done
                .send(Did::Worked(id, crate::lock::work(&what)))
                .is_err()
            {
                return;
            }
        }
    };
    let t = std::thread::Builder::new().name("work".into()).spawn(run);
    t.map(|_| n).map_err(|e| e.to_string())
}

/// A part of something long.
fn page(b: &[u8], from: u32) -> Tell {
    let rest = b.get(from as usize..).unwrap_or_default();
    let data = rest[..rest.len().min(PAGE)].to_vec();
    Tell::Story {
        last: data.len() == rest.len(),
        data,
    }
}

impl Desk {
    /// The pilots in `dir`, or a new folder for them.
    pub fn open(dir: &Path, post: Post, now: u64) -> Result<Desk, String> {
        let mut log = Vec::new();
        let key = Key::at(&dir.join("book.key"))?;
        let mark = match veil::read(&dir.join("which.bin"), Lock::default()) {
            Ok(b) => b
                .try_into()
                .map_err(|_| format!("The file which.bin in {} is damaged.", dir.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                veil::write(&dir.join("which.bin"), Lock::default(), &key.id())?;
                key.id()
            }
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        };
        let (mut people, wrong) = People::open(&dir.join("people.bin"))?;
        log.extend(wrong);
        people.near.insert(key.id(), 3);
        people.home = Some(mark);
        let (results, wrong) = Results::open(&dir.join("results.bin"));
        log.extend(wrong);
        let lodges = open_lodges(dir, mark, &key, &people)?;
        let links = links::Links::open(dir, now)?;
        let (jobs, todo) = channel();
        let (tell, done) = channel();
        let old = see_to_work(&people, tell.clone())?;
        std::thread::Builder::new()
            .name("mail".into())
            .spawn(move || work(&todo, &tell, post))
            .map_err(|e| e.to_string())?;
        Ok(Desk {
            links,
            cluster: cluster::Cluster::open(dir, &people, now)?,
            watch: watch::Watch::open(dir),
            tickets: tickets::Tickets::default(),
            dir: dir.to_owned(),
            key,
            mark,
            lodges,
            people,
            private: HashMap::new(),
            visitors: Vec::new(),
            came: 0,
            board: Board::open(dir),
            new_results: Vec::new(),
            squads_seen: 0,
            results,
            results_saved: 0,
            tally: Tally::default(),
            right: HashSet::new(),
            codes: HashMap::new(),
            linking: HashMap::new(),
            jobs,
            done,
            mails: false,
            title: String::new(),
            relay: false,
            shown: Shown {
                ready: Some((0, old)).filter(|r| r.1 > 0),
                ..Shown::default()
            },
            mail_day: 0,
            mail_fails: 0,
            naming: Vec::new(),
            news: Vec::new(),
            late: Vec::new(),
            learned: Vec::new(),
            ended: Vec::new(),
            playing: HashMap::new(),
            far: links::Ways::new(now),
            passing: Vec::new(),
            log,
        })
    }

    pub fn shown(&self, now: u64) -> Shown {
        Shown {
            pilots: self.people.len(),
            online: self.board.online(),
            links: self.links_shown(now),
            network: self.network(now),
            copied: self.links.copied(),
            trouble: (self.people.broken.clone()).or_else(|| self.links.clock_trouble()),
            ..self.shown.clone()
        }
    }

    pub fn key(&self) -> Id {
        self.key.id()
    }

    pub fn mark(&self) -> Id {
        self.mark
    }

    fn file(&self, id: &Id) -> PathBuf {
        self.dir.join("pilots").join(hex(id))
    }

    fn private(&mut self, id: &Id) -> Result<&mut Private, String> {
        if !self.private.contains_key(id) {
            // (Only the lately used ones stay in memory.)
            if self.private.len() > 20_000 {
                self.private.clear();
            }
            let p = match veil::read(&self.file(id), Lock::default()) {
                Ok(b) => Private::read(&b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Private::default()),
                Err(_) => None,
            };
            let Some(p) = p else {
                // (Taken for empty, it would be written over.)
                let line = format!("ERROR the file pilots/{} can't be read", hex(id));
                if !self.log.contains(&line) {
                    self.log.push(line);
                }
                return Err("This directory can't read your pilot's file just now.".into());
            };
            self.private.insert(*id, p);
        }
        Ok(self.private.get_mut(id).expect("just put in"))
    }

    fn save(&mut self, id: &Id) -> Result<(), String> {
        let b = self.private(id)?.bytes();
        veil::write(&self.file(id), Lock::default(), &b).inspect_err(|_| {
            self.private.remove(id);
        })
    }

    /// How long somebody played here goes to the other directories, and into
    /// every copy: it mustn't be lost with one of them.
    fn see_to_played(&mut self, now: u64) {
        for id in std::mem::take(&mut self.board.played) {
            self.playing.entry(id).or_insert(now + TELL);
        }
        let due: Vec<Id> = (self.playing.iter())
            .filter(|p| *p.1 <= now)
            .map(|p| *p.0)
            .collect();
        for id in due {
            self.playing.remove(&id);
            let since = self
                .people
                .story(&id)
                .and_then(|s| s.seen().first().copied());
            let (Some(first), Some(t)) = (since, self.board.total(&id)) else {
                continue;
            };
            if t == 0 {
                continue;
            }
            let p = Played::new(&self.key, &id, t, first, now);
            if self.people.beside(&id, Vec::new(), vec![p], now) == Ok(true) {
                self.news.push((id, 0));
            }
        }
    }

    fn visitor(&mut self, link: Box<dyn Link>, from: SocketAddr, now: u64) -> Visitor {
        self.came += 1;
        Visitor {
            number: self.came,
            line: false,
            mate: None,
            exchange: Exchange::default(),
            peer: None,
            network: None,
            link,
            from: one_home(from.ip()),
            at: from,
            heard: now,
            count: (now, 0),
            asked: None,
            proved: None,
            session: None,
            me: None,
            looked: 0,
        }
    }

    /// Somebody whose first message was for us.
    pub fn meet(&mut self, mut link: Box<dyn Link>, from: SocketAddr, first: &[u8], now: u64) {
        if now < self.cluster.dead {
            return link.close("");
        }
        let mut v = self.visitor(link, from, now);
        if self.hear(&mut v, first, now) {
            self.visitors.push(v);
        } else {
            self.left(&v, now);
        }
    }

    fn left(&mut self, v: &Visitor, now: u64) {
        if v.line {
            self.board.gone(v.number, now);
        }
        if v.peer.is_some() {
            // (Not while the others are being served.)
            self.ended.push(v.number);
        }
    }

    /// `now`: seconds since 1970.
    /// Nobody is connected.
    pub fn is_quiet(&self) -> bool {
        self.visitors.is_empty()
    }

    pub fn tick(&mut self, now: u64) {
        if now < self.cluster.dead {
            // (As if its power were cut: nobody is told anything.)
            for mut v in std::mem::take(&mut self.visitors) {
                v.link.close("");
                self.left(&v, now);
            }
            for n in std::mem::take(&mut self.ended) {
                self.link_ended(n, now);
            }
            return;
        }
        while let Ok(d) = self.done.try_recv() {
            self.did(d, now);
        }
        self.see_to_links(now);
        for mut v in std::mem::take(&mut self.visitors) {
            if self.serve(&mut v, now) {
                self.visitors.push(v);
            } else {
                self.left(&v, now);
            }
        }
        self.one_line_each();
        for n in std::mem::take(&mut self.ended) {
            self.link_ended(n, now);
        }
        self.see_to_network(now);
        self.see_to_sums(now);
        self.see_to_names(now);
        for (to, t) in std::mem::take(&mut self.late) {
            self.tell(to, &t);
        }
        for (mark, bytes, sig) in std::mem::take(&mut self.learned) {
            for v in self.visitors.iter_mut().filter(|v| v.peer.is_some()) {
                if let Some(m) = &mut v.mate {
                    m.lodge(mark, bytes.clone(), sig);
                }
            }
        }
        for (id, from) in std::mem::take(&mut self.news) {
            self.is_new_here(&id, now);
            for v in &mut self.visitors {
                if let Some(m) = v.mate.as_mut().filter(|_| v.number != from) {
                    m.tell(&id);
                }
            }
        }
        let (near, all) = (self.links.known(true), self.links.known(false));
        let home: Vec<bool> = (self.visitors.iter()).map(|v| self.is_home(v.at)).collect();
        for (v, home) in self.visitors.iter_mut().zip(home) {
            let Some(m) = &mut v.mate else { continue };
            // (Directories hear it when they meet.)
            if v.peer.is_none() {
                m.tell_places(if home { near.clone() } else { all.clone() });
            }
            let calls = v.peer.as_ref().is_some_and(|p| p.we_called());
            // (Its pilots first: results speak of them.)
            let both = v.peer.is_some() && m.heard_all();
            let some = if both { m.results.len() } else { 0 };
            for b in m.results.drain(..some) {
                let done = (v.exchange).hear(&b, &mut self.results, &self.people, now);
                if let Ok(Some(key)) = done {
                    self.new_results.push((key, v.number));
                }
            }
            for _ in 0..32 {
                if v.link.queued() > STUCK / 8 {
                    break;
                }
                let more = |x: &mut Exchange| {
                    let b = x.next(&self.results, now).filter(|_| both)?;
                    Some(crate::swap::Say::Results(b).encode())
                };
                let b = m.next(&self.people, now);
                let Some(b) = b.or_else(|| more(&mut v.exchange)) else {
                    break;
                };
                let b = if calls {
                    Say::Swap(b).encode()
                } else {
                    Tell::Swap(b).encode()
                };
                v.link.send(true, b);
            }
        }
        if self.squads_seen != now {
            self.squads_seen = now;
            let books = Books {
                people: &self.people,
                key: self.key.id(),
                seat: None,
            };
            self.board.see_to_squads(&books);
        }
        for (key, from) in std::mem::take(&mut self.new_results) {
            self.tell_result(&key, from);
        }
        if now >= self.results_saved + 60 || now < self.results_saved {
            self.results_saved = now;
            if let Err(e) = self.results.save() {
                self.log.push(format!("ERROR {e}"));
            }
        }
        self.board.tick(now);
        self.see_to_played(now);
        for (f, from) in std::mem::take(&mut self.passing) {
            self.pass_on(&f, from);
        }
        self.see_to_far();
        let out = self.board.take();
        if !out.is_empty() {
            let at: HashMap<u64, usize> = (self.visitors.iter().enumerate())
                .map(|(i, v)| (v.number, i))
                .collect();
            for (l, d) in out {
                if let Some(i) = at.get(&l) {
                    let m = Tell::Line(d.encode()).encode();
                    self.visitors[*i].link.send(true, m);
                }
            }
        }
        self.log.append(&mut self.board.log);
    }

    pub fn shut_down(&mut self, why: &str) {
        for v in &mut self.visitors {
            v.link.close(why);
        }
        self.visitors.clear();
        self.board.save_all();
        if let Err(e) = self.results.save() {
            self.log.push(format!("ERROR {e}"));
        }
    }

    fn did(&mut self, d: Did, now: u64) {
        match d {
            Did::Sent((id, what), (digits, link, last), Ok(())) => {
                let of = (id, what, link.as_ref().map_or([0; 32], |l| l.mark));
                self.shown.mail_trouble = None;
                self.shown.mails += 1;
                self.log.push("a recovery code was sent by email".into());
                // (The same one again: the tries go on counting.)
                let old = self.codes.get(&of).filter(|c| c.digits == digits);
                let c = Code {
                    tries: old.map_or(0, |c| c.tries),
                    digits,
                    made: now,
                };
                // (He did something meanwhile, perhaps with this very code: it is over.)
                let now_last = self.people.story(&id).map(|s| s.face().last);
                if now_last != Some(last) {
                    return;
                }
                self.codes.retain(|_, c| now < c.made + CODE_LASTS);
                self.codes.insert(of, c);
                let codes = &self.codes;
                (self.linking).retain(|k, _| codes.contains_key(&(k.0, What::New, k.1)));
                if let (Some(l), What::New) = (link, what) {
                    self.linking.insert((id, l.mark), *l);
                }
            }
            Did::Sent(_, _, Err(e)) => {
                if e != crate::mail::REFUSED {
                    self.mail_fails = now;
                }
                self.log.push("ERROR a recovery code wasn't sent".into());
                self.shown.mail_trouble = Some(e);
            }
            Did::Worked(id, work) => {
                if self.people.show_work(&id, work, now) == Ok(true) {
                    self.news.push((id, 0));
                }
                let (n, all) = self.shown.ready.map_or((0, 0), |r| (r.0 + 1, r.1));
                self.shown.ready = (n < all).then_some((n, all));
                if n == all {
                    let line = "all pilots from before can go to other directories now";
                    self.log.push(line.into());
                }
            }
            Did::NotHis => self
                .log
                .push("a recovery code was asked for with another address".into()),
        }
    }

    fn serve(&mut self, v: &mut Visitor, now: u64) -> bool {
        if self.ends_lines(v, now) {
            return false;
        }
        for _ in 0..32 {
            if v.link.queued() > STUCK {
                v.link.close("");
                return false;
            }
            match v.link.poll() {
                None if now < v.heard + PATIENCE => return true,
                None => {
                    v.link.close("");
                    return false;
                }
                Some(LinkEvent::Closed(why)) => {
                    self.closed(v, &why);
                    return false;
                }
                Some(LinkEvent::Message(m)) => {
                    v.heard = now;
                    if !self.hear(v, &m, now) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// `false`: he goes.
    fn hear(&mut self, v: &mut Visitor, m: &[u8], now: u64) -> bool {
        if now >= v.count.0 + 10 {
            v.count = (now, 0);
        }
        v.count.1 += 1;
        let most = match &v.mate {
            Some(_) => MOST_SWAPS,
            None => MOST_MESSAGES,
        };
        if v.count.1 > most {
            v.link.close("Too many messages.");
            return false;
        }
        if speaks(m).is_some_and(|n| n != SPEAKS) {
            let why =
                "This directory has another version than you: one of you needs a newer build \
                       of Subspace Eternal.";
            self.closed(v, why);
            v.link.close(why);
            return false;
        }
        if v.peer.as_ref().is_some_and(|p| p.we_called()) {
            return self.hear_called(v, m, now);
        }
        let Some(say) = Say::decode(m) else {
            v.link.close(JUNK);
            return false;
        };
        match say {
            Say::Line(b) => return self.hear_line(v, &b, now),
            Say::Swap(b) => {
                // (A zone, or a game: they may bring pilots back that were
                // lost here.)
                let lodges = &self.lodges;
                let mate = v.mate.get_or_insert_with(|| {
                    // (In every copy: with it passwords go on working when
                    // all directories are gone.)
                    let mut m = Mate::new(Word::None, Kind::ToCopy);
                    for (mark, l) in lodges {
                        m.lodge(*mark, l.bytes.clone(), l.sig);
                    }
                    m
                });
                #[cfg(test)]
                if self.watch.deaf && b.first() == Some(&4) {
                    return true;
                }
                let done = mate.hear(&b, &mut self.people, now);
                let notes = std::mem::take(&mut mate.notes);
                self.note(notes);
                let fine = self.swapped(v, done);
                self.about_names(v, now);
                return fine;
            }
            Say::Join(_) if self.tickets.given() => {
                // (He would get a copy of everybody, and a say in names.)
                v.link
                    .close("This is a PFRS: it can't be linked with directories.");
                return false;
            }
            Say::Join(c) => return self.joined_by(v, *c, now),
            _ => {}
        }
        match self.answer(v, say, now) {
            Ok(Some(t)) => v.link.send(true, t.encode()),
            Ok(None) => {}
            Err(why) => v.link.send(true, Tell::No(why).encode()),
        }
        true
    }

    fn swapped(&mut self, v: &mut Visitor, done: Result<Option<Id>, String>) -> bool {
        match done {
            Ok(id) => {
                if let Some(id) = id.filter(|id| self.people.clashes(id)) {
                    self.say_who_is_first(&id);
                }
                self.news.extend(id.map(|id| (id, v.number)));
                true
            }
            Err(why) => {
                v.link.close(&why);
                false
            }
        }
    }

    /// To every other directory: this is new.
    fn tell_result(&mut self, key: &Id, but: u64) {
        for v in self.visitors.iter_mut().filter(|v| v.number != but) {
            v.exchange.tell(key);
        }
    }

    /// Records and games, from zones and pilots. `None`: it isn't about them.
    fn about_results(&mut self, v: &mut Visitor, up: &Up, now: u64) -> Option<bool> {
        let kind = match up {
            Up::Been(_) => 20,
            Up::Have(_) => 21,
            Up::Game(_) => 22,
            Up::Offer(_) => 23,
            Up::Sheet(_) => 24,
            _ => return None,
        };
        let who = self.board.who(v.number);
        let zone = matches!(up, Up::Offer(_) | Up::Sheet(_));
        let Some(id) = who.filter(|w| w.1 == zone).map(|w| w.0) else {
            v.link.close(JUNK);
            return Some(false);
        };
        // (Whoever asks too much isn't heard; it can be told later.)
        if self
            .board
            .over(id, kind, if kind == 24 { 600 } else { 120 }, now)
        {
            return Some(true);
        }
        let (r, p) = (&mut self.results, &self.people);
        let down = |v: &mut Visitor, d: Down| {
            v.link.send(true, Tell::Line(d.encode()).encode());
        };
        let done = match up {
            Up::Been(b) if b.pilot == id => r.been((**b).clone(), p, now).map(|n| (n, b.pilot)),
            Up::Have(all) => {
                let lacks = all.iter().filter(|k| {
                    let g = r.game(k);
                    g.is_none_or(|g| g.votes.iter().all(|v| v.pilot != id))
                });
                let lacks: Vec<Id> = lacks.copied().collect();
                if !lacks.is_empty() {
                    down(v, Down::Lacks(lacks));
                }
                return Some(true);
            }
            Up::Game(g) => {
                let key = g.game.key();
                r.played((**g).clone(), p, now).map(|n| (n, key))
            }
            Up::Offer(all) => {
                let wanted = all.iter().filter(|(pilot, arena, time)| {
                    r.his(pilot).is_some_and(|h| {
                        let mut has = h.sheets.iter();
                        h.been.iter().any(|b| b.zone == id)
                            && !has.any(|s| {
                                s.it.arena == *arena && s.it.time >= *time && s.zone() == id
                            })
                    })
                });
                let wanted: Vec<_> = wanted.map(|w| (w.0, w.1)).collect();
                if !wanted.is_empty() {
                    down(v, Down::Wants(wanted));
                }
                return Some(true);
            }
            Up::Sheet(s) if s.zone() == id => {
                let pilot = s.it.pilot;
                r.sheet((**s).clone(), now).map(|n| (n, pilot))
            }
            _ => Err(JUNK.into()),
        };
        // (Something refused is no reason to hang up: he may be new here.)
        if let Ok((true, key)) = done {
            self.tell_result(&key, 0);
        }
        Some(true)
    }

    fn hear_line(&mut self, v: &mut Visitor, b: &[u8], now: u64) -> bool {
        let connection = v.link.connection().unwrap_or_default();
        let (up, home) = (Up::decode(b), v.from);
        if let Some(Up::Zone { .. }) = &up {
            // (Anybody can make up zones.)
            if self.home_over("zone", home, 600, 60, now) {
                v.link.close("Too many zones from there. Try again later.");
                return false;
            }
        }
        if let (Some(Up::Me { key, .. }), true) = (&up, self.tickets.given()) {
            let who = self.people.whose(&key.device).map(|w| w.0);
            if self.logged_in(v, now).ok() != who {
                v.link.close(sessions::LOGGED_OUT);
                return false;
            }
        }
        if let Some(fine) = up.as_ref().and_then(|u| self.about_results(v, u, now)) {
            return fine;
        }
        let books = Books {
            people: &self.people,
            key: self.key.id(),
            seat: v.session.map(|s| s.1),
        };
        let begins = matches!(up, Some(Up::Me { .. }));
        let done = up.ok_or_else(|| JUNK.to_owned());
        let done = done.and_then(|up| self.board.hear(v.number, up, &connection, &books, now));
        v.line |= done.is_ok();
        if begins && done.is_ok() {
            v.me = v.session;
        }
        for (id, k) in std::mem::take(&mut self.board.boxes) {
            match self.people.beside(&id, vec![k], Vec::new(), now) {
                Ok(true) => self.news.push((id, 0)),
                Ok(false) => {}
                Err(e) => self.log.push(format!("ERROR {e}")),
            }
        }
        if let Err(why) = done {
            v.link.close(&why);
            return false;
        }
        true
    }

    /// Too often from one home? (Behind a relay all are one: then only the
    /// other limits hold.)
    fn home_over(&mut self, what: &str, from: IpAddr, within: u64, most: u32, now: u64) -> bool {
        !self.relay && (self.tally).over(format!("{what}|{from}"), within, most, now)
    }

    /// `None`: the answer comes later.
    fn answer(&mut self, v: &mut Visitor, say: Say, now: u64) -> Result<Option<Tell>, String> {
        let c = v.link.connection().unwrap_or_default();
        Ok(Some(match say {
            Say::Which => {
                let (tickets, tickets_sig) = self.tickets_key();
                Tell::Here {
                    now,
                    tickets,
                    tickets_sig,
                    name: self.title.clone(),
                    key: self.key.id(),
                    proof: prove_directory(&self.key, &c),
                    mark: self.mark,
                    marks: self.lodges.keys().copied().collect(),
                    mail: self.mails,
                    pilots: self.people.len() as u32,
                    known: self.links.known(self.is_home(v.at)),
                }
            }
            Say::Story(id, from) => {
                // (Also one without the work: he is to see to that.)
                // What his password is proven with nobody gets who can't prove
                // that he knows it; only whether there is something.
                let b = self.people.whole(&id).map_or(Vec::new(), |mut p| {
                    p.sealed = p.sealed.iter().map(Sealed::husk).collect();
                    p.write()
                });
                page(&b, from)
            }
            Say::Records(id, from) => {
                let name = self.people.shown(&id).unwrap_or_default();
                page(&Record::of(&self.results, &id, name).write(), from)
            }
            Say::Game(key, from) => {
                let g = self.results.game(&key);
                let b = g.map_or(Vec::new(), |g| g.write(W(Vec::new())).0);
                page(&b, from)
            }
            Say::Free(name) => {
                self.is_free(&name)?;
                Tell::Free
            }
            Say::Who(name) => {
                let all = self.people.all_named(name.trim());
                let named = |id: &Id| {
                    let s = self.people.story(id)?;
                    Some(Named {
                        id: *id,
                        mark: s.mark,
                        root: s.root().to_owned(),
                        name: self.people.shown(id)?,
                    })
                };
                Tell::Are(all.iter().take(8).filter_map(named).collect())
            }
            Say::Squad { of, name } => {
                let s = match &of {
                    Some(id) => self.people.squad_of(id),
                    None => self.people.squads.named(name.trim()),
                };
                let first = of.unwrap_or_default();
                Tell::Squad(s.map(|s| Box::new(self.people.squad_told(s, &first))))
            }
            Say::Set {
                mark,
                name,
                request,
            } => {
                let l = &self.lodges.get(&mark).ok_or(ELSEWHERE)?.lodge;
                Tell::Set(l.set(&name, &request).ok_or(JUNK)?)
            }
            Say::Register {
                mark,
                steps,
                sealed,
                work,
                label,
            } => {
                let new = Naming {
                    visitor: v.number,
                    number: 0,
                    until: 0,
                    waits: HashSet::new(),
                    asks_leader: false,
                    again: 0,
                    refused: None,
                    renames: false,
                    mark,
                    steps,
                    sealed,
                    work,
                    label,
                    name: String::new(),
                    from: v.from,
                };
                return self.register(new, now);
            }
            Say::Login { id, request } => self.login(v, id, &request, now)?,
            Say::LoginEnd(last) => {
                let (id, master, asked) = v.asked.take().ok_or(JUNK)?;
                if !asked.is_right(&last) {
                    return Err("Name and password don't fit.".into());
                }
                self.tally.forget(&format!("try|{}|{}", hex(&id), v.from));
                if self.right.len() > 100_000 {
                    self.right.clear();
                }
                self.right.insert((id, v.from));
                v.proved = Some((id, master));
                Tell::In(self.sealed(&id)?.ok_or(JUNK)?)
            }
            Say::Do {
                id,
                steps,
                sealed,
                work,
                label,
            } => {
                let reset = |s: &Step| matches!(s.signed.deed, Deed::Reset { .. });
                let code = !steps.is_empty() && steps.iter().all(reset);
                if self.tickets.given() && !code && !self.may_change(v, &id, now) {
                    return Err(sessions::LOGGED_OUT.into());
                }
                let names = |s: &Step| match &s.signed.deed {
                    Deed::Rename { name, .. } => Some(name.clone()),
                    _ => None,
                };
                if let Some(name) = steps.iter().find_map(names) {
                    // (Who leads gives it out.)
                    if steps.iter().any(|s| s.signed.pilot != id) || sealed.is_some() {
                        return Err(JUNK.into());
                    }
                    self.is_free(&name)?;
                    self.naming.push(Naming {
                        visitor: v.number,
                        number: 0,
                        until: 0,
                        waits: HashSet::new(),
                        asks_leader: false,
                        again: 0,
                        refused: None,
                        renames: true,
                        mark: self.mark,
                        steps,
                        sealed: Sealed::nothing(),
                        work,
                        label,
                        name,
                        from: v.from,
                    });
                    return Ok(None);
                }
                let vouch = |s: &Step| matches!(s.signed.deed, Deed::Vouch(_));
                if self.tickets.given() && steps.iter().any(vouch) {
                    return Err(crate::story::NEEDS_CODE.into());
                }
                let new =
                    |s: &Step| matches!(s.signed.deed, Deed::Renew { .. } | Deed::Reset { .. });
                let new = steps.iter().any(new);
                self.act(&id, steps, sealed, work, &label, now)?;
                if new {
                    self.codes.remove(&(id, What::Change, [0; 32]));
                    // (Everybody else is out.)
                    let mine = v.session.filter(|s| s.0 == id).map(|s| s.1);
                    self.private(&id)?.sessions.only(mine);
                    self.save(&id)?;
                }
                if code {
                    v.proved = self.people.view(&id).map(|f| (id, f.master));
                }
                Tell::Done
            }
            Say::Email {
                device,
                proof,
                sig,
                mark,
                email,
                old,
                step,
            } => {
                let id = self.his_own(v, (&device, &proof), &c, now)?;
                let him = self.people.view(&id).ok_or(JUNK)?;
                if !signed_words(&him.master, &email_words(&c, &id, &mark), &sig) {
                    return Err("That password isn't right.".into());
                }
                // (Where no computer is known, both addresses always have a say.)
                let first = !self.tickets.given() && him.devices.first() == Some(&device);
                let step = step.map(|s| *s);
                self.link(v.from, &him, first, (mark, step), (&email, &old), now)?
            }
            Say::Linked {
                device,
                proof,
                code,
                old,
            } => {
                let id = self.his_own(v, (&device, &proof), &c, now)?;
                self.linked(v.from, &id, (&code, &old), now)?
            }
            Say::Mail { id, email } => self.mail(v.from, &id, &email, now)?,
            Say::Code { code, step } => {
                let id = step.signed.pilot;
                let mine = self.people.story(&id).ok_or(JUNK)?;
                let (mark, f) = (mine.mark, mine.face());
                if !matches!(step.signed.deed, Deed::Reset { .. } | Deed::Renew { .. })
                    || !f.vouch.contains(&self.key.id())
                    || step.signed.after != f.last
                {
                    return Err("Something changed meanwhile. Try again.".into());
                }
                // (Who proved the password may take computers off: none of them counts for
                // anything here.)
                if matches!(step.signed.deed, Deed::Renew { .. })
                    && self.tickets.given()
                    && self.may_change(v, &id, now)
                {
                    return Ok(Some(Tell::Vouched(step.vouch(&mark, &self.key))));
                }
                // (It is used up once the step is here: an answer may get lost.)
                self.code_fits(v.from, (id, What::Change, [0; 32]), &code, now)?;
                self.tally.forget(&format!("code|{}", v.from));
                Tell::Vouched(step.vouch(&mark, &self.key))
            }
            Say::Open => self.open_session(v, now)?,
            Say::Session { pilot, token } => self.has_session(v, pilot, &token, now)?,
            Say::Keep(next) => self.keep_login(v, next, now)?,
            Say::Resume {
                pilot,
                number,
                secret,
                next,
            } => self.resume(v, (pilot, number), (secret, next), now)?,
            Say::Forget(number) => self.forget_login(v, &number, now)?,
            Say::LogOut { everywhere } => self.log_out(v, everywhere, now)?,
            // (Seen to before.)
            Say::Line(_) | Say::Swap(_) | Say::Join(_) => return Err(JUNK.into()),
            Say::Ticket {
                device,
                proof,
                zone,
            } => {
                let id = self.his_own(v, (&device, &proof), &c, now)?;
                self.ticket(id, device, zone, now)?
            }
            Say::Computers { device, proof } => {
                let id = self.his_own(v, (&device, &proof), &c, now)?;
                let f = self.people.view(&id).ok_or(JUNK)?;
                let mine = self.private(&id)?;
                let mut old = false;
                if let Some(c) = mine.computers.iter_mut().find(|c| c.key == device) {
                    old = now >= c.seen + 3600;
                    if old {
                        c.seen = now;
                    }
                }
                let all = (f.devices.iter())
                    .map(|d| {
                        let known = mine.computers.iter().find(|c| c.key == *d);
                        known.cloned().unwrap_or(Computer {
                            key: *d,
                            ..Default::default()
                        })
                    })
                    .collect();
                if old {
                    let _ = self.save(&id);
                }
                Tell::Computers(all)
            }
        }))
    }

    /// Whose computer this is, proven.
    fn his_own(
        &mut self,
        v: &Visitor,
        (device, proof): (&Id, &Proof),
        c: &[u8; 32],
        now: u64,
    ) -> Result<Id, String> {
        // (The hand alone isn't enough: whoever once got hold of it must be logged in.)
        let who = match self.tickets.given() {
            true => Some(self.logged_in(v, now)?),
            false => None,
        };
        let his = self.people.whose(device).filter(|w| w.1);
        let his = his.filter(|_| proven_computer(device, c, proof));
        his.map(|w| w.0)
            .filter(|id| who.is_none_or(|w| w == *id))
            .ok_or_else(|| "This computer isn't on that pilot's list.".into())
    }

    fn is_free(&self, name: &str) -> Result<(), String> {
        good_name(name)?;
        not_numbered(name)?;
        let Some(first) = self.people.named(name) else {
            return Ok(());
        };
        // (Such a one comes last: then nobody else has it either.)
        if self.people.released.contains(&first) {
            return Ok(());
        }
        // Left over from a directory that is no more, brought by some game's
        // copy, and never here himself: he keeps nobody from the name (owner,
        // 2026-12-28). Linked ones have the same pilots: there all count.
        let mut all = self.people.all_named(name);
        all.push(first);
        let gone = |id: &Id| {
            let of = self.people.story(id).map(|s| s.mark);
            of != Some(self.mark) && !self.board.was_here(id)
        };
        match self.links.is_alone() && all.iter().all(gone) {
            true => Ok(()),
            false => Err(NAME_TAKEN.into()),
        }
    }

    /// What this pilot's password is proven with now.
    fn sealed(&mut self, id: &Id) -> Result<Option<Sealed>, String> {
        let Some(f) = self.people.view(id) else {
            return Ok(None);
        };
        let of = |s: &&Sealed| s.master == f.master;
        if let Some(s) = self.people.sealed(id).iter().find(of) {
            return Ok(Some(s.clone()));
        }
        Ok(None)
    }

    fn login(&mut self, v: &mut Visitor, id: Id, b: &[u8], now: u64) -> Result<Tell, String> {
        // (Before anything is kept by a name he made up.)
        if self.home_over("login", v.from, 15 * MINUTE, LOGINS, now) {
            return Err(SLOWLY.into());
        }
        let s = self.people.story(&id).ok_or("There is no such pilot.")?;
        let (mark, root) = (s.mark, s.root().to_owned());
        let known = self.right.contains(&(id, v.from));
        // (Behind a relay all are one home.)
        let most = if self.relay { 10 * TRIES } else { TRIES };
        let who = hex(&id);
        if (self.tally).over(format!("try|{who}|{}", v.from), 15 * MINUTE, most, now)
            || !known && (self.tally).over(format!("try|{who}"), DAY, TRIES_A_DAY, now)
        {
            return Err(SLOWLY.into());
        }
        let kept = self.sealed(&id)?.ok_or(
            "This directory knows this pilot only from somebody's copy, and a copy doesn't have what \
             his password is proven with. Start the game once on a computer that knows him.",
        )?;
        let l = &self.lodges.get(&mark).ok_or(ELSEWHERE)?.lodge;
        let (asked, answer) = l.ask(&root, Some(&kept.secret.upload), b).ok_or(JUNK)?;
        v.asked = Some((id, kept.master, asked));
        Ok(Tell::Login(answer))
    }

    fn register(&mut self, mut n: Naming, now: u64) -> Result<Option<Tell>, String> {
        let Some(Step { signed, .. }) = n.steps.first() else {
            return Err(JUNK.into());
        };
        let Deed::Register { name, master, .. } = &signed.deed else {
            return Err(JUNK.into());
        };
        let id = signed.pilot;
        n.until = 0;
        if !worked(&effort_for(&n.mark, &id, name), n.work)
            || n.sealed.master != *master
            || !n.sealed.is_real(&id)
            || !self.lodges.contains_key(&n.mark)
        {
            return Err(JUNK.into());
        }
        self.is_free(name)?;
        // (Before the name is kept for him.)
        let other =
            |s: &crate::story::Story| s.mark != n.mark || s.steps().first() != n.steps.first();
        if self.people.story(&id).is_some_and(other) {
            return Err(crate::story::THAT_NUMBER.into());
        }
        n.name.clone_from(name);
        // (Only what is right counts for the limits.)
        let told = |steps: &[Step]| Told {
            mark: n.mark,
            work: n.work,
            steps: steps.to_vec(),
            seen: None,
        };
        let (_, t) = told(&n.steps).story(now)?;
        if let Some(why) = t.why {
            return Err(why);
        }
        if self.home_over("new", n.from, DAY, NEW, now)
            || self.tally.over("new".into(), DAY, NEW_IN_ALL, now)
        {
            return Err("Too many new pilots today. Try again tomorrow.".into());
        }
        if self.naming.iter().any(|x| low(&x.name) == low(&n.name)) {
            return Err(NAME_TAKEN.into());
        }
        // The other directories may have it, or be giving it out just now.
        // (When all have been served: then every line is known.)
        self.naming.push(n);
        Ok(None)
    }

    /// Nobody else has the name.
    fn is_named(&mut self, n: Naming, now: u64) -> Result<Tell, String> {
        let id = n.steps[0].signed.pilot;
        if !self.may_name(&id, &n.name, now) {
            return Err(NAME_TAKEN.into());
        }
        if n.renames {
            self.act(&id, n.steps, None, n.work, &n.label, now)?;
            return Ok(Tell::Done);
        }
        let p = Parcel {
            sealed: vec![n.sealed],
            ..Parcel::only(Told {
                mark: n.mark,
                work: n.work,
                steps: n.steps.clone(),
                seen: None,
            })
        };
        let c = self.people.bring(&p, Word::None, now)?;
        if let Some(why) = c.took.why {
            return Err(why);
        }
        self.labels(&id, &n.steps, &n.label, now);
        self.news.push((id, 0));
        // (Whoever runs a pilot database has no business with who is in it.)
        self.log.push(match self.tickets.given() {
            true => "a new pilot".into(),
            false => format!("new pilot \"{}\"", plain(&n.name, 40)),
        });
        Ok(Tell::Done)
    }

    fn see_to_names(&mut self, now: u64) {
        for mut n in std::mem::take(&mut self.naming) {
            if n.until == 0 {
                self.ask_for_name(&mut n, now);
            } else if n.asks_leader {
                self.ask_leader(&mut n, now);
            }
            self.naming.push(n);
        }
        for i in (0..self.naming.len()).rev() {
            let n = &self.naming[i];
            if (n.asks_leader || !n.waits.is_empty()) && now < n.until {
                continue;
            }
            let n = self.naming.remove(i);
            let (to, id) = (n.visitor, n.steps.first().map(|s| s.signed.pilot));
            let t = match (n.refused, n.asks_leader) {
                (Some(why), _) => Tell::No(why.into()),
                (_, true) => {
                    if let Ok(Some(l)) = self.names_come_from(now) {
                        self.leader_answers(l, false, now);
                    }
                    Tell::No(cluster::NOBODY_LEADS.into())
                }
                _ => self.is_named(n, now).unwrap_or_else(Tell::No),
            };
            // (Renaming changes nothing about who is logged in.)
            let master = id.and_then(|id| self.people.view(&id)).map(|f| f.master);
            if let (Tell::Done, Some(v)) = (&t, self.visitors.iter_mut().find(|v| v.number == to)) {
                v.proved = id.zip(master);
            }
            self.tell(to, &t);
        }
    }

    fn tell(&mut self, to: u64, t: &Tell) {
        if let Some(v) = self.visitors.iter_mut().find(|v| v.number == to) {
            v.link.send(true, t.encode());
        }
    }

    /// Labels of his computers are only here.
    fn labels(&mut self, id: &Id, steps: &[Step], label: &str, now: u64) {
        let label = plain(label, crate::say::MAX_LABEL);
        let devices: Vec<Id> = (steps.iter())
            .filter_map(|s| match &s.signed.deed {
                Deed::Register { .. } => Some(*id),
                Deed::Device(d) | Deed::Reset { device: d, .. } => Some(*d),
                _ => None,
            })
            .collect();
        let Some(f) = self.people.view(id) else {
            return;
        };
        let his = f.devices.clone();
        let Ok(p) = self.private(id) else { return };
        let was = p.clone();
        for d in devices {
            match p.computers.iter_mut().find(|c| c.key == d) {
                Some(c) => c.seen = now,
                None => p.computers.push(Computer {
                    key: d,
                    label: label.clone(),
                    seen: now,
                }),
            }
        }
        // What no computer of his needs any more goes.
        p.computers.retain(|c| his.contains(&c.key));
        if f.vouch.is_empty() {
            p.mark = None;
        }
        if *p != was {
            if let Err(e) = self.save(id) {
                self.log.push(format!("ERROR {e}"));
            }
        }
    }

    fn act(
        &mut self,
        id: &Id,
        steps: Vec<Step>,
        sealed: Option<Sealed>,
        work: u64,
        label: &str,
        now: u64,
    ) -> Result<(), String> {
        let mut s = self
            .people
            .story(id)
            .ok_or("There is no such pilot.")?
            .clone();
        for x in &steps {
            // (Whoever is made here is asked for.)
            if matches!(x.signed.deed, Deed::Register { .. }) {
                return Err(JUNK.into());
            }
            if let Deed::Rename { name, .. } = &x.signed.deed {
                self.is_free(name)?;
            }
            if let Deed::Squad(d) = &x.signed.deed {
                self.people.squads.may(id, &s, d)?;
            }
            s.add(x, now)?;
        }
        // A new password without what proves it would lock him out.
        let needs = |s: &Step| matches!(s.signed.deed, Deed::Renew { .. } | Deed::Reset { .. });
        let needs = steps.iter().any(needs);
        if needs && sealed.is_none() || sealed.as_ref().is_some_and(|s| !s.is_real(id)) {
            return Err(JUNK.into());
        }
        // (Looked at first: only what is really his counts for the limit.)
        if (self.tally).over(format!("deed|{}", hex(id)), DAY, DEEDS, now) {
            return Err("Too many changes to this pilot today. Try again tomorrow.".into());
        }
        let p = Parcel {
            sealed: sealed.into_iter().collect(),
            ..Parcel::only(Told {
                mark: s.mark,
                work,
                steps: s.steps().to_vec(),
                seen: None,
            })
        };
        let c = self.people.bring(&p, Word::None, now)?;
        if let Some(why) = c.took.why {
            return Err(why);
        }
        self.labels(id, &steps, label, now);
        if c.news {
            self.news.push((*id, 0));
        }
        Ok(())
    }

    /// Somebody at this home wants an email sent; the same answer whoever he is.
    fn may_mail(&mut self, from: IpAddr, now: u64) -> Result<(), String> {
        if !self.mails {
            return Err(NO_MAILS.into());
        }
        if now / DAY != self.mail_day {
            (self.mail_day, self.shown.mails) = (now / DAY, 0);
        }
        if self.home_over("mail", from, DAY, MAILS_ASKED, now) || self.shown.mails >= MAILS {
            return Err("Too many emails were asked for today. Try again tomorrow.".into());
        }
        if now < self.mail_fails + MAIL_TROUBLE {
            return Err(
                "The PFRS can't send emails at the moment: its owner has to see to that. \
                 Try again in a few minutes."
                    .into(),
            );
        }
        if self.tally.over("looks".into(), DAY, 10 * MAILS, now) {
            return Err("Too many emails were asked for today. Try again tomorrow.".into());
        }
        Ok(())
    }

    /// A code to this address, if it is the one under `mark`. Whether one more goes
    /// there today.
    fn send_code(
        &mut self,
        (pilot, what): (Id, What),
        name: &str,
        (mark, address): ([u8; 32], String),
        link: Option<Box<Linking>>,
        now: u64,
    ) -> Result<bool, String> {
        let to = format!("to|{}|{what:?}|{address}", hex(&pilot));
        if self.tally.over(to, DAY, MAILS_TO_ONE, now) {
            return Ok(false);
        }
        let r = random()?;
        let n = u64::from_le_bytes(r[..8].try_into().expect("8 bytes")) % 100_000_000;
        // (While one is good the same goes out again: whoever asks for another can't
        // spoil the one he is typing.)
        let of = link.as_ref().map_or([0; 32], |l| l.mark);
        let good = |c: &&Code| now < c.made + CODE_LASTS;
        let old = self.codes.get(&(pilot, what, of)).filter(good);
        let digits = old.map_or(format!("{n:08}"), |c| c.digits.clone());
        let _ = self.jobs.send(Job::Check {
            pilot,
            name: name.to_owned(),
            mark,
            address,
            digits,
            what,
            link,
            last: self.people.story(&pilot).ok_or(JUNK)?.face().last,
        });
        Ok(true)
    }

    fn mail(&mut self, from: IpAddr, id: &Id, email: &str, now: u64) -> Result<Tell, String> {
        let address = clean_address(email).ok_or(NO_ADDRESS)?;
        // (Said whether the address fits or not.)
        if self.home_over(&format!("mail|{}", hex(id)), from, DAY, MAILS_HE_ASKED, now) {
            return Err(
                "Too many codes were asked for this pilot today. Try again tomorrow.".into(),
            );
        }
        self.may_mail(from, now)?;
        let me = self.key.id();
        let f = self.people.view(id);
        // The answer is the same, whether there is one or not.
        let Some(f) = f.filter(|f| f.vouch.contains(&me)) else {
            return Ok(Tell::Sent);
        };
        let Some(mark) = self.private(id)?.mark else {
            return Ok(Tell::Sent);
        };
        self.send_code((*id, What::Change), &f.name, (mark, address), None, now)?;
        Ok(Tell::Sent)
    }

    /// His codes are to go to another address. It counts once the codes came back
    /// ([`Desk::linked`]), so a typing mistake shows at once.
    fn link(
        &mut self,
        from: IpAddr,
        him: &Face,
        first: bool,
        (mark, step): ([u8; 32], Option<Step>),
        (email, old): (&str, &str),
        now: u64,
    ) -> Result<Tell, String> {
        let address = clean_address(email).ok_or(NO_ADDRESS)?;
        let was = self.private(&him.id)?.mark;
        let me = self.key.id();
        let good = match &step {
            Some(s) => s.signed.deed == Deed::Vouch(vec![me]) && s.signed.after == him.last,
            None => him.vouch.contains(&me),
        };
        if !him.vouch.is_empty() && !him.vouch.contains(&me) {
            return Err("This pilot's email address is linked at another PFRS.".into());
        }
        if !good {
            return Err("Something changed meanwhile. Try again.".into());
        }
        // (Who only learned the password can't take his codes from him.)
        let was = was.filter(|w| *w != mark && !first);
        let old = match was {
            Some(w) => Some((w, clean_address(old).ok_or(OLD_ADDRESS)?)),
            None => None,
        };
        self.may_mail(from, now)?;
        let new = (mark, address);
        let too_many = "Too many emails to that address today. Try again tomorrow.";
        let link = Box::new(Linking {
            mark,
            step,
            old: old.is_some(),
        });
        // (In its place once that email is out: until then a request before it, with
        // its codes, stands.)
        if !self.send_code((him.id, What::New), &him.name, new, Some(link.clone()), now)? {
            return Err(too_many.into());
        }
        if let Some(o) = old {
            self.send_code((him.id, What::Old), &him.name, o, Some(link), now)?;
        }
        Ok(Tell::Sent)
    }

    fn linked(
        &mut self,
        from: IpAddr,
        id: &Id,
        (code, old): (&str, &str),
        now: u64,
    ) -> Result<Tell, String> {
        // (Several may be under way, one perhaps a thief's: the code says which.)
        let typed: String = code.chars().filter(char::is_ascii_digit).collect();
        let marks: Vec<Mark> = (self.linking.keys())
            .filter(|k| k.0 == *id)
            .map(|k| k.1)
            .collect();
        let is = |m: &&Mark| {
            let c = self.codes.get(&(*id, What::New, **m));
            c.is_some_and(|c| c.digits == typed)
        };
        let Some(mark) = marks.iter().find(is).or(marks.first()).copied() else {
            return Err(WRONG_CODE.into());
        };
        let l = self.linking.get(&(*id, mark)).ok_or(WRONG_CODE)?;
        let (step, both) = (l.step.clone(), l.old);
        self.code_fits(from, (*id, What::New, mark), code, now)?;
        if both {
            self.code_fits(from, (*id, What::Old, mark), old, now)?;
        }
        if let Some(s) = step {
            self.act(id, vec![s], None, 0, "", now)?;
        }
        self.private(id)?.mark = Some(mark);
        self.save(id)?;
        self.linking.retain(|k, _| k.0 != *id);
        self.codes.retain(|k, _| k.0 != *id);
        self.tally.forget(&format!("code|{from}"));
        Ok(Tell::Done)
    }

    /// The code that was sent for this. (Whoever had it right forgets the tries once
    /// all went well.)
    fn code_fits(
        &mut self,
        from: IpAddr,
        of: (Id, What, Mark),
        typed: &str,
        now: u64,
    ) -> Result<(), String> {
        if self.home_over("code", from, CODE_LASTS, CODE_TRIES, now) {
            return Err(SLOWLY.into());
        }
        let c = self.codes.get_mut(&of).ok_or(WRONG_CODE)?;
        c.tries += 1;
        let typed: String = typed.chars().filter(char::is_ascii_digit).collect();
        if c.tries > CODE_TRIES_ALL || now >= c.made + CODE_LASTS {
            self.codes.remove(&of);
            return Err(WRONG_CODE.into());
        }
        if c.digits != typed {
            return Err(WRONG_CODE.into());
        }
        Ok(())
    }
}

const WRONG_CODE: &str = "That code isn't right, or it is too old.";
const NO_ADDRESS: &str = "That isn't an email address.";
const OLD_ADDRESS: &str = "Type the address you had before, too: a code goes there. (Not on the \
                           computer you have longest: that one may change it alone.)";
const ELSEWHERE: &str =
    "This directory doesn't know that pilot's group yet. Try again in a minute.";

fn low(name: &str) -> String {
    name.to_ascii_lowercase()
}

fn read_lodges(b: &[u8]) -> Option<HashMap<Id, Lodging>> {
    let mut r = R(b);
    let all = r.list(|r| {
        let (mark, bytes, sig, trust) = (r.take()?, r.bytes(1024)?, r.take()?, r.u8()?);
        let lodge = Lodge::from_bytes(&bytes)?;
        let l = Lodging {
            lodge,
            bytes,
            sig,
            trust,
        };
        Some((mark, l))
    })?;
    Some(all.into_iter().collect())
}

fn write_lodges(dir: &Path, all: &HashMap<Id, Lodging>) -> Result<(), String> {
    let all: Vec<_> = all.iter().collect();
    let w = W(Vec::new()).list(&all, |w, (m, l)| {
        (w.raw(*m).bytes(&l.bytes)).raw(&l.sig).u8(l.trust)
    });
    veil::write(&dir.join("lodges.bin"), Lock::default(), &w.0)
}

/// Into those we know, if it is better than what we have. Whether it is.
fn learn(
    all: &mut HashMap<Id, Lodging>,
    (mark, bytes, sig): (Id, Vec<u8>, Proof),
    chosen: bool,
    needed: impl Fn(&Id) -> bool,
) -> bool {
    let real = signed_words(&mark, &lodge_words(&mark, &bytes), &sig);
    let trust = if real { 2 } else { u8::from(chosen) };
    if all.get(&mark).is_some_and(|l| trust <= l.trust) {
        return false;
    }
    let Some(lodge) = Lodge::from_bytes(&bytes) else {
        return false;
    };
    if all.len() >= crate::say::MOST_MARKS && !all.contains_key(&mark) {
        // (A group nobody here is of makes room.)
        let Some(m) = all.keys().find(|m| !needed(m)).copied() else {
            return false;
        };
        all.remove(&m);
    }
    let l = Lodging {
        lodge,
        bytes,
        sig: if real { sig } else { [0; 64] },
        trust,
    };
    all.insert(mark, l);
    true
}

/// What passwords are proven with, of the copy in this folder: of the groups
/// whose own hand is under it.
pub fn kept_lodges(dir: &Path) -> Vec<(Id, Vec<u8>, Proof)> {
    let b = veil::read(&dir.join("lodges.bin"), Lock::default()).unwrap_or_default();
    let all = read_lodges(&b).unwrap_or_default().into_iter();
    all.filter(|(_, l)| l.trust == 2)
        .map(|(m, l)| (m, l.bytes, l.sig))
        .collect()
}

/// What another directory told of passwords, beside a copy of its pilots.
pub fn keep_lodges(dir: &Path, new: Vec<(Id, Vec<u8>, Proof)>) {
    keep(dir, new, false);
}

fn keep(dir: &Path, new: Vec<(Id, Vec<u8>, Proof)>, chosen: bool) {
    let b = veil::read(&dir.join("lodges.bin"), Lock::default()).unwrap_or_default();
    let mut all = read_lodges(&b).unwrap_or_default();
    let mut news = false;
    for l in new {
        news |= learn(&mut all, l, chosen, |_| true);
    }
    if news {
        let _ = write_lodges(dir, &all);
    }
}

/// Nobody has it any more: passwords of this group are proven with a new one
/// (each player's once he has set another password).
pub fn fresh_lodge(dir: &Path, mark: Id) {
    let b = veil::read(&dir.join("lodges.bin"), Lock::default()).unwrap_or_default();
    if read_lodges(&b).is_some_and(|all| all.contains_key(&mark)) {
        return;
    }
    keep(dir, vec![(mark, Lodge::default().bytes(), [0; 64])], true);
}

fn open_lodges(
    dir: &Path,
    mark: Id,
    key: &Key,
    people: &People,
) -> Result<HashMap<Id, Lodging>, String> {
    let at = dir.join("lodges.bin");
    let gone = || {
        format!(
            "The file lodges.bin is missing or damaged. Put back your last copy of the folder {}.",
            dir.display()
        )
    };
    match veil::read(&at, Lock::default()) {
        Ok(b) => return read_lodges(&b).ok_or_else(gone),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(gone()),
    }
    let mut all = HashMap::new();
    let old = veil::read(&dir.join("passwords.key"), Lock::default()).ok();
    let bytes = match old {
        Some(b) => Some(b),
        None if mark == key.id() && people.is_empty() => Some(Lodge::default().bytes()),
        None if mark == key.id() => return Err(gone()),
        // (It comes from another directory.)
        None => None,
    };
    if let Some(bytes) = bytes {
        let sig = match mark == key.id() {
            true => key.sign_words(&lodge_words(&mark, &bytes)),
            false => [0; 64],
        };
        let lodge = Lodge::from_bytes(&bytes).ok_or_else(gone)?;
        let trust = if sig == [0; 64] { 1 } else { 2 };
        let l = Lodging {
            lodge,
            bytes,
            sig,
            trust,
        };
        all.insert(mark, l);
    }
    write_lodges(dir, &all)?;
    Ok(all)
}

impl Desk {
    /// The same from a game or a zone, whose copy may be all that is left of a
    /// directory: only with the group's own hand under it, and only once one
    /// of its pilots is here. The others stay in `all`.
    fn learn_from_copy(&mut self, all: &mut Vec<(Id, Vec<u8>, Proof)>) {
        if all.is_empty() {
            return;
        }
        let (now, later) =
            (std::mem::take(all).into_iter()).partition(|l| self.people.has_of(&l.0));
        *all = later;
        let now: Vec<(Id, Vec<u8>, Proof)> = now;
        for (mark, bytes, sig) in now {
            let known = self.lodges.get(&mark).is_some_and(|l| l.trust == 2);
            if !known && signed_words(&mark, &lodge_words(&mark, &bytes), &sig) {
                self.learn_lodge((mark, bytes, sig), false);
                self.log
                    .push("pilots of another directory can fly here now".into());
            }
        }
    }

    /// What passwords of a group are proven with, from another directory.
    fn learn_lodge(&mut self, l: (Id, Vec<u8>, Proof), chosen: bool) {
        let (mark, ours) = (l.0, self.mark);
        let people = &self.people;
        let needed = |m: &Id| {
            let of = |id| people.story(id).is_some_and(|s| s.mark == *m);
            *m == ours || people.ids().any(of)
        };
        if !learn(&mut self.lodges, l, chosen, needed) {
            return;
        }
        let l = &self.lodges[&mark];
        self.learned.push((mark, l.bytes.clone(), l.sig));
        if let Err(e) = write_lodges(&self.dir, &self.lodges) {
            self.log.push(format!("ERROR {e}"));
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod lines;
#[cfg(test)]
mod many;
