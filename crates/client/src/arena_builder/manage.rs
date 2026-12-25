//! Manage arena pack identity and the embedded copies in every local crate.
use super::{pack, zip};
use crate::zonecrate::{self, ArenaSource};
use std::path::{Path, PathBuf};

struct Change {
    path: PathBuf,
    before: Vec<u8>,
    after: Vec<u8>,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))
}

// Use a separate temporary file; never replace an unrelated file.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let tmp = path.with_extension("arena-manage.tmp");
    let fail = |e: std::io::Error| format!("Couldn't update {}: {e}", path.display());
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(fail)?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = result.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail(e));
    }
    Ok(())
}

fn named_pack(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    pack_line(bytes, "name", name)
}

/// The pack with the line `key = value` in its `arena.txt`; all else stays.
fn pack_line(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>, String> {
    let mut files = zip::read(bytes)?;
    let (_, manifest) = files
        .iter_mut()
        .find(|(n, _)| n.eq_ignore_ascii_case("arena.txt"))
        .ok_or("Arena pack has no arena.txt.")?;
    let text = String::from_utf8_lossy(manifest);
    let mut out = String::new();
    let mut found = false;
    for line in text.lines() {
        if line
            .split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
        {
            out += &format!("{key} = {value}\n");
            found = true;
        } else {
            out += line;
            out += "\n";
        }
    }
    if !found {
        out += &format!("{key} = {value}\n");
    }
    *manifest = out.into_bytes();
    Ok(zip::write(&files))
}

/// Rebuild only affected zone manifests and embedded pack members. Keep
/// unrelated archive members, including future metadata, intact.
fn crate_change(bytes: &[u8], old: &str, new: Option<&str>) -> Result<Option<Vec<u8>>, String> {
    if !zonecrate::is_zip(bytes) {
        return Ok(None);
    }
    let zone = zonecrate::read_zone(bytes)?;
    let mut matched = Vec::new();
    for a in &zone.arenas {
        if let ArenaSource::Pack(b) = &a.source {
            let p = pack::read_bytes(b)?;
            if p.name.eq_ignore_ascii_case(old)
                || (p.name.is_empty() && a.name == zonecrate::arena_name(old))
            {
                matched.push(a.name.clone());
            }
        }
    }
    if matched.is_empty() {
        return Ok(None);
    }
    let renamed = new.map(zonecrate::arena_name);
    if let Some(n) = &renamed {
        if zone
            .arenas
            .iter()
            .any(|a| &a.name == n && !matched.contains(&a.name))
        {
            return Err(format!(
                "The zone {} already has an arena called {n}.",
                zone.name
            ));
        }
        if matched.len() > 1 {
            return Err(format!(
                "The zone {} has multiple copies of this arena.",
                zone.name
            ));
        }
    }
    let mut files = zip::read(bytes)?;
    let mi = files
        .iter()
        .position(|(n, _)| n.eq_ignore_ascii_case("zone.txt"))
        .ok_or("Missing zone.txt")?;
    let manifest = String::from_utf8_lossy(&files[mi].1).into_owned();
    let mut out = String::new();
    let mut first = true;
    let mut members = Vec::new();
    for line in manifest.lines() {
        if let Some((k, value)) = line.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let value = value.trim();
            if key == "main" || key == "subarena" {
                let mut v = value.to_owned();
                if let Some(name) = value.strip_prefix("pack:") {
                    if matched.contains(&zonecrate::arena_name(name)) {
                        members.push(format!("arenas/{name}.arena"));
                        if let Some(n) = &renamed {
                            v = format!("pack:{n}");
                        } else {
                            continue;
                        }
                    }
                }
                out += &format!("{} = {v}\n", if first { "main" } else { "subarena" });
                first = false;
                continue;
            }
            if key == "empty" {
                continue;
            }
        }
        out += line;
        out += "\n";
    }
    // The last arena may be deleted. Preserve the crate itself as an
    // editable, non-enterable empty crate instead of deleting a whole zone.
    if first {
        out += "empty = 1\n";
    }
    files[mi].1 = out.into_bytes();
    if let Some(n) = &renamed {
        for (name, data) in &mut files {
            if members.iter().any(|m| m.eq_ignore_ascii_case(name)) {
                *name = format!("arenas/{n}.arena");
                *data = named_pack(data, new.expect("rename name"))?;
            }
        }
    } else {
        files.retain(|(name, _)| !members.iter().any(|m| m.eq_ignore_ascii_case(name)));
    }
    let result = zip::write(&files);
    zonecrate::read_zone(&result)?;
    Ok(Some(result))
}

