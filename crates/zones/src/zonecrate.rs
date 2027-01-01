//! Zone crates (owner, 2026-12-02): our own file type that ties a zone's
//! pieces together — map, ship settings, game mode, bots — under the zone's
//! name. Deployed crates are listed under Local Zones.
//!
//! The format is plain text for now (hand-editable until the Crate
//! Builder exists): `key = value` lines (`;` comments), then optionally a
//! `[Lineup]` section holding the zone's saved bot lineup and admins in the
//! zone-file format (see `bot_files`). Unknown keys are kept when saved, so
//! later tools can add their own (`graphics`, `sounds`, ...).

use crate::library::Library;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ZoneCrate {
    /// The zone's name in the zone list.
    pub name: String,
    pub map: String,
    pub ships: String,
    pub mode: String,
    /// Bot set to start with when the crate has no saved lineup yet.
    pub bots: String,
    /// The saved lineup section (zone-file text), if any.
    pub lineup: Option<String>,
    /// Keys this version does not know, kept in order.
    pub extra: Vec<(String, String)>,
    /// A zone of several arenas (Add Zone, owner 2026-12-09): the main
    /// arena first, then the subarenas. Empty for a one-arena text crate.
    pub arenas: Vec<ZoneArena>,
}

/// Where an arena of a zone comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArenaSource {
    /// A built-in zone's arena (its crate's key: "svs", "trench").
    Builtin(String),
    /// The zone's own copy of a `.arena` pack (the file's bytes).
    Pack(Vec<u8>),
}

/// One arena of a zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneArena {
    pub name: String,
    pub source: ArenaSource,
    /// One more copy of that arena of the zone, for several Team versus
    /// matches at once. (Made when the zone runs, never written down.)
    pub copy_of: Option<usize>,
}

impl ZoneCrate {
    /// Whether crowns are switched on in this zone (Zone Admin; owner,
    /// 2026-12-30): `crowns = on`.
    pub fn crowns(&self) -> bool {
        (self.extra.iter()).any(|(k, v)| k == "crowns" && v.eq_ignore_ascii_case("on"))
    }

    pub fn set_crowns(&mut self, on: bool) {
        self.extra.retain(|(k, _)| k != "crowns");
        if on {
            self.extra.push(("crowns".into(), "on".into()));
        }
    }
}

/// The built-in arenas a zone can use: crate key and arena name. They
/// bring their bots (their deploy rules are built in).
pub const BUILTIN_ARENAS: [(&str, &str); 5] = [
    ("svs", "svs"),
    ("trench", "trench"),
    ("king", "king"),
    ("killer-wasp", "killerwasp"),
    ("versus", "versus"),
];

/// An arena's name as SubSpace/Continuum writes them: all lowercase, no
/// spaces (owner, 2026-12-09). A pack "Flag Rush" is arena "flagrush".
pub fn arena_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether a crate file is a zone of several arenas (a zip) rather than
/// an old text crate.
pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

/// A zone of several arenas as a `.crate` file: a zip holding `zone.txt`
/// (`name`, `main`, `subarena` lines: `builtin:svs` or `pack:NAME`) and
/// the zone's own copy of each pack as `arenas/NAME.arena`.
pub fn write_zone(name: &str, arenas: &[ZoneArena]) -> Vec<u8> {
    let mut txt = format!("; A zone of several arenas (Add Zone).\nname = {name}\n");
    let mut files = Vec::new();
    for (i, a) in arenas.iter().enumerate() {
        let key = if i == 0 { "main" } else { "subarena" };
        match &a.source {
            ArenaSource::Builtin(k) => txt += &format!("{key} = builtin:{k}\n"),
            ArenaSource::Pack(bytes) => {
                txt += &format!("{key} = pack:{}\n", a.name);
                files.push((format!("arenas/{}.arena", a.name), bytes.clone()));
            }
        }
    }
    files.insert(0, ("zone.txt".to_owned(), txt.into_bytes()));
    crate::arena_builder::zip::write(&files)
}

/// A new hidden number for a zone or an arena, unlike any other.
pub fn new_number() -> String {
    use std::hash::{BuildHasher, Hasher};
    // (The system seeds these.)
    let n = || {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    };
    format!("{:016x}{:016x}", n(), n())
}

