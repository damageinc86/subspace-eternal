//! Every player keeps a whole copy of the record of each arena he played in
//! (owner, 2026-12-24: yes, on friends' computers, for LAN games only, never
//! online). So a record can't vanish with the host's computer: the copy
//! tells which matches are missing, and the host can have it put back.

use net::msg::Offer;
use net::player::{Id, Proof};
use server::book::{read_word, write_word};
use server::chain::{Chain, Hash, Played};
use std::fs::File;
use std::path::{Path, PathBuf};

/// All copies together take no more than this.
const MOST: u64 = 500 << 20;
/// And one no more than this: a beacon doesn't take back a longer one.
const MOST_ONE: u64 = 90 << 20;
/// Missing matches named.
const NAMED: usize = 5;

/// Where the copies of one arena are.
#[derive(Clone, Debug, Default)]
pub struct Copies {
    dir: PathBuf,
    /// Fingerprints: of the zone's arena, whoever hosts it, and of this
    /// host's.
    arena: String,
    place: String,
    pub about: About,
}

/// Whose beacon a copy is from, beside the copy, for the hangar's list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub zone: String,
    pub host: String,
    /// All arenas of one zone of one beacon belong together.
    pub group: String,
    /// It is our own beacon.
    pub own: bool,
}

/// The copies of one zone of one beacon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub about: About,
    pub files: Vec<PathBuf>,
}

fn veil_text(p: impl AsRef<Path>) -> std::io::Result<String> {
    net::veil::read_text(p.as_ref(), Default::default())
}

fn about_path(copy: &Path) -> PathBuf {
    copy.with_extension("about")
}

impl About {
    fn write(&self) -> String {
        let plain = |t: &str| t.replace(['\n', '\r', '\t'], " ");
        let (zone, host) = (plain(&self.zone), plain(&self.host));
        format!("{zone}\t{host}\t{}\t{}\n", self.group, u8::from(self.own))
    }

    fn read(copy: &Path) -> Option<About> {
        let t = veil_text(about_path(copy)).ok()?;
        let f: Vec<&str> = t.trim_end().split('\t').collect();
        let [zone, host, group, own] = f[..] else {
            return None;
        };
        Some(About {
            zone: zone.into(),
            host: host.into(),
            group: group.into(),
            own: own == "1",
        })
    }
}

static SHRINKING: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> =
    std::sync::Mutex::new(Vec::new());

/// Until all copies are as they shall be.
pub fn wait() {
    let all = std::mem::take(&mut *SHRINKING.lock().unwrap_or_else(|e| e.into_inner()));
    for t in all {
        let _ = t.join();
    }
}

/// Everything this player has copies of.
pub fn groups(dir: &Path) -> Vec<Group> {
    wait();
    let files = std::fs::read_dir(dir.join("copies")).into_iter().flatten();
    let mut all: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    all.retain(|p| p.extension().is_some_and(|e| e == "chain"));
    all.sort();
    let mut out: Vec<Group> = Vec::new();
    for p in all {
        let Some(about) = About::read(&p) else {
            continue;
        };
        match out.iter_mut().find(|g| g.about.group == about.group) {
            Some(g) => g.files.push(p),
            None => out.push(Group {
                about,
                files: vec![p],
            }),
        }
    }
    out
}

/// The records in those files that say something of their own: of two that
/// were one once, the one with more in it. The newest of each arena first.
pub fn chains(files: &[PathBuf]) -> Vec<Chain> {
    let mut out: Vec<Chain> = Vec::new();
    for p in files {
        let text = net::veil::salvage(Default::default(), &std::fs::read(p).unwrap_or_default()).0;
        let Some((c, _)) = Chain::read(&String::from_utf8_lossy(&text)) else {
            continue;
        };
        match out.iter_mut().find(|k| k.id == c.id) {
            Some(k) if k.wins_by(&c) => *k = c,
            Some(_) => {}
            None => out.push(c),
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.last_time()));
    out
}

/// The copy that is being kept, for what is still to come. Nobody else
/// writes in it meanwhile, not another game on this computer either.
#[derive(Debug)]
pub struct Copy {
    file: net::veil::Growing,
    /// (Of its own: the copy itself is written anew at times.)
    _lock: File,
    path: PathBuf,
    size: u64,
    /// Its entries.
    pub entries: u32,
}

/// A copy with more in it than the host has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub offer: Offer,
    path: PathBuf,
    /// Another beacon, whose host has the same name: nobody but the player
    /// knows whether it is the same friend.
    pub foreign: bool,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// The beacon's signature under a copy, beside it: entries, key, signature.
fn word_path(copy: &Path) -> PathBuf {
    copy.with_extension("signed")
}

fn read_signed(copy: &Path) -> Option<(u32, Id, Proof)> {
    let t = veil_text(word_path(copy)).ok()?;
    let (n, word) = t.trim_end().split_once('\t')?;
    let (key, sig) = read_word(word)?;
    Some((n.parse().ok()?, key, sig))
}

