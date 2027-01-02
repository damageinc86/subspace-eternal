//! This player's own eye on a beacon's record (owner, 2026-12-24: every
//! protection against a host who alters it). His game counts what it sees,
//! signs the pages that say the same, and remembers how far the record
//! went: next time the host must show that it goes on from there.
//!
//! Only fingerprints are kept for that, no names and no numbers: it is no
//! history that comes along anywhere.

use super::copies::{Copies, Copy, Found};
use super::notes::Notes;
use super::session::Welcome;
use net::link::Link;
use net::msg::{FlagNews, Said, Score, ToClient, ToServer};
use net::player::{signed, ChainKey, Id, Key, Note, Proof};
use server::chain::{follow, replaced};
use server::chain::{
    label, link, Block, Chain, End, Hash, Page, Party, PersonLine, Returned, What,
};
use server::records::{Mark, Match, Number, Record, Stats, View};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const FIRST: &str = "subspace-eternal seen 1";
/// Faults kept for one arena.
const MOST_FAULTS: usize = 20;
/// Told in the chat in one visit.
const MOST_TOLD: usize = 3;
/// Pages known for checking the others' signatures.
const PAGES: u32 = 3000;
/// An own death the host still hasn't written down after this long is
/// missing.
const LATE: u32 = 12_000;
/// The host has this long to show what we ask for.
const PATIENCE: u32 = 6000;
/// Times are the host's and ours: they may be this far apart in all.
const APART: u64 = 3000;
/// Longest entry, in bytes, and most fingerprints taken.
const MOST_ENTRY: usize = 8 << 20;
const MOST_SINCE: usize = 128 << 20;
/// Of so many entries we know the fingerprints, and wait for the whole.
const HEADS: usize = 5000;
/// Bytes that wait for our copy at most.
const MOST_WAITING: usize = 16 << 20;
const FALSE_TOTALS: &str = "the totals the host wrote down aren't what the record comes to. Your \
                            game didn't sign them.";
/// Notes taken in from one message.
const MOST_HEARD: usize = 50;

/// What is kept of an arena's record between visits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub chain: Hash,
    /// Up to this entry, and its fingerprint.
    pub at: (u32, Hash),
    /// What we did after that entry, before we left (kills on people and
    /// bots, deaths); `None`: our game didn't end properly.
    pub rest: Option<(u64, u64, u64)>,
    /// How often a copy had been put in its place then.
    pub era: u32,
    /// What was wrong (seconds since 1970, in words).
    pub faults: Vec<(u64, String)>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(t: &str) -> Option<Hash> {
    let mut out = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

impl Memory {
    fn write(&self) -> String {
        let (n, h) = &self.at;
        let mut t = format!(
            "{FIRST}\nchain\t{}\nat\t{n}\t{}\n",
            hex(&self.chain),
            hex(h)
        );
        if let Some((people, bots, deaths)) = self.rest {
            t += &format!("rest\t{people}\t{bots}\t{deaths}\n");
        }
        t += &format!("era\t{}\n", self.era);
        for (time, what) in &self.faults {
            t += &format!("fault\t{time}\t{}\n", what.replace(['\n', '\t'], " "));
        }
        t + "end\n"
    }

    fn read(t: &str) -> Option<Memory> {
        let mut m = Memory::default();
        let mut lines = t.lines();
        if lines.next()? != FIRST {
            return None;
        }
        for l in lines {
            let f: Vec<&str> = l.split('\t').collect();
            match f[..] {
                ["chain", c] => m.chain = bytes(c)?,
                ["at", n, h] => m.at = (n.parse().ok()?, bytes(h)?),
                ["rest", a, b, c] => {
                    m.rest = Some((a.parse().ok()?, b.parse().ok()?, c.parse().ok()?));
                }
                ["era", n] => m.era = n.parse().ok()?,
                ["fault", time, what] => m.faults.push((time.parse().ok()?, what.into())),
                ["end"] => return Some(m),
                _ => return None,
            }
        }
        None
    }

    pub fn load(path: &Path) -> Option<Memory> {
        Memory::read(&net::veil::read_text(path, Default::default()).ok()?)
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        // (Two games on one computer may both write it.)
        let new = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::write(
            &new,
            net::veil::hide(Default::default(), self.write().as_bytes())?,
        )?;
        std::fs::rename(&new, path)
    }
}

/// Where the memory of an arena is kept: known by the beacon's certificate
/// and the zone, so another host's record of the same zone is another one.
pub fn path(dir: &Path, place: &[u8; 16]) -> PathBuf {
    dir.join("seen").join(hex(place) + ".txt")
}

/// The fingerprint of that arena of that beacon.
pub fn place(server: &[u8], zone: &str, arena: &str) -> [u8; 16] {
    let who = [server, b"\0", zone.as_bytes(), b"\0", arena.as_bytes()].concat();
    let mut out = [0; 16];
    out.copy_from_slice(&net::cert::sha256(&who)[..16]);
    out
}

/// What we keep of the arena besides our memory of it.
#[derive(Clone, Debug, Default)]
pub struct Keeps {
    pub place: [u8; 16],
    pub notes: Notes,
    /// `None`: no copy is kept.
    pub copies: Option<Copies>,
    /// Who the host is.
    pub host: String,
}

/// What one player did since the last page, as told by the beacon to all.
#[derive(Clone, Debug, Default)]
struct Tally {
    people: u64,
    bots: u64,
    deaths: u64,
    taken: u64,
    transferred: u64,
    dropped: u64,
    claimed: u64,
    tags: u64,
    /// Won and lost: flag games, rounds, matches.
    games: [u64; 2],
    rounds: [u64; 2],
    matches: [u64; 2],
    kings: [u64; 2],
    /// Crowns given at the start, won back, lost by dying, by time, by
    /// leaving.
    crowns: [u64; 5],
    /// Points gained: by kills, by flags. And those in the first score told
    /// of him, which may be from an earlier visit.
    points: [u64; 2],
    first: [u64; 2],
    /// He went or came meanwhile: something may have been left out.
    loose: bool,
}

/// What the check of a whole record is held against.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// We are a pilot here, who may have played on another computer too.
    elsewhere: bool,
    pub chain: Hash,
    /// What we remember from earlier visits, and what we saw in this one.
    before: Option<Memory>,
    pub now: (u32, Hash),
    /// Our label, name, and the entries there were when we came in.
    label: Hash,
    name: String,
    came: u32,
    host: String,
    /// What the beacon signed, to us or to others.
    notes: Vec<Note>,
    copies: Option<Copies>,
    /// A copy is being kept already.
    keeping: bool,
    era: u32,
    returned: Vec<Returned>,
}

#[derive(Clone, Debug)]
struct Seen {
    name: String,
    bot: bool,
    freq: u16,
    spectating: bool,
    left: bool,
    score: Option<Score>,
}

pub struct Witness {
    key: Key,
    /// Whom the record knows us by: that key, or the pilot whose computer
    /// this is.
    own: net::player::Id,
    pilot: bool,
    connection: [u8; 32],
    path: PathBuf,
    /// As it was before this visit, and as it is now.
    before: Option<Memory>,
    pub memory: Memory,
    /// Our own id, name.
    me: u16,
    signer: Option<ChainKey>,
    /// Our number in the chain.
    number: Option<u32>,
    persons: BTreeMap<u32, PersonLine>,
    /// The record's end when we came in, and what the host showed so far to
    /// prove that it goes on from what we remember.
    /// Its id.
    id: Hash,
    book: (u32, Hash),
    since: Vec<u8>,
    /// The record as it goes on now. It is remembered for next time once
    /// the host showed that it goes on from what we remember.
    head: (u32, Hash),
    /// He was asked for that then.
    proving: Option<u32>,
    /// Whether we are the host; in a public zone, all we were since we came
    /// (owners come and go).
    host: Vec<bool>,
    /// A public zone: it may have several owners.
    public: bool,
    /// Every page since this one we agreed with.
    agreed: Option<u32>,
    /// Time (in ticks) written down for each name, and when we came in.
    times: BTreeMap<String, u64>,
    began: u32,
    entry: Vec<u8>,
    batch: Vec<(u32, Hash, Page)>,
    /// Pages and what we signed.
    pages: BTreeMap<u32, (Hash, Option<(u32, Proof)>)>,
    seen: BTreeMap<u16, Seen>,
    tally: BTreeMap<String, Tally>,
    /// The zone plays Base Duel: rounds don't end a match there.
    duel: bool,
    /// So does Killer Wasp, whose teams have names.
    wasp: bool,
    /// Team versus: who has lost his last life only watches at the end, so
    /// who won is told by its own numbers.
    versus: bool,
    /// Matches that were won or ended since the last page.
    results: Vec<Result<String, String>>,
    /// The last matches that ended, and whether all pages of each while we were
    /// there said what we saw; and whether one of the match on now didn't.
    over: Vec<(Match, bool)>,
    spoilt: bool,
    /// How many games, rounds, matches and rounds for the crown everybody was
    /// told of.
    told_of: [u64; 4],
    /// The match on is such a round.
    king: bool,
    /// Who killed whom, as told to all: (dead, by).
    kills: Vec<(String, String)>,
    /// A match is on, as far as we were told of its beginning.
    playing: bool,
    /// Our deaths (by whom, when, his number) and damage the host hasn't written down.
    deaths: Vec<(String, u32, u16)>,
    hurt: u64,
    reset: bool,
    now: u32,
    keeps: Keeps,
    /// The key the beacon signs with, and its last word for an entry whose
    /// fingerprint we haven't seen.
    beacon: Id,
    era: u32,
    /// Copies put back, as the host says.
    returned: Vec<Returned>,
    /// What we had heard of this arena before its beacon said a word.
    heard: Vec<Note>,
    word: Option<(u32, Proof)>,
    /// Fingerprints of the last entries.
    heads: BTreeMap<u32, Hash>,
    /// Our copy, and entries that aren't in it yet. (`None`: not kept any
    /// more.)
    copy: Option<Copy>,
    /// The record itself, to count again what the host says it comes to;
    /// and totals we haven't signed because we hadn't got it yet.
    record: Option<Box<Chain>>,
    unsigned: Vec<(u32, Hash, Option<u32>)>,
    waiting: Option<Vec<(u32, String)>>,
    /// When our notes go to the others, and when they last did.
    pass_on: Option<u32>,
    passed_on: Option<u32>,
    new_notes: bool,
    notes_saved: u32,
    /// When deaths of ours were found missing.
    lost: Vec<u32>,
    /// Our copy has more in it than the host's record.
    found: Option<Found>,
    offered: bool,
    /// The host wants it: to be read, and sent bit by bit.
    pub give: Option<Found>,
    /// To be sent.
    pub say: Vec<ToServer>,
    /// For the chat, and the session log.
    pub notices: Vec<String>,
    told: usize,
}

