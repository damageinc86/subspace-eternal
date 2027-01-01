//! Game mode files: the built-in modes, and the player's own in
//! `library/modes` next to the game (the library reads the same folder).
//! Renaming a mode renames its file and updates every crate that names it
//! (owner, 2026-12-09: the player never deals with broken crates).

use crate::library::{Library, BUILTIN_MODES};
use modes::ModeKind;
use std::path::{Path, PathBuf};

/// A game mode the editor lists.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeEntry {
    /// Library name: the file name without `.mode`, lower-cased.
    pub key: String,
    /// The name shown (the file's `name =`, else its file name).
    pub name: String,
    pub text: String,
    /// `None` when the file can't be read as a mode (`problem` says why).
    pub kind: Option<ModeKind>,
    pub problem: Option<String>,
    /// The player's own file in `library/modes`, if any.
    pub own: Option<PathBuf>,
    /// One of the game's own modes (an own file may replace its text).
    pub builtin: bool,
}

pub fn modes_dir(base: &Path) -> PathBuf {
    base.join("library").join("modes")
}

fn crates_dir(base: &Path) -> PathBuf {
    base.join("crates")
}

/// Files with extension `ext` in `dir`: (lower-cased stem, path, stem),
/// sorted by path.
fn files(dir: &Path, ext: &str) -> Vec<(String, PathBuf, String)> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf, String)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)))
        .map(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            (stem.to_lowercase(), p, stem)
        })
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn entry(key: &str, text: String, stem: &str, own: Option<PathBuf>, builtin: bool) -> ModeEntry {
    let (kind, problem, name) = match modes::parse(&text) {
        Ok(m) => {
            let named = text.lines().any(|l| {
                !l.trim_start().starts_with(';')
                    && l.split_once('=')
                        .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("name"))
            });
            (
                Some(m.kind),
                None,
                if named { m.name } else { stem.to_owned() },
            )
        }
        Err(e) => (None, Some(e), stem.to_owned()),
    };
    ModeEntry {
        key: key.to_owned(),
        name,
        text,
        kind,
        problem,
        own,
        builtin,
    }
}

/// The built-in modes in their order (an own file of the same name takes
/// a built-in's place), then the player's other modes by file name.
pub fn list(base: &Path) -> Vec<ModeEntry> {
    let builtin = Library::builtin();
    let mut own = files(&modes_dir(base), "mode");
    let mut out = Vec::new();
    for key in BUILTIN_MODES {
        let replaced = own
            .iter()
            .position(|(k, _, _)| k == key)
            .map(|i| own.remove(i));
        out.push(match replaced {
            Some((_, path, stem)) => {
                let text = read_text(&path);
                entry(key, text, &stem, Some(path), true)
            }
            None => entry(key, builtin.modes[key].clone(), key, None, true),
        });
    }
    own.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, path, stem) in own {
        let text = read_text(&path);
        out.push(entry(&key, text, &stem, Some(path), false));
    }
    out
}

fn read_text(p: &Path) -> String {
    std::fs::read(p)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

/// Names Windows keeps for devices (CON, NUL, COM1...): a file can't have
/// them, whatever its extension.
pub fn windows_device(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    matches!(n.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((n.starts_with("COM") || n.starts_with("LPT"))
            && n.len() == 4
            && n.as_bytes()[3].is_ascii_digit()
            && n.as_bytes()[3] != b'0')
}

/// Whether `name` can be a mode's name and file name, with the reason if
/// not.
pub fn valid_name(name: &str) -> Result<(), String> {
    let name = crate::ship_editor::sets::without_host(name);
    let ok = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    if name.trim().is_empty() {
        Err("Type a name for the mode.".into())
    } else if name.chars().count() > 40 {
        Err("Use 40 letters or fewer.".into())
    } else if !name.chars().all(ok) || name.trim() != name {
        Err("Use only letters, digits, spaces, - and _ (no spaces at the ends).".into())
    } else if windows_device(name) {
        Err(format!(
            "{name} is a name Windows keeps for itself. Pick another name."
        ))
    } else {
        Ok(())
    }
}

/// `name` is free: no other mode (but `except`) has it as its file name or
/// its shown name. Changing only the letter case of `except`'s own name is
/// always allowed.
fn check_free(base: &Path, name: &str, except: Option<&str>) -> Result<(), String> {
    valid_name(name)?;
    let low = name.to_lowercase();
    let modes = list(base);
    let own_name = modes
        .iter()
        .find(|m| Some(m.key.as_str()) == except)
        .is_some_and(|m| m.key == low || m.name.to_lowercase() == low);
    let taken = !own_name
        && modes
            .iter()
            .filter(|m| Some(m.key.as_str()) != except)
            .any(|m| m.key == low || m.name.to_lowercase() == low);
    if taken {
        Err(format!("A mode called \"{name}\" already exists."))
    } else {
        Ok(())
    }
}

/// A new own mode `name`, a copy of `source_text` with its new name.
pub fn create(base: &Path, source_text: &str, name: &str) -> Result<PathBuf, String> {
    check_free(base, name, None)?;
    let dir = modes_dir(base);
    let file = dir.join(format!("{name}.mode"));
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&file, modes::set_name(source_text, name)))
        .map_err(|e| format!("Couldn't save {}: {e}", file.display()))?;
    crate::freeze_log::event(format_args!("game mode made: {name}"));
    Ok(file)
}

