//! How long pilots were in this zone, in the zone's own hand. All of it is
//! kept here: a new pilot database gets it from the zones again.

use accounts::talk::Session;
use net::cert::Identity;
use net::msg::{R, W};
use net::player::Id;
use std::collections::HashMap;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Whoever stays longer gets another line, so that a crash loses little.
const CUT: u64 = 15 * 60;
/// Looks at the zone without him until he is gone. (Changing arenas takes
/// a moment.)
const MISSED: u8 = 3;
/// Shorter stays aren't written down.
const LEAST: u64 = 5;

struct Open {
    from: u64,
    seen: u64,
    missed: u8,
}

pub struct Played {
    file: PathBuf,
    id: Identity,
    /// Who is in the zone.
    open: HashMap<Id, Open>,
    /// Stays that couldn't be written yet.
    left: Vec<(Id, u64, u64)>,
    /// Number of the newest line.
    last: u64,
    /// Where in the file the lines after this number begin.
    place: (u64, u64),
}

fn read_one(r: &mut impl Read) -> Option<(Session, u64)> {
    let mut n = [0; 2];
    r.read_exact(&mut n).ok()?;
    let n = usize::from(u16::from_le_bytes(n));
    let mut b = vec![0; n];
    r.read_exact(&mut b).ok()?;
    let mut all = R(&b);
    let s = Session::read(&mut all)?;
    all.0.is_empty().then_some((s, n as u64 + 2))
}