impl Witness {
    /// Whether a copy of the record will be kept (some seconds after we
    /// came).
    #[cfg(test)]
    pub fn keeps_copies(&self) -> bool {
        self.keeps.copies.is_some()
    }

    /// This is a public zone, and here we are an owner of it or not.
    pub fn owner(&mut self, is: bool) {
        self.public = true;
        if !self.host.contains(&is) {
            self.host.push(is);
        }
    }

    /// `path`: from [`path`].
    pub fn new(
        (key, own): (Key, net::player::Id),
        link: &dyn Link,
        path: PathBuf,
        keeps: Keeps,
        me: &Welcome,
        now: u32,
    ) -> Witness {
        let before = Memory::load(&path);
        let seen = Seen {
            name: me.name.clone(),
            bot: false,
            freq: me.flying.freq,
            spectating: me.flying.spectating,
            left: false,
            score: None,
        };
        Witness {
            key,
            own,
            pilot: me.pilot,
            connection: link.connection().unwrap_or_default(),
            path,
            memory: before.clone().unwrap_or_default(),
            before,
            me: me.id,
            signer: None,
            number: None,
            persons: BTreeMap::new(),
            id: [0; 32],
            book: (0, [0; 32]),
            since: Vec::new(),
            head: (0, [0; 32]),
            proving: None,
            host: vec![me.host],
            public: false,
            agreed: None,
            times: BTreeMap::new(),
            began: now,
            entry: Vec::new(),
            batch: Vec::new(),
            pages: BTreeMap::new(),
            seen: [(me.id, seen)].into(),
            tally: BTreeMap::new(),
            duel: false,
            wasp: false,
            versus: false,
            results: Vec::new(),
            told_of: [0; 4],
            king: false,
            over: Vec::new(),
            spoilt: false,
            kills: Vec::new(),
            playing: false,
            deaths: Vec::new(),
            hurt: 0,
            reset: false,
            now,
            heard: keeps.notes.about(&keeps.place),
            keeps,
            beacon: [0; 32],
            era: 0,
            returned: Vec::new(),
            word: None,
            heads: BTreeMap::new(),
            copy: None,
            record: None,
            unsigned: Vec::new(),
            waiting: Some(Vec::new()),
            pass_on: None,
            passed_on: None,
            new_notes: false,
            notes_saved: now,
            lost: Vec::new(),
            found: None,
            offered: false,
            give: None,
            say: Vec::new(),
            notices: Vec::new(),
            told: 0,
        }
    }

    /// Something doesn't fit: kept, and told.
    fn fault(&mut self, what: String) {
        crate::freeze_log::event(format_args!("ERROR lan: record: {what}"));
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.told += 1;
        if self.told <= MOST_TOLD {
            self.notices.push(format!("Records: {what}"));
        }
        self.memory.faults.push((time, what));
        let more = self.memory.faults.len().saturating_sub(MOST_FAULTS);
        self.memory.faults.drain(..more);
        self.keep();
    }

    /// What checking the whole record came to: what is new is told.
    pub fn found(&mut self, c: &mut Checked) {
        for f in &c.flaws {
            self.once(&format!("checking all of it: {f}"));
        }
        if c.chain != self.id {
            return;
        }
        if let (Some((n, h)), Some((m, sig))) = (c.word, self.word) {
            if n == m {
                self.heads.insert(n, h);
                self.vouched(n, sig);
            }
        }
        if let (None, Some(mut r), Some(new)) = (&self.record, c.record.take(), &self.waiting) {
            let from = r.head().0;
            let mut wrong = Vec::new();
            for (n, text) in new.iter().filter(|e| e.0 > from) {
                let body = text.trim_end().rfind('\n').map_or("", |i| &text[..=i]);
                if !r.hear(body) {
                    wrong.push(*n);
                }
            }
            if r.head() == self.head {
                self.record = Some(r);
                for (n, hash, agreed) in std::mem::take(&mut self.unsigned) {
                    if wrong.contains(&n) {
                        self.fault(FALSE_TOTALS.into());
                    } else {
                        let signed = self.sign(n, hash, agreed);
                        self.say.extend(signed);
                    }
                }
            }
        }
        if let Some(copy) = c.copy.take() {
            self.copy = Some(copy);
            self.write_copy();
        } else if self.copy.is_none() {
            self.waiting = None;
        }
        if let (Some(f), None, false) = (&c.found, &self.found, self.offered) {
            crate::freeze_log::event(format_args!(
                "lan: our copy of the record has {} more matches: offered to the host",
                f.offer.matches
            ));
            self.found = Some(f.clone());
            if f.foreign {
                self.notices.push(format!(
                    "Your computer has records from another beacon whose host was called {} too, \
                     with {} matches this one doesn't have. If he is the same friend and lost \
                     them, type ?givecopy to offer them to him.",
                    f.offer.host, f.offer.matches
                ));
            } else {
                self.offer_copy();
            }
        }
    }

    /// Tell the host of our copy. False: we have none he could use.
    pub fn offer_copy(&mut self) -> bool {
        let Some(f) = self.found.as_ref().filter(|_| !self.offered) else {
            return false;
        };
        self.offered = true;
        self.say.push(ToServer::Offer(f.offer.clone()));
        true
    }

    /// What came since goes into our copy.
    fn write_copy(&mut self) {
        let (Some(copy), Some(all)) = (&mut self.copy, &mut self.waiting) else {
            return;
        };
        let done = copy.add(all);
        all.clear();
        if let Err(e) = done {
            crate::freeze_log::event(format_args!("ERROR lan: our copy of the record: {e}"));
            (self.copy, self.waiting) = (None, None);
        }
        self.sign_copy();
    }

    /// The beacon's last word stands beside the copy it is about.
    fn sign_copy(&mut self) {
        let notes = self.keeps.notes.about(&self.keeps.place);
        let of_it = |n: &&Note| n.chain == self.id && n.key == self.beacon;
        let (Some(n), Some(c)) = (notes.iter().find(of_it), &self.copy) else {
            return;
        };
        if n.entries <= c.entries && self.heads.get(&n.entries) == Some(&n.head) {
            if let Err(e) = c.signed(n.entries, &n.key, &n.sig) {
                crate::freeze_log::event(format_args!("ERROR lan: our copy of the record: {e}"));
            }
        }
    }

    /// The beacon signed how far its record goes: a note, once we know that
    /// it is so.
    fn vouched(&mut self, entries: u32, sig: Proof) {
        self.word = None;
        let Some(head) = self.heads.get(&entries).copied() else {
            // (From before we came: the whole record will show it.)
            self.word = (entries <= self.book.0).then_some((entries, sig));
            return;
        };
        let n = Note {
            place: self.keeps.place,
            chain: self.id,
            key: self.beacon,
            era: self.era,
            entries,
            head,
            sig,
        };
        if !n.is_real() {
            return self.once("the beacon's own signature isn't real");
        }
        self.new_notes |= self.keeps.notes.learn(n, true);
        self.sign_copy();
    }

    fn save_notes(&mut self) {
        if !std::mem::take(&mut self.new_notes) {
            return;
        }
        self.notes_saved = self.now;
        if let Err(e) = self.keeps.notes.save() {
            crate::freeze_log::event(format_args!("ERROR lan: notes of records: {e}"));
        }
    }