fn changes(
    base: &Path,
    mut edit: impl FnMut(&[u8]) -> Result<Option<Vec<u8>>, String>,
) -> Result<Vec<Change>, String> {
    let rd = match std::fs::read_dir(base.join("crates")) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Couldn't read crates: {e}")),
    };
    let mut out = Vec::new();
    for e in rd {
        let path = e.map_err(|e| e.to_string())?.path();
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("crate"))
        {
            continue;
        }
        let before = read(&path)?;
        if let Some(after) = edit(&before).map_err(|e| format!("{}: {e}", path.display()))? {
            out.push(Change {
                path,
                before,
                after,
            });
        }
    }
    Ok(out)
}

fn rollback(changes: &[Change], why: String) -> String {
    let mut errors = Vec::new();
    for c in changes.iter().rev() {
        if let Err(e) = replace(&c.path, &c.before) {
            errors.push(e);
        }
    }
    if errors.is_empty() {
        why
    } else {
        format!("{why}; rollback failed: {}", errors.join("; "))
    }
}

fn apply(changes: &[Change]) -> Result<(), String> {
    for (i, c) in changes.iter().enumerate() {
        if let Err(e) = replace(&c.path, &c.after) {
            return Err(rollback(&changes[..i], e));
        }
    }
    Ok(())
}

/// The zone in `crates\` file `path` and the arenas in it get their hidden
/// numbers, as far as they have none (built before there were any): scores
/// are known by them, so they must never change again. An arena's own pack
/// in `arenas\` gets the same one.
pub fn give_numbers(base: &Path, path: &Path) -> Result<(), String> {
    let before = read(path)?;
    let mut after = before.clone();
    let mut changes = Vec::new();
    if zonecrate::is_zip(&before) {
        let mut sources: Vec<PathBuf> = (pack::folders(base).into_iter())
            .flat_map(|f| f.packs)
            .map(|p| p.path)
            .collect();
        let mut given: Vec<(String, String)> = Vec::new();
        let mut files = zip::read(&before)?;
        let mut changed = false;
        for (name, data) in &mut files {
            if !name.to_lowercase().starts_with("arenas/") {
                continue;
            }
            let p = pack::read_bytes(data)?;
            if !p.number.is_empty() {
                continue;
            }
            let known = given.iter().find(|g| g.0.eq_ignore_ascii_case(&p.name));
            let number = match known {
                Some((_, n)) => n.clone(),
                None => {
                    let mut number = zonecrate::new_number();
                    let own = (sources.iter())
                        .position(|s| old_name(s).is_ok_and(|n| n.eq_ignore_ascii_case(&p.name)));
                    if let Some(source) = own.map(|i| sources.swap_remove(i)) {
                        // One that can't be read stays as it is.
                        if let Ok(Ok((bytes, own))) =
                            read(&source).map(|b| pack::read_bytes(&b).map(|p| (b, p)))
                        {
                            if own.number.is_empty() {
                                changes.push(Change {
                                    after: pack_line(&bytes, "number", &number)?,
                                    path: source,
                                    before: bytes,
                                });
                            } else {
                                number = own.number;
                            }
                        }
                    }
                    given.push((p.name.clone(), number.clone()));
                    number
                }
            };
            *data = pack_line(data, "number", &number)?;
            changed = true;
        }
        if changed {
            after = zip::write(&files);
        }
    }
    if zonecrate::number_of(&after).is_none() {
        after = zonecrate::with_number(&after, &zonecrate::new_number())?;
    }
    if after != before {
        changes.push(Change {
            path: path.to_owned(),
            before,
            after,
        });
    }
    apply(&changes)
}

fn old_name(path: &Path) -> Result<&str, String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid arena filename.".into())
}