impl Copy {
    /// The next entries, as they came.
    pub fn add(&mut self, entries: &[(u32, String)]) -> std::io::Result<()> {
        let had = self.entries;
        for (n, text) in entries.iter().filter(|e| e.0 > had) {
            if *n != self.entries + 1 {
                return Err(std::io::Error::other("an entry is missing"));
            }
            self.size += text.len() as u64;
            if self.size > MOST_ONE {
                return Err(std::io::Error::other("it is too long"));
            }
            self.file.add(text.as_bytes(), false)?;
            self.entries = *n;
        }
        Ok(())
    }

    /// [`Copy::shrink`] on a thread of its own: it can take a moment.
    pub fn finish(self) {
        let work = || {
            if let Err(e) = self.shrink() {
                crate::freeze_log::event(format_args!("ERROR lan: our copy of the record: {e}"));
            }
        };
        let mut all = SHRINKING.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|t| !t.is_finished());
        all.extend(std::thread::Builder::new().spawn(work));
    }

    /// The details of the session go, now that it is over (owner,
    /// 2026-12-25): its totals and matches stay.
    fn shrink(self) -> std::io::Result<()> {
        let Copy {
            file, path, _lock, ..
        } = self;
        // (Windows gives a file a new content only when nobody has it open.)
        drop(file);
        let text = veil_text(&path)?;
        let signed = read_signed(&path).map(|s| s.0);
        if let Some(short) = Chain::shrink(&text, signed) {
            server::book::write_whole(&path, &short)?;
            crate::freeze_log::event(format_args!(
                "lan: our copy of the record: {} bytes, {} without the session's details",
                text.len(),
                short.len()
            ));
        }
        Ok(())
    }

    /// The beacon signed the record up to here.
    pub fn signed(&self, n: u32, key: &Id, sig: &Proof) -> std::io::Result<()> {
        let new = self.path.with_extension("signing");
        let t = format!("{n}\t{}", write_word(key, sig));
        net::veil::write(&new, Default::default(), t.as_bytes()).map_err(std::io::Error::other)?;
        std::fs::rename(new, word_path(&self.path))
    }
}

impl Found {
    /// What the host gets: the beacon's signature, and the record up to
    /// there.
    pub fn read(&self) -> Option<Vec<u8>> {
        let (n, key, sig) = read_signed(&self.path)?;
        let text = veil_text(&self.path).ok()?;
        let part = Chain::up_to(&text, n)?;
        let all = (write_word(&key, &sig) + part).into_bytes();
        (all.len() as u64 <= MOST_ONE + 1000).then_some(all)
    }
}

fn name(m: &Played) -> String {
    let h = &m.game.head;
    let day = crate::records_window::date(h.start);
    format!("match {} ({day}, {}, {})", h.number, h.kind, h.result)
}

impl Copies {
    pub fn new(dir: &Path, zone: &str, arena: &str, place: &[u8; 16], about: About) -> Copies {
        let which = [zone.as_bytes(), b"\0", arena.as_bytes()].concat();
        Copies {
            dir: dir.join("copies"),
            arena: hex(&net::cert::sha256(&which)[..8]),
            place: hex(&place[..8]),
            about,
        }
    }

    fn file(&self, chain: &Hash) -> PathBuf {
        let name = format!("{}-{}-{}.chain", self.arena, self.place, hex(&chain[..8]));
        self.dir.join(name)
    }

    /// Our copies of this arena, whoever hosted it: also whether it was this
    /// host.
    fn all(&self) -> Vec<(PathBuf, bool)> {
        let files = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut out: Vec<(PathBuf, bool)> = files
            .filter_map(|f| {
                let name = f.file_name().into_string().ok()?;
                let rest = name.strip_suffix(".chain")?.strip_prefix(&self.arena)?;
                let ours = rest.strip_prefix('-')?.starts_with(&self.place);
                Some((f.path(), ours))
            })
            .collect();
        out.sort();
        out
    }

    /// What our copies have that this record `c` of host `host` doesn't: in
    /// words, and the best of them for the host to take back.
    /// Last, what our own details say against it.
    pub fn compare(&self, c: &Chain, host: &str) -> (Vec<String>, Option<Found>, Option<String>) {
        let (mut lines, mut best) = (Vec::new(), None::<(u32, Found)>);
        let mut short = None;
        for (path, ours) in self.all() {
            let Ok(text) = veil_text(&path) else {
                continue;
            };
            let Some((k, _)) = Chain::read(&text).filter(|k| k.0.flaws.is_empty()) else {
                continue;
            };
            let same = k.id == c.id;
            if same {
                short = short.or_else(|| c.falls_short(&k));
            }
            // (The same zone is played at other friends' too.)
            let his = same || ours || k.host().is_some_and(|h| h == host);
            // He put another one in its place himself.
            let known = |r: &server::chain::Returned| r.id == k.id && r.time >= k.last_time();
            if !his || c.returned.iter().any(known) {
                continue;
            }
            let both = k.common(c);
            let missing: Vec<&Played> = k.matches_after(both).collect();
            if missing.is_empty() {
                continue;
            }
            let mut names: Vec<String> = (missing.iter().rev().take(NAMED))
                .map(|m| name(m))
                .collect();
            if missing.len() > NAMED {
                names.push("and more before that".into());
            }
            lines.push(format!(
                "Your computer has a copy with {} that the host's record doesn't have: {}.",
                match missing.len() {
                    1 => "a match".into(),
                    n => format!("{n} matches"),
                },
                names.join("; ")
            ));
            // Only what the beacon signed for is of use to him, and only if
            // he wins more by it than he loses.
            let signed = read_signed(&path).map_or(0, |s| s.0);
            let gain = missing.len() - k.matches_after(signed.max(both)).count();
            let lose = c.matches_after(both).count();
            let better = |b: &(u32, Found)| (b.0, b.1.offer.entries) >= (gain as u32, signed);
            if gain <= lose || best.as_ref().is_some_and(better) {
                continue;
            }
            let offer = Offer {
                entries: signed,
                matches: gain as u32,
                time: k.last_time(),
                host: k.host().unwrap_or("?").to_owned(),
            };
            best = Some((
                gain as u32,
                Found {
                    offer,
                    path,
                    foreign: !same && !ours,
                },
            ));
        }
        (lines, best.map(|b| b.1), short)
    }

