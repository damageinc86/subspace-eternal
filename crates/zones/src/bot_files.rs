//! Bot files next to the program: the `bots` folder (the Workshop's bot
//! sets) and the zone's saved lineup (`zones/local-svs.txt`).

use bots::admin::Permissions;
use bots::lineup::{BringIn, Lineup, Teams};
use bots::set::{builtin_sets, file_name, parse_set, write_set, BotSet};
use sim::settings::SpawnArea;
use std::path::{Path, PathBuf};

/// The folder the program is in.
pub fn program_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The Workshop's bot sets: `bots/` next to the program.
pub fn bots_dir() -> PathBuf {
    program_dir().join("bots")
}

/// The local test zone's saved lineup.
pub fn zone_file() -> PathBuf {
    program_dir().join("zones").join("local-svs.txt")
}

/// The built-in sets, then every set file in `bots/` (a file with a
/// built-in set's name replaces it). Messages for bad files and lines.
pub fn library() -> (Vec<BotSet>, Vec<String>) {
    library_in(&bots_dir())
}

pub fn library_in(dir: &Path) -> (Vec<BotSet>, Vec<String>) {
    let mut sets = builtin_sets();
    let mut msgs = Vec::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "txt"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    for path in files {
        let file = path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&path) else {
            msgs.push(format!("{file}: can't be read"));
            continue;
        };
        let (set, problems) = parse_set(&text);
        msgs.extend(problems.into_iter().map(|m| format!("{file}: {m}")));
        if set.name.is_empty() {
            msgs.push(format!("{file}: has no Name= line, skipped"));
            continue;
        }
        match sets
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case(&set.name))
        {
            Some(old) => *old = set,
            None => sets.push(set),
        }
    }
    (sets, msgs)
}

/// Save a set to `bots/` as a text file.
pub fn save_set(set: &BotSet) -> Result<(), String> {
    save_set_in(&bots_dir(), set)
}

pub fn save_set_in(dir: &Path, set: &BotSet) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Can't make the bots folder: {e}"))?;
    let path = dir.join(file_name(&set.name));
    std::fs::write(&path, write_set(set)).map_err(|e| format!("Can't save {}: {e}", path.display()))
}

/// A saved zone-file lineup (empty lineup and the launcher as admin if
/// there is no file), with messages for bad lines.
#[cfg(any(test, feature = "testing"))]
pub fn load_zone_from(path: &Path) -> (Lineup, Permissions, Vec<String>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (Lineup::default(), Permissions::launcher("You"), Vec::new());
    };
    parse_zone(&text)
}

/// A lineup and its admins from zone-file text (a crate's `[Lineup]`).
pub fn parse_zone(text: &str) -> (Lineup, Permissions, Vec<String>) {
    // Notepad may start the file with a byte-order mark.
    let text = text.trim_start_matches('\u{feff}');
    let mut lineup = Lineup::default();
    let mut msgs = Vec::new();
    // Only the Bot= lines go to the set reader, in their own places, so
    // its "Line N" messages match the file.
    let mut bot_lines = String::new();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            bot_lines.push('\n');
            continue;
        };
        let v = v.trim();
        let key = k.trim().to_lowercase();
        match key.as_str() {
            "teams" => lineup.dispersal.teams = Teams::parse(v).unwrap_or_default(),
            "keep" => lineup.dispersal.keep = v.parse::<u8>().ok().filter(|n| (1..=32).contains(n)),
            "bringin" => {
                lineup.dispersal.bring_in = match v.parse::<u32>() {
                    Ok(n) if (1..=10).contains(&n) => BringIn::Every(n),
                    _ => BringIn::AllAtOnce,
                }
            }
            "deploy" => lineup.deploy_all = v.eq_ignore_ascii_case("on"),
            _ => {}
        }
        if key == "bot" {
            bot_lines += line;
        }
        bot_lines.push('\n');
    }
    let (set, problems) = parse_set(&bot_lines);
    msgs.extend(problems);
    lineup.add_set(&set);
    let mut perms = Permissions::from_text(text);
    if perms.admins.is_empty() {
        perms.admins.push("You".into());
    }
    (lineup, perms, msgs)
}

/// Save zone-file text as the local test zone's file.
pub fn save_zone_text(text: &str) -> Result<(), String> {
    let path = zone_file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Can't make the zones folder: {e}"))?;
    }
    std::fs::write(&path, text).map_err(|e| format!("Can't save {}: {e}", path.display()))
}

#[cfg(any(test, feature = "testing"))]
pub fn save_zone_to(path: &Path, lineup: &Lineup, perms: &Permissions) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Can't make the zones folder: {e}"))?;
    }
    std::fs::write(path, zone_text(lineup, perms))
        .map_err(|e| format!("Can't save {}: {e}", path.display()))
}

/// A lineup and its admins as zone-file text.
pub fn zone_text(lineup: &Lineup, perms: &Permissions) -> String {
    let d = &lineup.dispersal;
    let mut out = String::from("; The zone's bots and who may control them.\n");
    out += &format!("Teams={}\n", d.teams.word());
    out += &format!("Keep={}\n", d.keep.map_or("off".into(), |k| k.to_string()));
    out += &format!(
        "BringIn={}\n",
        match d.bring_in {
            BringIn::AllAtOnce => "all".into(),
            BringIn::Every(n) => n.to_string(),
        }
    );
    out += &format!("Deploy={}\n", if lineup.deploy_all { "on" } else { "off" });
    for b in &lineup.bots {
        out += &bots::set::bot_line(&b.spec);
        out.push('\n');
    }
    out += &perms.to_text();
    out
}