    /// A fault that would be told anew each time.
    pub fn once(&mut self, what: &str) {
        if !self.memory.faults.iter().any(|k| k.1 == what) {
            self.fault(what.to_owned());
        }
    }

    pub fn keep(&self) {
        if self.memory.chain != [0; 32] {
            if let Err(e) = self.memory.save(&self.path) {
                crate::freeze_log::event(format_args!("ERROR lan: memory of a record: {e}"));
            }
        }
    }

    #[cfg(test)]
    pub fn gift(&self) -> Option<Vec<u8>> {
        self.found.as_ref()?.read()
    }

    /// A game that doesn't sign.
    #[cfg(test)]
    pub fn forget(&mut self) {
        self.number = None;
    }

    /// What we tell the beacon about ourselves.
    pub fn sent(&mut self, m: &ToServer) {
        match m {
            ToServer::Died(d) => {
                let by = match self.seen.get(&d.killer) {
                    Some(k) if d.killer != self.me && !k.left => k.name.clone(),
                    _ => String::new(),
                };
                self.deaths.push((by, self.now, d.killer));
                // (We may die before we hear of the record; or never do.)
                if self.signer.is_none() && self.deaths.len() > 100 {
                    self.deaths.remove(0);
                }
            }
            ToServer::Hurt(all) => {
                self.hurt += all.iter().map(|h| u64::from(h.amount)).sum::<u64>();
            }
            ToServer::Flying(f) => {
                self.fly(self.me, f.freq, f.spectating);
            }
            ToServer::ScoreReset => self.reset = true,
            _ => {}
        }
    }

    fn fly(&mut self, id: u16, freq: u16, spectating: bool) {
        if let Some(s) = self.seen.get_mut(&id) {
            (s.freq, s.spectating) = (freq, spectating);
        }
    }

    /// What `id` did, if he is a person who is there.
    fn of(&mut self, id: u16) -> Option<&mut Tally> {
        let watching = self.signer.is_some();
        let s = self
            .seen
            .get(&id)
            .filter(|s| watching && !s.bot && !s.left)?;
        Some(self.tally.entry(s.name.clone()).or_default())
    }

    /// Everybody playing won or lost.
    fn won(&mut self, team: u16, which: impl Fn(&mut Tally) -> &mut [u64; 2]) {
        let playing: Vec<(u16, u16)> = (self.seen.iter())
            .filter(|(_, s)| !s.spectating)
            .map(|(id, s)| (*id, s.freq))
            .collect();
        for (id, freq) in playing {
            if let Some(t) = self.of(id) {
                which(t)[usize::from(freq != team)] += 1;
            }
        }
    }

    fn king_won(&mut self, winners: &[u16]) {
        self.told_of[3] += 1;
        let flying: Vec<u16> = (self.seen.iter())
            .filter(|(_, s)| !s.spectating)
            .map(|(id, _)| *id)
            .collect();
        for id in flying {
            let lost = usize::from(!winners.contains(&id));
            self.of(id).into_iter().for_each(|t| t.kings[lost] += 1);
        }
        let names = winners.iter().filter_map(|w| self.seen.get(w));
        let names: Vec<String> = names.map(|s| s.name.clone()).collect();
        let result = server::records::kings(&names);
        // (Beside another match it is only told of.)
        self.results
            .push(if self.king { Ok(result) } else { Err(result) });
    }

    pub fn watches(&self) -> bool {
        self.signer.is_some()
    }

    /// While we're leaving: no time passes.
    pub fn hear_now(&mut self, m: &ToClient) -> Vec<ToServer> {
        self.hear(m, self.now)
    }

    /// Everything the beacon says, in order. The answers.
    pub fn hear(&mut self, m: &ToClient, now: u32) -> Vec<ToServer> {
        self.now = now;
        let mut answers = std::mem::take(&mut self.say);
        if self.signer.is_none() {
            self.results.clear();
        }
        match m {
            ToClient::Entered {
                id,
                name,
                flying,
                bot,
                ..
            } => {
                let s = Seen {
                    name: name.clone(),
                    bot: *bot,
                    freq: flying.freq,
                    spectating: flying.spectating,
                    left: false,
                    score: None,
                };
                if !*bot && self.signer.is_some() {
                    // (He may not know what we know.)
                    self.pass_on.get_or_insert(now.wrapping_add(300));
                }
                // (A bot told of again has a new name only.)
                self.seen.insert(*id, s);
            }
            ToClient::Left { id } => {
                if let Some(t) = self.of(*id) {
                    t.loose = true;
                }
                if let Some(s) = self.seen.get_mut(id) {
                    s.left = true;
                }
            }
            ToClient::Flying { id, flying } => self.fly(*id, flying.freq, flying.spectating),
            ToClient::Killed { id, death } => {
                let bot = self.seen.get(id).is_some_and(|s| s.bot);
                let name = |id: &u16| self.seen.get(id).map(|s| s.name.clone());
                if self.signer.is_some() {
                    let both = name(id).zip(name(&death.killer));
                    self.kills.extend(both);
                }
                if let Some(t) = self.of(*id) {
                    t.deaths += 1;
                }
                if death.killer != *id {
                    if let Some(t) = self.of(death.killer) {
                        *(if bot { &mut t.bots } else { &mut t.people }) += 1;
                    }
                }
            }
            ToClient::Score { id, score } => {
                let Some(s) = self.seen.get_mut(id) else {
                    return answers;
                };
                let had = s.score.replace(*score);
                let of = |s: &Score| [s.kill_points, s.points.saturating_sub(s.kill_points)];
                let (was, is) = (of(&had.unwrap_or_default()), of(score));
                if let Some(t) = self.of(*id) {
                    for i in 0..2 {
                        let more = is[i].saturating_sub(was[i]).max(0) as u64;
                        t.points[i] += more;
                        if had.is_none() {
                            t.first[i] = more;
                        }
                    }
                }
            }
            ToClient::FlagNews(n) => match *n {
                FlagNews::Taken { player, .. } => {
                    self.of(player).into_iter().for_each(|t| t.taken += 1)
                }
                FlagNews::Claimed { player, .. } => {
                    self.of(player).into_iter().for_each(|t| t.claimed += 1)
                }
                FlagNews::Dropped { player, count } => {
                    let t = self.of(player);
                    t.into_iter().for_each(|t| t.dropped += u64::from(count))
                }
                FlagNews::Transferred { to, count, .. } => {
                    if let Some(t) = self.of(to) {
                        t.taken += u64::from(count);
                        t.transferred += u64::from(count);
                    }
                }
                FlagNews::Won { team, points } => {
                    self.told_of[0] += 1;
                    self.won(team, |t| &mut t.games);
                    self.results
                        .push(Ok(format!("Freq {team} won {points} points")));
                }
                FlagNews::Reset => self.results.push(Err("nobody won".into())),
                _ => {}
            },
            ToClient::Match(_) => self.duel = true,
            ToClient::ModeState(b) => match b.first() {
                Some(&modes::versus::VERSION) => self.versus = true,
                _ => self.wasp = true,
            },
            ToClient::Says(s) => match *s {
                Said::RoundWon { team } => {
                    self.told_of[1] += 1;
                    self.won(team, |t| &mut t.rounds);
                    if !self.duel && !self.wasp {
                        self.results.push(Ok(format!("Freq {team} won")));
                    }
                }
                Said::MatchWon { team } => {
                    if !self.versus {
                        self.told_of[2] += 1;
                        self.won(team, |t| &mut t.matches);
                    }
                    let name = match self.wasp {
                        true => modes::wasp::game::TEAMS[usize::from(team == 1)].to_owned(),
                        false => format!("Freq {team}"),
                    };
                    self.results.push(Ok(format!("{name} won ")));
                }
                Said::MatchDrawn => self.results.push(Ok("Draw ".into())),
                Said::Tag { player } => self.of(player).into_iter().for_each(|t| t.tags += 1),
                Said::CrownsGiven { ref pilots } => {
                    for p in pilots {
                        self.of(*p).into_iter().for_each(|t| t.crowns[0] += 1);
                    }
                }
                Said::Crown { player, cause, .. } => {
                    let i = usize::from(cause).min(4);
                    self.of(player).into_iter().for_each(|t| t.crowns[i] += 1);
                }
                Said::KingWon { ref winners, .. } => self.king_won(winners),
                _ => {}
            },
            ToClient::Book {
                id,
                entries,
                head,
                key,
                era,
                persons,
            } => {
                (self.beacon, self.era) = (*key, *era);
                self.begin(id, *entries, head, persons, &mut answers);
                self.pass_on = Some(now.wrapping_add(200));
            }
            ToClient::Vouched { entries, sig } => self.vouched(*entries, *sig),
            ToClient::Notes(all) => {
                let mut new = 0;
                // (Some at a time: they are checked while we play.)
                let luck = now as usize % all.len().max(1);
                for n in all
                    .iter()
                    .cycle()
                    .skip(luck)
                    .take(all.len().min(MOST_HEARD))
                {
                    new += usize::from(self.keeps.notes.learn(*n, false));
                }
                self.new_notes |= new > 0;
            }
            ToClient::Give => {
                // (Once, and only what we offered.)
                if self.offered && self.give.is_none() {
                    self.give = self.found.take();
                }
                if self.give.is_some() {
                    self.notices.push(
                        "The host wants his records back: your copy is on its way to him.".into(),
                    );
                }
            }
            ToClient::Since { last, data } => {
                if self.proving.is_some() && self.since.len() < MOST_SINCE {
                    self.since.extend(data);
                }
                if *last && self.proving.is_some() {
                    self.goes_on();
                }
            }
            ToClient::Entry { last, data } => {
                self.entry.extend(data);
                if self.entry.len() > MOST_ENTRY {
                    self.entry.clear();
                    self.stop("the host sends entries without end".into());
                }
                if *last {
                    let e = std::mem::take(&mut self.entry);
                    self.turn(&String::from_utf8_lossy(&e), &mut answers);
                }
            }
            _ => {}
        }
        answers
    }

