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
}
