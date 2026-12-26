//! Files nobody can read or change with an editor (owner, 2026-12-26). What
//! counts is signed besides: whoever builds his own program from the
//! source can open these, for the game itself has to.
//!
//! A file from before is read as it is, and hidden the next time it is
//! written.

use crate::cert::sha256;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom, Write};
use std::path::Path;

/// A file written as one.
const WHOLE: &[u8; 8] = b"\x89SEhid\x01\n";
/// One that grows, piece by piece.
const GROWS: &[u8; 8] = b"\x89SElog\x01\n";
const NONCE: usize = 12;
const TAG: usize = 16;

/// What a file is locked with: nothing but what every game knows, or also
/// something only this owner has.
#[derive(Clone, Copy, Default)]
pub struct Lock<'a>(pub &'a [u8]);

fn key(lock: Lock) -> LessSafeKey {
    let head = b"subspace-eternal: a file of its own\0";
    let k = sha256(&[&head[..], &sha256(lock.0)].concat());
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &k).expect("32 bytes are a key"))
}

/// Which piece of a file this is, so that none is moved or left out.
fn place(n: u64) -> [u8; 8] {
    n.to_le_bytes()
}

fn close(k: &LessSafeKey, n: u64, plain: &[u8]) -> Result<Vec<u8>> {
    let r = crate::player::random().map_err(Error::other)?;
    let nonce: [u8; NONCE] = r[..NONCE].try_into().expect("12 of 32");
    let mut b = plain.to_vec();
    let once = Nonce::assume_unique_for_key(nonce);
    k.seal_in_place_append_tag(once, Aad::from(place(n)), &mut b)
        .map_err(|_| Error::other("a file couldn't be locked"))?;
    Ok([&nonce[..], &b].concat())
}

fn open(k: &LessSafeKey, n: u64, b: &[u8]) -> Option<Vec<u8>> {
    let (nonce, rest) = b.split_first_chunk::<NONCE>()?;
    let mut rest = rest.to_vec();
    let once = Nonce::assume_unique_for_key(*nonce);
    let plain = k.open_in_place(once, Aad::from(place(n)), &mut rest).ok()?;
    Some(plain.to_vec())
}

fn damaged() -> Error {
    Error::new(ErrorKind::InvalidData, "it is damaged or was changed")
}

/// These bytes as a hidden file.
pub fn hide(lock: Lock, plain: &[u8]) -> Result<Vec<u8>> {
    Ok([&WHOLE[..], &close(&key(lock), 0, plain)?].concat())
}

/// What is in these bytes of a file; one from before is as it is.
pub fn show(lock: Lock, b: &[u8]) -> Result<Vec<u8>> {
    match b.strip_prefix(WHOLE) {
        Some(rest) => open(&key(lock), 0, rest).ok_or_else(damaged),
        // (Only a piece that was being written may be missing.)
        None if b.starts_with(GROWS) => match salvage(lock, b) {
            (all, true) => Ok(all),
            _ => Err(damaged()),
        },
        None => Ok(b.to_vec()),
    }
}

/// What can still be read, and whether that is all of it. For records that
/// tell themselves what is missing in the middle.
pub fn salvage(lock: Lock, b: &[u8]) -> (Vec<u8>, bool) {
    if !b.starts_with(GROWS) {
        return show(lock, b).map_or((Vec::new(), false), |p| (p, true));
    }
    let (all, end) = pieces(lock, b);
    let whole = torn(&b[end..]) && all.iter().all(Option::is_some);
    (all.into_iter().flatten().flatten().collect(), whole)
}

pub fn read(path: &Path, lock: Lock) -> Result<Vec<u8>> {
    show(lock, &std::fs::read(path)?)
}

pub fn read_text(path: &Path, lock: Lock) -> Result<String> {
    String::from_utf8(read(path, lock)?).map_err(|_| damaged())
}

/// All of the file or none of it, for this user only.
pub fn write(path: &Path, lock: Lock, plain: &[u8]) -> std::result::Result<(), String> {
    let b = hide(lock, plain).map_err(|e| e.to_string())?;
    crate::files::write_private(path, &b)
}

/// The pieces of a file that grows (`None`: a bad one), and where they end.
fn pieces(lock: Lock, b: &[u8]) -> (Vec<Option<Vec<u8>>>, usize) {
    let k = key(lock);
    let (mut all, mut at) = (Vec::new(), GROWS.len());
    while let Some((n, rest)) = b.get(at..).and_then(|b| b.split_first_chunk::<4>()) {
        let n = u32::from_le_bytes(*n) as usize;
        let Some(p) = rest.get(..n).filter(|_| n >= NONCE + TAG) else {
            break;
        };
        let good = open(&k, all.len() as u64, p);
        // (The last one: the power went before all of it was there.)
        if good.is_none() && at + 4 + n == b.len() {
            break;
        }
        all.push(good);
        at += 4 + n;
    }
    (all, at.min(b.len()))
}