    /// We're in: whose record this is, and whether we know it.
    fn begin(
        &mut self,
        id: &Hash,
        entries: u32,
        head: &Hash,
        persons: &str,
        a: &mut Vec<ToServer>,
    ) {
        let signer = self.key.for_chain(id);
        // A pilot signs with his first computer's key: the record knows only
        // one of each.
        if self.signs() {
            a.push(ToServer::Signer {
                key: signer.id(),
                proof: signer.prove(&self.connection),
            });
        }
        self.signer = Some(signer);
        self.id = *id;
        (self.book, self.head) = ((entries, *head), (entries, *head));
        self.heads.insert(entries, *head);
        let told = Block::read(persons).unwrap_or_default();
        for p in told.persons {
            self.person(p);
        }
        // (Whether that is really in the record, the check of it shows.)
        self.returned = told.returned;
        // What happened before isn't for us to judge.
        self.tally.clear();
        self.results.clear();
        self.kills.clear();
        let knew = self.before.as_ref().map(|b| (b.chain == *id, b.at));
        match knew {
            Some((true, (n, _))) if n < entries => {
                // Remembered once he showed that it goes on from there.
                self.proving = Some(self.now);
                a.push(ToServer::Remembers(n));
                return;
            }
            Some((true, at)) if at != self.head => self.missing(),
            Some((false, _)) => self.gone(
                "this beacon began a new record since you last played here. The old one, with \
                 what was in it, is gone.",
            ),
            _ => {}
        }
        self.remember(*id);
    }

    /// From now on this is the record we know.
    fn remember(&mut self, chain: Hash) {
        (self.memory.chain, self.memory.at) = (chain, self.head);
        self.memory.rest = None;
        self.memory.era = self.era;
        self.keep();
    }

    /// Nothing after this can be judged.
    fn stop(&mut self, what: String) {
        self.signer = None;
        self.tally.clear();
        self.fault(what);
    }

    /// Every tick.
    pub fn tick(&mut self, now: u32) {
        self.now = now;
        let late = |t: u32| now.wrapping_sub(t) >= PATIENCE;
        if self.proving.is_some_and(late) {
            self.proving = None;
            self.fault(
                "the host doesn't show that this beacon's record goes on from what your computer \
                 remembers."
                    .into(),
            );
        }
        if now.wrapping_sub(self.notes_saved) >= 3000 {
            self.save_notes();
        }
        let due = |t: u32| now.wrapping_sub(t) as i32 >= 0;
        let rested = self.passed_on.is_none_or(|t| now.wrapping_sub(t) >= 2000);
        if self.pass_on.is_some_and(due) && rested {
            (self.pass_on, self.passed_on) = (None, Some(now));
            let all = self.keeps.notes.some(net::msg::MOST_NOTES);
            if !all.is_empty() {
                self.say.push(ToServer::Notes(all));
            }
        }
    }

    fn signs(&self) -> bool {
        self.key.id() == self.own
    }

    /// The chain we are in.
    fn chain(&self) -> Hash {
        self.id
    }

    /// For checking the whole record as it is now.
    pub fn known(&self) -> Known {
        Known {
            elsewhere: self.pilot,
            chain: self.id,
            before: self.before.clone(),
            now: self.head,
            label: label(&self.id, &self.own),
            name: self
                .seen
                .get(&self.me)
                .map_or(String::new(), |s| s.name.clone()),
            came: self.book.0,
            host: self.keeps.host.clone(),
            notes: (self.keeps.notes.about(&self.keeps.place).into_iter())
                .chain(self.heard.clone())
                .chain(self.word.map(|(entries, sig)| Note {
                    place: self.keeps.place,
                    chain: self.id,
                    key: self.beacon,
                    era: self.era,
                    entries,
                    // (Not known: the check finds it.)
                    head: [0; 32],
                    sig,
                }))
                .collect(),
            copies: self.keeps.copies.clone(),
            keeping: self.copy.is_some(),
            era: self.era,
            returned: self.returned.clone(),
        }
    }

    fn missing(&mut self) {
        self.gone(
            "this beacon's record isn't the one your computer remembers from last time: something \
             in it was changed or is missing. (If the host's computer lost power, the last \
             entries can be missing too.)",
        );
    }

    /// What we remember isn't there: because a copy was put back, or else
    /// something is wrong.
    fn gone(&mut self, wrong: &str) {
        let why = self.before.as_ref().and_then(|b| {
            let r = replaced(&self.returned, &self.id, &b.chain, b.at.0, b.era)?;
            Some(put_back(r))
        });
        self.fault(why.unwrap_or_else(|| wrong.to_owned()));
    }

    /// The host showed what came after the entry we remember.
    fn goes_on(&mut self) {
        self.proving = None;
        let Some(b) = &self.before else { return };
        let (n, hash) = b.at;
        let all = std::mem::take(&mut self.since);
        if follow((n, hash), &all) != Some(self.book) {
            self.missing();
        } else {
            crate::freeze_log::event(format_args!(
                "lan: the record goes on from entry {n} as remembered, now {}",
                self.book.0
            ));
        }
        self.remember(self.id);
    }

    fn person(&mut self, p: PersonLine) {
        let Some(signer) = &self.signer else { return };
        let mine = p.label == label(&self.chain(), &self.own);
        let other = |k: &PersonLine| k.label != p.label || k.key.is_some() && k.key != p.key;
        if mine {
            self.number = Some(p.number);
            if self.signs() && p.key.is_some_and(|k| k != signer.id()) {
                self.fault("it names another signing key as yours".into());
            }
        } else if self.persons.get(&p.number).is_some_and(other) {
            self.fault(format!("the signing key of {} was swapped", p.name));
        }
        self.persons.insert(p.number, p);
    }

    /// A new entry of the record.
    fn turn(&mut self, text: &str, a: &mut Vec<ToServer>) {
        if self.signer.is_none() {
            return;
        }
        let end = text.strip_suffix('\n').and_then(|t| {
            let at = t.rfind('\n').map_or(0, |i| i + 1);
            let (n, h) = t[at..].strip_prefix("=\t")?.split_once('\t')?;
            Some((&text[..at], n.parse::<u32>().ok()?, bytes(h)?))
        });
        let (n, before) = self.head;
        let new = end.and_then(|(body, number, hash)| {
            let real = link(&before, &net::cert::sha256(body.as_bytes()));
            (number == n + 1 && hash == real).then_some((body, hash))
        });
        let Some((body, hash)) = new else {
            // (Told once: nothing after it can fit.)
            return self.stop("the host's entries don't follow each other".into());
        };
        let n = n + 1;
        self.head = (n, hash);
        self.heads.insert(n, hash);
        while self.heads.len() > HEADS {
            self.heads.pop_first();
        }
        if let Some(w) = &mut self.waiting {
            w.push((n, text.to_owned()));
            if w.len() > HEADS {
                // (The whole record never came.)
                self.waiting = None;
            } else if w.iter().map(|e| e.1.len()).sum::<usize>() > MOST_WAITING {
                self.waiting = None;
            } else if w.len() >= 50 {
                self.write_copy();
            }
        }
        if self.proving.is_none() && self.memory.chain == self.id {
            self.memory.at = self.head;
        }
        let Some(b) = Block::read(body) else {
            return self.fault(format!("entry {n} can't be read"));
        };
        let right = self.record.as_mut().map(|r| r.hear(body));
        if b.sum.is_some() {
            // Everything we agreed with, in totals: they count only if they
            // come to the same when we count.
            match right {
                Some(true) => a.extend(self.sign(n, hash, self.agreed)),
                Some(false) => self.fault(FALSE_TOTALS.into()),
                None => self.unsigned.push((n, hash, self.agreed)),
            }
            self.keep();
            return self.write_copy();
        }
        for p in b.persons {
            self.person(p);
        }
        for g in &b.sigs {
            let (Some((h, mine)), Some(p)) = (self.pages.get(&g.page), self.persons.get(&g.who))
            else {
                continue;
            };
            let good = match Some(g.who) == self.number {
                true => *mine == Some((g.from, g.sig)),
                false => {
                    let good = |k: net::player::Id| signed(&k, &self.id, h, g.from, &g.sig);
                    p.key.is_some_and(good)
                }
            };
            if !good {
                let name = p.name.clone();
                self.fault(format!("a signature in the name of {name} isn't his"));
            }
        }
        if b.cleared.is_some() && b.cleared == self.number && !std::mem::take(&mut self.reset) {
            self.fault("your score was reset, but not by you".into());
        }
        if let Some(p) = b.page {
            let more = p.more;
            self.batch.push((n, hash, p));
            if !more {
                self.judge(a);
                self.keep();
                self.write_copy();
            }
        }
    }

