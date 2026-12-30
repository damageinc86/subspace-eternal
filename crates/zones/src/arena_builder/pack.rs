//! `.arena` packs (owner, 2026-12-09): `arenas\<name>\<name>.arena` next to
//! the game, one zip file holding the arena's own copies of its settings
//! file, map and game mode (and the mode's pictures), plus `arena.txt`
//! saying which is which and where each came from.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// An arena: its own copies of its settings file, map and game mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaPack {
    pub name: String,
    /// The arena's hidden number, by which its scores are known whatever it
    /// is called (owner, 2026-12-24); empty: it has none yet.
    pub number: String,
    /// The settings file's name in the pack ("pub.conf") and its text.
    pub settings_name: String,
    pub settings: String,
    pub map_name: String,
    pub map: Vec<u8>,
    pub mode_name: String,
    pub mode: String,
    /// The mode's picture pack: its name and files (pack.txt, pictures).
    pub graphics: Option<(String, BTreeMap<String, Vec<u8>>)>,
    /// Where the settings, map and mode were copied from (for reference).
    pub from: [String; 3],
    /// The extended graphics the mode's `graphic` lines use on this map
    /// (picture name `folder/file` → PNG), kept at `extended/<name>`.
    pub extended: BTreeMap<String, Vec<u8>>,
    /// The pack's own extended graphics list (`graphics.txt`, owner
    /// 2026-12-16); None: an older pack without one.
    pub assignments: Option<Vec<(modes::baseduel::GraphicSlot, String)>>,
    /// Crowns switched on beside the mode (owner, 2026-12-30).
    pub crowns: bool,
}

impl ArenaPack {
    /// The graphics this arena shows: its own list, or for an older pack
    /// the `graphic` lines its mode copy has for its map.
    pub fn graphics_in_force(&self) -> Vec<(modes::baseduel::GraphicSlot, String)> {
        match &self.assignments {
            Some(list) => list.clone(),
            None => modes::parse(&self.mode)
                .map(|m| m.graphics_for(&self.from[1]))
                .unwrap_or_default(),
        }
    }
}

/// The `arenas` folder next to the game (`base`).
pub fn arenas_dir(base: &Path) -> PathBuf {
    base.join("arenas")
}

/// Where arena `name` lives: `arenas\<name>\<name>.arena`.
pub fn path_for(base: &Path, name: &str) -> PathBuf {
    arenas_dir(base).join(name).join(format!("{name}.arena"))
}

/// The pack's files, `arena.txt` first.
fn files(p: &ArenaPack) -> Vec<(String, Vec<u8>)> {
    let mut txt = format!(
        "; An arena made by the arena builder.\nname = {}\nsettings = {}\nmap = {}\nmode = {}\n",
        p.name, p.settings_name, p.map_name, p.mode_name
    );
    if !p.number.is_empty() {
        txt += &format!("number = {}\n", p.number);
    }
    if p.crowns {
        txt += "crowns = on\n";
    }
    if let Some((g, _)) = &p.graphics {
        txt += &format!("graphics = {g}\n");
    }
    txt += &format!(
        "from settings = {}\nfrom map = {}\nfrom mode = {}\n",
        p.from[0], p.from[1], p.from[2]
    );
    let mut out = vec![
        ("arena.txt".to_owned(), txt.into_bytes()),
        (p.settings_name.clone(), p.settings.clone().into_bytes()),
        (p.map_name.clone(), p.map.clone()),
        (p.mode_name.clone(), p.mode.clone().into_bytes()),
    ];
    if let Some((g, pics)) = &p.graphics {
        for (f, b) in pics {
            out.push((format!("graphics/{g}/{f}"), b.clone()));
        }
    }
    for (name, b) in &p.extended {
        out.push((format!("extended/{name}"), b.clone()));
    }
    if let Some(list) = &p.assignments {
        out.push((
            "graphics.txt".to_owned(),
            modes::graphics_list_text(list).into_bytes(),
        ));
    }
    out
}

pub fn encode(p: &ArenaPack) -> Vec<u8> {
    super::zip::write(&files(p))
}

/// Write pack `p` to `path` (folders made as needed). It is written to a
/// temporary file first, then put in place, so a failed save never leaves
/// half a pack.
pub fn write(path: &Path, p: &ArenaPack) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Couldn't save {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let tmp = path.with_extension("arena.tmp");
    std::fs::write(&tmp, encode(p)).map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