/// Whether a mode (built-in or own) already has `name` as its file name
/// or shown name, in any letter case.
pub fn exists(base: &Path, name: &str) -> bool {
    let low = name.to_lowercase();
    list(base)
        .iter()
        .any(|m| m.key == low || m.name.to_lowercase() == low)
}

/// Replace own mode `name` with `source_text` (named `name`), in its own
/// file. Built-in modes are never replaced this way.
pub fn overwrite(base: &Path, source_text: &str, name: &str) -> Result<PathBuf, String> {
    valid_name(name)?;
    let low = name.to_lowercase();
    let entry = list(base)
        .into_iter()
        .find(|m| m.key == low || m.name.to_lowercase() == low);
    let file = match entry {
        Some(ModeEntry { own: Some(p), .. }) => p,
        Some(_) => {
            return Err("Built-in modes can't be overwritten. Pick another name.".into());
        }
        None => return Err(format!("The mode \"{name}\" isn't there any more.")),
    };
    std::fs::write(&file, modes::set_name(source_text, name))
        .map_err(|e| format!("Couldn't save {}: {e}", file.display()))?;
    crate::freeze_log::event(format_args!("game mode overwritten: {name}"));
    Ok(file)
}

/// The player's own file for mode `key`.
fn own_file(base: &Path, key: &str, what: &str) -> Result<PathBuf, String> {
    let m = list(base).into_iter().find(|m| m.key == key);
    match m {
        // Every file in library/modes is the player's own, including one
        // that replaces a built-in mode (deleting it brings that back).
        Some(ModeEntry { own: Some(p), .. }) => Ok(p),
        Some(ModeEntry { builtin: true, .. }) => Err(format!(
            "Built-in modes can't be {what}. Make a new mode from it instead."
        )),
        _ => Err(format!("The mode \"{key}\" isn't there any more.")),
    }
}

/// Rename own mode `key` (file and name). Every crate naming it is changed
/// to the new name; returns those crates (file names, sorted).
pub fn rename(base: &Path, key: &str, new_name: &str) -> Result<Vec<String>, String> {
    let old = own_file(base, key, "renamed")?;
    let entry = list(base).into_iter().find(|m| m.key == key);
    if entry.as_ref().is_some_and(|m| m.builtin) {
        // Moving it would bring the built-in back next to it, and crates
        // naming the built-in would follow the file.
        return Err(
            "This file takes the place of a built-in mode, so it can't be renamed. Make a new mode from it instead."
                .into(),
        );
    }
    if entry.is_some_and(|m| m.name == new_name) {
        return Ok(Vec::new());
    }
    check_free(base, new_name, Some(key))?;
    let new = modes_dir(base).join(format!("{new_name}.mode"));
    let text = read_text(&old);
    std::fs::rename(&old, &new)
        .and_then(|()| std::fs::write(&new, modes::set_name(&text, new_name)))
        .map_err(|e| format!("Couldn't rename {}: {e}", old.display()))?;
    crate::freeze_log::event(format_args!("game mode renamed: {key} -> {new_name}"));
    let new_key = new_name.to_lowercase();
    let mut updated = Vec::new();
    if new_key != key {
        for (stem, path, _) in files(&crates_dir(base), "crate") {
            let text = read_text(&path);
            if crate::zonecrate::mode_of(&text).as_deref() != Some(key) {
                continue;
            }
            if let Some(t) = crate::zonecrate::with_mode(&text, &new_key) {
                std::fs::write(&path, t)
                    .map_err(|e| format!("Couldn't update {}: {e}", path.display()))?;
                crate::freeze_log::event(format_args!(
                    "crate {} now names game mode {new_key}",
                    path.display()
                ));
                updated.push(stem);
            }
        }
    }
    updated.sort();
    Ok(updated)
}

