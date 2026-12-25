//! A zone's scoreboard, kept between games (owner, 2026-12-24): who comes
//! back finds his points, wins and losses as he left them, until the host
//! resets the zone's scores. As ASSS's `persist` keeps the "reset"
//! interval, for each arena.

use net::msg::Score;
use net::player::Id;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FIRST_LINE: &str = "subspace-eternal scores 1";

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
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Inner {
    zone: String,
    /// Counts the resets.
    season: u32,
    /// Arenas only join; one that left the zone may come back.
    arenas: Vec<Arena>,
    people: BTreeMap<Id, Person>,
}

/// A book, open in this game; no other one on this computer can have it.
#[derive(Debug)]
pub struct Book {
    path: PathBuf,
    inner: Mutex<(Inner, bool)>,
    _lock: File,
}

/// What a list of books shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub zone: String,
    pub players: usize,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn id(t: &str) -> Option<Id> {
    let mut out = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// On one line, between tabs.
fn plain(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).collect()
}

impl Inner {
    fn write(&self) -> String {
        let mut t = format!("{FIRST_LINE}\nzone\t{}\n", plain(&self.zone));
        t += &format!("season\t{}\n", self.season);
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
        }
        // Shows that it is whole.
        t + "end\n"
    }

    /// `None`: not a whole, sound book.
    fn read(text: &str) -> Option<Inner> {
        let mut lines = text.lines();
        if lines.next()? != FIRST_LINE {
            return None;
        }
        let mut b = Inner::default();
        let mut last = None;
        for l in lines {
            let f: Vec<&str> = l.split('\t').collect();
            match f[..] {
                ["zone", name] => b.zone = name.to_owned(),
                ["season", n] => b.season = n.parse().ok()?,
                ["arena", number, name] => b.arenas.push(Arena {
                    number: number.to_owned(),
                    name: name.to_owned(),
                }),
                ["player", key, seen, name] => {
                    let key = id(key)?;
                    let p = Person {
                        name: name.to_owned(),
                        seen: seen.parse().ok()?,
                        scores: BTreeMap::new(),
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
                ["end"] => return Some(b),
                _ => return None,
            }
        }
        None
    }
}

/// The book in `path`, without opening it.
pub fn about(path: &Path) -> Option<About> {
    let b = Inner::read(&std::fs::read_to_string(path).ok()?)?;
    let with_score = b.people.values().filter(|p| !p.scores.is_empty()).count();
    Some(About {
        zone: b.zone,
        players: with_score,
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
        let book = Book {
            path: path.to_owned(),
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

    /// The host's reset: everybody's scoreboard line, in every arena.
    pub fn reset(&self) {
        self.with(|(b, changed)| {
            b.season = b.season.wrapping_add(1);
            for p in b.people.values_mut() {
                p.scores.clear();
            }
            *changed = true;
        });
    }

    /// Write it down if anything changed: beside the old one first, so that
    /// there is always a whole one.
    pub fn save(&self) -> Result<(), String> {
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
}
