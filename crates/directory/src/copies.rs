//! Dated copies of a directory's pilots, against a fault in our own program: one of
//! each of the last seven days, and one of each of the four weeks before. Other
//! directories are no help against that, as they would have the same fault.

use std::path::{Path, PathBuf};

const DAY: u64 = 24 * 3600;
const DAYS: u64 = 7;
const WEEKS: u64 = 4;
/// Kept however old they are.
const ALWAYS: usize = 3;
/// What this directory is now, whatever its pilots were then.
const STAYS: [&str; 5] = [
    "book.key",
    "network.bin",
    "signed.txt",
    "proofs.bin",
    "known.txt",
];

fn folder(dir: &Path) -> PathBuf {
    dir.join("copies")
}

fn is_date(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 10
        && (b.iter().enumerate()).all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

fn date(now: u64) -> String {
    accounts::board::date(now)[..10].to_owned()
}

/// "2026-12-29", the newest first.
pub fn all(dir: &Path) -> Vec<String> {
    let all = std::fs::read_dir(folder(dir))
        .into_iter()
        .flatten()
        .flatten();
    let all = all.filter_map(|e| e.file_name().into_string().ok());
    let mut all: Vec<String> = all.filter(|n| is_date(n)).collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

/// Those that needn't be kept, of all (the newest first) on this day.
fn too_many(all: &[String], now: u64) -> Vec<String> {
    let days: Vec<String> = (0..DAYS * (WEEKS + 1))
        .map(|d| date(now.saturating_sub(d * DAY)))
        .collect();
    let (mut weeks, mut out) = (Vec::new(), Vec::new());
    // (The oldest of a week stays: tomorrow it may be the only one of the week before.)
    for (i, c) in all.iter().enumerate().rev() {
        let age = days.iter().position(|d| d == c).map(|d| d as u64);
        let week = age.map(|a| a / DAYS);
        let first = week.is_some_and(|w| w == 0 || !weeks.contains(&w));
        match first || i < ALWAYS {
            true => weeks.extend(week),
            false => out.push(c.clone()),
        }
    }
    out
}

/// Files only: there are no folders in it.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        // (One that is being written has another name until it is whole.)
        if e.path().is_file() && e.path().extension().is_none_or(|x| x != "part") {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// Today's copy, if there is none yet. (While the directory runs: its files only
/// grow, or are replaced whole.) `None`: there was nothing to do.
pub fn make(dir: &Path, now: u64) -> Option<Result<String, String>> {
    let (from, today) = (dir.join("pilots"), date(now));
    let to = folder(dir).join(&today);
    if to.exists() || !from.join("people.bin").is_file() {
        return None;
    }
    let half = folder(dir).join("half");
    let _ = std::fs::remove_dir_all(&half);
    let done = copy(&from, &half).and_then(|()| std::fs::rename(&half, &to));
    if let Err(e) = done {
        let _ = std::fs::remove_dir_all(&half);
        return Some(Err(format!(
            "Today's copy of the pilots can't be made ({e})."
        )));
    }
    for old in too_many(&all(dir), now) {
        let _ = std::fs::remove_dir_all(folder(dir).join(old));
    }
    Some(Ok(today))
}

/// The pilots as they were on that day; those of now are put aside. (Nobody uses the
/// folder now.) Other directories bring what is newer.
pub fn go_back(dir: &Path, day: &str) -> Result<(), String> {
    let from = folder(dir).join(day);
    if !is_date(day) || !from.is_dir() {
        return Err(format!("There is no copy of {day}."));
    }
    let fail = |e: std::io::Error| format!("The copy can't be taken ({e}).");
    // (All of it is there before anything is changed.)
    let (new, now) = (dir.join("pilots-new"), dir.join("pilots"));
    let _ = std::fs::remove_dir_all(&new);
    copy(&from, &new).map_err(fail)?;
    for f in STAYS {
        if now.join(f).is_file() {
            std::fs::copy(now.join(f), new.join(f)).map_err(fail)?;
        }
    }
    if now.exists() {
        super::put_aside(dir)?;
    }
    std::fs::rename(&new, &now).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_of_days_and_four_of_weeks() {
        let dir = std::env::temp_dir().join(format!("sse-copies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pilots")).unwrap();
        let day = |d: u64| 1_800_000_000 + d * DAY;
        assert!(make(&dir, day(0)).is_none(), "nobody is there");
        for d in 0..80 {
            let t = d.to_string();
            std::fs::write(dir.join("pilots/people.bin"), &t).unwrap();
            std::fs::write(dir.join("pilots/book.key"), &t).unwrap();
            make(&dir, day(d)).unwrap().unwrap();
            assert!(make(&dir, day(d) + 60).is_none(), "once a day");
        }
        let has = all(&dir);
        assert!(has[..7].iter().eq((73..80)
            .rev()
            .map(|d| date(day(d)))
            .collect::<Vec<_>>()
            .iter()));
        assert!((10..=12).contains(&has.len()), "{has:?}");
        assert!(has.last().unwrap()[..] <= date(day(55))[..], "{has:?}");
        // Back, with the key of now, and nothing is lost.
        go_back(&dir, &has[3]).unwrap();
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        assert_eq!(
            (read("pilots/people.bin"), read("pilots/book.key")),
            ("76".into(), "79".into())
        );
        assert_eq!(read("pilots-old-1/people.bin"), "79");
        assert!(go_back(&dir, "../../etc").is_err() && go_back(&dir, "2020-01-01").is_err());
        // Off for months: some stay.
        make(&dir, day(400)).unwrap().unwrap();
        assert_eq!(all(&dir).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
