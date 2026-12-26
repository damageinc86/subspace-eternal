//! Files that must not get lost halfway.

use std::path::Path;

/// All of a file or none of it: a power cut must not leave half.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{} can't be saved ({e})", path.display());
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(fail)?;
    }
    let part = path.with_extension("part");
    let mut f = std::fs::File::create(&part).map_err(fail)?;
    std::io::Write::write_all(&mut f, bytes).map_err(fail)?;
    // (Or the new name could come before what is in it.)
    f.sync_all().map_err(fail)?;
    drop(f);
    std::fs::rename(&part, path).map_err(fail)
}