/// Delete own mode `key`'s file.
pub fn delete(base: &Path, key: &str) -> Result<(), String> {
    let file = own_file(base, key, "deleted")?;
    std::fs::remove_file(&file).map_err(|e| format!("Couldn't delete {}: {e}", file.display()))?;
    crate::freeze_log::event(format_args!("game mode deleted: {key}"));
    Ok(())
}

/// The crates (file names, sorted) that name mode `key`.
pub fn crates_using(base: &Path, key: &str) -> Vec<String> {
    files(&crates_dir(base), "crate")
        .into_iter()
        .filter(|(_, p, _)| crate::zonecrate::mode_of(&read_text(p)).as_deref() == Some(key))
        .map(|(stem, _, _)| stem)
        .collect()
}

/// Write `lines` as own mode `key`'s description.
pub fn save_details(base: &Path, key: &str, lines: &[String]) -> Result<(), String> {
    let file = own_file(base, key, "changed")?;
    let text = modes::set_details(&read_text(&file), lines);
    std::fs::write(&file, text).map_err(|e| format!("Couldn't save {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-modes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(p: PathBuf, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn read(p: PathBuf) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    #[test]
    fn list_builtins_then_own() {
        let d = scratch("list");
        write(
            d.join("library/modes/zeta.mode"),
            "name = Zeta\nkind = none\n",
        );
        write(
            d.join("library/modes/trench-turf.mode"),
            "name = My Trench\nkind = turf\n",
        );
        write(d.join("library/modes/broken.mode"), "kind = racing\n");
        let l = list(&d);
        let keys: Vec<&str> = l.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "none",
                "vie-flags",
                "warzone",
                "vie-turf",
                "trench-turf",
                "king",
                "killer-wasp",
                "team-versus",
                "sniper-1996",
                "broken",
                "zeta"
            ]
        );
        assert!(l[0].builtin && l[0].own.is_none() && l[0].name == "Free play");
        assert!(
            l[4].builtin && l[4].own.is_some() && l[4].name == "My Trench",
            "own file replaces the built-in in place"
        );
        assert!(l[8].builtin && l[8].name == "Sniper 1996");
        assert!(l[9].kind.is_none() && l[9].problem.as_deref().unwrap().contains("kind must be"));
        assert_eq!(l[9].name, "broken");
        assert!(!l[10].builtin && l[10].own.is_some());
        delete(&d, "broken").unwrap();
        assert!(!d.join("library/modes/broken.mode").exists());
        assert!(delete(&d, "warzone").is_err(), "built-ins can't be deleted");
    }

    #[test]
    fn deleting_a_replacing_file_brings_the_builtin_back() {
        let d = scratch("replace");
        write(
            d.join("library/modes/trench-turf.mode"),
            "name = My Trench\nkind = turf\n",
        );
        save_details(&d, "trench-turf", &["Mine.".into()]).unwrap();
        delete(&d, "trench-turf").unwrap();
        let l = list(&d);
        assert_eq!(l[4].name, "Trench Wars turf");
        assert!(l[4].own.is_none());
    }

    #[test]
    fn renaming_without_a_change_or_a_replacing_file_moves_nothing() {
        let d = scratch("rename-safe");
        write(
            d.join("library/modes/trench-turf.mode"),
            "name = Trench Wars turf\nkind = turf\n",
        );
        write(d.join("crates/t.crate"), "name = T\nmode = trench-turf\n");
        assert!(rename(&d, "trench-turf", "Trench Wars turf").is_err());
        assert!(rename(&d, "trench-turf", "My Trench").is_err());
        assert!(d.join("library/modes/trench-turf.mode").exists());
        assert_eq!(
            read(d.join("crates/t.crate")),
            "name = T\nmode = trench-turf\n"
        );
        create(&d, "kind = none\n", "Mine").unwrap();
        write(d.join("crates/m.crate"), "name = M\nmode = mine\n");
        assert_eq!(
            rename(&d, "mine", "Mine"),
            Ok(vec![]),
            "same name: nothing to do"
        );
        assert!(d.join("library/modes/Mine.mode").exists());
    }

    #[test]
    fn case_only_rename_of_a_name_another_mode_shows() {
        let d = scratch("case-only");
        write(
            d.join("library/modes/vie turf.mode"),
            "name = vie turf\nkind = turf flags\n",
        );
        assert_eq!(rename(&d, "vie turf", "VIE Turf"), Ok(vec![]));
        assert!(list(&d).iter().any(|m| m.name == "VIE Turf" && !m.builtin));
    }

    #[test]
    fn create_checks_names() {
        let d = scratch("create");
        assert_eq!(
            create(&d, "kind = none\n", ""),
            Err("Type a name for the mode.".into())
        );
        assert!(create(&d, "kind = none\n", "a/b").is_err());
        assert_eq!(
            create(&d, "kind = none\n", "Warzone"),
            Err("A mode called \"Warzone\" already exists.".into())
        );
        let p = create(&d, "name = Free play\nkind = none\n", "VIE turf").unwrap_err();
        assert!(p.contains("already exists"), "VIE turf is built in: {p}");
        let p = create(&d, "name = Free play\nkind = none\n", "My VIE turf").unwrap();
        assert_eq!(p, d.join("library/modes/My VIE turf.mode"));
        assert!(read(p).starts_with("name = My VIE turf\n"));
        assert!(!d.join("library/modes/a").exists());
    }

    #[test]
    fn overwrite_replaces_an_own_mode_but_never_a_built_in_one() {
        let d = scratch("overwrite");
        create(&d, "name = X\nkind = none\n", "Base Duel - bdeg").unwrap();
        assert!(exists(&d, "base duel - BDEG"), "names match in any case");
        assert!(!exists(&d, "Something else"));
        let file = overwrite(&d, "name = Y\nkind = turf flags\n", "Base Duel - bdeg").unwrap();
        assert_eq!(file, d.join("library/modes/Base Duel - bdeg.mode"));
        let text = read(file);
        assert!(text.contains("name = Base Duel - bdeg"), "{text}");
        assert!(text.contains("turf flags"), "the new version: {text}");
        assert!(overwrite(&d, "kind = none\n", "Nobody")
            .unwrap_err()
            .contains("isn't there"));
        let builtin = list(&d).into_iter().find(|m| m.builtin).unwrap();
        assert!(exists(&d, &builtin.name));
        assert!(overwrite(&d, "kind = none\n", &builtin.name)
            .unwrap_err()
            .contains("Built-in"));
    }

    #[test]
    fn rename_moves_file_and_updates_crates() {
        let d = scratch("rename");
        create(&d, "kind = none\n", "My Turf").unwrap();
        let crate_text =
            "; my zone\nname = Z\nmap = trench\nMode =  My Turf\nbots = x\n\n[Lineup]\n; keep\n";
        write(d.join("crates/z.crate"), crate_text);
        write(d.join("crates/other.crate"), "name = O\nmode = none\n");
        assert_eq!(rename(&d, "my turf", "Mine Turf"), Ok(vec!["z".to_owned()]));
        assert!(d.join("library/modes/Mine Turf.mode").exists());
        assert!(!d.join("library/modes/My Turf.mode").exists());
        assert!(read(d.join("library/modes/Mine Turf.mode")).starts_with("name = Mine Turf\n"));
        assert_eq!(
            read(d.join("crates/z.crate")),
            crate_text.replace("Mode =  My Turf", "Mode = mine turf")
        );
        assert_eq!(
            read(d.join("crates/other.crate")),
            "name = O\nmode = none\n"
        );
        assert_eq!(
            rename(&d, "mine turf", "MINE turf"),
            Ok(vec![]),
            "a case-only rename is allowed"
        );
        assert!(list(&d).iter().any(|m| m.name == "MINE turf"));
        assert!(rename(&d, "mine turf", "Warzone").is_err());
        assert!(
            rename(&d, "warzone", "Mine").is_err(),
            "built-ins can't be renamed"
        );
        assert_eq!(crates_using(&d, "mine turf"), ["z"]);
    }

    #[test]
    fn details_are_saved_into_own_modes_only() {
        let d = scratch("details");
        create(&d, "kind = none\n", "Mine").unwrap();
        save_details(&d, "mine", &["Hello.".into()]).unwrap();
        assert!(read(d.join("library/modes/Mine.mode")).ends_with("[Details]\nHello.\n"));
        assert!(save_details(&d, "none", &["x".into()]).is_err());
    }
}
