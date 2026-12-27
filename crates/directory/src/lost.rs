//! Everybody who kept the pilots is gone: a copy as every game and every zone
//! has one is enough to go on.

use accounts::book::Entry;
use accounts::shelf::Shelf;
use net::player::Id;
use net::veil::{self, Lock};
use std::path::{Path, PathBuf};

/// A copy of a book on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub at: PathBuf,
    pub book: Id,
    pub entries: usize,
    pub pilots: usize,
    /// The day of its last entry, in seconds since 1970.
    pub last: u64,
}

fn whole(at: &Path, book: Id) -> Option<(Copy, Vec<Entry>)> {
    if !accounts::official::is_good(&book) {
        return None;
    }
    // (Never the file itself: opening may mend it, and somebody uses it.)
    let tmp = std::env::temp_dir().join(format!(
        "sse-copy-{}-{:?}.bin",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::copy(at, &tmp).ok()?;
    let r = Shelf::open(&tmp, book, None);
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_file(tmp.with_extension("damaged"));
    let (_, b, all, _) = r.ok()?;
    let c = Copy {
        at: at.to_owned(),
        book,
        entries: all.len(),
        pilots: b.pilots(),
        last: all.last()?.time,
    };
    Some((c, all))
}

fn id_of(b: &[u8]) -> Option<Id> {
    if let Ok(id) = b.try_into() {
        return Some(id);
    }
    let t = std::str::from_utf8(b).ok()?.trim();
    crate::unhex(t)
}

/// The copies games and zones of this computer have, the longest first.
pub fn copies(data: &Path) -> Vec<Copy> {
    let mut found = Vec::new();
    let mut todo = vec![(data.to_owned(), 0)];
    while let Some((d, deep)) = todo.pop() {
        for (book, id) in [("book.bin", "book.id"), ("pilots.bin", "database.txt")] {
            let b = veil::read(&d.join(id), Lock::default());
            if let Some(id) = b.ok().and_then(|b| id_of(&b)) {
                found.extend(whole(&d.join(book), id).map(|w| w.0));
            }
        }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if deep < 4 && e.path().is_dir() {
                todo.push((e.path(), deep + 1));
            }
        }
    }
    found.sort_by_key(|c| std::cmp::Reverse(c.entries));
    found
}

/// The directory in this folder goes on from that copy.
pub fn carry_on(dir: &Path, c: &Copy, address: &str) -> Result<(), String> {
    let (_, all) = whole(&c.at, c.book).ok_or("That copy can't be read any more.")?;
    let now = accounts::pilot::unix();
    accounts::desk::revive(&dir.join("pilots"), &c.book, &all, address, now)
}
