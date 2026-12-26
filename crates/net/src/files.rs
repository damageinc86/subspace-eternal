//! Files that must not get lost halfway.

use std::path::{Path, PathBuf};

/// Each file has its own: two saved at once must not meet.
fn part_of(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    path.with_file_name(name)
}

/// All of a file or none of it: a power cut must not leave half.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{} can't be saved ({e})", path.display());
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(fail)?;
    }
    let part = part_of(path);
    let mut f = std::fs::File::create(&part).map_err(fail)?;
    std::io::Write::write_all(&mut f, bytes).map_err(fail)?;
    // (Or the new name could come before what is in it.)
    f.sync_all().map_err(fail)?;
    drop(f);
    std::fs::rename(&part, path).map_err(fail)
}

/// The same for secrets: on systems with users, only this one may read it.
/// (On Windows the player's own folder is closed to others already.)
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let fail = |e: std::io::Error| format!("{} can't be saved ({e})", path.display());
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(fail)?;
        }
        // Closed first, then filled.
        let part = part_of(path);
        let _ = std::fs::remove_file(&part);
        let mut o = std::fs::OpenOptions::new();
        o.create_new(true).write(true).mode(0o600);
        o.open(&part).map_err(fail)?;
    }
    write_whole(path, bytes)
}