/// Replace only matching embedded arena members, preserving each zone's
/// manifest, arena order, unrelated members, and deployment status.
fn replace_embedded(
    bytes: &[u8],
    old: &str,
    replacement: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    if !zonecrate::is_zip(bytes) {
        return Ok(None);
    }
    zonecrate::read_zone(bytes)?;
    let mut files = zip::read(bytes)?;
    let mut changed = false;
    for (name, data) in &mut files {
        let Some(member) = name
            .strip_prefix("arenas/")
            .and_then(|n| n.strip_suffix(".arena"))
        else {
            continue;
        };
        let p = pack::read_bytes(data)?;
        if p.name.eq_ignore_ascii_case(old)
            || (p.name.is_empty() && zonecrate::arena_name(member) == zonecrate::arena_name(old))
        {
            *data = replacement.to_vec();
            changed = true;
        }
    }
    Ok(changed.then(|| zip::write(&files)))
}

/// Save the source pack and all its embedded copies as one operation.
/// Validate every crate first, and restore already written files on error.
pub fn save(base: &Path, path: &Path, p: &pack::ArenaPack) -> Result<(), String> {
    let old = old_name(path)?;
    let before = read(path)?;
    let after = pack::encode(p);
    let mut updates = changes(base, |bytes| replace_embedded(bytes, old, &after))?;
    updates.push(Change {
        path: path.to_owned(),
        before,
        after,
    });
    apply(&updates)
}

/// Put `mode_text` in every arena pack whose game mode is called
/// `mode_name` (any letter case), and in each pack's copies inside zone
/// crates. Returns the packs changed, by name.
pub fn update_mode(base: &Path, mode_name: &str, mode_text: &str) -> Result<Vec<String>, String> {
    let mut changed = Vec::new();
    for folder in pack::folders(base) {
        for entry in folder.packs {
            let Some(mut p) = std::fs::read(&entry.path)
                .ok()
                .and_then(|b| pack::read_bytes(&b).ok())
            else {
                continue;
            };
            let holds = modes::parse(&p.mode)
                .map(|m| m.name.eq_ignore_ascii_case(mode_name))
                .unwrap_or(false);
            if !holds || p.mode == mode_text {
                continue;
            }
            // An older pack's graphics come from its mode copy: keep them
            // as its own list before the copy is replaced (owner,
            // 2026-12-16: re-saving a mode never changes a pack's graphics).
            if p.assignments.is_none() {
                let kept = p.graphics_in_force();
                if !kept.is_empty() {
                    p.assignments = Some(kept);
                }
            }
            p.mode = mode_text.to_owned();
            save(base, &entry.path, &p)?;
            crate::freeze_log::event(format_args!(
                "arena pack {} now has the new {mode_name}",
                entry.name
            ));
            changed.push(entry.name);
        }
    }
    Ok(changed)
}

/// Save graphics `set` into the pack at `path` and its copies in zone
/// crates (owner, 2026-12-16): its own list, and the pictures the list
/// uses, from `pictures` (this PC's `extended graphics` folder) or else
/// the copy the pack already has.
pub fn save_pack_graphics(
    base: &Path,
    path: &Path,
    set: &[(modes::baseduel::GraphicSlot, String)],
    pictures: &std::collections::BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let mut p = pack::read(path)?;
    let mut have = p.extended.clone();
    have.extend(pictures.iter().map(|(k, v)| (k.clone(), v.clone())));
    p.extended = crate::extended::pictures_used(set, &have);
    p.assignments = Some(set.to_vec());
    save(base, path, &p)?;
    crate::freeze_log::event(format_args!(
        "arena pack {} now has {} extended graphics",
        p.name,
        set.len()
    ));
    Ok(())
}

