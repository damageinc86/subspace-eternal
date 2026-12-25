//! Totals in the place of details (owner, 2026-12-25): while people play,
//! every page is kept, so that all games can compare. When somebody comes or
//! goes, and at the end, one entry says what the pages since the last such
//! entry come to; everybody there counts it again and signs it. After the
//! session the pages themselves go, and the record stays small: the totals,
//! each match's table, and who signed.
//!
//! An entry of totals names the fingerprint of the entry before the first
//! page it stands for, so the chain holds without the pages. Of each entry
//! left out it keeps a short print, so that whoever remembers one of them
//! still finds it.

use super::*;

/// The start of an entry's fingerprint.
pub type Print = [u8; 8];

/// A match that was on when the totals were written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Going {
    pub kind: String,
    pub start: u64,
    pub seconds: u32,
    /// It began after this entry.
    pub begin: u32,
    pub alone: bool,
    pub sums: BTreeMap<u32, Stats>,
}

/// A match that ended: it went on after entry `begin`, up to `end`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Won {
    pub begin: u32,
    pub end: u32,
    pub odd: bool,
    /// Of these pages of it, some can't be confirmed by all: nobody but the
    /// host was there, or somebody without a record.
    pub alone: bool,
    pub game: Match,
}

/// Somebody who was there: whether as the host, his first page and his last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Was {
    pub host: bool,
    pub first: u32,
    pub last: u32,
}

/// What the entries after `from` come to, up to the one before this.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sum {
    pub from: u32,
    pub hash: Hash,
    pub prints: Vec<Print>,
    /// When the first and the last page were written.
    pub times: (u64, u64),
    pub seconds: u64,
    pub others: u32,
    /// The pages said what happened, one by one.
    pub lists: bool,
    pub here: BTreeMap<u32, Was>,
    pub seen: BTreeMap<u32, u64>,
    /// In this season, and of the one before (for all time only).
    pub did: BTreeMap<u32, Record<u32>>,
    pub old: BTreeMap<u32, Record<u32>>,
    pub scores: BTreeMap<u32, Score>,
    /// Kills on people and on bots while nobody but the host was there.
    pub unseen: BTreeMap<u32, (u64, u64)>,
    /// Signatures under what is left out, or before it, each with the
    /// fingerprint it is under.
    pub sigs: Vec<(Sig, Hash)>,
    pub odd: Vec<String>,
    pub going: Option<Going>,
    pub matches: Vec<Won>,
}

pub fn print(h: &Hash) -> Print {
    let mut p = [0; 8];
    p.copy_from_slice(&h[..8]);
    p
}

/// Totals tried one by one, if not all can go.
const MOST_TRIES: usize = 40;

fn unhex(t: &str) -> Option<Vec<u8>> {
    let good = t.len().is_multiple_of(2) && t.is_ascii();
    let all = (0..t.len()).step_by(2);
    good.then(|| {
        all.map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok())
            .collect()
    })?
}

impl Sum {
    pub fn write(&self) -> String {
        let mut t = format!(
            "sum\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            self.from,
            hex(&self.hash),
            self.times.0,
            self.times.1,
            self.seconds,
            self.others,
            u8::from(self.lists)
        );
        t += &format!("prints\t{}\n", hex(&self.prints.concat()));
        for (n, w) in &self.here {
            let host = u8::from(w.host);
            t += &format!("was\t{n}\t{host}\t{}\t{}\n", w.first, w.last);
        }
        for (n, time) in &self.seen {
            t += &format!("seen\t{n}\t{time}\n");
        }
        for (now, all) in [(1, &self.did), (0, &self.old)] {
            for (n, r) in all {
                t += &format!("total\t{n}\t{now}\t{}\n", r.stats.write());
                for (whom, k) in &r.beaten {
                    t += &format!("total-beat\t{n}\t{now}\t{whom}\t{k}\n");
                }
            }
        }
        for (n, s) in &self.scores {
            t += &score_line(*n, s);
        }
        for (n, (people, bots)) in &self.unseen {
            t += &format!("unseen\t{n}\t{people}\t{bots}\n");
        }
        for (s, hash) in &self.sigs {
            let (sig, hash) = (hex(&s.sig), hex(hash));
            t += &format!("agreed\t{}\t{}\t{}\t{sig}\t{hash}\n", s.page, s.who, s.from);
        }
        for o in &self.odd {
            t += &format!("odd\t{}\n", plain(o));
        }
        if let Some(g) = &self.going {
            let kind = plain(&g.kind);
            let alone = u8::from(g.alone);
            let (start, seconds) = (g.start, g.seconds);
            t += &format!("going\t{kind}\t{start}\t{seconds}\t{}\t{alone}\n", g.begin);
            for (n, s) in &g.sums {
                t += &format!("part\t{n}\t{}\n", s.write());
            }
        }
        for w in &self.matches {
            let (odd, alone) = (u8::from(w.odd), u8::from(w.alone));
            t += &format!("won\t{}\t{}\t{odd}\t{alone}\n", w.begin, w.end);
            t += &w.game.write(true);
        }
        t
    }