/// The Crowns switch of arena `arena` in a zone of several arenas, where it
/// was changed in Zone Admin: a line `crowns.NAME = on` in `zone.txt`.
pub fn arena_crowns(c: &ZoneCrate, arena: &str) -> Option<bool> {
    let key = format!("crowns.{}", arena.to_lowercase());
    let (_, v) = c.extra.iter().find(|(k, _)| *k == key)?;
    Some(v.eq_ignore_ascii_case("on"))
}

/// The file of such a zone with that switch set; everything else stays.
pub fn with_arena_crowns(bytes: &[u8], arena: &str, on: bool) -> Result<Vec<u8>, String> {
    let mut files = crate::arena_builder::zip::read(bytes)?;
    let txt = (files
        .iter_mut()
        .find(|f| f.0.eq_ignore_ascii_case("zone.txt")))
    .ok_or("This zone file has no zone.txt.")?;
    let key = format!("crowns.{}", arena.to_lowercase());
    let old = String::from_utf8_lossy(&txt.1).into_owned();
    let ours = |l: &str| (l.split_once('=')).is_some_and(|(k, _)| k.trim().to_lowercase() == key);
    let mut new: String = (old.lines())
        .filter(|l| !ours(l))
        .map(|l| format!("{l}\n"))
        .collect();
    new += &format!("{key} = {}\n", if on { "on" } else { "off" });
    txt.1 = new.into_bytes();
    Ok(crate::arena_builder::zip::write(&files))
}

/// The hidden number of the zone in a crate file.
pub fn number_of(bytes: &[u8]) -> Option<String> {
    let c = if is_zip(bytes) {
        read_zone(bytes)
    } else {
        parse(&String::from_utf8_lossy(bytes))
    };
    let (_, v) = c.ok()?.extra.into_iter().find(|(k, _)| k == "number")?;
    Some(v).filter(|v| !v.is_empty())
}

/// The crate file with this number; every other line stays.
pub fn with_number(bytes: &[u8], number: &str) -> Result<Vec<u8>, String> {
    let put = |text: &str| {
        let mut lines: Vec<&str> = text.lines().collect();
        let key = |l: &str| l.split_once('=').map(|(k, _)| k.trim().to_lowercase());
        let head = lines
            .iter()
            .position(|l| l.trim().eq_ignore_ascii_case("[lineup]"))
            .unwrap_or(lines.len());
        let new = format!("number = {number}");
        match (0..head).find(|&i| key(lines[i]).as_deref() == Some("number")) {
            Some(i) => lines[i] = &new,
            None => {
                let after_name = (0..head).find(|&i| key(lines[i]).as_deref() == Some("name"));
                lines.insert(after_name.map_or(0, |i| i + 1), &new);
            }
        }
        (lines.join("\n") + "\n").into_bytes()
    };
    if !is_zip(bytes) {
        return Ok(put(&String::from_utf8_lossy(bytes)));
    }
    let mut files = crate::arena_builder::zip::read(bytes)?;
    let zone = files
        .iter_mut()
        .find(|(n, _)| n.eq_ignore_ascii_case("zone.txt"))
        .ok_or("This zone file has no zone.txt.")?;
    zone.1 = put(&String::from_utf8_lossy(&zone.1));
    Ok(crate::arena_builder::zip::write(&files))
}

/// Read a zone of several arenas (see [`write_zone`]).
pub fn read_zone(bytes: &[u8]) -> Result<ZoneCrate, String> {
    let entries = crate::arena_builder::zip::read(bytes)?;
    let get = |name: &str| {
        entries
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, b)| b.clone())
    };
    let txt = get("zone.txt").ok_or("This zone file has no zone.txt.")?;
    let txt = String::from_utf8_lossy(&txt).into_owned();
    let mut c = ZoneCrate::default();
    let mut all = 0;
    for line in txt.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "name" => c.name = v.to_owned(),
            "main" | "subarena" => {
                if (k == "main") != c.arenas.is_empty() {
                    return Err("zone.txt must name the main arena first, once.".into());
                }
                let arena = if let Some(key) = v.strip_prefix("builtin:") {
                    let name = BUILTIN_ARENAS
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))
                        .map_or(key, |(_, n)| n);
                    ZoneArena {
                        name: arena_name(name),
                        source: ArenaSource::Builtin(key.to_lowercase()),
                        copy_of: None,
                    }
                } else if let Some(name) = v.strip_prefix("pack:") {
                    let bytes = get(&format!("arenas/{name}.arena"))
                        .ok_or(format!("The arena {name} is missing from this zone file."))?;
                    all += bytes.len();
                    if all > crate::arena_builder::zip::MOST_BYTES {
                        return Err("The arenas of this zone are too large.".into());
                    }
                    ZoneArena {
                        name: arena_name(name),
                        source: ArenaSource::Pack(bytes),
                        copy_of: None,
                    }
                } else {
                    return Err(format!("zone.txt: \"{v}\" isn't an arena."));
                };
                c.arenas.push(arena);
            }
            _ => c.extra.push((k, v.to_owned())),
        }
    }
    if c.name.is_empty() {
        return Err("zone.txt has no \"name = ...\" line".into());
    }
    if c.arenas.is_empty() && !c.extra.iter().any(|(k, v)| k == "empty" && v == "1") {
        return Err("zone.txt names no main arena".into());
    }
    Ok(c)
}