impl Played {
    pub fn open(dir: &Path, id: Identity) -> Result<Played, String> {
        let file = dir.join("played.bin");
        let mut p = Played {
            file,
            id,
            open: HashMap::new(),
            left: Vec::new(),
            last: 0,
            place: (0, 0),
        };
        let f = match std::fs::File::options()
            .read(true)
            .write(true)
            .open(&p.file)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(p),
            Err(e) => return Err(format!("{} can't be read ({e})", p.file.display())),
        };
        let mut r = BufReader::new(&f);
        let mut good = 0;
        while let Some((s, n)) = read_one(&mut r) {
            good += n;
            p.last = p.last.max(s.number);
        }
        // (The power went while the last line was written.)
        if f.metadata().is_ok_and(|m| m.len() > good) {
            let _ = f.set_len(good);
        }
        p.place = (p.last, good);
        Ok(p)
    }

    /// Who is in the zone now. What came of it: who came, and who went.
    pub fn here(&mut self, all: &[Id], now: u64) -> (Vec<Id>, Vec<Id>) {
        let (mut came, mut went, mut done) = (Vec::new(), Vec::new(), Vec::new());
        for id in all {
            let o = self.open.entry(*id).or_insert_with(|| {
                came.push(*id);
                Open {
                    from: now,
                    seen: now,
                    missed: 0,
                }
            });
            (o.seen, o.missed) = (now, 0);
            if now >= o.from + CUT {
                done.push((*id, o.from, now));
                o.from = now;
            }
            // (The clock was put back.)
            o.from = o.from.min(now);
        }
        self.open.retain(|id, o| {
            o.missed += u8::from(o.seen != now || !all.contains(id));
            let stays = o.missed < MISSED;
            if !stays {
                went.push(*id);
                done.push((*id, o.from, o.seen));
            }
            stays
        });
        self.left.extend(done);
        (came, went)
    }

    pub fn all(&self) -> Vec<Id> {
        self.open.keys().copied().collect()
    }

    /// The zone stops.
    pub fn close(&mut self, now: u64) -> Result<(), String> {
        let all = std::mem::take(&mut self.open);
        (self.left).extend(all.into_iter().map(|(id, o)| (id, o.from, now)));
        self.save()
    }

    /// What is over goes on the disk; if it can't, the next time.
    pub fn save(&mut self) -> Result<(), String> {
        if self.left.is_empty() {
            return Ok(());
        }
        let all = std::mem::take(&mut self.left);
        self.write(&all).inspect_err(|_| self.left = all)
    }

    fn write(&mut self, all: &[(Id, u64, u64)]) -> Result<(), String> {
        let mut out = Vec::new();
        let mut last = self.last;
        for (id, from, to) in all.iter().filter(|s| s.2 >= s.1 + LEAST) {
            last += 1;
            let s = Session::new(&self.id, last, *id, (*from, *to))?;
            let b = s.write(W(Vec::new())).0;
            out.extend((b.len() as u16).to_le_bytes());
            out.extend(b);
        }
        if out.is_empty() {
            return Ok(());
        }
        let say = |e: std::io::Error| format!("{} can't be written ({e})", self.file.display());
        if let Some(d) = self.file.parent() {
            std::fs::create_dir_all(d).map_err(say)?;
        }
        // (Not "append": Windows couldn't take a half line back then.)
        let f = std::fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.file);
        let mut f = f.map_err(say)?;
        let before = f.seek(SeekFrom::End(0)).map_err(say)?;
        if let Err(e) = f.write_all(&out).and_then(|()| f.sync_data()) {
            let _ = f.set_len(before);
            return Err(say(e));
        }
        self.last = last;
        Ok(())
    }

    /// The first lines after this number.
    pub fn after(&mut self, number: u64, most: usize) -> Vec<Session> {
        if number >= self.last {
            // (This file was lost, and began anew: go on where the database is.)
            // (No number a real zone could reach.)
            self.last = number.min(1 << 60);
            return Vec::new();
        }
        let Ok(f) = std::fs::File::open(&self.file) else {
            return Vec::new();
        };
        let mut at = if number >= self.place.0 {
            self.place.1
        } else {
            0
        };
        let mut r = BufReader::new(f);
        if r.seek(SeekFrom::Start(at)).is_err() {
            return Vec::new();
        }
        let mut out = Vec::new();
        while out.len() < most {
            let Some((s, n)) = read_one(&mut r) else {
                break;
            };
            if s.number <= number {
                at += n;
            } else {
                out.push(s);
            }
        }
        self.place = (number, at);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_are_kept_whatever_happens() {
        let dir = std::env::temp_dir().join(format!("sse-played-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let id = Identity::make().unwrap();
        let mut p = Played::open(&dir, id.clone()).unwrap();
        let (a, b) = ([1; 32], [2; 32]);
        assert_eq!(p.here(&[a, b], 1000).0.len(), 2);
        // A moment between two arenas isn't leaving.
        assert_eq!(p.here(&[a], 1001), (vec![], vec![]));
        assert_eq!(p.here(&[a, b], 1002), (vec![], vec![]));
        for t in 1003..1005 {
            assert!(p.here(&[a], t).1.is_empty());
        }
        assert_eq!(p.here(&[a], 1005).1, [b]);
        // (He was there for 2 seconds only.)
        assert!(p.after(0, 9).is_empty());
        p.here(&[a], 1000 + CUT);
        p.close(1000 + CUT + 60).unwrap();
        // The power goes while something is written.
        let f = dir.join("played.bin");
        let whole = std::fs::read(&f).unwrap();
        std::fs::write(&f, [&whole[..], &[90, 0, 1, 2]].concat()).unwrap();
        let mut p = Played::open(&dir, id.clone()).unwrap();
        let s = p.after(0, 9);
        let t: Vec<_> = s.iter().map(|s| (s.number, s.from, s.to)).collect();
        assert_eq!(t, [(1, 1000, 1000 + CUT), (2, 1000 + CUT, 1060 + CUT)]);
        assert!(s.iter().all(|s| s.is_from(id.cert())));
        let other = Identity::make().unwrap();
        assert!(!s[0].is_from(other.cert()));
        let mut forged = s[0].clone();
        forged.to = 9999;
        assert!(!forged.is_from(id.cert()));
        // On and on, and from the beginning for a new database.
        assert_eq!(p.after(1, 9), s[1..]);
        assert!(p.after(2, 9).is_empty());
        assert_eq!(p.after(0, 1), s[..1]);
        assert_eq!(p.after(1, 1), s[1..]);
        // The file is lost: the numbers go on after the database's.
        std::fs::remove_file(&f).unwrap();
        let mut p = Played::open(&dir, id).unwrap();
        assert!(p.after(7, 9).is_empty());
        p.here(&[a], 5000);
        p.close(5100).unwrap();
        assert_eq!(p.after(7, 9)[0].number, 8);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