pub fn rename(base: &Path, path: &Path, name: &str) -> Result<(), String> {
    crate::ship_editor::sets::valid_name(name)?;
    let old = old_name(path)?;
    if old == name {
        return Ok(());
    }
    // Avoid case-insensitive filesystem collisions and unrelated folders.
    let rd = std::fs::read_dir(pack::arenas_dir(base)).map_err(|e| e.to_string())?;
    for e in rd {
        if e.map_err(|e| e.to_string())?
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(name)
        {
            return Err("An arena with that name already exists. Use a different name.".into());
        }
    }
    let bytes = read(path)?;
    let new_bytes = named_pack(&bytes, name)?;
    let updates = changes(base, |bytes| crate_change(bytes, old, Some(name)))?;
    let dest = pack::path_for(base, name);
    let dir = dest.parent().ok_or("Invalid arena destination.")?;
    std::fs::create_dir(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    if let Err(e) = replace(&dest, &new_bytes) {
        let _ = std::fs::remove_dir(dir);
        return Err(e);
    }
    if let Err(e) = apply(&updates) {
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_dir(dir);
        return Err(e);
    }
    if let Err(e) = std::fs::remove_file(path) {
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_dir(dir);
        return Err(rollback(
            &updates,
            format!("Couldn't remove old arena: {e}"),
        ));
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

pub fn remove(base: &Path, path: &Path) -> Result<(), String> {
    let old = old_name(path)?;
    let updates = changes(base, |bytes| crate_change(bytes, old, None))?;
    apply(&updates)?;
    if let Err(e) = std::fs::remove_file(path) {
        return Err(rollback(
            &updates,
            format!("Couldn't delete {}: {e}", path.display()),
        ));
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zonecrate::ZoneArena;

    fn fixture(tag: &str) -> (PathBuf, PathBuf) {
        let base =
            std::env::temp_dir().join(format!("ssr-arena-manage-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let path = pack::path_for(&base, "Old arena");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, pack::sample_bytes("Old arena")).unwrap();
        std::fs::create_dir_all(base.join("crates")).unwrap();
        let a = ZoneArena {
            name: "oldarena".into(),
            source: ArenaSource::Pack(read(&path).unwrap()),
        };
        let b = ZoneArena {
            name: "svs".into(),
            source: ArenaSource::Builtin("svs".into()),
        };
        std::fs::write(
            base.join("crates/main.crate"),
            zonecrate::write_zone("Main", &[a.clone(), b.clone()]),
        )
        .unwrap();
        std::fs::write(
            base.join("crates/only.crate"),
            zonecrate::write_zone("Only", std::slice::from_ref(&a)),
        )
        .unwrap();
        std::fs::write(
            base.join("crates/sub.crate"),
            zonecrate::write_zone("Sub", &[b, a]),
        )
        .unwrap();
        (base, path)
    }

    #[test]
    fn save_updates_embedded_packs_and_preserves_unrelated_members() {
        let (base, path) = fixture("save");
        let crate_path = base.join("crates/main.crate");
        let mut files = zip::read(&read(&crate_path).unwrap()).unwrap();
        files.push(("future.txt".into(), b"keep me".to_vec()));
        std::fs::write(&crate_path, zip::write(&files)).unwrap();
        let mut p = pack::read_bytes(&read(&path).unwrap()).unwrap();
        p.settings += "\n; saved changes\n";
        crate::library::set_removed(&base, "only", true).unwrap();
        save(&base, &path, &p).unwrap();
        let saved = read(&path).unwrap();
        for name in ["main", "only", "sub"] {
            let c =
                zonecrate::read_zone(&read(&base.join(format!("crates/{name}.crate"))).unwrap())
                    .unwrap();
            let a = c.arenas.iter().find(|a| a.name == "oldarena").unwrap();
            assert_eq!(a.source, ArenaSource::Pack(saved.clone()));
        }
        let current = zip::read(&read(&crate_path).unwrap()).unwrap();
        assert!(current
            .iter()
            .any(|(n, b)| n == "future.txt" && b == b"keep me"));
        assert_eq!(current[0], files[0]);
        assert!(crate::library::removed_zones(&base).contains("only"));
    }

    fn graphics_set() -> Vec<(modes::baseduel::GraphicSlot, String)> {
        vec![(
            modes::baseduel::GraphicSlot::FlagClaimed,
            "red/t.png".to_owned(),
        )]
    }

    #[test]
    fn graphics_go_into_the_pack_and_its_crate_copies() {
        // Owner, 2026-12-16: graphics are saved into the pack, and the
        // zone crates holding it follow.
        let (base, path) = fixture("graphics");
        let mut pictures = std::collections::BTreeMap::new();
        pictures.insert("red/t.png".to_owned(), vec![4, 2]);
        save_pack_graphics(&base, &path, &graphics_set(), &pictures).unwrap();
        let p = pack::read(&path).unwrap();
        assert_eq!(p.assignments, Some(graphics_set()));
        assert_eq!(p.extended.get("red/t.png"), Some(&vec![4, 2]));
        let saved = read(&path).unwrap();
        let c = zonecrate::read_zone(&read(&base.join("crates/main.crate")).unwrap()).unwrap();
        let a = c.arenas.iter().find(|a| a.name == "oldarena").unwrap();
        assert_eq!(a.source, ArenaSource::Pack(saved));
    }

    #[test]
    fn a_deleted_picture_keeps_the_packs_copy() {
        let (base, path) = fixture("graphics-kept");
        let mut pictures = std::collections::BTreeMap::new();
        pictures.insert("red/t.png".to_owned(), vec![4, 2]);
        save_pack_graphics(&base, &path, &graphics_set(), &pictures).unwrap();
        // The picture is gone from this PC's folder: the pack's copy stays.
        save_pack_graphics(&base, &path, &graphics_set(), &Default::default()).unwrap();
        assert_eq!(
            pack::read(&path).unwrap().extended.get("red/t.png"),
            Some(&vec![4, 2])
        );
    }

    #[test]
    fn saving_graphics_writes_no_mode_file() {
        let (base, path) = fixture("graphics-no-mode");
        save_pack_graphics(&base, &path, &graphics_set(), &Default::default()).unwrap();
        assert!(!base.join("library/modes").exists());
    }

    #[test]
    fn save_refuses_unreadable_crates_before_writing_anything() {
        let (base, path) = fixture("save-failure");
        let before = read(&path).unwrap();
        let crate_path = base.join("crates/main.crate");
        let before_crate = read(&crate_path).unwrap();
        std::fs::write(base.join("crates/broken.crate"), b"PK\x03\x04broken").unwrap();
        let mut p = pack::read_bytes(&before).unwrap();
        p.settings += "\n; new\n";
        assert!(save(&base, &path, &p).is_err());
        assert_eq!(read(&path).unwrap(), before);
        assert_eq!(read(&crate_path).unwrap(), before_crate);
    }

    #[test]
    fn rename_updates_all_embedded_copies_without_changing_contents() {
        let (base, path) = fixture("rename");
        let original = pack::read_bytes(&read(&path).unwrap()).unwrap();
        rename(&base, &path, "New arena").unwrap();
        assert!(!path.exists());
        let renamed = pack::path_for(&base, "New arena");
        let p = pack::read_bytes(&read(&renamed).unwrap()).unwrap();
        assert_eq!(p.name, "New arena");
        assert_eq!(p.settings, original.settings);
        assert_eq!(p.map, original.map);
        for name in ["main", "only", "sub"] {
            let c =
                zonecrate::read_zone(&read(&base.join(format!("crates/{name}.crate"))).unwrap())
                    .unwrap();
            let a = c.arenas.iter().find(|a| a.name == "newarena").unwrap();
            let ArenaSource::Pack(bytes) = &a.source else {
                panic!()
            };
            assert_eq!(pack::read_bytes(bytes).unwrap().name, "New arena");
        }
    }

    #[test]
    fn deletion_promotes_next_arena_and_keeps_empty_crate_editable() {
        let (base, path) = fixture("remove");
        remove(&base, &path).unwrap();
        assert!(!path.exists());
        for name in ["main", "sub"] {
            let c =
                zonecrate::read_zone(&read(&base.join(format!("crates/{name}.crate"))).unwrap())
                    .unwrap();
            assert_eq!(c.arenas.len(), 1);
            assert_eq!(c.arenas[0].name, "svs");
        }
        let c = zonecrate::read_zone(&read(&base.join("crates/only.crate")).unwrap()).unwrap();
        assert!(c.arenas.is_empty());
        assert!(zonecrate::check(&c, &crate::library::Library::builtin()).is_err());
        let mut depot = crate::add_zone::AddZone::crate_builder(&base);
        let i = depot
            .existing
            .iter()
            .position(|e| e.file == "only")
            .unwrap();
        depot.click(crate::add_zone::Hit::Existing(i));
        depot.click(crate::add_zone::Hit::Edit(i));
        assert_eq!(depot.editing.as_deref(), Some("only"));
        assert!(depot.main.is_none());
    }
}