/// The arena's own team spawns as zone-file lines (`Spawn0=512,447,43`,
/// teams 0-3: X, Y, radius in tiles, as `[Spawn]`'s `Team0-X` ...).
pub fn spawn_text(spawns: &[SpawnArea; 4]) -> String {
    spawns
        .iter()
        .enumerate()
        .map(|(t, a)| format!("Spawn{t}={},{},{}\n", a.x, a.y, a.radius))
        .collect()
}

/// The arena's own team spawns from zone-file text, if it has any.
pub fn parse_spawns(text: &str) -> Option<[SpawnArea; 4]> {
    let mut spawns = [SpawnArea::default(); 4];
    let mut any = false;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim().to_lowercase();
        let Some(t) = k
            .strip_prefix("spawn")
            .and_then(|t| t.parse::<usize>().ok())
            .filter(|t| *t < 4)
        else {
            continue;
        };
        let n: Vec<i64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if let [x, y, r] = n[..] {
            spawns[t] = SpawnArea {
                x: x.clamp(-1023, 1023) as i16,
                y: y.clamp(-1023, 1023) as i16,
                radius: r.clamp(0, 1023) as u16,
            };
            any = true;
        }
    }
    any.then_some(spawns)
}

/// The Crowns switch of one arena, into the file of its zone.
pub fn save_arena_crowns(file: &str, arena: &str, on: bool) -> Result<(), String> {
    let path = program_dir().join("crates").join(format!("{file}.crate"));
    let bytes = std::fs::read(&path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
    let bytes = crate::zonecrate::with_arena_crowns(&bytes, arena, on)?;
    std::fs::write(&path, bytes).map_err(|e| format!("Can't save {}: {e}", path.display()))
}

/// Save a zone crate as `crates/<file>.crate` next to the program.
pub fn save_crate(file: &str, c: &crate::zonecrate::ZoneCrate) -> Result<(), String> {
    let dir = program_dir().join("crates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't make the crates folder: {e}"))?;
    let path = dir.join(format!("{file}.crate"));
    std::fs::write(&path, crate::zonecrate::write(c))
        .map_err(|e| format!("Can't save {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bots::lineup::{BringIn, Teams};
    use bots::set::builtin_sets;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-bot-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn spawn_lines_round_trip() {
        let s = [
            SpawnArea {
                x: 512,
                y: 447,
                radius: 43,
            },
            SpawnArea {
                x: -20,
                y: 30,
                radius: 0,
            },
            SpawnArea::default(),
            SpawnArea {
                x: 1,
                y: 2,
                radius: 3,
            },
        ];
        let text = spawn_text(&s);
        assert!(text.starts_with("Spawn0=512,447,43\n"));
        assert_eq!(parse_spawns(&text), Some(s));
        assert_eq!(parse_spawns("Teams=even\nBot=x"), None, "none saved");
        // In a zone file with the rest, the lineup reader skips them.
        let (l, _, msgs) = parse_zone(&format!("Teams=even\n{text}"));
        assert!(msgs.is_empty() && l.bots.is_empty(), "{msgs:?}");
    }

    #[test]
    fn zone_file_round_trip() {
        let d = temp_dir("zone");
        let path = d.join("zones").join("local-svs.txt");
        let mut l = Lineup::default();
        l.load(&builtin_sets()[0]);
        l.dispersal.teams = Teams::Own;
        l.dispersal.keep = Some(9);
        l.dispersal.bring_in = BringIn::AllAtOnce;
        l.deploy_all = true;
        let p = Permissions::launcher("You");
        save_zone_to(&path, &l, &p).unwrap();
        let (l2, p2, msgs) = load_zone_from(&path);
        assert!(msgs.is_empty(), "{msgs:?}");
        assert_eq!(l2, l);
        assert_eq!(p2, p);
        // No file yet: an empty lineup, the launcher as admin.
        let (l3, p3, _) = load_zone_from(&d.join("missing.txt"));
        assert!(l3.bots.is_empty());
        assert_eq!(p3, Permissions::launcher("You"));
    }

    #[test]
    fn zone_file_with_byte_order_mark_and_real_line_numbers() {
        let d = temp_dir("bom");
        let path = d.join("z.txt");
        std::fs::write(&path, "\u{feff}Teams=one\nKeep=off\nBot=A, Warbird, 0, Easy, Pub\nBot=B, Zeppelin, 0, Easy, Pub\n").unwrap();
        let (l, _, msgs) = load_zone_from(&path);
        assert_eq!(l.dispersal.teams, Teams::One);
        assert_eq!(l.bots.len(), 1);
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].starts_with("Line 4:"), "{msgs:?}");
    }

    #[test]
    fn library_adds_and_replaces_builtins() {
        let d = temp_dir("lib");
        let mut mine = builtin_sets()[1].clone();
        mine.bots[0].name = "Changed".into();
        save_set_in(&d, &mine).unwrap();
        save_set_in(
            &d,
            &bots::set::BotSet {
                name: "Extra".into(),
                bots: vec![],
            },
        )
        .unwrap();
        std::fs::write(d.join("broken.txt"), "Bot=x\n").unwrap();
        let (sets, msgs) = library_in(&d);
        let names: Vec<&str> = sets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "SVS pub (8)",
                "1v1 duelist",
                "Target practice",
                "TW base (16)",
                "Base Duel bots",
                bots::set::VERSUS_SET,
                bots::set::WARZONE_SET,
                bots::set::KILLER_WASP_SET,
                bots::set::KING_SET,
                "Extra"
            ]
        );
        assert_eq!(sets[1].bots[0].name, "Changed");
        assert!(msgs.iter().any(|m| m.contains("broken.txt")), "{msgs:?}");
    }
}