    pub(super) fn begin(f: &[&str]) -> Option<Sum> {
        let [_, from, hash, first, last, seconds, others, lists] = f[..] else {
            return None;
        };
        Some(Sum {
            from: from.parse().ok()?,
            hash: id(hash)?,
            times: (first.parse().ok()?, last.parse().ok()?),
            seconds: seconds.parse().ok()?,
            others: others.parse().ok()?,
            lists: yes(lists)?,
            ..Default::default()
        })
    }

    /// One more line of it.
    pub(super) fn line(&mut self, f: &[&str]) -> Option<()> {
        match f[..] {
            ["prints", all] => {
                let all = unhex(all)?;
                let whole = all.len().is_multiple_of(8);
                self.prints = whole.then(|| {
                    let one = |p: &[u8]| p.try_into().unwrap_or_default();
                    all.chunks(8).map(one).collect()
                })?;
            }
            ["was", n, host, first, last] => {
                let w = Was {
                    host: yes(host)?,
                    first: first.parse().ok()?,
                    last: last.parse().ok()?,
                };
                self.here.insert(n.parse().ok()?, w);
            }
            ["seen", n, time] => {
                self.seen.insert(n.parse().ok()?, time.parse().ok()?);
            }
            ["total", n, now, stats] => {
                let r = self.of(now)?.entry(n.parse().ok()?).or_default();
                r.stats = Stats::read(stats)?;
            }
            ["total-beat", n, now, whom, k] => {
                let r = self.of(now)?.entry(n.parse().ok()?).or_default();
                r.beaten.insert(whom.parse().ok()?, k.parse().ok()?);
            }
            ["score", n, points, kill_points, wins, losses] => {
                let s = Score {
                    points: points.parse().ok()?,
                    kill_points: kill_points.parse().ok()?,
                    wins: wins.parse().ok()?,
                    losses: losses.parse().ok()?,
                };
                self.scores.insert(n.parse().ok()?, s);
            }
            ["agreed", page, who, from, sig, hash] => self.sigs.push((
                Sig {
                    page: page.parse().ok()?,
                    who: who.parse().ok()?,
                    from: from.parse().ok()?,
                    sig: proof(sig)?,
                },
                id(hash)?,
            )),
            ["unseen", n, people, bots] => {
                let k = (people.parse().ok()?, bots.parse().ok()?);
                self.unseen.insert(n.parse().ok()?, k);
            }
            ["odd", what] => self.odd.push(what.into()),
            ["going", kind, start, seconds, begin, alone] => {
                self.going = Some(Going {
                    kind: kind.into(),
                    start: start.parse().ok()?,
                    seconds: seconds.parse().ok()?,
                    begin: begin.parse().ok()?,
                    alone: yes(alone)?,
                    sums: BTreeMap::new(),
                });
            }
            ["part", n, stats] => {
                let g = self.going.as_mut()?;
                g.sums.insert(n.parse().ok()?, Stats::read(stats)?);
            }
            ["won", begin, end, odd, alone] => self.matches.push(Won {
                begin: begin.parse().ok()?,
                end: end.parse().ok()?,
                odd: yes(odd)?,
                alone: yes(alone)?,
                game: Match::default(),
            }),
            _ => return None,
        }
        Some(())
    }

    fn of(&mut self, now: &str) -> Option<&mut BTreeMap<u32, Record<u32>>> {
        Some(match yes(now)? {
            true => &mut self.did,
            false => &mut self.old,
        })
    }

    /// Whether these are the entries it stands for, as far as anybody can
    /// say who hasn't got them.
    pub(super) fn stands_for(&self, first: u32, last: u32, hash: &Hash) -> bool {
        self.from.checked_add(1) == Some(first)
            && (u64::from(last) + 1).checked_sub(first.into()) == Some(self.prints.len() as u64)
            && self.prints.last() == Some(&print(hash))
    }