/// Read the pack at `path`.
pub fn read(path: &Path) -> Result<ArenaPack, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    read_bytes(&bytes)
}

/// Read a pack from its file's bytes (a pack copied into a zone crate).
pub fn read_bytes(bytes: &[u8]) -> Result<ArenaPack, String> {
    let entries = super::zip::read(bytes)?;
    let get = |name: &str| {
        entries
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, b)| b.clone())
    };
    let txt = get("arena.txt").ok_or("This .arena has no arena.txt.")?;
    let txt = String::from_utf8_lossy(&txt).into_owned();
    let value = |key: &str| {
        txt.lines()
            .filter(|l| !l.trim_start().starts_with(';'))
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim().to_owned())
    };
    let need = |key: &str, what: &str| -> Result<(String, Vec<u8>), String> {
        let name = value(key).ok_or(format!("arena.txt doesn't say which {what} to use."))?;
        let bytes = get(&name).ok_or(format!("The {what} {name} is missing from this .arena."))?;
        Ok((name, bytes))
    };
    let (settings_name, settings) = need("settings", "settings file")?;
    let (map_name, map) = need("map", "map")?;
    let (mode_name, mode) = need("mode", "game mode")?;
    let graphics = value("graphics").map(|g| {
        let prefix = format!("graphics/{g}/");
        let pics = entries
            .iter()
            .filter_map(|(n, b)| n.strip_prefix(&prefix).map(|f| (f.to_owned(), b.clone())))
            .collect();
        (g, pics)
    });
    let extended = entries
        .iter()
        .filter_map(|(n, b)| {
            n.strip_prefix("extended/")
                .map(|f| (f.to_owned(), b.clone()))
        })
        .collect();
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    let assignments = get("graphics.txt").map(|b| modes::parse_graphics_list(&text(b)));
    Ok(ArenaPack {
        assignments,
        crowns: value("crowns").is_some_and(|v| v.eq_ignore_ascii_case("on")),
        name: value("name").unwrap_or_default(),
        number: value("number").unwrap_or_default(),
        settings_name,
        settings: text(settings),
        map_name,
        map,
        mode_name,
        mode: text(mode),
        graphics,
        from: [
            value("from settings").unwrap_or_default(),
            value("from map").unwrap_or_default(),
            value("from mode").unwrap_or_default(),
        ],
        extended,
    })
}

/// A pack in `arenas\`.
#[derive(Clone, Debug, PartialEq)]
pub struct PackEntry {
    pub name: String,
    pub path: PathBuf,
    /// Why it can't be opened.
    pub problem: Option<String>,
}

/// The packs in `arenas\` (folders holding `<name>.arena`), by name.
pub fn list(base: &Path) -> Vec<PackEntry> {
    let Ok(rd) = std::fs::read_dir(arenas_dir(base)) else {
        return Vec::new();
    };
    let mut out: Vec<PackEntry> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path().join(format!("{name}.arena"));
            path.is_file().then(|| PackEntry {
                // Everything the builder needs must read, map and mode too.
                problem: super::start_from_pack(&path).err(),
                name,
                path,
            })
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// A folder in `arenas\` holding packs.
#[derive(Clone, Debug, PartialEq)]
pub struct PackFolder {
    pub name: String,
    pub packs: Vec<PackEntry>,
}

/// Every folder in `arenas\` holding at least one `.arena` file, with all
/// the packs in it (the arena builder's one-pack folders and folders the
/// player fills with several). Folders and packs sorted by name.
pub fn folders(base: &Path) -> Vec<PackFolder> {
    let Ok(rd) = std::fs::read_dir(arenas_dir(base)) else {
        return Vec::new();
    };
    let mut out: Vec<PackFolder> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let mut packs: Vec<PackEntry> = std::fs::read_dir(e.path())
                .ok()?
                .flatten()
                .map(|f| f.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case("arena"))
                })
                .map(|path| PackEntry {
                    name: path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    problem: None,
                    path,
                })
                .collect();
            if packs.is_empty() {
                return None;
            }
            packs.sort_by_key(|p| p.name.to_lowercase());
            Some(PackFolder {
                name: e.file_name().to_string_lossy().into_owned(),
                packs,
            })
        })
        .collect();
    out.sort_by_key(|f| f.name.to_lowercase());
    out
}

/// Read every pack of `f` and note why any can't be played.
pub fn check_packs(f: &mut PackFolder) {
    for p in &mut f.packs {
        p.problem = super::start_from_pack(&p.path).err();
    }
}