    /// Our signature under totals, if we agreed with all pages we were there
    /// for.
    fn sign(&mut self, n: u32, hash: Hash, agreed: Option<u32>) -> Option<ToServer> {
        let from = agreed.filter(|_| self.signs())?;
        let sig = self.signer.as_ref()?.sign(&hash, from);
        self.pages.insert(n, (hash, Some((from, sig))));
        Some(ToServer::Signed { page: n, from, sig })
    }

    /// Whether the pages of this moment say what we saw. If so we sign them.
    fn judge(&mut self, a: &mut Vec<ToServer>) {
        let batch = std::mem::take(&mut self.batch);
        let wrong = self.compare(&batch);
        let me = self.number;
        for (_, _, p) in &batch {
            self.spoilt |= wrong.is_some();
            if let Some(End::Match(m)) = &p.end {
                let here = me.is_some_and(|me| p.here.iter().any(|h| h.0 == me));
                self.over.extend(here.then(|| (m.clone(), !self.spoilt)));
                let old = self.over.len().saturating_sub(8);
                self.over.drain(..old);
            }
            // (A new one begins behind the page.)
            self.spoilt &= p.begin.is_none();
            if let Some((kind, _)) = &p.begin {
                self.king = kind == server::records::KING;
            }
            self.playing = p.begin.is_some() || self.playing && p.end.is_none();
        }
        self.tally.clear();
        self.results.clear();
        self.told_of = [0; 4];
        self.kills.clear();
        let last = batch.last().map_or(0, |p| p.0);
        if let Some(why) = &wrong {
            let what = format!(
                "the host's record says something else than your game saw ({why}). Your game \
                 didn't sign it."
            );
            self.fault(what);
            a.push(ToServer::Differs {
                page: last,
                why: why.clone(),
            });
        }
        for (n, hash, p) in batch {
            let here = self
                .number
                .is_some_and(|me| p.here.iter().any(|h| h.0 == me));
            if !here || wrong.is_some() {
                self.agreed = None;
                self.pages.insert(n, (hash, None));
                continue;
            }
            let from = *self.agreed.get_or_insert(n);
            let sig = self.signer.as_ref().map(|s| (from, s.sign(&hash, from)));
            if let Some((from, sig)) = sig {
                a.push(ToServer::Signed { page: n, from, sig });
            }
            self.pages.insert(n, (hash, sig));
        }
        self.pages.retain(|k, _| k + PAGES > last);
    }

    /// Whether that is the match we saw; `None`: we didn't see it.
    pub fn saw(&self, g: &accounts::results::Game) -> Option<bool> {
        // (One with that number that never was in the record is none we saw.)
        let of = |o: &&(Match, bool)| o.0.head.number == g.number;
        let (m, good) = self.over.iter().rfind(of)?;
        Some(*good && server::results::is_match(g, m, &self.id))
    }