    /// The short print of entry `n`, if it stands for it.
    fn print_of(&self, n: u32) -> Option<&Print> {
        let i = n.checked_sub(self.from)?.checked_sub(1)?;
        self.prints.get(i as usize)
    }
}

/// What a later page of the same record can't have less of.
fn less(all: Option<&Record<u32>>, part: &Record<u32>) -> bool {
    let none = Record::default();
    let all = all.unwrap_or(&none);
    let mut both = all.stats.clone();
    both.at_least(&part.stats);
    let beat = |(d, n): (&u32, &u32)| all.beaten.get(d).is_some_and(|m| m >= n);
    both != all.stats || !part.beaten.iter().all(beat)
}

impl Chain {
    /// The entry of totals for all pages since the last one: `None` if
    /// there are no pages.
    pub fn sum_up(&self) -> Option<Block> {
        let from = self.kept;
        let first = self.pages.partition_point(|p| p.entry <= from);
        let pages = &self.pages[first..];
        let mut s = Sum {
            from,
            hash: self.hash_at(from)?,
            prints: self.hashes[from as usize..].iter().map(print).collect(),
            times: (pages.first()?.time, pages.last()?.time),
            lists: self.lists,
            scores: self.run.scores.clone(),
            odd: self.run.odd.clone(),
            ..Default::default()
        };
        for p in pages {
            s.seconds = s.seconds.saturating_add(p.seconds);
            s.others = s.others.max(p.others);
            for (n, host) in &p.here {
                let w = s.here.entry(*n).or_insert(Was {
                    host: false,
                    first: p.entry,
                    last: p.entry,
                });
                w.host |= *host;
                w.last = p.entry;
            }
            if p.altered {
                continue;
            }
            for (n, r) in &p.full {
                s.seen.insert(*n, p.time);
                let (people, bots) = r.stats.kills();
                if (people, bots) != (0, 0) && self.others(p).is_empty() {
                    let k = s.unseen.entry(*n).or_default();
                    *k = (k.0.saturating_add(people), k.1.saturating_add(bots));
                }
                let all = if p.now { &mut s.did } else { &mut s.old };
                all.entry(*n).or_default().merge(r);
            }
        }
        // Signatures under totals, all of them; and under pages the last one
        // of whoever went without signing these: the others will.
        let end = pages.last()?.entry;
        let mut sigs: BTreeMap<(u32, u32, u32), Sig> = BTreeMap::new();
        for g in &self.run.sigs {
            let total = self.stay.binary_search(&g.page).is_ok();
            if !total && s.here.get(&g.who).is_some_and(|w| w.last == end) {
                continue;
            }
            let had = sigs.entry((g.who, g.from, if total { g.page } else { 0 }));
            let had = had.or_insert(*g);
            if had.page < g.page {
                *had = *g;
            }
        }
        let with_hash = |g: Sig| Some((g, self.hash_at(g.page)?));
        s.sigs = sigs.into_values().filter_map(with_hash).collect();
        let alone = |begin: u32, end: u32| {
            let mut its = pages.iter().filter(|p| p.entry > begin && p.entry <= end);
            its.any(|p| {
                let nobody = self.others(p).is_empty();
                let hosts = p.here.len() - self.others(p).len();
                nobody && (!p.did.is_empty() || p.entry == end) || p.others > 0 || hosts > 1
            })
        };
        s.going = self.open.as_ref().map(|o| Going {
            alone: alone(o.begin, u32::MAX),
            kind: o.kind.clone(),
            start: o.start,
            seconds: o.seconds,
            begin: o.begin,
            sums: o.sums.clone(),
        });
        let ended = self.matches.iter().filter(|m| m.end > from && !m.altered);
        s.matches = ended
            .map(|m| Won {
                begin: m.begin,
                end: m.end,
                odd: m.odd,
                alone: alone(m.begin, m.end),
                game: m.game.clone(),
            })
            .collect();
        Some(Block {
            persons: self.run.persons.clone(),
            sum: Some(s),
            ..Default::default()
        })
    }

    /// An entry of totals: if its pages are there they must come to the
    /// same; if not, it counts in their place.
    pub(super) fn total(&mut self, b: &Block, s: &Sum, before: Option<Block>, good: bool) {
        let entry = self.hashes.len() as u32;
        let alone = (self.gaps.last()).is_some_and(|g| g.1 + 1 == entry && g.0 == s.from + 1);
        if s.from != self.kept {
            self.flaw("its totals stand for more than pages");
        } else if !alone {
            if before.is_none_or(|x| x.write() != b.write()) {
                self.flaw("its totals aren't what the pages before it come to");
            }
        } else if good {
            self.count(s, entry);
        }
        // (From here on both ways are the same.)
        for p in &mut self.souls {
            (p.over, p.over_at) = ((0, 0, 0), self.seconds);
        }
    }

