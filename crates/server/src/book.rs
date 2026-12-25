//! A zone's scoreboard, kept between games (owner, 2026-12-24): who comes
//! back finds his points, wins and losses as he left them, until the host
//! resets the zone's scores. As ASSS's `persist` keeps the "reset"
//! interval, for each arena.

use crate::records::{
    hex, id, plain, read_matches, read_record, write_record, Match, Number, Pilot, Record, Stats,
    View, MOST_MATCHES, MOST_PILOTS,
};
use net::msg::Score;
use net::player::Id;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FIRST_LINE: &str = "subspace-eternal scores 3";
/// Version 2 had no points in the records, and no `reset`.
const FIRST_LINE_2: &str = "subspace-eternal scores 2";
/// Version 1 had the scoreboard only.
const FIRST_LINE_1: &str = "subspace-eternal scores 1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Arena {
    /// Its hidden number; empty for one that has none.
    number: String,
    name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Person {
    name: String,
    /// Seconds since 1970.
    seen: u64,
    /// By arena.
    scores: BTreeMap<usize, Score>,
    /// The records likewise: since the last reset, and of all time.
    season: BTreeMap<usize, Record<Id>>,
    all: BTreeMap<usize, Record<Id>>,
    /// For `?stats`: as `season`, but his own `?scorereset` clears it too.
    reset: BTreeMap<usize, Stats>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Inner {
    zone: String,
    /// Counts the resets.
    season: u32,
    /// Arenas only join; one that left the zone may come back.
    arenas: Vec<Arena>,
    people: BTreeMap<Id, Person>,
    /// Number of the last match.
    matches: u32,
}

/// A book, open in this game; no other one on this computer can have it.
#[derive(Debug)]
pub struct Book {
    path: PathBuf,
    inner: Mutex<(Inner, bool)>,
    /// The newest matches, and those not in the file yet.
    matches: Mutex<(Vec<Match>, Vec<Match>)>,
    _lock: File,
}

/// What a list of books shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub zone: String,
    pub players: usize,
    /// With a record.
    pub pilots: usize,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Inner {
    fn write(&self) -> String {
        let mut t = format!("{FIRST_LINE}\nzone\t{}\n", plain(&self.zone));
        t += &format!("season\t{}\nmatches\t{}\n", self.season, self.matches);
        for a in &self.arenas {
            t += &format!("arena\t{}\t{}\n", plain(&a.number), plain(&a.name));
        }
        for (key, p) in &self.people {
            t += &format!("player\t{}\t{}\t{}\n", hex(key), p.seen, plain(&p.name));
            for (arena, s) in &p.scores {
                t += &format!(
                    "score\t{arena}\t{}\t{}\t{}\t{}\n",
                    s.points, s.kill_points, s.wins, s.losses
                );
            }
            for (of, all) in [("season", &p.season), ("all", &p.all)] {
                for (arena, r) in all {
                    t += &write_record(r, *arena, of, |k| hex(k));
                }
            }
            for (arena, s) in &p.reset {
                t += &format!("reset\t{arena}\t{}\n", s.write());
            }
        }
        // Shows that it is whole.
        t + "end\n"
    }

    /// `None`: not a whole, sound book.
    fn read(text: &str) -> Option<Inner> {
        let mut lines = text.lines();
        let first = lines.next()?;
        if ![FIRST_LINE, FIRST_LINE_2, FIRST_LINE_1].contains(&first) {
            return None;
        }
        let mut b = Inner::default();
        let mut last = None;
        for l in lines {
            let f: Vec<&str> = l.split('\t').collect();
            match f[..] {
                ["zone", name] => b.zone = name.to_owned(),
                ["season", n] => b.season = n.parse().ok()?,
                ["matches", n] => b.matches = n.parse().ok()?,
                ["stats" | "beat", ..] => {
                    let p = b.people.get_mut(&last?)?;
                    if read_record(&f, &mut p.season, &mut p.all, id)? >= b.arenas.len() {
                        return None;
                    }
                }
                ["reset", arena, stats] => {
                    let arena: usize = arena.parse().ok()?;
                    if arena >= b.arenas.len() {
                        return None;
                    }
                    let p = b.people.get_mut(&last?)?;
                    p.reset.insert(arena, Stats::read(stats)?);
                }
                ["arena", number, name] => b.arenas.push(Arena {
                    number: number.to_owned(),
                    name: name.to_owned(),
                }),
                ["player", key, seen, name] => {
                    let key = id(key)?;
                    let p = Person {
                        name: name.to_owned(),
                        seen: seen.parse().ok()?,
                        ..Default::default()
                    };
                    b.people.insert(key, p);
                    last = Some(key);
                }
                ["score", arena, points, kill_points, wins, losses] => {
                    let arena: usize = arena.parse().ok()?;
                    if arena >= b.arenas.len() {
                        return None;
                    }
                    let s = Score {
                        points: points.parse().ok()?,
                        kill_points: kill_points.parse().ok()?,
                        wins: wins.parse().ok()?,
                        losses: losses.parse().ok()?,
                    };
                    b.people.get_mut(&last?)?.scores.insert(arena, s);
                }
                ["end"] => {
                    if first != FIRST_LINE {
                        b.people.values_mut().for_each(Person::catch_up);
                    }
                    return Some(b);
                }
                _ => return None,
            }
        }
        None
    }
}

impl Person {
    /// From an older version: his points were on the scoreboard only.
    fn catch_up(&mut self) {
        for (arena, r) in &self.season {
            self.reset.insert(*arena, r.stats.clone());
        }
        for (arena, s) in &self.scores {
            let mut points = Stats::default();
            for (which, n) in [
                (Number::KillPoints, s.kill_points),
                (Number::FlagPoints, s.points.saturating_sub(s.kill_points)),
            ] {
                points.add(which, n.max(0) as u64);
            }
            if !points.is_empty() {
                self.reset.entry(*arena).or_default().merge(&points);
                self.all.entry(*arena).or_default().stats.merge(&points);
                self.season.entry(*arena).or_default().stats.merge(&points);
            }
        }
    }
}

/// The file of a book's matches.
fn matches_path(path: &Path) -> PathBuf {
    path.with_extension("matches")
}

/// The matches in the file, the last `most`.
fn load_matches(path: &Path, most: usize) -> Vec<Match> {
    let text = std::fs::read(matches_path(path)).unwrap_or_default();
    let mut all = read_matches(&String::from_utf8_lossy(&text));
    all.drain(..all.len().saturating_sub(most));
    all
}

impl Inner {
    fn view(&self, matches: &[Match]) -> View {
        let name = |k: &Id| (self.people.get(k)).map_or("somebody".into(), |p| p.name.clone());
        let named = |all: &BTreeMap<usize, Record<Id>>| {
            (all.iter())
                .map(|(arena, r)| {
                    let mut n = Record::<String> {
                        stats: r.stats.clone(),
                        ..Default::default()
                    };
                    for (k, times) in &r.beaten {
                        *n.beaten.entry(name(k)).or_default() += times;
                    }
                    (*arena, n)
                })
                .collect()
        };
        let mut people: Vec<&Person> = (self.people.values())
            .filter(|p| !p.all.is_empty())
            .collect();
        people.sort_by_key(|p| std::cmp::Reverse(p.seen));
        View {
            zone: self.zone.clone(),
            season: self.season,
            arenas: self.arenas.iter().map(|a| a.name.clone()).collect(),
            pilots: (people.into_iter().take(MOST_PILOTS))
                .map(|p| Pilot {
                    name: p.name.clone(),
                    seen: p.seen,
                    season: named(&p.season),
                    all: named(&p.all),
                })
                .collect(),
            matches: matches.iter().rev().map(|m| m.head.clone()).collect(),
        }
    }
}

/// What the book in `path` shows, without opening it.
pub fn view(path: &Path) -> Option<View> {
    let b = Inner::read(&std::fs::read_to_string(path).ok()?)?;
    Some(b.view(&load_matches(path, MOST_MATCHES)))
}

/// One of its matches.
pub fn a_match(path: &Path, number: u32) -> Option<Match> {
    let all = load_matches(path, usize::MAX);
    all.into_iter().rev().find(|m| m.head.number == number)
}

/// The book in `path`, without opening it.
pub fn about(path: &Path) -> Option<About> {
    let b = Inner::read(&std::fs::read_to_string(path).ok()?)?;
    let with_score = b.people.values().filter(|p| !p.scores.is_empty()).count();
    let pilots = b.people.values().filter(|p| !p.all.is_empty()).count();
    Some(About {
        zone: b.zone,
        players: with_score,
        pilots,
    })
}

impl Book {
    /// Open the book in `path`, or begin it. Also what to tell the host.
    pub fn open(path: &Path, zone: &str) -> Result<(Book, Option<String>), String> {
        let fail = |e: std::io::Error| format!("the zone's scores can't be opened ({e})");
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        let lock = File::create(path.with_extension("lock")).map_err(fail)?;
        if lock.try_lock().is_err() {
            return Err("another copy of the game has this zone's scores open".into());
        }
        let mut note = None;
        let mut inner = match std::fs::read(path) {
            Ok(b) => match Inner::read(&String::from_utf8_lossy(&b)) {
                Some(b) => b,
                None => {
                    // Kept: somebody may want to look at it.
                    let aside = path.with_extension(format!("damaged-{}", now()));
                    std::fs::rename(path, aside).map_err(fail)?;
                    note = Some(
                        "The file with this zone's scores was damaged. It was put aside, and \
                         everybody starts at nothing."
                            .to_owned(),
                    );
                    Inner::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Inner::default(),
            Err(e) => return Err(fail(e)),
        };
        inner.zone = zone.to_owned();
        // (The matches are written first: after a crash the count is behind.)
        let last = load_matches(path, 1).last().map_or(0, |m| m.head.number);
        inner.matches = inner.matches.max(last);
        let book = Book {
            path: path.to_owned(),
            matches: Mutex::new((load_matches(path, MOST_MATCHES), Vec::new())),
            inner: Mutex::new((inner, true)),
            _lock: lock,
        };
        Ok((book, note))
    }

    fn with<T>(&self, f: impl FnOnce(&mut (Inner, bool)) -> T) -> T {
        f(&mut self.inner.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The zone's arenas now, (number, name): each one's place in the book.
    /// Known by number, else by name: also one built anew keeps its scores.
    pub fn places(&self, arenas: &[(String, String)]) -> Vec<usize> {
        self.with(|(b, changed)| {
            *changed = true;
            let mut out: Vec<Option<usize>> = vec![None; arenas.len()];
            for by_number in [true, false] {
                for (i, (number, name)) in arenas.iter().enumerate() {
                    if out[i].is_some() {
                        continue;
                    }
                    let same = |a: &Arena| {
                        if by_number {
                            !number.is_empty() && a.number == *number
                        } else {
                            a.name.eq_ignore_ascii_case(name)
                        }
                    };
                    let found = (0..b.arenas.len())
                        .find(|&at| same(&b.arenas[at]) && !out.contains(&Some(at)));
                    out[i] = found;
                }
            }
            (out.into_iter().zip(arenas))
                .map(|(at, (number, name))| {
                    let a = Arena {
                        number: number.clone(),
                        name: name.clone(),
                    };
                    match at {
                        Some(at) => {
                            b.arenas[at] = a;
                            at
                        }
                        None => {
                            b.arenas.push(a);
                            b.arenas.len() - 1
                        }
                    }
                })
                .collect()
        })
    }

    pub fn season(&self) -> u32 {
        self.with(|(b, _)| b.season)
    }

    pub fn score(&self, who: &Id, arena: usize) -> Option<Score> {
        self.with(|(b, _)| b.people.get(who)?.scores.get(&arena).copied())
    }

    /// His score now. One from before a reset (`season`) counts no more.
    pub fn put(&self, season: u32, who: &Id, name: &str, arena: usize, score: Score) {
        self.with(|(b, changed)| {
            if season != b.season || arena >= b.arenas.len() {
                return;
            }
            let p = b.people.entry(*who).or_default();
            if p.name == name && p.scores.get(&arena).copied().unwrap_or_default() == score {
                return;
            }
            p.name = name.to_owned();
            p.seen = now();
            if score == Score::default() {
                p.scores.remove(&arena);
            } else {
                p.scores.insert(arena, score);
            }
            *changed = true;
        });
    }

    /// What somebody did since the last time. From before a reset it counts
    /// for all time only.
    pub fn add(&self, season: u32, who: &Id, name: &str, arena: usize, new: &Record<Id>) {
        self.with(|(b, changed)| {
            if new.is_empty() || arena >= b.arenas.len() {
                return;
            }
            let now_season = season == b.season;
            let p = b.people.entry(*who).or_default();
            p.name = name.to_owned();
            p.seen = now();
            p.all.entry(arena).or_default().merge(new);
            if now_season {
                p.season.entry(arena).or_default().merge(new);
                p.reset.entry(arena).or_default().merge(&new.stats);
            }
            *changed = true;
        });
    }

    /// For `?stats`.
    pub fn stats(&self, who: &Id, arena: usize, forever: bool) -> Stats {
        self.with(|(b, _)| {
            let p = b.people.get(who)?;
            match forever {
                true => p.all.get(&arena).map(|r| r.stats.clone()),
                false => p.reset.get(&arena).cloned(),
            }
        })
        .unwrap_or_default()
    }

    /// His own `?scorereset`: as in ASSS, `?stats` begins anew. His records
    /// stay, those only the host resets.
    pub fn reset_own(&self, who: &Id, arena: usize) {
        self.with(|(b, changed)| {
            if let Some(p) = b.people.get_mut(who) {
                *changed |= p.reset.remove(&arena).is_some();
            }
        });
    }

    /// A match is over: it gets its number.
    pub fn add_match(&self, mut m: Match, arena: usize) {
        self.with(|(b, changed)| {
            b.matches += 1;
            m.head.number = b.matches;
            m.head.season = b.season;
            m.head.arena = arena;
            m.head.arena_name = b
                .arenas
                .get(arena)
                .map_or(String::new(), |a| a.name.clone());
            *changed = true;
        });
        let mut all = self.matches.lock().unwrap_or_else(|e| e.into_inner());
        all.1.push(m.clone());
        all.0.push(m);
        let more = all.0.len().saturating_sub(MOST_MATCHES);
        all.0.drain(..more);
    }

    pub fn view(&self) -> View {
        let all = self.matches.lock().unwrap_or_else(|e| e.into_inner());
        self.with(|(b, _)| b.view(&all.0))
    }

    pub fn a_match(&self, number: u32) -> Option<Match> {
        let all = self.matches.lock().unwrap_or_else(|e| e.into_inner());
        all.0.iter().find(|m| m.head.number == number).cloned()
    }

    /// New matches go to the end of their file.
    fn save_matches(&self) -> std::io::Result<()> {
        use std::io::Write;
        let new = {
            let mut all = self.matches.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut all.1)
        };
        if new.is_empty() {
            return Ok(());
        }
        let text: String = new.iter().map(|m| m.write(true)).collect();
        let r = File::options()
            .create(true)
            .append(true)
            .open(matches_path(&self.path))
            // (One that was cut off by a crash ends here.)
            .and_then(|mut f| f.write_all(format!("\n{text}").as_bytes()).map(|()| f))
            .and_then(|f| f.sync_all());
        if r.is_err() {
            let mut all = self.matches.lock().unwrap_or_else(|e| e.into_inner());
            all.1.splice(0..0, new);
        }
        r
    }

    /// The host's reset: everybody's scoreboard line, in every arena.
    pub fn reset(&self) {
        self.with(|(b, changed)| {
            b.season = b.season.wrapping_add(1);
            for p in b.people.values_mut() {
                p.scores.clear();
                p.season.clear();
                p.reset.clear();
            }
            *changed = true;
        });
    }

    /// Write it down if anything changed: beside the old one first, so that
    /// there is always a whole one.
    pub fn save(&self) -> Result<(), String> {
        self.save_matches()
            .map_err(|e| format!("the zone's matches can't be saved ({e})"))?;
        let text = self.with(|(b, changed)| std::mem::take(changed).then(|| b.write()));
        let Some(text) = text else { return Ok(()) };
        let new = self.path.with_extension("new");
        let r = (|| {
            use std::io::Write;
            let mut f = File::create(&new)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&new, &self.path)
        })();
        r.map_err(|e| {
            self.with(|(_, changed)| *changed = true);
            format!("the zone's scores can't be saved ({e})")
        })
    }
}

impl Drop for Book {
    fn drop(&mut self) {
        let _ = self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sse-book-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("z.scores")
    }

    fn arenas(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|a| (a.0.into(), a.1.into())).collect()
    }

    fn score(points: i64) -> Score {
        Score {
            points,
            kill_points: points / 2,
            wins: 3,
            losses: 1,
        }
    }

    #[test]
    fn scores_come_back_until_the_reset() {
        let p = at("back");
        let (ann, bob) = ([1; 32], [2; 32]);
        {
            let (b, note) = Book::open(&p, "Night").unwrap();
            assert_eq!(note, None);
            assert_eq!(b.places(&arenas(&[("n1", "a"), ("", "b")])), [0, 1]);
            b.put(0, &ann, "Ann\tx", 0, score(100));
            b.put(0, &ann, "Ann", 1, score(7));
            b.put(0, &bob, "Bob", 0, score(-5));
            b.put(9, &bob, "Bob", 0, score(50));
            assert!(Book::open(&p, "Night").is_err(), "open once only");
        }
        let (b, _) = Book::open(&p, "Night").unwrap();
        assert_eq!(b.score(&ann, 0), Some(score(100)));
        assert_eq!(b.score(&ann, 1), Some(score(7)));
        assert_eq!(b.score(&bob, 0), Some(score(-5)));
        assert_eq!(b.score(&bob, 1), None);
        let shown = About {
            zone: "Night".into(),
            players: 2,
            pilots: 0,
        };
        assert_eq!(about(&p), Some(shown));
        b.reset();
        // An arena that hasn't heard of the reset yet.
        b.put(0, &ann, "Ann", 0, score(100));
        assert_eq!((b.season(), b.score(&ann, 0)), (1, None));
        b.put(1, &ann, "Ann", 0, score(2));
        drop(b);
        let (b, _) = Book::open(&p, "Night").unwrap();
        assert_eq!((b.season(), b.score(&ann, 0)), (1, Some(score(2))));
        drop(b);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// The owner: just editing a zone changes nothing for anybody.
    #[test]
    fn an_arena_is_known_by_number_or_name() {
        let p = at("arenas");
        let (b, _) = Book::open(&p, "Night").unwrap();
        let first = arenas(&[("n1", "duel"), ("n2", "turf"), ("", "svs")]);
        assert_eq!(b.places(&first), [0, 1, 2]);
        // Another order, one renamed, one built anew, one numbered now.
        let later = arenas(&[("n9", "svs"), ("n2", "big turf"), ("n7", "duel")]);
        assert_eq!(b.places(&later), [2, 1, 0]);
        // One swapped its name with another: the number counts.
        let swapped = arenas(&[("n7", "big turf"), ("n2", "duel")]);
        assert_eq!(b.places(&swapped), [0, 1]);
        // Gone for a while, back again; and the same pack twice.
        assert_eq!(b.places(&arenas(&[("n5", "new")])), [3]);
        assert_eq!(b.places(&arenas(&[("n9", "svs"), ("n9", "svs")])), [2, 4]);
        drop(b);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_damaged_book_is_put_aside() {
        let p = at("damaged");
        let (b, _) = Book::open(&p, "Night").unwrap();
        b.places(&arenas(&[("", "a")]));
        b.put(0, &[1; 32], "Ann", 0, score(1));
        drop(b);
        let whole = std::fs::read_to_string(&p).unwrap();
        for bad in [
            &whole[..whole.len() - 5],
            "",
            &whole.replace("score\t0", "score\t9"),
            &whole.replace("\t3\t1", "\tx\t1"),
        ] {
            assert_eq!(Inner::read(bad), None);
        }
        std::fs::write(&p, "junk").unwrap();
        let (b, note) = Book::open(&p, "Night").unwrap();
        assert!(note.unwrap().contains("damaged"));
        assert_eq!(b.score(&[1; 32], 0), None);
        drop(b);
        let names: Vec<String> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().any(|n| n.contains("damaged")), "{names:?}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    fn record(kills: u64, beaten: Id) -> Record<Id> {
        let mut r = Record::default();
        r.stats.add(Number::KillsPeople, kills);
        r.beaten.insert(beaten, kills as u32);
        r
    }

    #[test]
    fn records_and_matches_are_kept() {
        use crate::records::Entrant;
        let p = at("records");
        let (ann, bob) = ([1; 32], [2; 32]);
        let (b, _) = Book::open(&p, "Night").unwrap();
        b.places(&arenas(&[("n1", "a"), ("", "b")]));
        b.add(0, &ann, "Ann", 0, &record(3, bob));
        b.add(0, &ann, "Ann", 0, &record(2, bob));
        b.add(0, &bob, "Bob", 1, &record(1, ann));
        b.reset();
        assert_eq!(b.stats(&ann, 0, false), Stats::default());
        // From before the reset, told a little late.
        b.add(0, &ann, "Ann", 0, &record(1, bob));
        b.add(1, &ann, "Ann", 1, &record(4, bob));
        // Her own ?scorereset clears ?stats, not her record.
        let kills = |b: &Book, forever| b.stats(&ann, 1, forever).get(Number::KillsPeople);
        assert_eq!((kills(&b, false), kills(&b, true)), (4, 4));
        b.reset_own(&ann, 1);
        assert_eq!((kills(&b, false), kills(&b, true)), (0, 4));
        let m = |result: &str| {
            let mut m = Match::default();
            m.head.result = result.into();
            m.entrants.push(Entrant {
                key: Some(ann),
                name: "Ann".into(),
                ..Default::default()
            });
            m
        };
        b.add_match(m("one"), 0);
        b.save().unwrap();
        b.add_match(m("two"), 1);
        let shown = b.view();
        let kills = |r: &BTreeMap<usize, Record<String>>, arena| {
            r.get(&arena)
                .map_or(0, |r| r.stats.get(Number::KillsPeople))
        };
        let a = shown.pilots.iter().find(|p| p.name == "Ann").unwrap();
        assert_eq!((kills(&a.all, 0), kills(&a.all, 1)), (6, 4));
        assert_eq!((kills(&a.season, 0), kills(&a.season, 1)), (0, 4));
        assert_eq!(a.all[&0].beaten["Bob"], 6);
        assert!(shown.pilots.iter().any(|p| p.name == "Bob"));
        let heads: Vec<(u32, &str)> = (shown.matches.iter())
            .map(|h| (h.number, &h.result[..]))
            .collect();
        assert_eq!(heads, [(2, "two"), (1, "one")]);
        assert_eq!(b.a_match(1).unwrap().head.arena_name, "a");
        drop(b);
        // Read again, with and without opening it; numbers go on.
        assert_eq!(view(&p), Some(shown.clone()));
        assert_eq!(super::a_match(&p, 2).unwrap().entrants[0].key, Some(ann));
        let (b, _) = Book::open(&p, "Night").unwrap();
        assert_eq!(b.view(), shown);
        b.add_match(m("three"), 0);
        assert_eq!(b.view().matches[0].number, 3);
        drop(b);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    /// Yesterday's version of the game had scores only.
    #[test]
    fn a_book_of_version_1_is_read() {
        let old = format!(
            "{FIRST_LINE_1}\nzone\tZ\nseason\t2\narena\t\ta\nplayer\t{}\t5\tAnn\n\
             score\t0\t10\t5\t1\t0\nend\n",
            hex(&[1; 32])
        );
        let b = Inner::read(&old).unwrap();
        assert_eq!(b.people[&[1; 32]].scores[&0].points, 10);
        let reset = &b.people[&[1; 32]].reset[&0];
        assert_eq!(reset.lines(), ["  kill points: 5", "  flag points: 5"]);
        assert_eq!(Inner::read(&b.write()), Some(b));
    }
}
