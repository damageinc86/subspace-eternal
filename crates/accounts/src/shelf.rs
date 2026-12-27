//! A book in a file that only grows.

use crate::book::{Against, Book, Entry, MAX_ENTRY};
use crate::pilot::Talk;
use net::msg::{R, W};
use net::player::{Id, Key};
use net::veil::{Growing, Lock};
use std::path::Path;

pub struct Shelf(Growing);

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

/// Every game keeps the whole book too, in this folder: from any copy it can
/// go on. (Nothing in it is secret.)
pub fn keep_copy(dir: &Path, t: &mut Talk) -> Result<u32, String> {
    let at = dir.join("book.bin");
    let id = dir.join("book.id");
    if net::veil::read(&id, Lock::default()).ok().as_deref() != Some(&t.book[..]) {
        net::veil::write(&id, Lock::default(), &t.book)?;
    }
    let (mut shelf, mut book, mut all, _) = Shelf::open(&at, t.book, None)?;
    if let Against::Newer(cut) | Against::Revived(cut) = book.keepers.against(&t.keepers) {
        let cut = t.keepers.cut_of(&all, cut);
        if cut < all.len() {
            all.truncate(cut);
            drop(shelf);
            Shelf::rewrite(&at, &all)?;
            (shelf, book, _, _) = Shelf::open(&at, t.book, None)?;
        }
    }
    let more = t.book(book.count())?;
    for (i, e) in more.iter().enumerate() {
        if let Err(why) = book.add(e) {
            shelf.add(&more[..i])?;
            return Err(why);
        }
    }
    if !more.is_empty() {
        shelf.add(&more)?;
    }
    Ok(book.count())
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
        let aside = path.with_extension("damaged");
        // Nothing is thrown away.
        let (mut f, found) = Growing::open(path, Lock::default(), Some(&aside)).map_err(fail)?;
        let bytes = found.pieces.concat();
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
        if key.is_some() && (found.damaged || was > good + 1 || !torn || rest.len() > MAX_ENTRY + 2)
        {
            if found.damaged {
                // (As it was, for whoever looks at it.)
                std::fs::copy(&aside, path).map_err(fail)?;
            }
            return Err(format!(
                "The database's book is damaged after entry {good} of at least {was}. Put back \
                 your last copy of the folder {}.",
                path.parent().unwrap_or(path).display()
            ));
        }
        all.truncate(good);
        let end = good.checked_sub(1).map_or(0, |i| ends[i]);
        let mut wrong = None;
        if found.damaged || found.cut || end < bytes.len() {
            if !found.damaged && !found.cut {
                std::fs::write(&aside, &bytes).map_err(fail)?;
            }
            wrong = Some(format!(
                "ERROR the book of pilots was damaged after entry {good}; the file as it was is \
                 kept as {}",
                aside.display()
            ));
            drop(f);
            net::veil::write_growing(path, Lock::default(), &bytes[..end]).map_err(fail)?;
            f = Growing::open(path, Lock::default(), None).map_err(fail)?.0;
        }
        Ok((Shelf(f), book, all, wrong))
    }

    /// The file holds only these from now on.
    pub fn rewrite(path: &Path, all: &[Entry]) -> Result<(), String> {
        let w = all
            .iter()
            .fold(W(Vec::new()), |w, e| w.bytes(&e.write(W(Vec::new())).0));
        net::veil::write_growing(path, Lock::default(), &w.0)
            .map_err(|e| format!("The book of pilots can't be saved ({e})."))
    }

    /// It is on the disk when this returns.
    pub fn add(&mut self, all: &[Entry]) -> Result<(), String> {
        let w = W(Vec::new());
        let w = all
            .iter()
            .fold(w, |w, e| w.bytes(&e.write(W(Vec::new())).0));
        (self.0.add(&w.0, true)).map_err(|e| format!("The book of pilots can't be saved ({e})."))
    }
}