/// A pack the game can play (the SVS map and settings, the VIE flags
/// mode), as a `.arena` file's bytes, named `name`.
#[cfg(any(test, feature = "testing"))]
pub fn sample_bytes(name: &str) -> Vec<u8> {
    let p = ArenaPack {
        number: String::new(),
        assignments: None,
        crowns: false,
        name: name.into(),
        settings_name: "svs.conf".into(),
        settings: crate::ship_editor::sets::templates()[0].1.into(),
        map_name: "svs.lvl".into(),
        map: include_bytes!("../../../../assets/maps/svs.lvl").to_vec(),
        mode_name: "vie-flags.mode".into(),
        mode: include_str!("../../../../assets/modes/vie-flags.mode").into(),
        graphics: None,
        from: Default::default(),
        extended: Default::default(),
    };
    super::zip::write(&files(&p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample(name: &str) -> ArenaPack {
        let mut pics = BTreeMap::new();
        pics.insert("pack.txt".to_owned(), b"; pictures\n".to_vec());
        pics.insert("0w.png".to_owned(), vec![1, 2, 3]);
        ArenaPack {
            number: String::new(),
            assignments: None,
            crowns: false,
            name: name.into(),
            settings_name: "pub.conf".into(),
            settings: "[Flag]\nFlagMode=2\n".into(),
            map_name: "jav.lvl".into(),
            map: vec![9; 100],
            mode_name: "vie-turf.mode".into(),
            mode: "name = VIE turf\nkind = turf flags\n".into(),
            graphics: Some(("trench".into(), pics)),
            from: [
                "conf/pub/pub.conf".into(),
                "maps/jav/jav.lvl".into(),
                "VIE turf (built in)".into(),
            ],
            extended: Default::default(),
        }
    }

    fn zip_names(p: &ArenaPack) -> Vec<String> {
        super::super::zip::read(&encode(p))
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect()
    }

    #[test]
    fn the_crowns_switch_round_trips() {
        let mut p = sample("Night");
        let old = String::from_utf8(files(&p)[0].1.clone()).unwrap();
        assert!(!old.contains("crowns"), "off says nothing: {old}");
        assert!(!read_bytes(&encode(&p)).unwrap().crowns);
        p.crowns = true;
        assert!(read_bytes(&encode(&p)).unwrap().crowns);
        assert!(super::super::start_from_bytes(&encode(&p), None).is_ok_and(|s| s.crowns));
    }

    #[test]
    fn graphics_txt_round_trips() {
        use modes::baseduel::GraphicSlot;
        let mut p = sample("g");
        p.assignments = Some(vec![(GraphicSlot::FlagTaken, "red/t.png".into())]);
        assert_eq!(read_bytes(&encode(&p)).unwrap(), p);
        assert!(zip_names(&p).contains(&"graphics.txt".to_owned()));
    }

    #[test]
    fn cleared_set_stays_cleared() {
        let mut p = sample("c");
        p.assignments = Some(vec![]);
        assert_eq!(read_bytes(&encode(&p)).unwrap().assignments, Some(vec![]));
    }

    #[test]
    fn old_pack_uses_its_modes_lines() {
        use modes::baseduel::GraphicSlot;
        let mut p = sample("o");
        p.assignments = None;
        p.mode =
            "name = Warzone\nkind = carry\ngraphic flag-taken on red/redstar.lvl = red/t.png\n"
                .into();
        p.from[1] = "red/redstar.lvl".into();
        assert_eq!(
            p.graphics_in_force(),
            vec![(GraphicSlot::FlagTaken, "red/t.png".to_owned())]
        );
        assert!(!zip_names(&p).contains(&"graphics.txt".to_owned()));
        assert_eq!(read_bytes(&encode(&p)).unwrap().assignments, None);
    }

    #[test]
    fn extended_pictures_round_trip() {
        let mut p = sample("x");
        p.extended.insert("deva/warp.png".into(), vec![1, 2, 3]);
        let bytes = encode(&p);
        let names: Vec<String> = super::super::zip::read(&bytes)
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert!(
            names.contains(&"extended/deva/warp.png".to_owned()),
            "{names:?}"
        );
        assert_eq!(read_bytes(&bytes).unwrap(), p);
    }

    #[test]
    fn read_bytes_reads_what_write_wrote() {
        let d = scratch("bytes");
        let path = path_for(&d, "b");
        write(&path, &sample("b")).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(read_bytes(&bytes).unwrap(), sample("b"));
        assert!(read_bytes(b"junk").is_err());
    }

    #[test]
    fn folders_list_every_pack_in_each_folder() {
        let d = scratch("folders");
        let good = sample_bytes("a");
        std::fs::create_dir_all(d.join("arenas/mine")).unwrap();
        std::fs::write(d.join("arenas/mine/b.arena"), &good).unwrap();
        std::fs::write(d.join("arenas/mine/a.arena"), &good).unwrap();
        std::fs::write(d.join("arenas/mine/c.arena"), b"junk").unwrap();
        std::fs::create_dir_all(d.join("arenas/x")).unwrap();
        std::fs::write(d.join("arenas/x/x.arena"), &good).unwrap();
        std::fs::create_dir_all(d.join("arenas/empty")).unwrap();
        std::fs::write(d.join("arenas/empty/notes.txt"), b"hi").unwrap();
        let f = folders(&d);
        let names: Vec<(&str, Vec<&str>)> = f
            .iter()
            .map(|f| {
                (
                    f.name.as_str(),
                    f.packs.iter().map(|p| p.name.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(names, [("mine", vec!["a", "b", "c"]), ("x", vec!["x"])]);
        // Read only when asked (a folder opened), so listing is quick.
        assert!(f[0].packs.iter().all(|p| p.problem.is_none()));
        let mut mine = f[0].clone();
        check_packs(&mut mine);
        let probs: Vec<bool> = mine.packs.iter().map(|p| p.problem.is_some()).collect();
        assert_eq!(probs, [false, false, true]);
        assert!(folders(&d.join("nowhere")).is_empty());
    }

    #[test]
    fn pack_round_trips() {
        let d = scratch("round");
        let path = path_for(&d, "My arena");
        assert_eq!(
            path,
            d.join("arenas").join("My arena").join("My arena.arena")
        );
        write(&path, &sample("My arena")).unwrap();
        assert_eq!(read(&path).unwrap(), sample("My arena"));
        let mut plain = sample("Plain");
        plain.graphics = None;
        write(&path_for(&d, "Plain"), &plain).unwrap();
        assert_eq!(read(&path_for(&d, "Plain")).unwrap(), plain);
    }

    #[test]
    fn windows_zipped_pack_opens() {
        let d = scratch("deflated");
        let path = path_for(&d, "w");
        write(&path, &sample("w")).unwrap();
        let entries = super::super::zip::read(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::write(&path, super::super::zip::build(&entries, true)).unwrap();
        assert_eq!(read(&path).unwrap(), sample("w"));
    }

    #[test]
    fn failed_save_leaves_the_old_pack() {
        let d = scratch("fail");
        let path = path_for(&d, "a");
        write(&path, &sample("a")).unwrap();
        let tmp = path.with_extension("arena.tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        let mut changed = sample("a");
        changed.settings = "[Flag]\nFlagMode=0\n".into();
        assert!(write(&path, &changed).is_err());
        assert_eq!(read(&path).unwrap(), sample("a"));
    }

    #[test]
    fn list_marks_broken_packs() {
        let d = scratch("list");
        write(&path_for(&d, "good"), &sample("good")).unwrap();
        std::fs::create_dir_all(d.join("arenas/bad")).unwrap();
        std::fs::write(d.join("arenas/bad/bad.arena"), b"garbage").unwrap();
        std::fs::create_dir_all(d.join("arenas/empty")).unwrap();
        let l = list(&d);
        let names: Vec<&str> = l.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["bad", "good"]);
        assert!(l[0].problem.is_some() && l[1].problem.is_none());
        assert!(list(&d.join("nowhere")).is_empty());
    }

    #[test]
    fn missing_parts_are_named() {
        let d = scratch("parts");
        let p = d.join("x.arena");
        std::fs::write(&p, super::super::zip::write(&[("a.conf".into(), vec![])])).unwrap();
        assert_eq!(read(&p), Err("This .arena has no arena.txt.".into()));
        let txt = "name = x\nsettings = a.conf\nmap = jav.lvl\nmode = m.mode\n";
        let files = vec![
            ("arena.txt".to_owned(), txt.as_bytes().to_vec()),
            ("a.conf".to_owned(), vec![]),
            ("m.mode".to_owned(), vec![]),
        ];
        std::fs::write(&p, super::super::zip::write(&files)).unwrap();
        assert_eq!(
            read(&p),
            Err("The map jav.lvl is missing from this .arena.".into())
        );
    }
}
