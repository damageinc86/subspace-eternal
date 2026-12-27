//! Which book of pilots is the game's (owner, 2026-12-26: "I don't want to
//! allow an island to form"). Its id stands in `official.txt`, first line, 64
//! letters and digits; the second line may say where it is found at first.
//! While that file is empty, any book is taken: tests make their own.

use net::player::Id;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const TEXT: &str = include_str!("official.txt");

static ON: AtomicBool = AtomicBool::new(false);

fn read(t: &str) -> Option<(Id, String)> {
    let mut lines = t.lines().map(str::trim);
    let l = lines.next()?;
    if l.len() != 64 || !l.is_ascii() {
        return None;
    }
    let mut id = [0; 32];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(&l[2 * i..2 * i + 2], 16).ok()?;
    }
    Some((id, lines.next().unwrap_or_default().to_owned()))
}

/// The programs call this when they start.
pub fn only() {
    ON.store(true, Relaxed);
}

/// The one book, and where it is found at first (may be empty).
pub fn book() -> Option<(Id, String)> {
    read(TEXT).filter(|_| ON.load(Relaxed))
}

/// May pilots of this book be used?
pub fn is_good(id: &Id) -> bool {
    book().is_none_or(|b| b.0 == *id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_empty_or_right() {
        assert!(TEXT.trim().is_empty() || read(TEXT).is_some());
        let t = format!("{}\npilots.example.org\n", "0a".repeat(32));
        assert_eq!(read(&t), Some(([10; 32], "pilots.example.org".into())));
        assert_eq!(read("junk"), None);
    }
}