/// What is left behind the good pieces is one the power went out on: not
/// all of it is there, or nothing yet.
fn torn(rest: &[u8]) -> bool {
    match rest.split_first_chunk::<4>() {
        Some((n, more)) => {
            more.len() <= u32::from_le_bytes(*n) as usize || rest.iter().all(|b| *b == 0)
        }
        None => true,
    }
}

/// The pieces of a file that grows, one after the other.
pub struct Pieces {
    file: std::io::BufReader<std::fs::File>,
    key: LessSafeKey,
    /// Where the next one is, and which.
    pub place: (u64, u64),
}

impl Pieces {
    /// `place`: where to begin, as [`Pieces::place`] was once; (0, 0): at the
    /// beginning.
    pub fn open(path: &Path, lock: Lock, place: (u64, u64)) -> Result<Pieces> {
        let mut file = std::io::BufReader::new(std::fs::File::open(path)?);
        let at = place.0.max(GROWS.len() as u64);
        file.seek(SeekFrom::Start(at))?;
        Ok(Pieces {
            file,
            key: key(lock),
            place: (at, place.1),
        })
    }
}

impl Iterator for Pieces {
    type Item = Vec<u8>;

    fn next(&mut self) -> Option<Vec<u8>> {
        let mut n = [0; 4];
        self.file.read_exact(&mut n).ok()?;
        let n = u64::from(u32::from_le_bytes(n));
        let mut b = Vec::new();
        (&mut self.file).take(n).read_to_end(&mut b).ok()?;
        let p = open(&self.key, self.place.1, &b).filter(|_| b.len() as u64 == n)?;
        self.place = (self.place.0 + 4 + n, self.place.1 + 1);
        Some(p)
    }
}

/// A file that only grows.
pub struct Growing {
    file: std::fs::File,
    key: LessSafeKey,
    /// Pieces in it, and where the next one goes.
    count: u64,
    end: u64,
}

/// How [`Growing::open`] found it.
#[derive(Default)]
pub struct Found {
    /// Piece by piece; of a file from before it is all one.
    pub pieces: Vec<Vec<u8>>,
    /// Something behind them isn't right: more than what was being written.
    pub damaged: bool,
    /// The last piece wasn't whole and is gone.
    pub cut: bool,
}

/// (Not what is in it.)
impl std::fmt::Debug for Growing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Growing({} pieces)", self.count)
    }
}

impl Growing {
    /// Opened for writing behind its good pieces, or made. A file from
    /// before is hidden now. `keep`: a damaged one is copied there first.
    pub fn open(path: &Path, lock: Lock, keep: Option<&Path>) -> Result<(Growing, Found)> {
        let b = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let mut found = Found::default();
        let mut end;
        if b.starts_with(GROWS) {
            let (all, last) = pieces(lock, &b);
            found.damaged = !torn(&b[last..]) || all.iter().any(Option::is_none);
            // (What follows on a bad one makes no sense here.)
            found.pieces = all.into_iter().map_while(|p| p).collect();
            end = GROWS.len();
            for _ in &found.pieces {
                let n = b[end..end + 4].try_into().expect("four bytes");
                end += 4 + u32::from_le_bytes(n) as usize;
            }
            found.cut = last < b.len();
            match keep {
                Some(k) if found.damaged || found.cut => std::fs::write(k, &b)?,
                None if found.damaged => return Err(damaged()),
                _ => {}
            }
        } else {
            let old = !b.is_empty();
            let mut new = GROWS.to_vec();
            if old {
                let p = close(&key(lock), 0, &b)?;
                new.extend((p.len() as u32).to_le_bytes());
                new.extend(p);
                found.pieces.push(b);
            }
            end = new.len();
            crate::files::write_private(path, &new).map_err(Error::other)?;
        }
        // (Not opened for appending: Windows lets such a file not be cut.)
        let mut file = std::fs::OpenOptions::new().write(true).open(path)?;
        file.set_len(end as u64)?;
        file.seek(SeekFrom::End(0))?;
        let g = Growing {
            file,
            key: key(lock),
            count: found.pieces.len() as u64,
            end: end as u64,
        };
        Ok((g, found))
    }

    /// One more piece, on the disk when this returns (if `sync`).
    pub fn add(&mut self, plain: &[u8], sync: bool) -> Result<()> {
        let p = close(&self.key, self.count, plain)?;
        let all = [&(p.len() as u32).to_le_bytes()[..], &p].concat();
        let done = (self.file.seek(SeekFrom::Start(self.end)))
            .and_then(|_| self.file.write_all(&all))
            .and_then(|()| if sync { self.file.sync_data() } else { Ok(()) });
        if done.is_err() {
            // Half a piece would spoil the ones after it.
            let _ = self.file.set_len(self.end);
            return done;
        }
        self.count += 1;
        self.end += all.len() as u64;
        Ok(())
    }
}