/// Read a crate. Errors name the line ("line 3: ...").
pub fn parse(text: &str) -> Result<ZoneCrate, String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut c = ZoneCrate::default();
    let mut lines = text.lines().enumerate();
    for (n, raw) in lines.by_ref() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.eq_ignore_ascii_case("[lineup]") {
            break;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("line {}: expected key = value", n + 1));
        };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_owned());
        match k.as_str() {
            "name" => c.name = v,
            "map" => c.map = v,
            "ships" => c.ships = v,
            "mode" => c.mode = v,
            "bots" => c.bots = v,
            _ => c.extra.push((k, v)),
        }
    }
    let rest: Vec<&str> = lines.map(|(_, l)| l).collect();
    if !rest.is_empty() {
        c.lineup = Some(rest.join("\n") + "\n");
    }
    if c.name.is_empty() {
        return Err("the crate has no \"name = ...\" line".into());
    }
    Ok(c)
}

/// Write a crate back as text.
pub fn write(c: &ZoneCrate) -> String {
    let mut out =
        String::from("; A zone crate: the pieces this zone is made of (library names).\n");
    for (k, v) in [
        ("name", &c.name),
        ("map", &c.map),
        ("ships", &c.ships),
        ("mode", &c.mode),
        ("bots", &c.bots),
    ] {
        out += &format!("{k} = {v}\n");
    }
    for (k, v) in &c.extra {
        out += &format!("{k} = {v}\n");
    }
    if let Some(l) = &c.lineup {
        out += "\n[Lineup]\n";
        out += l;
    }
    out
}

/// The index of a crate text's `mode =` line (before `[Lineup]`), if any.
fn mode_line(text: &str) -> Option<usize> {
    for (i, line) in text.lines().enumerate() {
        let t = line.trim().trim_start_matches('\u{feff}');
        if t.eq_ignore_ascii_case("[lineup]") {
            return None;
        }
        if t.starts_with(';') {
            continue;
        }
        if t.split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("mode"))
        {
            return Some(i);
        }
    }
    None
}

/// The game mode a crate's text names (lower-cased, as library names).
pub fn mode_of(text: &str) -> Option<String> {
    let line = text.lines().nth(mode_line(text)?)?;
    line.split_once('=').map(|(_, v)| v.trim().to_lowercase())
}

/// The crate text with only its `mode =` line changed to name `mode`;
/// every other line stays as it was. `None` when it has no mode line.
pub fn with_mode(text: &str, mode: &str) -> Option<String> {
    let at = mode_line(text)?;
    let mut out = String::new();
    for (i, piece) in text.split_inclusive('\n').enumerate() {
        if i == at {
            let ending = &piece[piece.trim_end_matches(['\r', '\n']).len()..];
            let key = piece.split_once('=').map_or("mode", |(k, _)| k.trim_end());
            out.push_str(&format!("{key} = {mode}{ending}"));
        } else {
            out.push_str(piece);
        }
    }
    Some(out)
}