    /// What is different, in words.
    fn compare(&mut self, batch: &[(u32, Hash, Page)]) -> Option<String> {
        let mut did: BTreeMap<u32, Record<u32>> = BTreeMap::new();
        for (_, _, p) in batch {
            for (n, _) in &p.here {
                did.entry(*n).or_default();
            }
            for (n, r) in &p.did {
                did.entry(*n).or_default().merge(r);
            }
        }
        // Our own deaths: only we know them all.
        let mut wrong = None;
        if let Some(r) = self.number.and_then(|me| did.get(&me)) {
            let s = &r.stats;
            let deaths = s.deaths();
            let taken = s.get(Number::Taken);
            if deaths > self.deaths.len() as u64 {
                wrong = Some("deaths of yours".to_owned());
            } else if taken > self.hurt {
                wrong = Some("damage you took".to_owned());
            }
            self.hurt = self.hurt.saturating_sub(taken);
        }
        wrong = wrong.or_else(|| self.present(batch));
        wrong = wrong.or_else(|| self.one_by_one(batch));
        let elapsed = u64::from(self.now.wrapping_sub(self.began));
        let mut times = Vec::new();
        for (n, r) in &did {
            let Some(p) = self.persons.get(n) else {
                wrong = wrong.or(Some("somebody nobody knows".into()));
                continue;
            };
            let (name, mine) = (p.name.clone(), Some(*n) == self.number);
            let t = self.tally.get(&name).cloned().unwrap_or_default();
            let s = &r.stats;
            let mut check = |what: &str, says: u64, low: u64, high: u64| {
                let low = if t.loose { 0 } else { low };
                if !(low..=high).contains(&says) && wrong.is_none() {
                    let saw = if low == high {
                        low.to_string()
                    } else {
                        format!("{low} to {high}")
                    };
                    wrong = Some(format!("{what} of {name}: {says}, not {saw}"));
                }
            };
            let (people, bots) = s.kills();
            // Those of us he killed: the host may not have them all yet.
            let of_us = self.deaths.iter().filter(|d| d.0 == name).count() as u64;
            check("kills of people", people, t.people, t.people + of_us);
            let beaten = r.beaten.values().map(|k| u64::from(*k)).sum();
            check("people he beat", beaten, 0, people);
            check("kills of bots", bots, t.bots, t.bots);
            if !mine {
                let deaths = s.deaths();
                check("deaths", deaths, t.deaths, t.deaths);
            }
            for (what, number, saw) in [
                ("flags taken", Number::FlagsTaken, t.taken),
                ("flags won", Number::FlagsWon, t.transferred),
                ("flags dropped", Number::FlagsDropped, t.dropped),
                ("flags claimed", Number::FlagsClaimed, t.claimed),
                ("tiles touched", Number::Tags, t.tags),
                ("rounds with a crown", Number::KingRounds, t.crowns[0]),
                ("crowns won back", Number::CrownsBack, t.crowns[1]),
                ("crowns lost by dying", Number::CrownsDied, t.crowns[3]),
                ("crowns lost by time", Number::CrownsExpired, t.crowns[4]),
            ] {
                check(what, s.get(number), saw, saw);
            }
            // (A round begun anew takes them too; of one who leaves it is
            // written down before it is told.)
            let left = s.get(Number::CrownsLeft);
            let most = t.crowns[2] + u64::from(t.loose);
            check("crowns lost by leaving", left, 0, most);
            let rounds = |a, b| s.get(a) + s.get(b);
            let told_of = self.told_of;
            for (k, (what, says, saw)) in [
                (
                    "games won or lost",
                    [s.get(Number::GamesWon), s.get(Number::GamesLost)],
                    t.games,
                ),
                (
                    "rounds won or lost",
                    [
                        rounds(Number::RoundsWon, Number::DuelsWon),
                        rounds(Number::RoundsLost, Number::DuelsLost),
                    ],
                    t.rounds,
                ),
                (
                    "matches won or lost",
                    [s.get(Number::MatchesWon), s.get(Number::MatchesLost)],
                    t.matches,
                ),
                (
                    "rounds for the crown won or lost",
                    [s.get(Number::KingWon), s.get(Number::KingLost)],
                    t.kings,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                for i in 0..2 {
                    // (Which ship and team we have ourselves the host may not
                    // know yet, or not allow; the others see what he has.)
                    let (low, high) = if mine {
                        (0, told_of[k])
                    } else {
                        (saw[i], saw[i])
                    };
                    check(what, says[i], low, high);
                }
            }
            for (i, number) in [Number::KillPoints, Number::FlagPoints].iter().enumerate() {
                let low = t.points[i] - t.first[i];
                let says = s.get(*number);
                // All of the first score told, or nothing of it.
                let (a, b) = (low, t.points[i]);
                if says != a {
                    check("points", says, b, b);
                }
            }
            // (Told in steps, and it takes a moment to come.)
            let time = s.get(Number::Played).saturating_add(s.get(Number::Watched));
            let sum = self
                .times
                .get(&name)
                .copied()
                .unwrap_or(0)
                .saturating_add(time);
            check("time", sum, 0, elapsed + APART);
            times.push((name, sum));
        }
        if wrong.is_none() {
            self.times.extend(times);
        }
        self.deaths_written(&did);
        wrong.or_else(|| self.ends(batch))
    }

    /// Kill by kill, among those who were there all the time.
    fn one_by_one(&self, batch: &[(u32, Hash, Page)]) -> Option<String> {
        if batch.iter().any(|(_, _, p)| !p.recount()) {
            return Some("its totals don't add up from what happened".into());
        }
        let me = self.seen.get(&self.me).map(|s| s.name.clone());
        let steady = |n: &String| !self.tally.get(n).is_some_and(|t| t.loose);
        let name = |p: &Party<u32>| match p {
            Party::Person(n) => self.persons.get(n).map(|p| p.name.clone()),
            Party::Bot(n) | Party::Other(n) => Some(n.clone()).filter(|n| !n.is_empty()),
        };
        let mut says: BTreeMap<(String, String), i64> = BTreeMap::new();
        for d in batch.iter().flat_map(|p| p.2.deeds.iter().flatten()) {
            if let What::Kill { dead, by, .. } = &d.what {
                // (Who isn't there any more has no name.)
                let (Some(dead), Some(by)) = (name(dead), name(by)) else {
                    continue;
                };
                *says.entry((dead, by)).or_default() += 1;
            }
        }
        let persons: BTreeSet<&String> = self.persons.values().map(|p| &p.name).collect();
        let concerns = |k: &(String, String)| persons.contains(&k.0) || persons.contains(&k.1);
        for k in self.kills.iter().filter(|k| concerns(k)) {
            *says.entry(k.clone()).or_default() -= 1;
        }
        for ((dead, by), n) in says {
            // Of our own deaths nobody tells us: we know them ourselves.
            let ours = Some(&dead) == me.as_ref();
            // (While word of it was on the way another bot may have come in the
            // place of the one who did it.)
            let now = |id: &u16| self.seen.get(id).is_some_and(|s| s.bot && s.name == by);
            let known =
                |d: &&(String, u32, u16)| d.0 == by || d.0.is_empty() || by == dead || now(&d.2);
            let most = match ours {
                true => self.deaths.iter().filter(known).count() as i64,
                false => 0,
            };
            if n > most && steady(&dead) && steady(&by) {
                return Some(format!("{by} killing {dead}, which didn't happen"));
            }
            if n < 0 && steady(&dead) && steady(&by) {
                return Some(format!("{by} killed {dead}, and it isn't in it"));
            }
        }
        None
    }

    /// Who was there, who is the host, and the scoreboard: as we see it.
    fn present(&self, batch: &[(u32, Hash, Page)]) -> Option<String> {
        let (_, _, page) = batch.last()?;
        let name = |n: &u32| self.persons.get(n).map(|p| &p.name[..]);
        let here: BTreeSet<&str> = page.here.iter().filter_map(|h| name(&h.0)).collect();
        let seen: BTreeSet<&str> = (self.seen.values())
            .filter(|s| !s.bot && !s.left)
            .map(|s| &s.name[..])
            .collect();
        if here.len() != page.here.len() || !here.is_subset(&seen) {
            return Some("somebody was there you don't see".into());
        }
        if here.len() + page.others as usize != seen.len() {
            return Some("somebody who is there is left out".into());
        }
        let hosts = page.here.iter().filter(|h| h.1).count();
        let mine = page.here.iter().find(|h| Some(h.0) == self.number);
        let many = hosts > 1 && !self.public;
        if many || mine.is_some_and(|m| !self.host.contains(&m.1)) {
            return Some("who the host is".into());
        }
        for (_, _, p) in batch {
            for (n, says) in &p.scores {
                let there = |s: &&Seen| Some(&s.name[..]) == name(n) && !s.left && !s.bot;
                let told = self.seen.values().find(there);
                if told.is_some_and(|s| s.score.unwrap_or_default() != *says) {
                    return Some(format!("the score of {}", name(n)?));
                }
            }
        }
        None
    }

    /// Our deaths the host has now are done with.
    fn deaths_written(&mut self, did: &BTreeMap<u32, Record<u32>>) {
        let own = self.number.and_then(|me| did.get(&me));
        let mut left = own.map_or(0, |r| r.stats.deaths()).min(1 << 20) as usize;
        for (n, r) in did {
            let Some(name) = self.persons.get(n).map(|p| p.name.clone()) else {
                continue;
            };
            let seen = self.tally.get(&name).map_or(0, |t| t.people);
            // (He can't have killed us more often than we died.)
            let most = r
                .stats
                .kills()
                .0
                .saturating_sub(seen)
                .min(self.deaths.len() as u64);
            for _ in 0..most {
                let his = self.deaths.iter().position(|d| d.0 == name);
                if let Some(i) = his.filter(|_| left > 0) {
                    self.deaths.remove(i);
                    left -= 1;
                }
            }
        }
        // As many as the page has: those by bots and our own doing first,
        // then whoever's (a killer who has left counts as ourselves).
        let known: Vec<&String> = self.persons.values().map(|p| &p.name).collect();
        for any in [false, true] {
            let left = &mut left;
            self.deaths.retain(|d| {
                let done = *left > 0 && (any || !known.contains(&&d.0));
                *left -= usize::from(done);
                !done
            });
        }
        let (now, before) = (self.now, self.deaths.len());
        self.deaths.retain(|d| now.wrapping_sub(d.1) < LATE);
        let late = before - self.deaths.len();
        // (One can be lost when two things happen in one moment.)
        self.lost.extend(std::iter::repeat_n(now, late));
        self.lost.retain(|t| now.wrapping_sub(*t) < 60_000);
        if self.lost.len() > 2 {
            let n = std::mem::take(&mut self.lost).len();
            self.fault(format!("{n} of your deaths aren't in it"));
        }
    }

    /// The results of matches must be those everybody was told.
    fn ends(&self, batch: &[(u32, Hash, Page)]) -> Option<String> {
        let ends: Vec<&End> = batch.iter().filter_map(|p| p.2.end.as_ref()).collect();
        let results: Vec<&str> = (ends.iter())
            .filter_map(|e| match e {
                End::Match(m) => Some(&m.head.result[..]),
                End::Dropped => None,
            })
            .collect();
        let fits = |said: &str, r: &str| match said.strip_suffix(' ') {
            // (The score follows.)
            Some(_) => r.starts_with(said),
            None => r == said,
        };
        for r in &results {
            let told = self.results.iter().any(|s| match s {
                Ok(s) | Err(s) => fits(s, r),
            });
            if !told && !r.is_empty() && *r != "not finished" {
                return Some(format!("a match's result: {r}"));
            }
        }
        for s in self.results.iter().flatten().filter(|_| self.playing) {
            let dropped = ends.contains(&&End::Dropped);
            if !dropped && !results.iter().any(|r| fits(s, r)) {
                return Some(format!("a match that ended isn't in it: {}", s.trim_end()));
            }
        }
        None
    }
}

impl Drop for Witness {
    fn drop(&mut self) {
        self.write_copy();
        self.save_notes();
        if self.signer.is_some() && self.proving.is_none() {
            let me = self.seen.get(&self.me).map(|s| s.name.clone());
            let t = me
                .and_then(|n| self.tally.get(&n).cloned())
                .unwrap_or_default();
            // (And what we haven't heard of yet.)
            self.memory.rest = Some((t.people + 2, t.bots + 2, self.deaths.len() as u64 + 1));
        }
        self.keep();
        // The session is over: its results stay.
        if let Some(c) = self.copy.take() {
            c.finish();
        }
    }
}

/// What came of checking a whole record.
#[derive(Debug, Default)]
pub struct Checked {
    pub good: bool,
    pub lines: Vec<String>,
    /// Those of them that say what is wrong.
    pub flaws: Vec<String>,
    /// How sure its matches are, by our own check.
    pub marks: BTreeMap<u32, Mark>,
    /// The record it was, our copy of it, and one of ours that has more.
    pub chain: Hash,
    /// Its fingerprint where the beacon signed it before we came.
    pub word: Option<(u32, Hash)>,
    pub record: Option<Box<Chain>>,
    pub copy: Option<Copy>,
    pub found: Option<Found>,
}

fn put_back(r: &Returned) -> String {
    format!(
        "on {} the host put a player's copy of this record in the place of his own. What came \
         after that copy was made isn't in it any more.",
        crate::records_window::date(r.time)
    )
}

impl Checked {
    fn bad(&mut self, what: String) {
        self.good = false;
        self.lines.push(what.clone());
        self.flaws.push(what);
    }
}

/// One arena's chain: what to say of it.
pub fn judge_chain(name: &str, c: &Chain, out: &mut Checked) {
    let marks = c.marks();
    let count = |m: Mark| marks.values().filter(|x| **x == m).count();
    out.lines.push(format!(
        "{name}: {} entries. Matches confirmed by everyone: {}, by some: {}, by nobody: {}; \
         altered: {}.",
        c.head().0,
        count(Mark::Everyone),
        count(Mark::Few),
        count(Mark::Nobody),
        count(Mark::Altered)
    ));
    let altered = count(Mark::Altered);
    out.lines.extend(c.odd.iter().cloned());
    out.lines
        .extend(c.returned.iter().filter(|r| r.at != 0).map(|r| {
            let what = put_back(r);
            what[..1].to_uppercase() + &what[1..]
        }));
    for f in c.flaws.iter().take(MOST_FAULTS) {
        out.bad(f.clone());
    }
    if altered > 0 && c.flaws.is_empty() {
        out.bad(format!("{altered} matches were altered."));
    }
    out.marks.extend(marks);
}

/// The host sent his whole record of this arena: check all of it, every
/// signature too (on a thread of its own: it can take seconds).
pub fn check(data: &[u8], known: &Known) -> Checked {
    let mut out = Checked {
        good: true,
        ..Default::default()
    };
    let text = String::from_utf8_lossy(data);
    let parts = text.split_once('\n').and_then(|(place, rest)| {
        let place: usize = place.strip_prefix("place\t")?.parse().ok()?;
        let at = rest.find("\nend\n")? + 5;
        let view = View::read(&rest[..at])?;
        let (chain, whole) = Chain::read(&rest[at..])?;
        Some((place, view, chain, &rest[at..at + whole]))
    });
    let Some((place, view, c, whole)) = parts else {
        out.bad("What the host sent can't be read.".into());
        return out;
    };
    let name = view.arenas.get(place).map_or("this arena", |a| a);
    judge_chain(name, &c, &mut out);
    out.chain = c.id;
    let holds = |at: (u32, Hash)| c.holds(at.0, &at.1);
    let before = known.before.as_ref().filter(|b| b.chain == c.id);
    // (Not if the host put a copy back since.)
    let before = before.filter(|b| holds(b.at) || c.replaced(&c.id, b.at.0, b.era).is_none());
    // (He said that a copy was put back: the record must say so too.)
    if known.returned.iter().any(|r| !c.returned.contains(r)) || known.era != c.era {
        out.bad("It doesn't say of itself what the host says about copies put back.".into());
    }
    if c.id != known.chain || !holds(known.now) || before.is_some_and(|b| !holds(b.at)) {
        out.bad("It isn't the record your computer remembers.".into());
    } else if c.flaws.is_empty() {
        out.lines
            .push("It holds everything your computer remembers of it.".into());
    }
    // What it once signed must still be so.
    let mut left_out = 0;
    for n in known.notes.iter().filter(|n| n.chain == c.id) {
        let Some((i, k)) = c.keys.iter().enumerate().rfind(|k| k.1 .0 == n.key) else {
            continue;
        };
        let head = c.hash_at(n.entries);
        // (Its word from before we came: only now we see for what.)
        if n.head == [0; 32] {
            out.word = head.map(|h| (n.entries, h));
            continue;
        }
        if c.holds(n.entries, &n.head) || !n.is_real() {
            continue;
        }
        if c.replaced(&c.id, n.entries, n.era).is_some() {
            left_out = left_out.max(n.entries);
            continue;
        }
        // (A key that came with somebody's copy proves nothing about the
        // host.)
        if i + 1 == c.keys.len() || k.1 == c.era {
            out.bad(format!(
                "This beacon once signed that its record had {} entries, and they aren't the \
                 ones it shows now: something was changed or taken out.",
                n.entries
            ));
            break;
        }
    }
    if left_out > 0 {
        let from = c.returned.iter().filter(|r| r.at != 0).map(|r| r.at).min();
        out.lines.push(format!(
            "Before a copy was put back, this record had {left_out} entries. Those from {} on were \
             lost then.",
            from.unwrap_or(0)
        ));
    }
    if let Some(copies) = &known.copies {
        let (lines, found, short) = copies.compare(&c, &known.host);
        out.lines.extend(lines);
        if let Some(what) = short {
            out.bad(format!("In the host's record {what}."));
        }
        out.found = found;
        if c.flaws.is_empty() && c.id == known.chain && holds(known.now) && !known.keeping {
            match copies.keep(&c, whole, &mut out.found) {
                Ok(k) => out.copy = Some(k),
                Err(e) => crate::freeze_log::event(format_args!(
                    "ERROR lan: no copy of the record is kept: {e}"
                )),
            }
        }
    }
    let me = c.number_of(&known.label);
    if let (Some(me), Some(b)) = (me, before) {
        if !known.elsewhere && c.while_away(me, b.at.0, known.came, b.rest) {
            out.bad("It says you did something there while you were away.".into());
        }
    }
    let same = c.souls.iter().filter(|s| s.name == known.name).count();
    if same > 1 {
        out.lines.push(format!(
            "{same} different players were called {}: only one of them is you.",
            known.name
        ));
    }
    // What the window shows must be what it adds up to.
    let mut real: Vec<&Stats> = c.souls.iter().map(|s| &s.all.stats).collect();
    for p in &view.pilots {
        let Some(r) = p.all.get(&place).filter(|r| !r.stats.is_empty()) else {
            continue;
        };
        match real.iter().position(|s| **s == r.stats) {
            Some(i) => {
                real.swap_remove(i);
            }
            None => {
                let what = "aren't what the record adds up to";
                out.bad(format!("The numbers of {} {what}.", p.name));
            }
        }
    }
    for h in view.matches.iter().filter(|h| h.arena == place) {
        let ours = c.a_match(h.number).map(|m| &m.game.head);
        // (From before there were signatures: nobody confirmed that.)
        out.marks.entry(h.number).or_default();
        let same = ours.is_some_and(|o| {
            let shown = server::records::Head {
                mark: Mark::Nobody,
                ..h.clone()
            };
            *o == shown
        });
        if ours.is_some() && !same {
            out.bad(format!("Match {} isn't shown as it is written.", h.number));
        }
    }
    if c.flaws.is_empty() && c.id == known.chain {
        out.record = Some(Box::new(c));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_is_kept() {
        let d = crate::lan::testzone::folder("memory");
        let of = |server: u8| path(&d, &place(&[server; 32], "zone", "arena"));
        let p = of(1);
        assert_ne!(p, of(2), "another host");
        assert_eq!(Memory::load(&p), None);
        let m = Memory {
            chain: [3; 32],
            at: (7, [4; 32]),
            rest: Some((1, 2, 3)),
            era: 0,
            faults: vec![(5, "a\tb".into())],
        };
        m.save(&p).unwrap();
        let back = Memory::load(&p).unwrap();
        assert_eq!((back.chain, back.at, back.rest), (m.chain, m.at, m.rest));
        assert_eq!(back.faults, [(5, "a b".into())]);
        let _ = std::fs::remove_dir_all(d);
    }

    /// A beacon that says whatever the test wants, to Ann (0), who is in with
    /// Bob (1); Dave (2) is the host.
    struct Liar {
        w: Witness,
        chain: Chain,
        now: u32,
        dir: PathBuf,
    }

    fn flying() -> net::msg::Flying {
        net::msg::Flying {
            ship: 0,
            freq: 0,
            spectating: false,
            entries: 0,
        }
    }

    impl Liar {
        fn new(name: &str, before: impl FnOnce(&mut Memory)) -> Liar {
            let dir = crate::lan::testzone::folder(name);
            let key = Key::load_or_make(&dir).unwrap();
            let mut chain = Chain::new([5; 32]);
            let keys = [key.for_chain(&[5; 32]).id(), [2; 32], [3; 32]];
            for (i, name) in ["Ann", "Bob", "Dave"].iter().enumerate() {
                let mut label = [i as u8; 32];
                if i == 0 {
                    label = server::chain::label(&[5; 32], &key.id());
                }
                chain.add(&Block {
                    persons: vec![PersonLine {
                        number: i as u32,
                        label,
                        key: Some(keys[i]),
                        name: (*name).into(),
                    }],
                    ..Default::default()
                });
            }
            let mut m = Memory {
                chain: [5; 32],
                at: (1, chain.hash_at(1).unwrap()),
                ..Default::default()
            };
            before(&mut m);
            m.save(&dir.join("seen.txt")).unwrap();
            let me = Welcome {
                id: 0,
                name: "Ann".into(),
                zone: "z".into(),
                zone_name: "Z".into(),
                arena: 0,
                flying: flying(),
                pilot: false,
                host: false,
            };
            let net = net::memory::Net::new(1, 0, 0, 0);
            let own = key.id();
            let w = Witness::new(
                (key, own),
                &net.connect(),
                dir.join("seen.txt"),
                Keeps::default(),
                &me,
                0,
            );
            let mut l = Liar {
                w,
                chain,
                now: 0,
                dir,
            };
            for (id, name) in [(1, "Bob"), (2, "Dave")] {
                l.say(ToClient::Entered {
                    id,
                    name: name.into(),
                    flying: flying(),
                    already: true,
                    bot: false,
                });
            }
            l
        }

        fn say(&mut self, m: ToClient) -> Vec<ToServer> {
            self.now += 100;
            self.w.hear(&m, self.now)
        }

        fn begin(&mut self) -> Vec<ToServer> {
            let (entries, head) = self.chain.head();
            let persons = self.chain.souls.iter().enumerate().map(|(i, s)| {
                PersonLine {
                    number: i as u32,
                    label: s.label,
                    key: s.key,
                    name: s.name.clone(),
                }
                .write()
            });
            let m = ToClient::Book {
                id: self.chain.id,
                entries,
                head,
                key: [0; 32],
                era: 0,
                persons: persons.collect(),
            };
            self.say(m)
        }

        fn since(&mut self, n: u32) {
            let data = self.chain.proof_after(n, u32::MAX);
            self.say(ToClient::Since { last: true, data });
        }

        /// The honest page, changed by the test: whether she signed it.
        fn page(&mut self, f: impl FnOnce(&mut Page)) -> bool {
            let mut p = Page {
                seconds: 60,
                here: vec![(0, false), (1, false), (2, true)],
                ..Default::default()
            };
            f(&mut p);
            let data = self.chain.add(&Block {
                page: Some(p),
                ..Default::default()
            });
            let data = data.into_bytes();
            let answers = self.say(ToClient::Entry { last: true, data });
            let signed = |a: &ToServer| matches!(a, ToServer::Signed { .. });
            answers.iter().any(signed)
        }

        fn faults(&self) -> usize {
            self.w.memory.faults.len()
        }
    }

    impl Drop for Liar {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn lies_about_who_and_what_arent_signed() {
        let mut l = Liar::new("liar", |_| {});
        l.begin();
        l.since(1);
        assert!(l.page(|_| {}));
        assert_eq!(l.faults(), 0);
        let did = |n: Number, v: u64| {
            let mut r = Record::default();
            r.stats.add(n, v);
            r
        };
        type Lie = Box<dyn FnOnce(&mut Page)>;
        let score = |points| Score {
            points,
            ..Default::default()
        };
        let lies: Vec<(&str, Lie)> = vec![
            (
                "Bob left out",
                Box::new(|p| p.here = vec![(0, false), (2, true)]),
            ),
            ("one too many", Box::new(|p| p.others = 1)),
            ("she is the host", Box::new(|p| p.here[0].1 = true)),
            ("two hosts", Box::new(|p| p.here[1].1 = true)),
            (
                "a score",
                Box::new(move |p| {
                    let _ = p.scores.insert(1, score(999_999));
                }),
            ),
            (
                "her deaths",
                Box::new(move |p| {
                    let _ = p.did.insert(0, did(Number::DeathsBots, 5));
                }),
            ),
            (
                "a day in a minute",
                Box::new(move |p| {
                    let _ = p.did.insert(1, did(Number::Played, 8_640_000));
                }),
            ),
            (
                "kills without end",
                Box::new(move |p| {
                    let _ = p.did.insert(1, did(Number::KillsPeople, 1 << 59));
                }),
            ),
        ];
        for (i, (what, lie)) in lies.into_iter().enumerate() {
            assert!(!l.page(lie), "{what}");
            assert_eq!(l.faults(), i + 1, "{what}");
            // The next honest one is signed again, but doesn't stand for it.
            assert!(l.page(|_| {}), "after {what}");
        }
        let last = l.chain.head().0;
        assert_eq!(l.w.pages[&last].1.unwrap().0, last);
    }

    /// She dies in the moment before she hears of the record.
    #[test]
    fn a_death_before_the_record_is_known_counts() {
        let mut l = Liar::new("early", |_| {});
        let death = net::msg::Death {
            time: 0,
            killer: 0,
            x: 0,
            y: 0,
            vx: 0,
            vy: 0,
            bounty: 0,
            blow: None,
        };
        l.w.sent(&ToServer::Died(death));
        l.begin();
        l.since(1);
        let mut r = Record::default();
        r.stats.add(Number::DeathsOwn, 1);
        let once = r.clone();
        assert!(l.page(move |p| {
            p.did.insert(0, once);
        }));
        assert!(
            !l.page(move |p| {
                p.did.insert(0, r);
            }),
            "but only once"
        );
    }

    #[test]
    fn the_host_must_show_that_it_goes_on() {
        // He says nothing.
        let mut l = Liar::new("silent", |_| {});
        l.begin();
        l.w.tick(l.now + PATIENCE - 1);
        assert_eq!(l.faults(), 0);
        let kept = Memory::load(&l.dir.join("seen.txt")).unwrap();
        assert_eq!(kept.at.0, 1, "what she knew isn't lost before that");
        l.w.tick(l.now + PATIENCE);
        assert_eq!(l.faults(), 1);
        // He shows something else.
        let mut l = Liar::new("other", |m| m.at.1 = [9; 32]);
        l.begin();
        l.since(1);
        assert_eq!(l.faults(), 1);
        // She did something while she was away.
        let mut l = Liar::new("away", |m| m.rest = Some((0, 0, 0)));
        let mut r = Record::default();
        r.stats.add(Number::DeathsBots, 500);
        let p = Page {
            did: [(0, r)].into(),
            ..Default::default()
        };
        let mut text = l.chain.first_line();
        let mut c = Chain::new([5; 32]);
        for s in l.chain.souls.clone().iter().enumerate() {
            text += &c.add(&Block {
                persons: vec![PersonLine {
                    number: s.0 as u32,
                    label: s.1.label,
                    key: s.1.key,
                    name: s.1.name.clone(),
                }],
                ..Default::default()
            });
        }
        let page = Block {
            page: Some(p),
            ..Default::default()
        };
        text += &c.add(&page);
        l.chain = c;
        l.begin();
        l.since(1);
        assert_eq!(l.faults(), 0);
        let data = format!("place\t0\nzone\tz\nseason\t0\narena\ta\nend\n{text}");
        let c = check(data.as_bytes(), &l.w.known());
        assert!(
            !c.good && c.flaws[0].contains("while you were away"),
            "{:?}",
            c.lines
        );
    }

    fn checked(c: &Chain, text: &str, n: Note) -> Checked {
        let data = format!("place\t0\n{}{text}", View::default().write());
        let known = Known {
            chain: c.id,
            now: c.head(),
            era: c.era,
            returned: c.returned.clone(),
            notes: vec![n],
            ..Default::default()
        };
        check(data.as_bytes(), &known)
    }

    fn a_note(k: &Key, c: &Hash, era: u32, entries: u32) -> Note {
        let head = [7; 32];
        Note {
            place: [1; 16],
            chain: *c,
            key: k.id(),
            era,
            entries,
            head,
            sig: k.vouch(c, era, entries, &head),
        }
    }

    /// What a copy that was put back excuses, and what not.
    #[test]
    fn notes_and_copies_put_back() {
        let d = crate::lan::testzone::folder("excuses");
        let key = |n: &str| Key::at(&d.join(n)).unwrap();
        let (eve, dave) = (key("eve"), key("dave"));
        let mut c = Chain::new([5; 32]);
        let mut text = c.first_line();
        let first = Block {
            arena: Some(("n".into(), "a".into())),
            by: Some(eve.id()),
            ..Default::default()
        };
        let back = Block {
            returned: vec![Returned {
                id: [6; 32],
                entries: 9,
                time: 1,
                at: 2,
                era: 1,
            }],
            ..Default::default()
        };
        let own = Block {
            by: Some(dave.id()),
            ..Default::default()
        };
        for b in [first, back, own] {
            text += &c.add(&b);
        }
        assert_eq!(c.flaws, [""; 0]);
        // Eve gave the copy, and signs whatever she likes now.
        for era in 0..3 {
            let r = checked(&c, &text, a_note(&eve, &c.id, era, 1000));
            assert!(r.good, "{era}: {:?}", r.flaws);
        }
        // His own word since then holds.
        let r = checked(&c, &text, a_note(&dave, &c.id, 1, 1000));
        assert!(
            !r.good && r.flaws[0].contains("once signed"),
            "{:?}",
            r.lines
        );
        // From before: it is told, not held against him.
        let r = checked(&c, &text, a_note(&dave, &c.id, 0, 1000));
        assert!(r.good && r.lines.iter().any(|l| l.contains("had 1000 entries")));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Totals the host made up: she doesn't sign them, and says so; also if
    /// she can count them only later.
    #[test]
    fn false_totals_arent_signed() {
        for late in [false, true] {
            for lie in [false, true] {
                let mut l = Liar::new("totals", |_| {});
                l.begin();
                l.since(1);
                let had = Box::new(l.chain.clone());
                if !late {
                    l.w.record = Some(had.clone());
                }
                assert!(l.page(|_| {}));
                let mut b = l.chain.sum_up().unwrap();
                if lie {
                    let mut r = Record::default();
                    r.stats.add(Number::KillsPeople, 9999);
                    b.sum.as_mut().unwrap().did.insert(2, r);
                }
                let data = l.chain.add(&b).into_bytes();
                let t = l.chain.head().0;
                let mut said = l.say(ToClient::Entry { last: true, data });
                assert!(l.page(|_| {}));
                if late {
                    let mut c = Checked {
                        chain: l.chain.id,
                        record: Some(had),
                        ..Default::default()
                    };
                    l.w.found(&mut c);
                    said = std::mem::take(&mut l.w.say);
                }
                let mut said = said.iter();
                let signed = said.any(|s| matches!(s, ToServer::Signed { page, .. } if *page == t));
                assert_eq!((signed, l.faults()), (!lie, usize::from(lie)), "{late}");
            }
        }
    }
}