/// A file that grows, with this in it so far; all of it or none.
pub fn write_growing(path: &Path, lock: Lock, plain: &[u8]) -> Result<()> {
    let p = close(&key(lock), 0, plain)?;
    let all = [&GROWS[..], &(p.len() as u32).to_le_bytes(), &p].concat();
    crate::files::write_private(path, &all).map_err(Error::other)
}

/// One more piece at the end of a file, without having it open.
pub fn append(path: &Path, lock: Lock, plain: &[u8], sync: bool) -> Result<()> {
    Growing::reopen(path, lock)?.add(plain, sync)
}

impl Growing {
    /// Only to add something: what is in it isn't looked at, nor what is
    /// wrong with it.
    pub fn reopen(path: &Path, lock: Lock) -> Result<Growing> {
        let mut f = match std::fs::File::options().read(true).write(true).open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Ok(Growing::open(path, lock, None)?.0);
            }
            Err(e) => return Err(e),
        };
        let long = f.metadata()?.len();
        let mut head = [0; 8];
        if long < 8 || f.read_exact(&mut head).is_err() || head != *GROWS {
            drop(f);
            return Ok(Growing::open(path, lock, None)?.0);
        }
        // (Only the lengths, not what is in them.)
        let (mut at, mut count) = (8u64, 0u64);
        let mut n = [0; 4];
        while at + 4 <= long {
            f.seek(SeekFrom::Start(at))?;
            f.read_exact(&mut n)?;
            let next = at + 4 + u64::from(u32::from_le_bytes(n));
            if next > long || next < at + 4 + (NONCE + TAG) as u64 {
                break;
            }
            (at, count) = (next, count + 1);
        }
        f.set_len(at)?;
        Ok(Growing {
            file: f,
            key: key(lock),
            count,
            end: at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Lock = Lock(b"mine");

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sse-veil-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn nobody_reads_or_changes_it_with_an_editor() {
        let d = dir("whole");
        let f = d.join("x");
        std::fs::write(&f, "name = Dave").unwrap();
        assert_eq!(read_text(&f, A).unwrap(), "name = Dave", "from before");
        write(&f, A, b"name = Dave").unwrap();
        let mut b = std::fs::read(&f).unwrap();
        assert!(!b.windows(4).any(|w| w == b"Dave"));
        assert_eq!(read_text(&f, A).unwrap(), "name = Dave");
        assert!(read(&f, Lock(b"another's")).is_err());
        let n = b.len() - 20;
        b[n] ^= 1;
        std::fs::write(&f, &b).unwrap();
        assert_eq!(read(&f, A).unwrap_err().kind(), ErrorKind::InvalidData);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_grows_and_survives_a_power_cut() {
        let d = dir("grows");
        let f = d.join("x");
        std::fs::write(&f, "old ").unwrap();
        let (mut g, was) = Growing::open(&f, A, None).unwrap();
        assert_eq!(was.pieces, [b"old "]);
        g.add(b"one ", true).unwrap();
        drop(g);
        append(&f, A, b"two ", true).unwrap();
        append(&f, A, b"three", false).unwrap();
        let mut p = Pieces::open(&f, A, (0, 0)).unwrap();
        p.next().unwrap();
        let rest: Vec<_> = Pieces::open(&f, A, p.place).unwrap().collect();
        assert_eq!(rest.concat(), b"one two three");
        let whole = std::fs::read(&f).unwrap();
        assert_eq!(read_text(&f, A).unwrap(), "old one two three");
        // Half a piece at the end goes; the others stay.
        for cut in 1..20 {
            std::fs::write(&f, &whole[..whole.len() - cut]).unwrap();
            assert_eq!(read_text(&f, A).unwrap(), "old one two ");
            let (g, was) = Growing::open(&f, A, None).unwrap();
            assert!(was.pieces.len() == 3 && !was.damaged);
            drop(g);
            append(&f, A, b"new", false).unwrap();
            assert_eq!(read_text(&f, A).unwrap(), "old one two new");
        }
        // Changed in the middle, or a piece taken out: it shows.
        let mut b = whole.clone();
        b[30] ^= 1;
        assert_eq!(salvage(A, &b), (b"one two three".to_vec(), false));
        std::fs::write(&f, &b).unwrap();
        assert!(read(&f, A).is_err() && Growing::open(&f, A, None).is_err());
        let aside = d.join("aside");
        let (_, was) = Growing::open(&f, A, Some(&aside)).unwrap();
        assert!(was.damaged && was.pieces.is_empty());
        assert_eq!(std::fs::read(&aside).unwrap(), b);
        let first = 8 + 4 + u32::from_le_bytes(whole[8..12].try_into().unwrap()) as usize;
        std::fs::write(&f, [&whole[..8], &whole[first..]].concat()).unwrap();
        assert!(read(&f, A).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