    /// Keep this record, as the host's file has it. A copy that has
    /// something else in it stays beside it (`found` may be that one).
    pub fn keep(&self, c: &Chain, text: &str, found: &mut Option<Found>) -> std::io::Result<Copy> {
        if text.len() as u64 > MOST_ONE {
            return Err(std::io::Error::other("it is too long"));
        }
        std::fs::create_dir_all(&self.dir)?;
        let path = self.file(&c.id);
        let entries = c.head().0;
        wait();
        let lock = File::create(path.with_extension("lock"))?;
        lock.try_lock().map_err(|_| {
            std::io::Error::other("another copy of the game is keeping this record")
        })?;
        let had = net::veil::salvage(
            Default::default(),
            &std::fs::read(&path).unwrap_or_default(),
        )
        .0;
        if !text.as_bytes().starts_with(&had) {
            let old = std::str::from_utf8(&had).ok().and_then(Chain::read);
            let good = old.is_some_and(|k| {
                let whole = k.0.flaws.is_empty() && k.0.head().0 > 0;
                whole && k.0.common(c) < k.0.head().0
            });
            if good {
                let time = crate::records_window::now();
                let aside = path.with_extension(format!("{time}.chain"));
                net::veil::write_growing(&aside, Default::default(), &had)?;
                let _ = std::fs::copy(about_path(&path), about_path(&aside));
                if word_path(&path).exists() {
                    std::fs::copy(word_path(&path), word_path(&aside))?;
                }
                if let Some(f) = found.as_mut().filter(|f| f.path == path) {
                    f.path = aside;
                }
            }
            let _ = std::fs::remove_file(word_path(&path));
        }
        // (All at once: a copy is never half there.)
        if text.as_bytes() != had {
            server::book::write_whole(&path, text)?;
        }
        let file = net::veil::Growing::open(&path, Default::default(), None)?.0;
        let _ = net::veil::write(
            &about_path(&path),
            Default::default(),
            self.about.write().as_bytes(),
        );
        let other = found.as_ref().map(|f| f.path.clone());
        self.make_room(&[Some(path.clone()), other]);
        Ok(Copy {
            file,
            _lock: lock,
            path,
            size: text.len() as u64,
            entries,
        })
    }

    /// The oldest copies go when there are too many; never these.
    fn make_room(&self, not: &[Option<PathBuf>]) {
        let files = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut all: Vec<_> = files
            .filter(|f| f.path().extension().is_some_and(|e| e == "chain"))
            .filter_map(|f| {
                let m = f.metadata().ok()?;
                Some((m.modified().ok()?, m.len(), f.path()))
            })
            .collect();
        all.sort();
        let mut sum: u64 = all.iter().map(|f| f.1).sum();
        for (_, len, path) in all {
            if sum <= MOST {
                break;
            }
            if !not.contains(&Some(path.clone())) && std::fs::remove_file(&path).is_ok() {
                let _ = std::fs::remove_file(word_path(&path));
                let _ = std::fs::remove_file(about_path(&path));
                let _ = std::fs::remove_file(path.with_extension("lock"));
                sum -= len;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use server::chain::Block;

    #[test]
    fn a_copy_never_grows_without_end() {
        let d = crate::lan::testzone::folder("room");
        let c = Copies::new(&d, "z", "a", &[1; 16], About::default());
        let mut k = Chain::new([5; 32]);
        let mut text = k.first_line();
        text += &k.add(&Block {
            arena: Some(("n".into(), "a".into())),
            ..Default::default()
        });
        std::fs::create_dir_all(&c.dir).unwrap();
        let friend = c.dir.join("friend.chain");
        std::fs::write(&friend, "a friend's").unwrap();
        let mut mine = c.keep(&k, &text, &mut None).unwrap();
        mine.size = MOST_ONE;
        assert!(mine.add(&[(2, "more".into())]).is_err());
        drop(mine);
        assert!(friend.exists());
        assert!(c
            .keep(&k, &" ".repeat(MOST_ONE as usize + 1), &mut None)
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
