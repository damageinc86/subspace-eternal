//! Pilots as they were kept before every directory could add to them: one
//! book, numbered and signed by the one that kept it. What the pilots signed
//! in it is their story.

use crate::book::{Hash, Signed, MAX_ENTRY};
use crate::people::{Parcel, People, Word};
use crate::story::{Step, Told};
use net::msg::R;
use net::player::Id;
use net::veil::{Growing, Lock};
use std::collections::HashMap;
use std::path::Path;

/// One entry of the book: when, and what was signed.
pub struct Entry {
    pub time: u64,
    pub signed: Signed,
}

impl Entry {
    pub fn read(r: &mut R) -> Option<Entry> {
        let _number = r.u32()?;
        let _before: Hash = r.take()?;
        let e = Entry {
            time: r.u64()?,
            signed: Signed::read(r)?,
        };
        let _sig: [u8; 64] = r.take()?;
        Some(e)
    }
}

/// What is good in such a file.
fn read(at: &Path) -> Option<Vec<Entry>> {
    // (Opening mends: never the file itself.)
    let tmp = std::env::temp_dir().join(format!(
        "sse-old-{}-{:?}.bin",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::copy(at, &tmp).ok()?;
    let r = Growing::open(&tmp, Lock::default(), Some(&tmp.with_extension("d")));
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_file(tmp.with_extension("d"));
    let bytes = r.ok()?.1.pieces.concat();
    let mut r = R(&bytes);
    let mut all = Vec::new();
    while let Some(one) = r.bytes(MAX_ENTRY) {
        all.push(Entry::read(&mut R(&one))?);
    }
    Some(all)
}

/// The story of one pilot, from his entries.
pub fn told(mark: Id, all: &[Entry]) -> Told {
    Told {
        mark,
        work: 0,
        steps: all.iter().map(|e| Step::old(e.signed.clone())).collect(),
        seen: Some(all.iter().map(|e| e.time).collect()),
    }
}

/// All pilots of this book into `p`. How many came, and of how many not
/// everything could be taken.
pub fn take_over(at: &Path, mark: Id, p: &mut People, now: u64) -> Option<(usize, usize)> {
    let mut order = Vec::new();
    let mut his: HashMap<Id, Vec<Entry>> = HashMap::new();
    for e in read(at)? {
        if e.signed.deed.is_of_keepers() {
            continue;
        }
        let id = e.signed.pilot;
        if !his.contains_key(&id) {
            order.push(id);
        }
        his.entry(id).or_default().push(e);
    }
    let (mut came, mut cut) = (0, 0);
    // (In their order: who had a name first keeps it.)
    for id in order {
        let parcel = Parcel {
            told: told(mark, &his[&id]),
            sealed: Vec::new(),
        };
        let word = Word::Good { from: 0, to: now };
        match p.bring(&parcel, word, now) {
            Ok(c) => {
                came += 1;
                cut += usize::from(c.took.why.is_some() || c.took.waits.is_some());
            }
            Err(_) => cut += 1,
        }
    }
    Some((came, cut))
}