    fn count(&mut self, s: &Sum, entry: u32) {
        self.lists |= s.lists;
        self.seconds = self.seconds.saturating_add(s.seconds);
        let mut full = s.old.clone();
        for (now, all) in [(false, &s.old), (true, &s.did)] {
            for (n, r) in all {
                let Some(p) = self.soul(*n) else {
                    self.flaw("somebody nobody knows did something");
                    continue;
                };
                p.all.merge(r);
                if now {
                    p.season.merge(r);
                    p.reset.merge(&r.stats);
                    full.entry(*n).or_default().merge(r);
                }
            }
        }
        for (n, time) in &s.seen {
            if let Some(p) = self.soul(*n) {
                p.seen = *time;
            }
        }
        for (n, score) in &s.scores {
            if let Some(p) = self.soul(*n) {
                p.score = Some(*score);
            }
        }
        let room = 20usize.saturating_sub(self.odd.len());
        self.odd.extend(s.odd.iter().take(room).cloned());
        let hosts = s.here.iter().filter(|h| h.1.host);
        self.hosts.extend(hosts.map(|h| *h.0));
        let of = |(n, r): (&u32, &Record<u32>)| {
            let (people, bots) = r.stats.kills();
            (*n, people, bots, r.stats.deaths())
        };
        self.pages.push(PageInfo {
            entry,
            first: s.from + 1,
            time: s.times.1,
            seconds: s.seconds,
            now: true,
            here: s.here.iter().map(|(n, w)| (*n, w.host)).collect(),
            signed: BTreeSet::new(),
            altered: false,
            others: s.others,
            did: full.iter().map(of).collect(),
            full,
            deeds: Vec::new(),
            odd: false,
            total: Some(Total {
                here: s.here.clone(),
                since: s.times.0,
                unseen: s.unseen.clone(),
                alone: (s.matches.iter().filter(|w| w.alone).map(|w| w.begin))
                    .chain(s.going.iter().filter(|g| g.alone).map(|g| g.begin))
                    .collect(),
                agreed: Vec::new(),
            }),
        });
        let at = |pages: &[PageInfo], n: u32| pages.partition_point(|p| p.entry <= n);
        for w in &s.matches {
            self.entrants += w.game.entrants.len();
            if self.entrants > MOST_ENTRANTS {
                return self.flaw("more matches and players than there can be");
            }
            self.matches.push(Played {
                game: w.game.clone(),
                from: at(&self.pages, w.begin),
                to: self.pages.len() - 1,
                begin: w.begin,
                end: w.end,
                altered: false,
                odd: w.odd,
            });
        }
        self.open = s.going.as_ref().map(|g| Open {
            kind: g.kind.clone(),
            start: g.start,
            seconds: g.seconds,
            from: at(&self.pages, g.begin),
            begin: g.begin,
            sums: g.sums.clone(),
        });
    }

    /// Entries that aren't in the file any more.
    pub(super) fn skip(&mut self, first: u32, last: u32, hash: Hash, s: &Sum) {
        self.gaps.push((first, last));
        for p in &s.prints {
            let mut h = [0; 32];
            h[..8].copy_from_slice(p);
            self.hashes.push(h);
            self.digests.push([0; 32]);
        }
        self.head = hash;
    }

    pub(super) fn in_gap(&self, n: u32) -> bool {
        let i = self.gaps.partition_point(|g| g.1 < n);
        self.gaps.get(i).is_some_and(|g| g.0 <= n)
    }

    /// Whether entry `n` is, or was, the one with this fingerprint.
    pub fn holds(&self, n: u32, hash: &Hash) -> bool {
        match n.checked_sub(1).filter(|_| self.in_gap(n)) {
            Some(i) => {
                let had = self.hashes.get(i as usize);
                had.is_some_and(|h| print(h) == print(hash))
            }
            None => self.hash_at(n) == Some(*hash),
        }
    }

    /// The same entry in both.
    pub(super) fn both_hold(&self, other: &Chain, n: u32) -> bool {
        match (self.hash_at(n), other.hash_at(n)) {
            (Some(h), _) => other.holds(n, &h),
            (_, Some(h)) => self.holds(n, &h),
            _ => {
                let one = |c: &Chain| c.hashes.get(n as usize - 1).copied();
                one(self).is_some() && one(self) == one(other)
            }
        }
    }

