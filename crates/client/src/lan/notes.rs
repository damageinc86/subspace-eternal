//! What beacons signed about how far their records go (owner, 2026-12-24:
//! players' games compare notes). A note holds no names and no numbers: a
//! fingerprint of the arena, how many entries there were, and the beacon's
//! own signature. Nobody can make one up, and a beacon whose record goes
//! less far than it once signed for is found out by whoever holds the note,
//! also by one who only heard of it in somebody else's beacon.

use net::player::Note;
use std::path::{Path, PathBuf};

/// Notes kept, and how many of them about arenas we were never in.
const MOST: usize = 500;
const MOST_HEARSAY: usize = 200;
/// Of one arena, those we only heard of.
const MOST_OF_ONE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    note: Note,
    /// The beacon itself gave it to us.
    own: bool,
}

/// All we have, the newest last.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    path: PathBuf,
    all: Vec<Held>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes<const N: usize>(t: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if t.len() != 2 * N || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn read(line: &str) -> Option<Held> {
    let f: Vec<&str> = line.split('\t').collect();
    let [own, place, chain, key, entries, head, sig] = f[..] else {
        return None;
    };
    let note = Note {
        place: bytes(place)?,
        chain: bytes(chain)?,
        key: bytes(key)?,
        entries: entries.parse().ok()?,
        head: bytes(head)?,
        sig: bytes(sig)?,
    };
    Some(Held {
        note,
        own: own == "own",
    })
}

impl Notes {
    pub fn load(dir: &Path) -> Notes {
        let path = dir.join("seen").join("notes.txt");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // (One that can't be read, or was changed, is no note.)
        let all = text.lines().filter_map(read).filter(|h| h.note.is_real());
        Notes {
            all: all.take(MOST).collect(),
            path,
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut t = String::new();
        for h in &self.all {
            let n = &h.note;
            t += &format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                if h.own { "own" } else { "heard" },
                hex(&n.place),
                hex(&n.chain),
                hex(&n.key),
                n.entries,
                hex(&n.head),
                hex(&n.sig)
            );
        }
        let new = self
            .path
            .with_extension(format!("{}.new", std::process::id()));
        std::fs::write(&new, t)?;
        std::fs::rename(&new, &self.path)
    }

    /// `own`: from the beacon it is about. Whether it was new to us.
    pub fn learn(&mut self, note: Note, own: bool) -> bool {
        let same = |h: &Held| {
            let n = &h.note;
            (n.place, n.chain, n.key) == (note.place, note.chain, note.key)
        };
        let had = self.all.iter().position(same);
        if had.is_some_and(|i| self.all[i].note.entries >= note.entries) || !note.is_real() {
            return false;
        }
        let own = own || had.is_some_and(|i| self.all[i].own);
        if let Some(i) = had {
            self.all.remove(i);
        }
        self.all.push(Held { note, own });
        // The oldest go. What we have from beacons themselves nobody can
        // crowd out.
        let heard_here = |h: &Held| !h.own && h.note.place == note.place;
        self.drop_above(MOST_OF_ONE, heard_here);
        self.drop_above(MOST_HEARSAY, |h| !h.own);
        self.drop_above(MOST, |_| true);
        true
    }

    fn drop_above(&mut self, most: usize, which: impl Fn(&Held) -> bool) {
        let mut over = self.all.iter().filter(|h| which(h)).count();
        self.all.retain(|h| {
            let goes = over > most && which(h);
            over -= usize::from(which(h));
            !goes
        });
    }

    /// For somebody else: the newest first.
    pub fn some(&self, most: usize) -> Vec<Note> {
        self.all.iter().rev().take(most).map(|h| h.note).collect()
    }

    pub fn about(&self, place: &[u8; 16]) -> Vec<Note> {
        let here = self.all.iter().filter(|h| h.note.place == *place);
        here.map(|h| h.note).collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use net::player::Key;

    pub fn note(key: &Key, place: u8, entries: u32) -> Note {
        let (chain, head) = ([9; 32], [entries as u8; 32]);
        Note {
            place: [place; 16],
            chain,
            key: key.id(),
            entries,
            head,
            sig: key.vouch(&chain, entries, &head),
        }
    }

    #[test]
    fn only_real_notes_are_kept_and_nobody_crowds_out_ours() {
        let d = crate::lan::testzone::folder("notes");
        let key = |n: &str| Key::at(&d.join(n)).unwrap();
        let (dave, eve) = (key("dave"), key("eve"));
        let mut all = Notes::load(&d);
        assert!(all.learn(note(&dave, 1, 5), true));
        assert!(!all.learn(note(&dave, 1, 4), true), "we know more");
        assert!(all.learn(note(&dave, 1, 8), false));
        let mut false_one = note(&dave, 1, 9);
        false_one.head = [1; 32];
        assert!(!all.learn(false_one, false));
        // Others' about the same arena, and about any number of others.
        for i in 0..6 {
            all.learn(note(&key(&format!("k{i}")), 1, 7), false);
        }
        assert_eq!(all.about(&[1; 16]).len(), 1 + MOST_OF_ONE);
        for i in 0..250u32 {
            let mut n = note(&eve, 2, 1);
            n.place[..4].copy_from_slice(&i.to_le_bytes());
            all.learn(n, false);
        }
        assert_eq!(all.all.len(), 1 + MOST_HEARSAY);
        all.save().unwrap();
        let mut text = std::fs::read_to_string(d.join("seen/notes.txt")).unwrap();
        text += "rubbish\n";
        std::fs::write(d.join("seen/notes.txt"), text).unwrap();
        let back = Notes::load(&d);
        assert_eq!(back.all, all.all);
        assert!(back.about(&[1; 16]).iter().any(|n| n.entries == 8));
        assert_eq!(back.some(5).len(), 5);
        let _ = std::fs::remove_dir_all(d);
    }
}