/// Whether the crate can be entered with this library: every piece there
/// and readable, and a turf mode only on a map with flags.
pub fn check(c: &ZoneCrate, lib: &Library) -> Result<(), String> {
    if c.arenas.is_empty() && c.extra.iter().any(|(k, v)| k == "empty" && v == "1") {
        return Err("This zone has no main arena. Edit its crate to add one.".into());
    }
    if !c.arenas.is_empty() {
        for a in &c.arenas {
            let why = match &a.source {
                ArenaSource::Builtin(key) => match lib.crates.get(key) {
                    Some(text) => parse(text).and_then(|b| check(&b, lib)).err(),
                    None => Some("it isn't built into this game".into()),
                },
                ArenaSource::Pack(bytes) => {
                    crate::arena_builder::start_from_bytes(bytes, None).err()
                }
            };
            if let Some(why) = why {
                return Err(format!("arena \"{}\": {why}", a.name));
            }
        }
        return Ok(());
    }
    let map = lib
        .maps
        .get(&c.map)
        .ok_or_else(|| format!("map \"{}\" is missing", c.map))?;
    let tiles =
        sim::map::TileMap::from_lvl(map).map_err(|_| format!("map \"{}\" can't be read", c.map))?;
    if !lib.ships.contains_key(&c.ships) {
        return Err(format!("ship settings \"{}\" are missing", c.ships));
    }
    let mode = lib.mode(&c.mode)?;
    if let Some(g) = &mode.graphics {
        if !lib.packs.contains_key(g) {
            return Err(format!(
                "game mode \"{}\" needs picture pack \"{g}\", which is missing",
                c.mode
            ));
        }
    }
    if mode.needs_flags() {
        let flags = (0..1024).any(|y| (0..1024).any(|x| tiles.get(x, y) == 170));
        if !flags {
            return Err(format!(
                "mode \"{}\" needs flags, and map \"{}\" has none",
                c.mode, c.map
            ));
        }
    }
    if !c.bots.is_empty() && c.lineup.is_none() {
        let (sets, _) = crate::bot_files::library();
        if !sets.iter().any(|s| s.name.eq_ignore_ascii_case(&c.bots)) {
            return Err(format!("bot set \"{}\" is missing", c.bots));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(name: &str) -> ZoneArena {
        ZoneArena {
            name: name.into(),
            source: ArenaSource::Pack(crate::arena_builder::pack::sample_bytes(name)),
            copy_of: None,
        }
    }

    fn svs() -> ZoneArena {
        ZoneArena {
            name: "svs".into(),
            source: ArenaSource::Builtin("svs".into()),
            copy_of: None,
        }
    }

    #[test]
    fn arena_names_follow_continuum() {
        assert_eq!(arena_name("Flag Rush"), "flagrush");
        assert_eq!(arena_name("  My  Big Arena "), "mybigarena");
        assert_eq!(
            BUILTIN_ARENAS,
            [
                ("svs", "svs"),
                ("trench", "trench"),
                ("king", "king"),
                ("killer-wasp", "killerwasp"),
                ("versus", "versus")
            ]
        );
        // Older zone files: names shown the new way, packs still found.
        let bytes = write_zone("Z", &[svs(), pack("Flag Rush")]);
        let c = read_zone(&bytes).unwrap();
        let names: Vec<&str> = c.arenas.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["svs", "flagrush"]);
        assert!(matches!(&c.arenas[1].source, ArenaSource::Pack(b) if !b.is_empty()));
    }

    #[test]
    fn zone_round_trips() {
        let arenas = vec![svs(), pack("mine"), pack("other")];
        let bytes = write_zone("My zone", &arenas);
        assert!(is_zip(&bytes));
        assert!(!is_zip(b"name = x\n"));
        let c = read_zone(&bytes).unwrap();
        assert_eq!(c.name, "My zone");
        assert_eq!(c.arenas, arenas);
        check(&c, &Library::builtin()).unwrap();
        assert!(read_zone(b"junk").is_err());
    }

    #[test]
    fn a_broken_pack_names_its_arena() {
        let mut c = read_zone(&write_zone("Z", &[svs(), pack("b")])).unwrap();
        c.arenas[1].source = ArenaSource::Pack(b"junk".to_vec());
        let e = check(&c, &Library::builtin()).unwrap_err();
        assert!(e.starts_with("arena \"b\": "), "{e}");
        c.arenas[1].source = ArenaSource::Builtin("nowhere".into());
        assert!(check(&c, &Library::builtin()).is_err());
    }

    #[test]
    fn library_keeps_zip_crates_apart() {
        let d = std::env::temp_dir().join(format!("ssr-zipcrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("crates")).unwrap();
        std::fs::write(d.join("crates/Mine.crate"), write_zone("Mine", &[svs()])).unwrap();
        std::fs::write(
            d.join("crates/old.crate"),
            "name = Old\nmap = svs\nships = svs\nmode = none\n",
        )
        .unwrap();
        let (lib, _) = Library::load_from(&d);
        assert!(lib.zone_files.contains_key("mine"));
        assert!(!lib.crates.contains_key("mine"));
        assert!(lib.crates.contains_key("old"));
        assert!(!lib.zone_files.contains_key("old"));
    }

    #[test]
    fn mode_line_is_read_and_changed_alone() {
        let t = "; my zone\nname = Z\n Mode =  My Turf \nbots = x\n\n[Lineup]\nmode = not this\n";
        assert_eq!(mode_of(t).as_deref(), Some("my turf"));
        assert_eq!(
            with_mode(t, "vie turf").unwrap(),
            "; my zone\nname = Z\n Mode = vie turf\nbots = x\n\n[Lineup]\nmode = not this\n"
        );
        assert_eq!(with_mode("name = Z\n", "x"), None);
        assert_eq!(mode_of("name = Z\n[Lineup]\nmode = y\n"), None);
    }

    #[test]
    fn crate_round_trips_and_keeps_unknown_keys() {
        let text = "name = Mine\nmap = trench\nships = svs\nmode = trench-turf\nbots =\ngraphics = neon\n\n[Lineup]\nTeams=set\nBot=A, Spider, 0, Normal, Pub\n";
        let c = parse(text).unwrap();
        assert_eq!((c.map.as_str(), c.ships.as_str()), ("trench", "svs"));
        assert_eq!(c.extra, [("graphics".to_string(), "neon".to_string())]);
        assert!(c.lineup.as_deref().unwrap().contains("Bot=A"));
        assert_eq!(parse(&write(&c)).unwrap(), c);
    }

    #[test]
    fn broken_crate_is_listed_with_reason() {
        assert_eq!(
            parse("name = X\nmap trench\n"),
            Err("line 2: expected key = value".into())
        );
        assert!(parse("map = svs\n").is_err(), "a name is needed");
        let lib = Library::builtin();
        let c = parse("name = X\nmap = nowhere\nships = svs\nmode = none\n").unwrap();
        assert_eq!(check(&c, &lib), Err("map \"nowhere\" is missing".into()));
        let c = parse("name = X\nmap = svs\nships = svs\nmode = zzz\n").unwrap();
        assert_eq!(check(&c, &lib), Err("game mode \"zzz\" is missing".into()));
        let c = parse("name = X\nmap = svs\nships = svs\nmode = none\nbots = Nope\n").unwrap();
        assert_eq!(check(&c, &lib), Err("bot set \"Nope\" is missing".into()));
    }

    #[test]
    fn turf_mode_needs_flag_tiles() {
        let lib = Library::builtin();
        let c = parse("name = X\nmap = svs\nships = svs\nmode = trench-turf\n").unwrap();
        let e = check(&c, &lib).unwrap_err();
        assert!(e.contains("needs flags"), "{e}");
        // Non-traditional mixes are fine: SVS ships on the Trench Wars map.
        let c = parse("name = X\nmap = trench\nships = svs\nmode = trench-turf\n").unwrap();
        assert_eq!(check(&c, &lib), Ok(()));
    }

    #[test]
    fn mode_needs_its_picture_pack() {
        let mut lib = Library::builtin();
        lib.modes
            .insert("x".into(), "kind = turf\ngraphics = nothere\n".into());
        let c = parse("name = X\nmap = trench\nships = trench\nmode = x\n").unwrap();
        assert_eq!(
            check(&c, &lib),
            Err("game mode \"x\" needs picture pack \"nothere\", which is missing".into())
        );
    }

    #[test]
    fn builtin_crates_check_out() {
        let lib = Library::builtin();
        for (file, text) in &lib.crates {
            let c = parse(text).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert_eq!(check(&c, &lib), Ok(()), "{file}");
        }
    }

    #[test]
    fn crowns_are_kept() {
        let old = parse("name = A\nmap = svs\nships = svs\nmode = none\n").unwrap();
        assert!(!old.crowns(), "zones from before");
        let mut c = old.clone();
        c.set_crowns(true);
        c.set_crowns(true);
        assert!(write(&c).matches("crowns = on").count() == 1);
        let mut c = parse(&write(&c)).unwrap();
        assert!(c.crowns());
        c.set_crowns(false);
        assert_eq!(c, old);
    }
}