    /// To show that the chain goes on from entry `n`, up to entry `to`:
    /// the entries' own fingerprints, and the totals that stand for some.
    pub fn proof_after(&self, n: u32, to: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut at = n + 1;
        while at <= to.min(self.hashes.len() as u32) {
            let gap = self.gaps.iter().find(|g| g.0 <= at && at <= g.1 + 1);
            let text = gap.and_then(|g| Some((g, self.totals.get(&(g.1 + 1))?)));
            // (At the entry of totals itself its own fingerprint will do.)
            match text.filter(|(g, _)| at <= g.1) {
                Some((g, (hash, text))) => {
                    out.push(1);
                    out.extend(hash);
                    out.extend((text.len() as u32).to_le_bytes());
                    out.extend(text.as_bytes());
                    at = g.1 + 2;
                }
                None => {
                    out.push(0);
                    out.extend(self.digests[at as usize - 1]);
                    at += 1;
                }
            }
        }
        out
    }

    /// Whether the host's record `self` says less than our own details
    /// `ours` of the same time: in words.
    pub fn falls_short(&self, ours: &Chain) -> Option<String> {
        let both = self.common(ours);
        // Only pages and signatures can go: what stays in ours must be there.
        let gone = |n: &&u32| **n <= both && self.in_gap(**n) && !ours.in_gap(**n);
        if ours.stay.iter().any(|n| gone(&n)) {
            return Some("something was left out that always stays".into());
        }
        let host = ours.hosts.iter().find(|n| !self.hosts.contains(n));
        if let Some(n) = host {
            let name = self.souls.get(*n as usize).map_or("?", |s| &s.name[..]);
            return Some(format!("{name}, who was the host, isn't called the host"));
        }
        let sums = self.pages.iter().filter(|p| p.total.is_some());
        for p in sums.filter(|p| p.first <= both) {
            let mine = |k: &&PageInfo| {
                k.total.is_none() && !k.altered && (p.first..=p.entry.min(both)).contains(&k.entry)
            };
            let mut part: BTreeMap<u32, Record<u32>> = BTreeMap::new();
            for (n, r) in ours.pages.iter().filter(mine).flat_map(|k| &k.full) {
                part.entry(*n).or_default().merge(r);
            }
            // All of those pages, or only some.
            let whole =
                p.entry <= both + 1 && ours.gaps.iter().all(|g| g.1 < p.first || g.0 >= p.entry);
            let more = |n: &u32| match p.full.get(n) {
                Some(r) if whole => part.get(n).is_none_or(|m| less(Some(m), r)),
                _ => false,
            };
            let short = part.iter().find(|(n, r)| less(p.full.get(n), r));
            let wrong = short.map(|s| *s.0);
            if let Some(n) = &wrong.or_else(|| p.full.keys().copied().find(more)) {
                let name = self.souls.get(*n as usize).map_or("?", |s| &s.name[..]);
                return Some(format!(
                    "the final totals of {name} aren't what your computer wrote down while you \
                     played"
                ));
            }
        }
        let ended = |c: &Chain| -> BTreeMap<u32, Match> {
            let all = c.matches.iter().filter(|m| m.end <= both);
            all.map(|m| (m.end, m.game.clone())).collect()
        };
        (ended(self) != ended(ours))
            .then(|| "a match isn't what your computer wrote down while you played".to_owned())
    }

    /// Whether nothing is lost with the pages these totals (entry `n`) stand
    /// for: everybody besides the host who confirmed any of them signed the
    /// totals too, or went before and his signature is in them.
    fn free(&self, n: u32, s: &Sum) -> bool {
        let first = self.pages.partition_point(|p| p.entry <= s.from);
        let pages = self.pages[first..].iter().take_while(|p| p.entry < n);
        let signed: BTreeSet<u32> = pages.flat_map(|p| p.signed.iter().copied()).collect();
        let mut others = signed.iter().filter(|w| !self.hosts.contains(w)).peekable();
        let exact = |w: u32| self.sealed.contains(&(n, w));
        let any = signed.iter().any(|w| !self.hosts.contains(w) && exact(*w));
        others.peek().is_none()
            || any && others.all(|w| exact(*w) || s.sigs.iter().any(|g| g.0.who == *w))
    }

