//! What beacons signed about how far their records go (owner, 2026-12-24:
//! players' games compare notes). A note holds no names and no numbers: a
//! fingerprint of the arena, how many entries there were, and the beacon's
//! own signature. Nobody can make one up, and a beacon whose record goes
//! less far than it once signed for is found out by whoever holds the note,
//! also by one who only heard of it in somebody else's beacon.

use net::player::Note;
use std::path::{Path, PathBuf};

/// Notes kept: from beacons themselves, and from other players.
const MOST: usize = 500;
const MOST_HEARSAY: usize = 300;
/// Of one arena, of each kind.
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
    let [own, place, chain, key, era, entries, head, sig] = f[..] else {
        return None;
    };
    let note = Note {
        place: bytes(place)?,
        chain: bytes(chain)?,
        key: bytes(key)?,
        era: era.parse().ok()?,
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
        // (Whether they are real is looked at when one is used.)
        let all = text.lines().filter_map(read);
        Notes {
            all: all.take(MOST + MOST_HEARSAY).collect(),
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
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                if h.own { "own" } else { "heard" },
                hex(&n.place),
                hex(&n.chain),
                hex(&n.key),
                n.era,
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
        let newer = |h: &Held| (h.note.era, h.note.entries) < (note.era, note.entries);
        if had.is_some_and(|i| !newer(&self.all[i])) {
            return false;
        }
        let own = own || had.is_some_and(|i| self.all[i].own);
        if !note.is_real() {
            return false;
        }
        if let Some(i) = had {
            self.all.remove(i);
        }
        // What beacons told us themselves only makes room for the same. Of
        // what others say any one goes: so nobody can fill it up for good,
        // nor push a certain one out.
        if own {
            self.all.push(Held { note, own });
            self.drop_above(MOST_OF_ONE, |h| h.own && h.note.place == note.place);
            self.drop_above(MOST, |h| h.own);
        } else {
            self.make_room(MOST_OF_ONE, |h| !h.own && h.note.place == note.place);
            self.make_room(MOST_HEARSAY, |h| !h.own);
            self.all.push(Held { note, own });
        }
        true
    }

    /// Any one of these goes if there are so many.
    fn make_room(&mut self, most: usize, which: impl Fn(&Held) -> bool) {
        let all: Vec<usize> = (0..self.all.len())
            .filter(|i| which(&self.all[*i]))
            .collect();
        if all.len() >= most {
            let r = net::player::random().unwrap_or_default();
            let r = u32::from_le_bytes([r[0], r[1], r[2], r[3]]) as usize;
            self.all.remove(all[r % all.len()]);
        }
    }

    /// The oldest go.
    fn drop_above(&mut self, most: usize, which: impl Fn(&Held) -> bool) {
        let mut over = self.all.iter().filter(|h| which(h)).count();
        self.all.retain(|h| {
            let goes = over > most && which(h);
            over -= usize::from(which(h));
            !goes
        });
    }

    /// For somebody else: any of them, so that they say little about where
    /// we were; half of them at least what beacons told us themselves.
    pub fn some(&self, most: usize) -> Vec<Note> {
        let luck = net::player::random().unwrap_or_default();
        let any = |own: bool| {
            let these = self.all.iter().filter(|h| h.own == own);
            let mut all: Vec<Note> = these.map(|h| h.note).collect();
            all.sort_by_key(|n| net::cert::sha256(&[&luck[..], &n.sig[..]].concat()));
            all
        };
        let (mut own, heard) = (any(true), any(false));
        own.truncate(most.saturating_sub(heard.len().min(most / 2)));
        let left = most - own.len();
        own.extend(heard.into_iter().take(left));
        own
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
            era: 0,
            entries,
            head,
            sig: key.vouch(&chain, 0, entries, &head),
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
        for i in 0..400u32 {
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
        // The beacon itself can't push out what others said of it, nor what
        // other beacons said.
        let mut all = Notes::load(&d);
        let had = (all.about(&[1; 16]),);
        for i in 0..600u32 {
            let k = key(&format!("m{}", i % 7));
            all.learn(note(&k, 1, 50 + i), false);
            let mut n = note(&eve, 9, 1);
            n.chain[..4].copy_from_slice(&i.to_le_bytes());
            n.sig = eve.vouch(&n.chain, 0, 1, &n.head);
            all.learn(n, true);
        }
        assert!(all.about(&[1; 16]).iter().any(|m| m.key == dave.id()));
        // Nor can anybody shut out what comes later.
        assert!(all.learn(note(&key("new"), 77, 5), false));
        assert!(all.some(200).iter().any(|n| n.key == dave.id()));
        assert_eq!(had.0.len(), 1 + MOST_OF_ONE);
        assert_eq!(all.about(&[9; 16]).len(), MOST_OF_ONE);
        let _ = std::fs::remove_dir_all(d);
    }
}
