//! A book in a file that only grows.

use crate::book::{Book, Entry, MAX_ENTRY};
use net::msg::{R, W};
use net::player::{Id, Key};
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

pub struct Shelf(File);

/// The entries in these bytes, and how many bytes they take: what was cut
/// off in the middle of writing is left out.
fn read(b: &[u8]) -> (Vec<Entry>, Vec<usize>) {
    let mut r = R(b);
    let (mut all, mut ends) = (Vec::new(), Vec::new());
    while let Some(one) = r.bytes(MAX_ENTRY) {
        let mut o = R(&one);
        let Some(e) = Entry::read(&mut o).filter(|_| o.0.is_empty()) else {
            break;
        };
        all.push(e);
        ends.push(b.len() - r.0.len());
    }
    (all, ends)
}

impl Shelf {
    /// The book in `path`, or a new one; also its entries, and what was
    /// wrong with the file. `key`: we are the database, and the only place
    /// where all of it is: more than an entry that was being written when the
    /// power went is an error then.
    pub fn open(
        path: &Path,
        id: Id,
        key: Option<&Key>,
    ) -> Result<(Shelf, Book, Vec<Entry>, Option<String>), String> {
        let fail = |e: std::io::Error| format!("{} can't be opened ({e})", path.display());
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(fail)?;
        }
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(fail(e)),
        };
        let (mut all, ends) = read(&bytes);
        let was = all.len();
        let (book, good) = Book::load(id, &mut all, key);
        let rest = &bytes[ends.last().copied().unwrap_or(0)..];
        // What was being written: shorter than it says, or not there yet.
        let torn = match rest {
            [a, b, more @ ..] => {
                more.len() < usize::from(u16::from_le_bytes([*a, *b]))
                    || rest.iter().all(|b| *b == 0)
            }
            _ => true,
        };
        if key.is_some() && (was > good + 1 || !torn || rest.len() > MAX_ENTRY + 2) {
            return Err(format!(
                "The database's book is damaged after entry {good} of at least {was}. Put back \
                 your last copy of the folder {}.",
                path.parent().unwrap_or(path).display()
            ));
        }
        all.truncate(good);
        let end = good.checked_sub(1).map_or(0, |i| ends[i]);
        let mut wrong = None;
        if end < bytes.len() {
            // Nothing is thrown away.
            let aside = path.with_extension("damaged");
            std::fs::write(&aside, &bytes).map_err(fail)?;
            wrong = Some(format!(
                "ERROR the book of pilots was damaged after entry {good}; the file as it was is \
                 kept as {}",
                aside.display()
            ));
        }
        // (Not opened for appending: Windows lets such a file not be cut.)
        let mut open = OpenOptions::new();
        let open = open.create(true).write(true).truncate(false);
        let mut f = open.open(path).map_err(fail)?;
        f.set_len(end as u64).map_err(fail)?;
        f.seek(SeekFrom::End(0)).map_err(fail)?;
        Ok((Shelf(f), book, all, wrong))
    }

    /// It is on the disk when this returns.
    pub fn add(&mut self, all: &[Entry]) -> Result<(), String> {
        let w = W(Vec::new());
        let w = all
            .iter()
            .fold(w, |w, e| w.bytes(&e.write(W(Vec::new())).0));
        (self.0.write_all(&w.0).and_then(|()| self.0.sync_data()))
            .map_err(|e| format!("The book of pilots can't be saved ({e})."))
    }
}