    /// A chain's file without the pages that totals stand for. `last`: an
    /// entry that must stay (somebody signed for it). `None`: there is
    /// nothing to leave out.
    pub fn shrink(text: &str, last: Option<u32>) -> Option<String> {
        let (c, whole) = Chain::read(text)?;
        let (_, raw, _) = split(text)?;
        // What a signature that stays is under stays too.
        let mut needed: BTreeSet<u32> = last.into_iter().collect();
        let mut sums = Vec::new();
        for r in &raw {
            let b = Block::read(r.text).unwrap_or_default();
            if let Some(s) = b.sum.filter(|_| r.gap.is_none()) {
                if c.free(r.number, &s) {
                    sums.push((s.from + 1, r.number - 1));
                }
            }
        }
        let end = sums.last()?.1;
        for r in raw.iter().filter(|r| r.number > end) {
            let b = Block::read(r.text).unwrap_or_default();
            needed.extend(b.sigs.iter().map(|s| s.page));
        }
        // (Nor does anything go that is a proof against somebody.)
        let sound = c.first_flaw.unwrap_or(u32::MAX);
        sums.retain(|(a, b)| *b + 1 < sound && needed.range(*a..=*b).next().is_none());
        // All at once, or if that would lose something, one by one.
        let whole = &text[whole..];
        let all = c.without(&raw, &sums, whole);
        if sums.is_empty() || all.is_some() {
            return all.filter(|_| !sums.is_empty());
        }
        let (mut good, mut best) = (Vec::new(), None);
        for one in sums.into_iter().rev().take(MOST_TRIES) {
            good.insert(0, one);
            match c.without(&raw, &good, whole) {
                Some(t) => best = Some(t),
                None => drop(good.remove(0)),
            }
        }
        best
    }

    /// The file without these entries, if it still says the same.
    fn without(&self, raw: &[Raw], sums: &[(u32, u32)], tail: &str) -> Option<String> {
        let mut out = self.first_line();
        for r in raw {
            let i = sums.partition_point(|g| g.1 < r.number);
            if sums.get(i).is_some_and(|g| g.0 <= r.number) {
                continue;
            }
            let left_out = match r.gap {
                Some(g) => Some(g),
                None => (sums.iter().find(|g| g.1 + 1 == r.number))
                    .and_then(|g| Some((g.0, g.1, self.hash_at(g.1)?))),
            };
            if let Some((a, b, hash)) = left_out {
                out += &format!("~\t{a}\t{b}\t{}\n", hex(&hash));
            }
            out += &format!("{}=\t{}\t{}\n", r.text, r.number, hex(&r.hash));
        }
        out += tail;
        let (short, _) = Chain::read(&out)?;
        let same = short.souls == self.souls
            && short.head() == self.head()
            && short.flaws == self.flaws
            && short.season == self.season
            && short.matches.len() == self.matches.len()
            && (short.matches.iter().zip(&self.matches)).all(|(a, b)| {
                // (Nor may it be less sure than before, or more.)
                a.game == b.game && short.mark(a) == self.mark(b)
            })
            && short.sure() == self.sure();
        same.then_some(out)
    }
}

/// The other side of [`Chain::proof_after`]: where one gets to from the
/// entry one knows.
pub fn follow(known: (u32, Hash), proof: &[u8]) -> Option<(u32, Hash)> {
    let (mut n, mut hash) = known;
    let mut at = proof;
    let take = |at: &mut &[u8], count: usize| -> Option<Vec<u8>> {
        let (a, b) = at.split_at_checked(count)?;
        *at = b;
        Some(a.to_vec())
    };
    while !at.is_empty() {
        let kind = take(&mut at, 1)?[0];
        let next: Hash = take(&mut at, 32)?.try_into().ok()?;
        if kind == 0 {
            hash = link(&hash, &next);
            n = n.checked_add(1)?;
            continue;
        }
        let len = u32::from_le_bytes(take(&mut at, 4)?.try_into().ok()?);
        let text = take(&mut at, len as usize)?;
        let s = Block::read(std::str::from_utf8(&text).ok()?)?.sum?;
        let last = s.from.checked_add(s.prints.len() as u32)?;
        let known = match n == s.from {
            true => s.hash == hash,
            false => s.print_of(n) == Some(&print(&hash)),
        };
        if !known || !s.stands_for(s.from + 1, last, &next) {
            return None;
        }
        hash = link(&next, &net::cert::sha256(&text));
        n = last.checked_add(1)?;
    }
    Some((n, hash))
}
