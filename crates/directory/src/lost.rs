//! All directories are gone: a copy as every game and every zone has one is
//! enough to go on. Every pilot in it proves himself.

use accounts::people::People;
use net::player::Id;
use net::veil::{self, Lock};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A copy of all pilots on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub at: PathBuf,
    pub pilots: usize,
    /// The day of the last change in it, in seconds since 1970.
    pub last: u64,
}

fn whole(at: &Path) -> Option<(Copy, People)> {
    // (Never the file itself: opening may mend it, and somebody uses it.)
    let tmp = std::env::temp_dir().join(format!(
        "sse-copy-{}-{:?}.bin",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::copy(at, &tmp).ok()?;
    let r = People::open(&tmp);
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_file(tmp.with_extension("damaged"));
    let (p, _) = r.ok()?;
    let seen = |id: &Id| p.story(id).and_then(|s| s.seen().last().copied());
    let c = Copy {
        at: at.to_owned(),
        pilots: p.len(),
        last: p.ids().filter_map(seen).max()?,
    };
    Some((c, p))
}

/// The copies games and zones of this computer have, the largest first.
pub fn copies(data: &Path) -> Vec<Copy> {
    let mut found = Vec::new();
    let mut todo = vec![(data.to_owned(), 0)];
    while let Some((d, deep)) = todo.pop() {
        found.extend(whole(&d.join("people.bin")).map(|w| w.0));
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if deep < 4 && e.path().is_dir() {
                todo.push((e.path(), deep + 1));
            }
        }
    }
    found.sort_by_key(|c| std::cmp::Reverse((c.pilots, c.last)));
    found
}

/// The directory in this folder goes on from that copy.
pub fn carry_on(dir: &Path, c: &Copy) -> Result<(), String> {
    let (_, p) = whole(&c.at).ok_or("That copy can't be read any more.")?;
    // (New pilots are of the group most are of.)
    let mut of: HashMap<Id, usize> = HashMap::new();
    for s in p.ids().filter_map(|id| p.story(id)) {
        *of.entry(s.mark).or_default() += 1;
    }
    let mark = of.into_iter().max_by_key(|m| (m.1, m.0)).map(|m| m.0);
    let mark = mark.ok_or("Nobody is in that copy.")?;
    let to = dir.join("pilots");
    let fail = |e: std::io::Error| format!("The copy can't be taken ({e}).");
    std::fs::create_dir_all(&to).map_err(fail)?;
    std::fs::copy(&c.at, to.join("people.bin")).map_err(fail)?;
    if let Some(d) = c.at.parent() {
        // (Without it nobody can enter on another computer until he has set a
        // new password.)
        let _ = std::fs::copy(d.join("lodges.bin"), to.join("lodges.bin"));
    }
    accounts::desk::fresh_lodge(&to, mark);
    veil::write(&to.join("which.bin"), Lock::default(), &mark)
}
